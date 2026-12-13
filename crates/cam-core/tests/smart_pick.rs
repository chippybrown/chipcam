//! The automatic tool pick, the job's material, and per-cut tool overrides, end to end.

use chipcam_core::import::ImportedDesign;
use chipcam_core::parts::{self, Floor, PartGeom, Settings};
use chipcam_core::project::{self, CamFile, ToolPick};
use chipcam_core::toolpaths::{self, SheetResult, Solve};
use chipcam_engine::library::Library;

fn library() -> Library {
    Library::parse(include_str!("fixtures/chipcam-tools-starter.json")).unwrap()
}

fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<[f64; 2]> {
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

/// One big panel on one sheet with, 6 mm deep: a 90 x 60 pocket (room for the 1/2 in bit), a 6 mm wide
/// enclosed groove (only the 1/8 in bit fits) and a 4 mm hole.
fn panel() -> (Vec<PartGeom>, CamFile) {
    let d: ImportedDesign = serde_json::from_str(include_str!("fixtures/dado-box-16x16.import.json")).unwrap();
    let (mut parts, auto, _) = parts::build(&d, &Settings::default(), 40.0);
    parts.sort_by(|a, b| (b.w * b.h).total_cmp(&(a.w * a.h)));
    let mut p = parts.remove(0);
    assert!(p.w > 300.0 && p.h > 300.0, "{} x {}", p.w, p.h);
    let floor = |l: Vec<[f64; 2]>| Floor { depth: 6.0, loops: vec![l], width: 0.0, open: false };
    p.floors = vec![floor(rect(40.0, 40.0, 130.0, 100.0)), floor(rect(160.0, 40.0, 166.0, 120.0)), floor(rect(200.0, 40.0, 204.0, 44.0))];
    let parts = vec![p];
    let (mut cam, _) = project::merge(None, &auto, &parts, "panel");
    cam.parts.retain(|n, _| *n == parts[0].name);
    (parts, cam)
}

fn ops(s: &Solve, sheet: usize) -> Vec<(String, u32, bool)> {
    s.sheets[sheet].ops.iter().map(|o| (o.name.clone(), o.tool, o.rest)).collect()
}
fn tools_for(sh: &SheetResult, kind: &str) -> Vec<u32> {
    sh.ops.iter().filter(|o| o.kind == kind).map(|o| o.tool).collect()
}

#[test]
fn auto_uses_the_big_bit_when_the_geometry_allows_the_primary_for_most_and_the_fine_bit_only_when_required() {
    let (parts, cam) = panel();
    let lib = library();
    let s = toolpaths::solve(&parts, &cam, Some(&lib), "panel");
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    let o = ops(&s, 0);
    // The 90 x 60 pocket goes to the 1/2 in (T1); the groove and the hole to the 1/8 in (T3).
    let t1 = s.sheets[0].ops.iter().find(|o| o.tool == 1).unwrap_or_else(|| panic!("no T1 op: {o:?}"));
    assert!(t1.parts.len() == 1 && !t1.rest && t1.auto_tool == Some(1) && !t1.overridden, "{t1:?}");
    assert!(tools_for(&s.sheets[0], "pocket").contains(&3), "{o:?}");
    // The corner cusps a 1/2 in leaves are below the rest-machining minimum, as with any bit, and the
    // part is cut out with the 1/4 in.
    assert_eq!(tools_for(&s.sheets[0], "profile"), vec![2]);
    // Names stay distinct when two bits share a depth.
    let mut names: Vec<_> = o.iter().map(|x| x.0.clone()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), o.len(), "{o:?}");
}

#[test]
fn a_wide_open_edge_rabbet_stays_on_the_primary_bit_but_the_same_floor_closed_takes_the_big_one() {
    let (mut parts, cam) = panel();
    let lib = library();
    let h = parts[0].h;
    let floor = |open: bool| Floor { depth: 6.0, loops: vec![rect(0.0, 0.0, 30.0, h)], width: 0.0, open };
    parts[0].floors = vec![floor(true)];
    let s = toolpaths::solve(&parts, &cam, Some(&lib), "panel");
    assert_eq!(tools_for(&s.sheets[0], "pocket"), vec![2], "{:?}", ops(&s, 0));
    // Not at an open edge (so it is a pocket and not a rabbet): the 1/2 in fits.
    parts[0].floors = vec![Floor { open: false, loops: vec![rect(20.0, 20.0, 60.0, h - 20.0)], ..floor(false) }];
    let s = toolpaths::solve(&parts, &cam, Some(&lib), "panel");
    assert!(tools_for(&s.sheets[0], "pocket").contains(&1), "{:?}", ops(&s, 0));
}

#[test]
fn manual_keeps_the_rules_tab_lists_exactly_as_before() {
    let (parts, mut cam) = panel();
    cam.rules.tool_pick = ToolPick::Manual;
    let lib = library();
    let s = toolpaths::solve(&parts, &cam, Some(&lib), "panel");
    let pockets = tools_for(&s.sheets[0], "pocket");
    assert!(!pockets.contains(&1), "manual mode must not use the 1/2 in unless the Rules tab lists it: {pockets:?}");
    assert!(pockets.contains(&2) && pockets.contains(&3), "{pockets:?}");
    cam.rules.pocket_tools = vec![1, 2, 3];
    let s = toolpaths::solve(&parts, &cam, Some(&lib), "panel");
    assert!(tools_for(&s.sheets[0], "pocket").contains(&1));
}

#[test]
fn a_per_cut_override_replaces_the_pick_and_the_gcode_follows() {
    let (parts, mut cam) = panel();
    let lib = library();
    let base = toolpaths::solve(&parts, &cam, Some(&lib), "panel");
    let key = "S1 pocket 6 T1";
    let first = base.sheets[0].ops.iter().find(|o| o.tool == 1).unwrap();
    assert_eq!(first.key, key);
    assert!(base.sheets[0].ops.iter().any(|o| o.key == "S1 pocket 6 T3" && o.tool == 3 && !o.rest));

    // Use the 1/4 in for the 1/2 in's cut: the 90 x 60 pocket moves to T2; the groove and the hole
    // (their own cut, T3) are untouched.
    cam.tool_overrides.insert(key.into(), 2);
    let s = toolpaths::solve(&parts, &cam, Some(&lib), "panel");
    let sh = &s.sheets[0];
    assert!(!tools_for(sh, "pocket").contains(&1), "{:?}", ops(&s, 0));
    assert!(!sh.gcode.contains("T1 M6"), "the 1/2 in is not used any more");
    let main = sh.ops.iter().find(|o| o.tool == 2 && o.kind == "pocket" && o.overridden).unwrap();
    assert!(main.auto_tool == Some(1) && !main.rest, "{main:?}");
    assert!(sh.ops.iter().any(|o| o.tool == 3 && !o.overridden && o.auto_tool == Some(3)), "{:?}", ops(&s, 0));
    assert!(s.warnings.is_empty() && sh.warnings.is_empty(), "{:?} {:?}", s.warnings, sh.warnings);
    let mut names: Vec<_> = sh.ops.iter().map(|o| o.name.clone()).collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), sh.ops.len(), "operation names are distinct: {names:?}");

    // A bit too big for a cut is refused for that cut, with a warning: the 1/4 in cannot enter the groove.
    cam.tool_overrides.clear();
    cam.tool_overrides.insert("S1 pocket 6 T3".into(), 2);
    let s = toolpaths::solve(&parts, &cam, Some(&lib), "panel");
    assert!(s.sheets[0].warnings.iter().any(|w| w.contains("does not fit") && w.contains("T2")), "{:?}", s.sheets[0].warnings);
    assert_eq!(s.sheets[0].gcode, base.sheets[0].gcode);
    cam.tool_overrides.clear();
    cam.tool_overrides.insert(key.into(), 2);

    // Auto again: the override is removed and the program is exactly the automatic one.
    cam.tool_overrides.remove(key);
    let again = toolpaths::solve(&parts, &cam, Some(&lib), "panel");
    assert_eq!(again.sheets[0].gcode, base.sheets[0].gcode);

    // A cut-out override changes the cut-out bit (and its width on the program).
    cam.tool_overrides.insert("S1 cut-outs".into(), 1);
    let s = toolpaths::solve(&parts, &cam, Some(&lib), "panel");
    let cut = s.sheets[0].ops.iter().find(|o| o.kind == "profile").unwrap();
    assert!(cut.tool == 1 && cut.overridden && cut.auto_tool == Some(2) && (cut.diameter - 12.7).abs() < 1e-9, "{cut:?}");
    assert_ne!(s.sheets[0].gcode, base.sheets[0].gcode);
}

#[test]
fn a_bad_or_stale_override_is_ignored_with_a_warning() {
    let (parts, mut cam) = panel();
    let lib = library();
    let base = toolpaths::solve(&parts, &cam, Some(&lib), "panel");
    cam.tool_overrides.insert("S1 pocket 6 T1".into(), 5); // a ball nose
    cam.tool_overrides.insert("S1 pocket 99 T2".into(), 2); // no such cut
    let s = toolpaths::solve(&parts, &cam, Some(&lib), "panel");
    assert!(s.warnings.iter().any(|w| w.contains("T5 is not a flat end mill")), "{:?}", s.warnings);
    assert!(s.warnings.iter().any(|w| w.contains("S1 pocket 99 T2") && w.contains("ignored")), "{:?}", s.warnings);
    assert_eq!(s.sheets[0].gcode, base.sheets[0].gcode);
}

#[test]
fn the_material_chooses_between_bits_of_one_size_from_the_library() {
    let (parts, mut cam) = panel();
    let mut lib = library();
    // Two 1/4 in bits: the library's own is an upcut, and a downcut is added as T9.
    let tools = &mut lib.groups[0].tools;
    let i = tools.iter().position(|t| t.name.contains("1/4\" Flat")).unwrap();
    tools[i].name = "1/4in upcut".into();
    let mut down = tools[i].clone();
    down.id = "down".into();
    down.name = "1/4in downcut".into();
    down.numbers[0].number = 9;
    tools.push(down);
    let cutout = |cam: &CamFile| toolpaths::solve(&parts, cam, Some(&lib), "panel").sheets[0].ops.iter().find(|o| o.kind == "profile").unwrap().tool;
    cam.rules.material = "Plywood".into();
    assert_eq!(cutout(&cam), 9, "downcut for sheet goods");
    cam.rules.material = "Melamine / particleboard".into();
    assert_eq!(cutout(&cam), 9);
    cam.rules.material = "Hardwood".into();
    assert_eq!(cutout(&cam), 2, "upcut for solid wood");
    // An unknown material name (a custom library material) is kept and behaves like plywood.
    cam.rules.material = "Aluminium".into();
    assert_eq!(cutout(&cam), 9);
    // The material shows in the G-code header.
    cam.rules.material = "MDF".into();
    let g = toolpaths::solve(&parts, &cam, Some(&lib), "panel").sheets[0].gcode.clone();
    assert!(g.contains("Material: MDF"), "{}", &g[..400.min(g.len())]);
}

#[test]
fn feed_hints_follow_the_material_and_never_change_the_jobs_feeds() {
    let (parts, mut cam) = panel();
    let lib = library();
    let hint = |cam: &CamFile| -> (f64, f64) {
        let s = toolpaths::solve(&parts, cam, Some(&lib), "panel");
        let t = s.tools.iter().find(|t| t.number == 2).unwrap();
        (t.hint.feed, t.feed)
    };
    let (ply_hint, ply_feed) = hint(&cam);
    cam.rules.material = "Hardwood".into();
    let (hard_hint, hard_feed) = hint(&cam);
    assert!(hard_hint < ply_hint, "{hard_hint} {ply_hint}");
    // The hint is for reading: the feed the job cuts with did not move.
    assert_eq!(ply_feed, hard_feed);
    assert_eq!(ply_hint, 2880.0);
}

#[test]
fn old_jobs_load_unchanged_and_overrides_only_appear_when_set() {
    // A job saved before this feature: no tool_pick, no overrides.
    let saved: CamFile = serde_json::from_str(include_str!("fixtures/drawer.cam.json")).unwrap();
    assert_eq!(saved.rules.tool_pick, ToolPick::Auto);
    assert!(saved.tool_overrides.is_empty());
    assert_eq!(saved.rules.material, "Plywood");
    let text = serde_json::to_string(&saved).unwrap();
    assert!(!text.contains("tool_overrides"), "an empty override list is not written");
    assert!(text.contains("\"tool_pick\":\"auto\""));
    // Round trip with overrides and a manual pick.
    let mut cam = saved.clone();
    cam.rules.tool_pick = ToolPick::Manual;
    cam.tool_overrides.insert("S1 cut-outs".into(), 1);
    let back: CamFile = serde_json::from_str(&serde_json::to_string(&cam).unwrap()).unwrap();
    assert_eq!(back, cam);
}
