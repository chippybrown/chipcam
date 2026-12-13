//! Small 2D helpers: ChipCAM nesting loops (lines, 3-point arcs, circles) to polylines, regions with
//! holes, and the widest circle a pocket floor holds (its usable width for tool choice).

use chipcam_engine::{Region, P2};
use chipcam_nesting::Seg;

/// Chord sag when flattening arcs, mm.
pub const SAG: f64 = 0.01;

pub fn signed_area(l: &[P2]) -> f64 {
    let n = l.len();
    (0..n).map(|i| l[i][0] * l[(i + 1) % n][1] - l[(i + 1) % n][0] * l[i][1]).sum::<f64>() / 2.0
}

fn arc_steps(r: f64, sweep: f64) -> usize {
    let step = if r > SAG { 2.0 * (1.0 - SAG / r).acos() } else { 0.5 };
    ((sweep.abs() / step.max(1e-3)).ceil() as usize).clamp(2, 720)
}

/// The circle through three points, or None when they are in line.
pub fn circle3(a: P2, m: P2, b: P2) -> Option<(P2, f64)> {
    let d = 2.0 * (a[0] * (m[1] - b[1]) + m[0] * (b[1] - a[1]) + b[0] * (a[1] - m[1]));
    if d.abs() < 1e-12 {
        return None;
    }
    let (a2, m2, b2) = (a[0] * a[0] + a[1] * a[1], m[0] * m[0] + m[1] * m[1], b[0] * b[0] + b[1] * b[1]);
    let cx = (a2 * (m[1] - b[1]) + m2 * (b[1] - a[1]) + b2 * (a[1] - m[1])) / d;
    let cy = (a2 * (b[0] - m[0]) + m2 * (a[0] - b[0]) + b2 * (m[0] - a[0])) / d;
    Some(([cx, cy], ((a[0] - cx).powi(2) + (a[1] - cy).powi(2)).sqrt()))
}

/// Points along a segment from its start, its end left out (the next segment starts there).
pub fn seg_points(s: &Seg) -> Vec<P2> {
    match s {
        Seg::Line { a, .. } => vec![*a],
        Seg::Arc { a, m, b } => {
            let Some((c, r)) = circle3(*a, *m, *b) else { return vec![*a, *m] };
            let ang = |p: P2| (p[1] - c[1]).atan2(p[0] - c[0]);
            let (a0, am, a1) = (ang(*a), ang(*m), ang(*b));
            let tau = std::f64::consts::TAU;
            let ccw = |x: f64| x.rem_euclid(tau);
            // Going anticlockwise from a, does m come before b?
            let sweep = if ccw(am - a0) < ccw(a1 - a0) { ccw(a1 - a0) } else { -ccw(a0 - a1) };
            let n = arc_steps(r, sweep);
            (0..n).map(|k| {
                let t = a0 + sweep * k as f64 / n as f64;
                [c[0] + r * t.cos(), c[1] + r * t.sin()]
            }).collect()
        }
        Seg::Circle { c, r } => {
            let n = arc_steps(*r, std::f64::consts::TAU).max(16);
            (0..n).map(|k| {
                let t = std::f64::consts::TAU * k as f64 / n as f64;
                [c[0] + r * t.cos(), c[1] + r * t.sin()]
            }).collect()
        }
    }
}

/// A closed loop as a polyline (no repeated closing point).
pub fn loop_points(l: &[Seg]) -> Vec<P2> {
    let mut pts: Vec<P2> = l.iter().flat_map(seg_points).collect();
    pts.dedup_by(|a, b| (a[0] - b[0]).abs() < 1e-7 && (a[1] - b[1]).abs() < 1e-7);
    if pts.len() > 2 {
        let (f, e) = (pts[0], pts[pts.len() - 1]);
        if (f[0] - e[0]).abs() < 1e-7 && (f[1] - e[1]).abs() < 1e-7 {
            pts.pop();
        }
    }
    pts
}

pub fn point_in(p: P2, l: &[P2]) -> bool {
    let mut inside = false;
    let n = l.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (l[i], l[j]);
        if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Loops (any orientation, outers and holes mixed) to regions: an outer CCW with its holes CW.
pub fn regions(loops: Vec<Vec<P2>>) -> Vec<Region> {
    let mut ls: Vec<Vec<P2>> = loops.into_iter().filter(|l| l.len() >= 3 && signed_area(l).abs() > 1e-6).collect();
    ls.sort_by(|a, b| signed_area(b).abs().total_cmp(&signed_area(a).abs()));
    // depth[i]: how many bigger loops contain loop i; parent: the smallest of them.
    let mut depth = vec![0usize; ls.len()];
    let mut parent = vec![None; ls.len()];
    for i in 0..ls.len() {
        let probe = interior_probe(&ls[i]);
        for j in 0..i {
            if point_in(probe, &ls[j]) {
                depth[i] += 1;
                parent[i] = Some(j);
            }
        }
    }
    let mut out: Vec<(usize, Region)> = Vec::new();
    for i in 0..ls.len() {
        if depth[i] % 2 == 0 {
            let mut o = ls[i].clone();
            if signed_area(&o) < 0.0 {
                o.reverse();
            }
            out.push((i, Region { outer: o, holes: vec![] }));
        }
    }
    for i in 0..ls.len() {
        if depth[i] % 2 == 1 {
            if let Some(p) = parent[i] {
                if let Some((_, r)) = out.iter_mut().find(|(k, _)| *k == p) {
                    let mut h = ls[i].clone();
                    if signed_area(&h) > 0.0 {
                        h.reverse();
                    }
                    r.holes.push(h);
                }
            }
        }
    }
    out.into_iter().map(|(_, r)| r).collect()
}

/// A point just inside a loop, near its first edge (a vertex can sit on another loop's boundary).
fn interior_probe(l: &[P2]) -> P2 {
    let (a, b) = (l[0], l[1 % l.len()]);
    let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len = (dx * dx + dy * dy).sqrt().max(1e-12);
    // Inward normal: left of the edge for an anticlockwise loop.
    let s = if signed_area(l) > 0.0 { 1.0 } else { -1.0 };
    let e = 1e-4;
    [mid[0] - s * dy / len * e, mid[1] + s * dx / len * e]
}

fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    ((p[0] - a[0] - t * dx).powi(2) + (p[1] - a[1] - t * dy).powi(2)).sqrt()
}

pub fn edge_distance(p: P2, r: &Region) -> f64 {
    std::iter::once(&r.outer).chain(r.holes.iter()).flat_map(|l| (0..l.len()).map(move |i| seg_dist(p, l[i], l[(i + 1) % l.len()]))).fold(f64::MAX, f64::min)
}

pub fn bbox(pts: impl IntoIterator<Item = P2>) -> (P2, P2) {
    pts.into_iter().fold(([f64::MAX; 2], [f64::MIN; 2]), |(lo, hi), p| ([lo[0].min(p[0]), lo[1].min(p[1])], [hi[0].max(p[0]), hi[1].max(p[1])]))
}

/// The diameter of the widest circle that fits in the region: the widest flat end mill that can
/// reach every part of a straight groove, and the number tool choice compares against.
pub fn inscribed_diameter(r: &Region) -> f64 {
    let (lo, hi) = bbox(r.outer.iter().copied());
    let (mut cx, mut cy) = ((lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0);
    let (mut sx, mut sy) = (hi[0] - lo[0], hi[1] - lo[1]);
    let mut best = 0.0f64;
    let n = 40;
    for _ in 0..6 {
        let (mut bx, mut by) = (cx, cy);
        for i in 0..=n {
            for j in 0..=n {
                let p = [cx - sx / 2.0 + sx * i as f64 / n as f64, cy - sy / 2.0 + sy * j as f64 / n as f64];
                if r.contains(p) {
                    let d = edge_distance(p, r);
                    if d > best {
                        best = d;
                        bx = p[0];
                        by = p[1];
                    }
                }
            }
        }
        cx = bx;
        cy = by;
        sx *= 4.0 / n as f64;
        sy *= 4.0 / n as f64;
    }
    2.0 * best
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }
    #[test]
    fn groove_width_is_its_short_side() {
        let r = Region { outer: rect(0.0, 0.0, 380.0, 6.0), holes: vec![] };
        assert!((inscribed_diameter(&r) - 6.0).abs() < 0.01, "{}", inscribed_diameter(&r));
        let r = Region { outer: rect(0.0, 0.0, 12.0, 406.4), holes: vec![] };
        assert!((inscribed_diameter(&r) - 12.0).abs() < 0.01);
    }
    #[test]
    fn holes_nest_inside_outers() {
        let rs = regions(vec![rect(10.0, 10.0, 20.0, 20.0), rect(0.0, 0.0, 100.0, 50.0)]);
        assert_eq!(rs.len(), 1);
        assert_eq!(rs[0].holes.len(), 1);
        assert!(signed_area(&rs[0].outer) > 0.0 && signed_area(&rs[0].holes[0]) < 0.0);
    }
    #[test]
    fn arcs_flatten_the_short_way_round() {
        let s = Seg::Arc { a: [10.0, 0.0], m: [7.0710678, 7.0710678], b: [0.0, 10.0] };
        let pts = seg_points(&s);
        assert!(pts.iter().all(|p| p[0] >= -1e-9 && p[1] >= -1e-9), "quarter arc stays in +x+y");
    }
}
