//! The companion `<design>.cam.json`, saved beside the .sc file: sheet size, where each part
//! sits, the machining rules and feeds. CAM never goes into the .sc file, so the design's history
//! stays pure CAD; re-importing a changed design keeps every part's placement by its name.

use crate::parts::{AutoNest, PartGeom};
use chipcam_engine::setup::Coolant;
use chipcam_engine::P2;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SheetCfg {
    /// Along X (the router's 48 in axis), mm.
    pub width: f64,
    /// Along Y (the 96 in axis), mm.
    pub length: f64,
    pub margin: f64,
    pub spacing: f64,
}
impl Default for SheetCfg {
    fn default() -> Self {
        SheetCfg { width: 1219.2, length: 2438.4, margin: 12.7, spacing: 12.7 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SheetDef {
    pub thickness: f64,
}
impl Default for SheetDef {
    fn default() -> Self {
        SheetDef { thickness: 18.0 }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Placement {
    pub sheet: usize,
    /// Lower-left corner of the placed part on the sheet, mm.
    pub x: f64,
    pub y: f64,
    /// Quarter turns anticlockwise from the canonical frame (long side along Y): 0..3.
    pub rot: u8,
    /// Turned over (about the sheet's Y axis): the other face up.
    pub flip: bool,
    pub excluded: bool,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ToolPick {
    #[default]
    Auto,
    Manual,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Rules {
    /// One of the six on the Rules tab (see `material`): "Plywood" (the default), "MDF", "Melamine /
    /// particleboard", "Hardwood", "Softwood" or "Plastic / acrylic". It steers the automatic bit
    /// pick and the feed hints, and names the library's cutting data.
    pub material: String,
    /// Who chooses the bits: ChipCAM, from the bits the library has (`auto`, the default), or the
    /// `profile_tool` and `pocket_tools` below (`manual`).
    pub tool_pick: ToolPick,
    /// How far cut-outs go into the spoilboard, mm.
    pub cut_through: f64,
    /// With `tool_pick` manual: the tool number for cut-outs.
    pub profile_tool: u32,
    /// With `tool_pick` manual: the flat end mills pockets may use, biggest first wins: a pocket gets the biggest that fits
    /// its narrowest spot, so 6 mm grooves go to a 1/8 in bit and 12 mm rabbets to a 1/4 in bit.
    pub pocket_tools: Vec<u32>,
    pub tabs: usize,
    pub tab_length: f64,
    pub tab_thickness: f64,
    /// Tabs are never thicker than this share of the sheet.
    pub tab_max_fraction: f64,
    pub ramp_angle: f64,
    /// Finishing lap on the walls of wide pockets, mm (0: none).
    pub finish_pass: f64,
    /// Thicker bodies are not sheet parts, mm.
    pub max_panel_thickness: f64,
    /// A tool fits a pocket up to this much wider than the pocket, mm.
    pub fit_tolerance: f64,
    /// Rest machining skips leftover strips narrower than this (and than half the smaller bit), mm:
    /// the corner cusps every round bit leaves are not worth a tool change.
    pub rest_min_width: f64,
}
impl Default for Rules {
    fn default() -> Self {
        Rules {
            material: "Plywood".into(),
            tool_pick: ToolPick::Auto,
            cut_through: 0.25,
            profile_tool: 2,
            pocket_tools: vec![2, 3],
            tabs: 4,
            tab_length: 10.0,
            tab_thickness: 3.0,
            tab_max_fraction: 0.45,
            ramp_angle: 3.0,
            finish_pass: 0.3,
            max_panel_thickness: 40.0,
            fit_tolerance: 0.01,
            rest_min_width: 1.5,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Machine {
    /// The tool library's machine name (tool numbers are per machine).
    pub name: String,
    pub safe_z: f64,
    pub plunge_gap: f64,
    pub spindle_delay_s: f64,
    pub return_home: bool,
    /// The post processor: `masso` (the default), `linuxcnc`, `mach`, `grbl`, `fanuc`, or the name or path of a
    /// custom post file. Jobs saved before posts were selectable have none: Masso.
    #[serde(alias = "dialect")]
    pub post: String,
    /// Park the tool at `park_x`, `park_y` (machine mm) at safe Z when done.
    pub park: bool,
    pub park_x: f64,
    pub park_y: f64,
    /// Stop after each automatic tool change to check the tool.
    pub pause_after_tool_change: bool,
    /// Dust collector or vacuum on and off, with the post's default codes or these (`M64 P1`).
    pub dust: bool,
    pub dust_on: String,
    pub dust_off: String,
    pub coolant: Coolant,
    /// Number the lines (N10, N20 ...). Missing: as the post does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_numbers: Option<bool>,
    /// Write comments in the G-code. Off: code only.
    pub comments: bool,
    /// Compact output: only the plain operation comments, for very large files. Off (the default):
    /// the G-code has a header, tool lists and comments for each part and operation.
    pub compact: bool,
}
impl Default for Machine {
    fn default() -> Self {
        Machine {
            name: "Masso".into(),
            safe_z: 6.0,
            plunge_gap: 2.0,
            spindle_delay_s: 4.5,
            return_home: true,
            post: crate::post::DEFAULT.into(),
            park: false,
            park_x: 0.0,
            park_y: 0.0,
            pause_after_tool_change: false,
            dust: false,
            dust_on: String::new(),
            dust_off: String::new(),
            coolant: Coolant::Off,
            line_numbers: None,
            comments: true,
            compact: false,
        }
    }
}

/// Wood feeds per tool number (the library's cutting data is for metals).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Feed {
    pub rpm: f64,
    pub feed: f64,
    pub plunge: f64,
    pub pocket_step: f64,
    pub profile_step: f64,
    pub stepover: f64,
}
impl Default for Feed {
    fn default() -> Self {
        Feed { rpm: 18000.0, feed: 3000.0, plunge: 1000.0, pocket_step: 2.0, profile_step: 3.0, stepover: 0.4 }
    }
}

pub fn default_feeds() -> BTreeMap<String, Feed> {
    let f = |rpm, feed, plunge, pocket_step, profile_step| Feed { rpm, feed, plunge, pocket_step, profile_step, stepover: 0.4 };
    BTreeMap::from([
        ("1".to_string(), f(18000.0, 4500.0, 1500.0, 4.0, 6.0)),
        ("2".to_string(), f(18000.0, 3800.0, 1500.0, 3.0, 5.0)),
        ("3".to_string(), f(18000.0, 2200.0, 900.0, 2.0, 2.0)),
    ])
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CamFile {
    pub format: String,
    pub version: u32,
    /// The design's file name (the .sc beside this file).
    pub design: String,
    pub sheet: SheetCfg,
    pub sheets: Vec<SheetDef>,
    pub parts: BTreeMap<String, Placement>,
    pub rules: Rules,
    pub machine: Machine,
    pub feeds: BTreeMap<String, Feed>,
    /// Per-cut tool choices that replace the automatic pick, by the cut's key (`S1 pocket 6 T1`: the
    /// sheet, the depth and the bit the automatic pick gives it; `S1 cut-outs`) to a tool number. Absent means every cut is automatic.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tool_overrides: BTreeMap<String, u32>,
}
impl Default for CamFile {
    fn default() -> Self {
        CamFile {
            format: "solidcraft-cam-studio".into(),
            version: 1,
            design: String::new(),
            sheet: SheetCfg::default(),
            sheets: vec![],
            parts: BTreeMap::new(),
            rules: Rules::default(),
            machine: Machine::default(),
            feeds: default_feeds(),
            tool_overrides: BTreeMap::new(),
        }
    }
}

/// `dado-box.sc` -> `dado-box.cam.json`, in the same folder.
pub fn cam_path(design: &Path) -> PathBuf {
    let stem = design.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "design".into());
    design.with_file_name(format!("{stem}.cam.json"))
}

pub fn load(path: &Path) -> Option<CamFile> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

pub fn save(path: &Path, cam: &CamFile) -> Result<(), String> {
    let text = serde_json::to_string_pretty(cam).map_err(|e| e.to_string())?;
    std::fs::write(path, text + "\n").map_err(|e| format!("couldn't write {}: {e}", path.display()))
}

pub fn apply_auto(cam: &mut CamFile, auto: &AutoNest) {
    cam.sheets = auto.sheets.iter().map(|&t| SheetDef { thickness: t }).collect();
    cam.parts = auto.places.iter().map(|(n, s, x, y, r)| (n.clone(), Placement { sheet: *s, x: *x, y: *y, rot: *r, flip: false, excluded: false })).collect();
}

/// After (re)import: keep saved placements for parts that still exist on a sheet of their
/// thickness, auto-place the rest, drop parts that are gone. Returns what changed, for the log.
pub fn merge(saved: Option<CamFile>, auto: &AutoNest, parts: &[PartGeom], design_name: &str) -> (CamFile, Vec<String>) {
    let mut notes = vec![];
    let Some(mut cam) = saved else {
        let mut cam = CamFile { design: design_name.to_string(), ..CamFile::default() };
        apply_auto(&mut cam, auto);
        notes.push(format!("new layout: {} parts on {} sheets", cam.parts.len(), cam.sheets.len()));
        return (cam, notes);
    };
    cam.design = design_name.to_string();
    // Sheets: keep the saved ones and add any thickness that is new.
    for &t in &auto.sheets {
        if !cam.sheets.iter().any(|s| (s.thickness - t).abs() < 0.1) {
            cam.sheets.push(SheetDef { thickness: t });
        }
    }
    let mut parts_out = BTreeMap::new();
    for g in parts {
        let ok = cam.parts.get(&g.name).filter(|p| cam.sheets.get(p.sheet).is_some_and(|s| (s.thickness - g.thickness).abs() < 0.1)).cloned();
        match ok {
            Some(p) => {
                parts_out.insert(g.name.clone(), p);
            }
            None => {
                if let Some((_, s, x, y, r)) = auto.places.iter().find(|q| q.0 == g.name) {
                    let t = auto.sheets[*s];
                    let sheet = cam.sheets.iter().position(|d| (d.thickness - t).abs() < 0.1).unwrap_or(0);
                    parts_out.insert(g.name.clone(), Placement { sheet, x: *x, y: *y, rot: *r, flip: false, excluded: false });
                    notes.push(format!("{}: new or changed thickness, placed automatically (check for overlap)", g.name));
                }
            }
        }
    }
    for n in cam.parts.keys() {
        if !parts_out.contains_key(n) {
            notes.push(format!("{n}: no longer in the design, removed from the layout"));
        }
    }
    cam.parts = parts_out;
    (cam, notes)
}

/// A canonical point (x, y) of a part w x h placed by `p`.
pub fn place_xy(w: f64, h: f64, p: &Placement, q: P2) -> P2 {
    let (x, y) = if p.flip { (w - q[0], q[1]) } else { (q[0], q[1]) };
    let (u, v) = match p.rot % 4 {
        1 => (h - y, x),
        2 => (w - x, h - y),
        3 => (y, w - x),
        _ => (x, y),
    };
    [u + p.x, v + p.y]
}

/// The placed part's extents along X and Y.
pub fn placed_size(w: f64, h: f64, p: &Placement) -> (f64, f64) {
    if p.rot % 2 == 1 { (h, w) } else { (w, h) }
}

/// Why placing `name` at `pl` breaks the sheet rules, if it does: its outline must stay at least
/// `sheet.margin` inside every sheet edge and at least `sheet.spacing` away from every other part
/// on the same sheet (true outline distance, so a part can never overlap or sit inside another).
pub fn placement_problem(parts: &[crate::parts::PartGeom], cam: &CamFile, name: &str, pl: &Placement) -> Option<String> {
    let g = parts.iter().find(|g| g.name == name)?;
    if pl.excluded {
        return None;
    }
    let me = placed_loops(g, pl);
    let (lo, hi) = loops_bbox(&me);
    let (m, gap) = (cam.sheet.margin, cam.sheet.spacing);
    let (sw, sl) = (cam.sheet.width, cam.sheet.length);
    let eps = 1e-6;
    if lo[0] < m - eps || lo[1] < m - eps || hi[0] > sw - m + eps || hi[1] > sl - m + eps {
        return Some(format!("{name} would go inside the {} edge margin", fmt_mm(m)));
    }
    for o in parts {
        if o.name == name {
            continue;
        }
        let Some(opl) = cam.parts.get(&o.name) else { continue };
        if opl.excluded || opl.sheet != pl.sheet {
            continue;
        }
        let other = placed_loops(o, opl);
        if loops_closer_than(&me, &other, gap - eps) {
            return Some(format!("{name} would be closer than {} to {}", fmt_mm(gap), o.name));
        }
    }
    None
}

fn fmt_mm(v: f64) -> String {
    format!("{:.1} mm", v)
}

fn placed_loops(g: &crate::parts::PartGeom, pl: &Placement) -> Vec<Vec<P2>> {
    if g.outline.is_empty() {
        let r = [[0.0, 0.0], [g.w, 0.0], [g.w, g.h], [0.0, g.h]];
        return vec![r.iter().map(|&q| place_xy(g.w, g.h, pl, q)).collect()];
    }
    g.outline.iter().map(|l| l.iter().map(|&q| place_xy(g.w, g.h, pl, q)).collect()).collect()
}

fn loops_bbox(ls: &[Vec<P2>]) -> (P2, P2) {
    crate::geom::bbox(ls.iter().flatten().copied())
}

fn loops_closer_than(a: &[Vec<P2>], b: &[Vec<P2>], gap: f64) -> bool {
    let (alo, ahi) = loops_bbox(a);
    let (blo, bhi) = loops_bbox(b);
    if alo[0] >= bhi[0] + gap || blo[0] >= ahi[0] + gap || alo[1] >= bhi[1] + gap || blo[1] >= ahi[1] + gap {
        return false;
    }
    for la in a {
        for lb in b {
            if la.is_empty() || lb.is_empty() {
                continue;
            }
            if point_in(la[0], lb) || point_in(lb[0], la) {
                return true;
            }
            for i in 0..la.len() {
                let (p, q) = (la[i], la[(i + 1) % la.len()]);
                for j in 0..lb.len() {
                    let (r, s) = (lb[j], lb[(j + 1) % lb.len()]);
                    if seg_dist(p, q, r, s) < gap {
                        return true;
                    }
                }
            }
        }
    }
    false
}

fn point_in(p: P2, poly: &[P2]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if p[0] < x {
                inside = !inside;
            }
        }
    }
    inside
}

fn pt_seg(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
    (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
}

fn orient(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

fn seg_dist(a: P2, b: P2, c: P2, d: P2) -> f64 {
    let (o1, o2, o3, o4) = (orient(a, b, c), orient(a, b, d), orient(c, d, a), orient(c, d, b));
    if (o1 > 0.0) != (o2 > 0.0) && (o3 > 0.0) != (o4 > 0.0) && o1 != 0.0 && o2 != 0.0 && o3 != 0.0 && o4 != 0.0 {
        return 0.0;
    }
    pt_seg(a, c, d).min(pt_seg(b, c, d)).min(pt_seg(c, a, b)).min(pt_seg(d, a, b))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn turns_keep_the_part_at_its_corner() {
        for rot in 0..4u8 {
            for flip in [false, true] {
                let p = Placement { rot, flip, x: 100.0, y: 50.0, ..Placement::default() };
                let pts: Vec<P2> = [[0.0, 0.0], [30.0, 0.0], [30.0, 80.0], [0.0, 80.0]].iter().map(|&q| place_xy(30.0, 80.0, &p, q)).collect();
                let (lo, hi) = crate::geom::bbox(pts);
                let (w, h) = placed_size(30.0, 80.0, &p);
                assert!((lo[0] - 100.0).abs() < 1e-9 && (lo[1] - 50.0).abs() < 1e-9, "rot {rot} flip {flip}: {lo:?}");
                assert!((hi[0] - lo[0] - w).abs() < 1e-9 && (hi[1] - lo[1] - h).abs() < 1e-9);
            }
        }
    }
    #[test]
    fn quarter_turn_is_anticlockwise() {
        let p = Placement { rot: 1, ..Placement::default() };
        // The canonical +X side (bottom edge) ends up on the right side running up... a point on the
        // bottom edge near X=w maps near the top: (h - 0, w).
        assert_eq!(place_xy(30.0, 80.0, &p, [30.0, 0.0]), [80.0, 30.0]);
    }
}
