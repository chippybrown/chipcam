//! G-code back to typed moves, for the viewer and the simulator: what the machine will do, read
//! from the very program that is exported (not from an internal toolpath that could differ).

use serde::Serialize;

pub const RAPID: u8 = 0;
pub const CUT: u8 = 1;
pub const RAMP: u8 = 2;
pub const PLUNGE: u8 = 3;
pub const RETRACT: u8 = 4;

/// Rapid rates used for timing (XY, Z), mm/min: the estimator uses the same.
pub const RAPID_RATE: [f64; 2] = chipcam_engine::estimate::RAPID;

#[derive(Clone, Debug, Serialize)]
pub struct Move {
    pub kind: u8,
    pub a: [f64; 3],
    pub b: [f64; 3],
    pub tool: u32,
    pub feed: f64,
    pub op: usize,
    /// 1-based program line.
    pub line: usize,
    pub seconds: f64,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Program {
    pub moves: Vec<Move>,
    /// Operation names from the post's "( -- name -- )" comments; index 0 is "setup".
    pub ops: Vec<String>,
    pub tools: Vec<u32>,
}

impl Program {
    /// [kind, x0, y0, z0, x1, y1, z1, tool, feed, op, line, seconds] per move, flat.
    pub fn flat(&self) -> Vec<f64> {
        let mut v = Vec::with_capacity(self.moves.len() * 12);
        for m in &self.moves {
            v.extend([m.kind as f64, m.a[0], m.a[1], m.a[2], m.b[0], m.b[1], m.b[2], m.tool as f64, m.feed, m.op as f64, m.line as f64, m.seconds]);
        }
        v
    }
    pub fn seconds(&self) -> f64 {
        self.moves.iter().map(|m| m.seconds).sum()
    }
}

fn words(code: &str) -> Vec<(char, f64)> {
    let mut out = vec![];
    let b: Vec<char> = code.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let c = b[i].to_ascii_uppercase();
        if c.is_ascii_alphabetic() {
            let mut j = i + 1;
            while j < b.len() && (b[j].is_ascii_digit() || b[j] == '.' || b[j] == '-' || b[j] == '+' || b[j] == ' ') {
                if b[j] == ' ' && j + 1 < b.len() && b[j + 1].is_ascii_alphabetic() {
                    break;
                }
                j += 1;
            }
            let num: String = b[i + 1..j].iter().filter(|c| !c.is_whitespace()).collect();
            if let Ok(v) = num.parse::<f64>() {
                out.push((c, v));
            }
            i = j;
        } else {
            i += 1;
        }
    }
    out
}

fn kind_of(a: [f64; 3], b: [f64; 3], rapid: bool) -> Option<u8> {
    let dxy = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    let dz = b[2] - a[2];
    if dxy < 1e-6 && dz.abs() < 1e-6 {
        return None;
    }
    Some(if rapid {
        // A rapid straight up out of the cut is a retract; rapids down to the plunge height and
        // across are travel.
        if dxy < 1e-6 && dz > 0.0 && a[2] < 0.0 { RETRACT } else { RAPID }
    } else if dxy < 1e-6 {
        if dz < 0.0 { PLUNGE } else { RETRACT }
    } else if dz.abs() > 1e-6 {
        RAMP
    } else {
        CUT
    })
}

fn seconds(kind: u8, a: [f64; 3], b: [f64; 3], feed: f64) -> f64 {
    let dxy = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
    let dz = (b[2] - a[2]).abs();
    if kind == RAPID {
        60.0 * (dxy / RAPID_RATE[0]).max(dz / RAPID_RATE[1])
    } else {
        60.0 * (dxy * dxy + dz * dz).sqrt() / feed.max(1.0)
    }
}

/// Parses a program (absolute XY plane moves, G0-G3, inch or mm). `home_z`: where the tool is
/// after a G28 Z home, in program Z.
pub fn parse(text: &str, home_z: f64) -> Program {
    let mut p = Program { ops: vec!["setup".into()], ..Program::default() };
    let mut pos = [0.0, 0.0, home_z];
    let (mut modal, mut feed, mut tool, mut op, mut scale) = (0u32, 1000.0, 0u32, 0usize, 1.0);
    for (ln, raw) in text.lines().enumerate() {
        let line = raw.trim();
        // Operation names: "( -- S1 Cut Outlines -- )".
        let marker = line.strip_prefix("( -- ").and_then(|s| s.strip_suffix(" -- )")).or_else(|| line.strip_prefix("; -- ").and_then(|s| s.strip_suffix(" --")));
        if let Some(inner) = marker {
            p.ops.push(inner.trim().to_string());
            op = p.ops.len() - 1;
            continue;
        }
        // "( ==== tool 3: name ==== )": the tool of a program that changes it by hand (M0), or the
        // one an M6 is about to load.
        let heading = line.strip_prefix("( ====").or_else(|| line.strip_prefix("; ===="));
        if let Some(rest) = heading.map(str::trim_start).and_then(|r| r.strip_prefix("tool ")) {
            let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if rest[digits.len()..].starts_with(':') {
                if let Ok(t) = digits.parse::<u32>() {
                    tool = t;
                    if !p.tools.contains(&tool) {
                        p.tools.push(tool);
                    }
                }
            }
            continue;
        }
        let mut code = String::new();
        let mut depth = 0;
        for c in line.chars() {
            match c {
                '(' => depth += 1,
                ')' => depth = (depth - 1).max(0),
                ';' if depth == 0 => break,
                _ if depth == 0 => code.push(c),
                _ => {}
            }
        }
        let w = words(&code);
        if w.is_empty() {
            continue;
        }
        let g: Vec<f64> = w.iter().filter(|(c, _)| *c == 'G').map(|(_, v)| *v).collect();
        let get = |c: char| w.iter().find(|(k, _)| *k == c).map(|(_, v)| *v);
        if g.iter().any(|&v| v == 20.0) {
            scale = 25.4;
        }
        if g.iter().any(|&v| v == 21.0) {
            scale = 1.0;
        }
        if w.iter().any(|&(c, v)| c == 'M' && v == 6.0) {
            if let Some(t) = get('T') {
                tool = t as u32;
                if !p.tools.contains(&tool) {
                    p.tools.push(tool);
                }
            }
        }
        if let Some(f) = get('F') {
            feed = f * scale;
        }
        if g.iter().any(|&v| v == 30.0) {
            // Masso park (G30): treated as a rapid to the current XY at home Z when no axes are given.
            let to = [get('X').map_or(pos[0], |v| v * scale), get('Y').map_or(pos[1], |v| v * scale), home_z];
            if let Some(k) = kind_of(pos, to, true) {
                p.moves.push(Move { kind: k, a: pos, b: to, tool, feed, op, line: ln + 1, seconds: seconds(k, pos, to, feed) });
            }
            pos = to;
            continue;
        }
        if g.iter().any(|&v| v == 28.0) {
            // Home: Z first, then X Y (as the Masso post writes it).
            let mut to = pos;
            if get('Z').is_some() {
                to[2] = home_z;
            }
            if get('X').is_some() || get('Y').is_some() {
                to[0] = 0.0;
                to[1] = 0.0;
            }
            if let Some(k) = kind_of(pos, to, true) {
                p.moves.push(Move { kind: k, a: pos, b: to, tool, feed, op, line: ln + 1, seconds: seconds(k, pos, to, feed) });
            }
            pos = to;
            continue;
        }
        if g.iter().any(|&v| v == 91.0 || v == 4.0 || v == 53.0) {
            continue;
        }
        for &v in &g {
            if v == 0.0 || v == 1.0 || v == 2.0 || v == 3.0 {
                modal = v as u32;
            }
        }
        let (x, y, z) = (get('X'), get('Y'), get('Z'));
        if x.is_none() && y.is_none() && z.is_none() {
            continue;
        }
        let to = [x.map_or(pos[0], |v| v * scale), y.map_or(pos[1], |v| v * scale), z.map_or(pos[2], |v| v * scale)];
        match modal {
            2 | 3 => {
                // The centre by its offsets (I J), or from the radius (R).
                let c = match (get('I').or(get('J')), get('R')) {
                    (None, Some(r)) => chipcam_engine::ops::arc_centre([pos[0], pos[1]], [to[0], to[1]], r * scale, modal == 3).unwrap_or([pos[0], pos[1]]),
                    _ => [pos[0] + get('I').unwrap_or(0.0) * scale, pos[1] + get('J').unwrap_or(0.0) * scale],
                };
                let r = ((pos[0] - c[0]).powi(2) + (pos[1] - c[1]).powi(2)).sqrt();
                let a0 = (pos[1] - c[1]).atan2(pos[0] - c[0]);
                let mut a1 = (to[1] - c[1]).atan2(to[0] - c[0]);
                let tau = std::f64::consts::TAU;
                if modal == 3 {
                    while a1 <= a0 + 1e-9 {
                        a1 += tau;
                    }
                } else {
                    while a1 >= a0 - 1e-9 {
                        a1 -= tau;
                    }
                }
                let sweep = a1 - a0;
                let n = ((sweep.abs() * r / 1.0).ceil() as usize).clamp(4, 256);
                let kind = if (to[2] - pos[2]).abs() > 1e-6 { RAMP } else { CUT };
                let mut prev = pos;
                for k in 1..=n {
                    let t = k as f64 / n as f64;
                    let q = if k == n { to } else { [c[0] + r * (a0 + sweep * t).cos(), c[1] + r * (a0 + sweep * t).sin(), pos[2] + (to[2] - pos[2]) * t] };
                    p.moves.push(Move { kind, a: prev, b: q, tool, feed, op, line: ln + 1, seconds: seconds(kind, prev, q, feed) });
                    prev = q;
                }
            }
            m => {
                if let Some(k) = kind_of(pos, to, m == 0) {
                    p.moves.push(Move { kind: k, a: pos, b: to, tool, feed, op, line: ln + 1, seconds: seconds(k, pos, to, feed) });
                }
            }
        }
        pos = to;
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn radius_arcs_and_hand_changed_tools_are_read() {
        // A quarter circle anticlockwise from (30,10) to (40,20): R10 is the minor arc, R-10 the major one.
        let g = "; -- Pocket --\n( ==== tool 4: 6 mm end mill ==== )\nM0\nG0 X30 Y10\nG1 Z-2 F900\nG3 X40 Y20 R10 F1000\n";
        let p = parse(g, 25.0);
        assert_eq!(p.tools, vec![4]);
        assert_eq!(p.ops, vec!["setup", "Pocket"]);
        let arc: Vec<_> = p.moves.iter().filter(|m| m.kind == CUT).collect();
        assert!(arc.iter().all(|m| m.b[0] >= 30.0 - 1e-9 && m.b[1] <= 20.0 + 1e-9), "{arc:?}");
        let end = arc.last().unwrap().b;
        assert!((end[0] - 40.0).abs() < 1e-9 && (end[1] - 20.0).abs() < 1e-9);
        let major = parse("G0 X30 Y10\nG3 X40 Y20 R-10 F1000\n", 25.0);
        assert!(major.moves.iter().any(|m| m.b[0] > 49.0), "a major arc is three quarters of the circle about (40,10)");
    }

    #[test]
    fn moves_are_typed() {
        let g = "( -- Pocket -- )\nT3 M6\nG0 Z6\nG0 X10 Y10\nG1 Z0 F900\nG1 X20 Y10 Z-2 F2200\nG1 X30 Y10\nG3 X40 Y20 I0 J10\nG1 Z-4\nG1 Z0\nG0 Z6\n";
        let p = parse(g, 25.0);
        let kinds: Vec<u8> = p.moves.iter().map(|m| m.kind).collect();
        assert_eq!(kinds[0], RAPID);
        assert_eq!(kinds[1], RAPID);
        assert_eq!(kinds[2], PLUNGE);
        assert_eq!(kinds[3], RAMP);
        assert_eq!(kinds[4], CUT);
        assert!(kinds.contains(&RETRACT));
        assert_eq!(p.ops, vec!["setup", "Pocket"]);
        assert_eq!(p.tools, vec![3]);
        let arc_end = p.moves.iter().rev().find(|m| m.kind == CUT).unwrap().b;
        assert!((arc_end[0] - 40.0).abs() < 1e-9 && (arc_end[1] - 20.0).abs() < 1e-9);
        // Anticlockwise from (30,10) about (30,20) to (40,20) is the short quarter, all at x >= 30.
        assert!(p.moves.iter().filter(|m| m.kind == CUT).all(|m| m.b[0] >= 30.0 - 1e-9));
    }
}
