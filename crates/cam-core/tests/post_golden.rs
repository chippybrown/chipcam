//! The G-code a whole design posts to, for every post, compared with files in `tests/golden/`.
//! The Masso files were written by the program before post processors were selectable, so the
//! Masso post in compact output with the default options must stay byte-identical. After a
//! deliberate change of output, run with `CHIPCAM_BLESS=1` to rewrite the files, and review the diff.

use chipcam_core::import::ImportedDesign;
use chipcam_core::parts::{self, PartGeom, Settings};
use chipcam_core::post;
use chipcam_core::project::{self, CamFile};
use chipcam_core::toolpaths::{self, SolveOptions};
use chipcam_core::gcode;

const DATE: &str = "2026-01-02";

fn setup() -> (Vec<PartGeom>, CamFile) {
    let d: ImportedDesign = serde_json::from_str(include_str!("fixtures/dado-box-16x16.import.json")).unwrap();
    let (parts, auto, skipped) = parts::build(&d, &Settings::default(), 40.0);
    assert!(skipped.is_empty(), "{skipped:?}");
    let (cam, _) = project::merge(None, &auto, &parts, "dado-box-16x16");
    (parts, cam)
}

/// (file name, G-code) of each sheet, for post `id` (built-in, or custom post file text) and these options.
fn sheets(def: post::PostDef, tweak: impl FnOnce(&mut project::Machine)) -> Vec<(String, String)> {
    let (parts, mut cam) = setup();
    tweak(&mut cam.machine);
    let lib = chipcam_engine::library::Library::parse(include_str!("fixtures/chipcam-tools-starter.json")).ok();
    toolpaths::solve_with(&parts, &cam, lib.as_ref(), "dado-box-16x16", &SolveOptions { post: def, date: DATE.into() }).sheets.into_iter().map(|s| (s.file_name, s.gcode)).collect()
}

fn builtin(id: &str) -> post::PostDef {
    post::builtin(id).unwrap()
}

fn compact(m: &mut project::Machine) {
    m.compact = true;
}

fn check(name: &str, text: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(name);
    if std::env::var_os("CHIPCAM_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e} (run with CHIPCAM_BLESS=1)", path.display()));
    assert_eq!(text, want, "{name} changed");
}

/// The lines that are code: no comments, blank lines or leading line numbers.
fn code(g: &str) -> Vec<String> {
    g.lines()
        .map(str::trim)
        .filter(|l| !(l.is_empty() || l.starts_with('(') || l.starts_with(';')))
        .map(|l| l.to_string())
        .collect()
}

/// How far the cutting moves of a program go in XY, and their bounding box: the toolpath itself.
fn shape(g: &str) -> (f64, [f64; 4]) {
    let p = gcode::parse(g, 30.0);
    let mut len = 0.0;
    let mut bb = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for m in p.moves.iter().filter(|m| m.kind == gcode::CUT || m.kind == gcode::RAMP) {
        len += (m.b[0] - m.a[0]).hypot(m.b[1] - m.a[1]);
        for q in [m.a, m.b] {
            bb = [bb[0].min(q[0]), bb[1].min(q[1]), bb[2].max(q[0]), bb[3].max(q[1])];
        }
    }
    (len, bb)
}

fn same_toolpath(a: &str, b: &str) {
    let (la, ba) = shape(a);
    let (lb, bb) = shape(b);
    assert!((la - lb).abs() < la * 1e-3, "cut length {la} vs {lb}");
    for i in 0..4 {
        assert!((ba[i] - bb[i]).abs() < 0.01, "bbox {ba:?} vs {bb:?}");
    }
}

#[test]
fn masso_compact_is_byte_identical_to_before_post_processors() {
    let s = sheets(builtin("masso"), compact);
    assert!(!s.is_empty());
    for (i, (file, gcode)) in s.iter().enumerate() {
        assert!(file.ends_with("Masso.nc"), "{file}");
        check(&format!("masso-sheet-{}.nc", i + 1), gcode);
    }
}

#[test]
fn masso_readable_is_the_same_program_with_comments_and_has_its_own_golden() {
    let c = sheets(builtin("masso"), compact);
    let r = sheets(builtin("masso"), |_| {});
    assert_eq!(c.len(), r.len());
    for (i, ((_, compact_g), (file, readable_g))) in c.iter().zip(&r).enumerate() {
        assert!(file.ends_with("Masso.nc"), "{file}");
        // Readable output only adds comments and blank lines: the code is the same.
        assert_eq!(code(compact_g), code(readable_g), "sheet {}", i + 1);
        // The operation markers the viewer reads are still there.
        for l in compact_g.lines().filter(|l| l.starts_with("( -- ")) {
            assert!(readable_g.lines().any(|x| x == l), "{l}");
        }
    }
    let g = &r[0].1;
    assert!(g.contains("( JOB: dado-box-16x16 Sheet 1 16.0mm )") || g.lines().any(|l| l.starts_with("( JOB: dado-box-16x16")), "{}", &g[..400]);
    assert!(g.contains("Generated 2026-01-02 by ChipCAM "));
    assert!(g.contains("( Post: Masso )") && g.contains("( Units: millimetres )") && g.contains("( Material: "));
    assert!(g.contains("( Tools: )") && g.lines().any(|l| l.starts_with("( - T")), "tool list");
    assert!(g.lines().any(|l| l.starts_with("( TOOL CHANGE: T")), "tool change heading");
    assert!(g.lines().any(|l| l.starts_with("( OPERATION: ")) && g.contains("tabs per part") && g.contains(" passes"));
    assert!(g.lines().any(|l| l.starts_with("( Part 1 of ")) && g.contains("( Move to next part: "));
    assert!(g.contains("( END OF "));
    // A blank line before each tool change heading.
    let lines: Vec<&str> = g.lines().collect();
    for (i, l) in lines.iter().enumerate().filter(|(_, l)| l.starts_with("( TOOL CHANGE")) {
        assert!(lines[i - 1].is_empty(), "no blank line before {l}");
    }
    // No comment is longer than 76 characters, and none has a character a controller rejects.
    for l in g.lines().filter(|l| l.starts_with('(') && !l.contains("generated by chipcam-engine")) {
        assert!(l.len() <= 76 || l.starts_with("(MSG"), "{l}");
        assert!(l.is_ascii() && !l[1..l.len() - 1].contains(['(', ')', ';', '%']), "{l}");
    }
    check("masso-readable-sheet-2.nc", &r[r.len() - 1].1);
}

#[test]
fn every_post_cuts_the_same_toolpath_and_spells_it_its_own_way() {
    let masso = sheets(builtin("masso"), |_| {});
    let last = masso.len() - 1;
    for id in ["linuxcnc", "mach", "grbl", "fanuc"] {
        let d = builtin(id);
        let ext = d.extension().to_string();
        let s = sheets(d, |_| {});
        let (file, g) = &s[last];
        assert!(file.ends_with(&format!(".{ext}")), "{file}");
        same_toolpath(&masso[last].1, g);
        assert!(g.contains("has not been tested on a real machine"), "{id} says it is untested");
        check(&format!("{id}-readable-sheet-2.nc"), g);
        match id {
            "linuxcnc" => {
                assert!(file.ends_with("LinuxCNC.ngc"));
                assert!(g.contains(" M6") && g.contains("G43 H2") && g.trim_end().ends_with("M2"));
            }
            "mach" => {
                assert!(file.ends_with("Mach.tap"));
                assert!(g.contains(" M6") && g.contains("G43 H"));
            }
            "grbl" => {
                assert!(!g.contains("M6") && !g.contains("G43") && !g.contains("G28"), "GRBL has no tool changer, offsets or G28");
                assert!(s[0].1.contains("\nM0\n"), "a manual tool change pauses");
            }
            "fanuc" => {
                assert!(g.starts_with("%\nO1000\n") && g.trim_end().ends_with("M30\n%"));
                assert!(g.contains("\nN10 ") && g.contains("G91 G28 Z0."));
            }
            _ => unreachable!(),
        }
    }
    // GRBL changes tools by hand, with a comment saying what to do, on the big sheet too.
    let grbl = sheets(builtin("grbl"), |_| {});
    let g = &grbl[0].1;
    assert!(g.lines().any(|l| l.contains("change to the") && l.contains("re-zero Z")), "a manual tool change says so");
    let masso_tools = gcode::parse(&masso[0].1, 30.0).tools;
    assert_eq!(gcode::parse(g, 30.0).tools, masso_tools, "the viewer still knows the tools of a hand-changed program");
}

#[test]
fn a_custom_post_can_write_radius_arcs() {
    let masso = sheets(builtin("masso"), |_| {});
    let d = post::parse_custom("r-arcs", r#"{"name": "Radius Arcs", "base": "linuxcnc", "arcs": "r", "decimals": 3, "extension": "gcode"}"#).unwrap();
    let s = sheets(d, |_| {});
    let (file, g) = &s[0];
    assert!(file.ends_with("Radius Arcs.gcode"), "{file}");
    assert!(g.lines().any(|l| (l.starts_with("G2 ") || l.starts_with("G3 ")) && l.contains(" R") && !l.contains(" I")), "radius arcs");
    same_toolpath(&masso[0].1, g);
    // No coordinate has more than three decimals.
    for l in code(g).iter().filter(|l| l.starts_with("G1 ") || l.starts_with("G0 ")) {
        for w in l.split(' ').skip(1).filter(|w| w.starts_with(['X', 'Y', 'Z'])) {
            assert!(w.split('.').nth(1).is_none_or(|d| d.len() <= 3), "{l}");
        }
    }
}

#[test]
fn the_friendly_options_write_each_posts_own_codes() {
    let on = |m: &mut project::Machine| {
        m.compact = true;
        m.park = true;
        m.park_x = 10.0;
        m.park_y = 20.0;
        m.pause_after_tool_change = true;
        m.dust = true;
        m.coolant = chipcam_engine::setup::Coolant::Mist;
        m.line_numbers = Some(true);
        m.spindle_delay_s = 0.0;
    };
    let s = sheets(builtin("masso"), on);
    let g = &s[s.len() - 1].1;
    assert!(g.contains("G0 X10.0000 Y20.0000"), "park");
    assert!(g.contains("M64 P1") && g.contains("M65 P1"), "dust on and off");
    assert!(g.contains("\nM7\n") || g.lines().any(|l| l.ends_with("M7")), "mist");
    assert!(g.lines().any(|l| l.ends_with("M9")), "coolant off");
    assert!(g.lines().any(|l| l.starts_with("N10 ")), "line numbers");
    assert!(!g.contains("G4 P"), "no spindle warm-up");
    check("masso-options-sheet-2.nc", g);
    // The pause after a tool change, on the sheet that changes tools.
    let first = &s[0].1;
    assert!(first.contains("loaded: check it, then resume") && first.lines().any(|l| l.ends_with("M0")), "pause after the tool change");
    assert!(!g.contains("M0"), "a sheet with one tool changes none");
    // Dust and the pause after a change are written in the right order: dust before the first cut, off after M5.
    let lines = code(g);
    let dust_on = lines.iter().position(|l| l.ends_with("M64 P1")).unwrap();
    let first_cut = lines.iter().position(|l| l.contains("G1 ")).unwrap();
    let dust_off = lines.iter().position(|l| l.ends_with("M65 P1")).unwrap();
    let last_m5 = lines.iter().rposition(|l| l.ends_with("M5")).unwrap();
    assert!(dust_on < first_cut && dust_off > last_m5);
    // GRBL can't switch a dust collector: it is written as a comment only, and a warning is raised.
    let (parts, mut cam) = setup();
    cam.machine.dust = true;
    cam.machine.pause_after_tool_change = true;
    let lib = chipcam_engine::library::Library::parse(include_str!("fixtures/chipcam-tools-starter.json")).ok();
    let solve = toolpaths::solve_with(&parts, &cam, lib.as_ref(), "dado-box-16x16", &SolveOptions { post: builtin("grbl"), date: DATE.into() });
    let g = &solve.sheets.last().unwrap().gcode;
    assert!(g.contains("( dust collector on skipped: GRBL has no output codes"), "{}", &g[..900]);
    assert!(!code(g).iter().any(|l| l.contains("M64")), "no dust code in GRBL code");
    let all: Vec<&String> = solve.sheets.iter().flat_map(|s| &s.warnings).collect();
    assert!(all.iter().any(|w| w.contains("Dust collector: GRBL")) && all.iter().any(|w| w.contains("already stops")), "{all:?}");
}

#[test]
fn comments_off_writes_code_only_and_the_viewer_lines_still_match() {
    let (parts, mut cam) = setup();
    cam.machine.comments = false;
    let lib = chipcam_engine::library::Library::parse(include_str!("fixtures/chipcam-tools-starter.json")).ok();
    let solve = toolpaths::solve_with(&parts, &cam, lib.as_ref(), "dado-box-16x16", &SolveOptions { post: builtin("masso"), date: DATE.into() });
    let sheet = &solve.sheets[0];
    assert!(!sheet.gcode.lines().any(|l| l.starts_with('(') || l.is_empty()));
    assert_eq!(code(&sheet.gcode).len(), sheet.gcode.lines().count());
    // Each move's line is a line of the written program that moves the same way.
    let lines: Vec<&str> = sheet.gcode.lines().collect();
    let p = gcode::parse(&sheet.gcode, 30.0);
    assert!(!sheet.moves.is_empty() && p.moves.len() * 12 == sheet.moves.len());
    for m in sheet.moves.chunks(12).filter(|m| m[0] == gcode::CUT as f64).take(200) {
        let l = lines[m[10] as usize - 1];
        assert!(l.starts_with("G1 ") || l.starts_with("G2 ") || l.starts_with("G3 "), "{l}");
    }
    assert!(sheet.move_ops.iter().any(|n| n.ends_with("Cut-outs")), "operation names survive comments off");
}

#[test]
fn a_job_saved_before_posts_have_no_post_and_means_masso() {
    let old: project::CamFile = serde_json::from_str(r#"{"machine": {"name": "Masso", "safe_z": 6.0}}"#).unwrap();
    assert_eq!(old.machine.post, "masso");
    assert!(!old.machine.compact && old.machine.comments && !old.machine.park && !old.machine.dust);
    let docs: project::CamFile = serde_json::from_str(r#"{"machine": {"dialect": "linuxcnc"}}"#).unwrap();
    assert_eq!(docs.machine.post, "linuxcnc");
    // The post and the options round-trip through the file.
    let mut m = project::CamFile::default();
    m.machine.post = "fanuc".into();
    m.machine.park = true;
    m.machine.line_numbers = Some(false);
    let back: project::CamFile = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
    assert_eq!(back.machine, m.machine);
}
