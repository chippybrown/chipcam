//! End to end on Chip's 16 x 16 x 16 in dado box, from a captured import (no SolidCraft needed):
//! layout, tool choice, Masso G-code, and a material-removal check of the posted program.

use chipcam_core::geom::{point_in, regions};
use chipcam_core::import::ImportedDesign;
use chipcam_core::parts::{self, PartGeom, Settings};
use chipcam_core::project::{self, place_xy, CamFile};
use chipcam_core::toolpaths::{self, SheetResult};
use chipcam_core::{gcode, rest};

fn design() -> ImportedDesign {
    serde_json::from_str(include_str!("fixtures/dado-box-16x16.import.json")).unwrap()
}

fn library() -> Option<chipcam_engine::library::Library> {
    // The starter library is used by the other tests; this one runs on the built-in T1-T3 (same geometry).
    None
}

fn setup() -> (Vec<PartGeom>, CamFile) {
    let d = design();
    let (parts, auto, skipped) = parts::build(&d, &Settings::default(), 40.0);
    assert!(skipped.is_empty(), "{skipped:?}");
    let (cam, _) = project::merge(None, &auto, &parts, "dado-box-16x16");
    (parts, cam)
}

/// A flat-bottomed-bit material-removal grid over one sheet (program Z, 0 = stock top).
struct Grid {
    cell: f64,
    nx: usize,
    ny: usize,
    h: Vec<f32>,
}

impl Grid {
    fn carve(s: &SheetResult, cell: f64) -> Grid {
        let (nx, ny) = ((s.width / cell) as usize + 1, (s.length / cell) as usize + 1);
        let mut g = Grid { cell, nx, ny, h: vec![0.0; nx * ny] };
        let p = gcode::parse(&s.gcode, 30.0);
        let radius = |t: u32| match t {
            1 => 6.35,
            2 => 3.175,
            3 => 1.5875,
            _ => 1.0,
        };
        for m in &p.moves {
            if m.a[2] >= 0.0 && m.b[2] >= 0.0 {
                continue;
            }
            if m.kind == gcode::RAPID || m.kind == gcode::RETRACT {
                // Only straight up out of the cut.
                let xy = (m.b[0] - m.a[0]).abs() + (m.b[1] - m.a[1]).abs();
                assert!(m.kind == gcode::RETRACT || (xy < 1e-9 && m.b[2] >= m.a[2]), "rapid in the stock at line {}", m.line);
                if m.b[2] >= m.a[2] {
                    continue;
                }
            }
            let r = radius(m.tool);
            let len = ((m.b[0] - m.a[0]).powi(2) + (m.b[1] - m.a[1]).powi(2) + (m.b[2] - m.a[2]).powi(2)).sqrt();
            let n = (len / (cell * 0.5)).ceil().max(1.0) as usize;
            for k in 0..=n {
                let t = k as f64 / n as f64;
                let q = [0, 1, 2].map(|i| m.a[i] + (m.b[i] - m.a[i]) * t);
                g.stamp(q, r);
            }
        }
        g
    }
    fn stamp(&mut self, q: [f64; 3], r: f64) {
        let (i0, i1) = (((q[0] - r) / self.cell).floor().max(0.0) as usize, (((q[0] + r) / self.cell).ceil() as usize).min(self.nx - 1));
        let (j0, j1) = (((q[1] - r) / self.cell).floor().max(0.0) as usize, (((q[1] + r) / self.cell).ceil() as usize).min(self.ny - 1));
        for j in j0..=j1 {
            for i in i0..=i1 {
                let (x, y) = (i as f64 * self.cell, j as f64 * self.cell);
                if (x - q[0]).powi(2) + (y - q[1]).powi(2) <= r * r + 1e-9 {
                    let c = &mut self.h[j * self.nx + i];
                    *c = c.min(q[2] as f32);
                }
            }
        }
    }
    fn at(&self, x: f64, y: f64) -> f32 {
        let (i, j) = ((x / self.cell).round() as usize, (y / self.cell).round() as usize);
        self.h[j.min(self.ny - 1) * self.nx + i.min(self.nx - 1)]
    }
}

fn dist_to_loops(p: [f64; 2], loops: &[Vec<[f64; 2]>]) -> f64 {
    loops.iter().flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()]))).map(|(a, b)| {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) } else { 0.0 };
        ((p[0] - a[0] - t * dx).powi(2) + (p[1] - a[1] - t * dy).powi(2)).sqrt()
    }).fold(f64::MAX, f64::min)
}

/// Every floor cut to depth (bar the corner cusps a round bit leaves) and nothing else inside a
/// part touched. Returns (floor cells reached share, gouged cells).
fn check_sheet(parts: &[PartGeom], cam: &CamFile, s: &SheetResult) -> (f64, usize) {
    let g = Grid::carve(s, 0.5);
    let (mut floor_total, mut floor_ok, mut gouged) = (0usize, 0usize, 0usize);
    for pg in parts {
        let Some(pl) = cam.parts.get(&pg.name) else { continue };
        if pl.sheet != s.index || pl.excluded {
            continue;
        }
        let outline: Vec<Vec<[f64; 2]>> = pg.outline.iter().map(|l| l.iter().map(|&q| place_xy(pg.w, pg.h, pl, q)).collect()).collect();
        let floors: Vec<(f64, Vec<Vec<[f64; 2]>>)> = pg.floors.iter().map(|f| (f.depth, f.loops.iter().map(|l| l.iter().map(|&q| place_xy(pg.w, pg.h, pl, q)).collect()).collect())).collect();
        let (lo, hi) = chipcam_core::geom::bbox(outline.iter().flatten().copied());
        let mut y = lo[1];
        while y <= hi[1] {
            let mut x = lo[0];
            while x <= hi[0] {
                let p = [x, y];
                let inside = outline.iter().filter(|l| point_in(p, l)).count() % 2 == 1 && dist_to_loops(p, &outline) > 0.6;
                if inside {
                    let h = g.at(x, y) as f64;
                    match floors.iter().find(|(_, ls)| ls.iter().filter(|l| point_in(p, l)).count() % 2 == 1) {
                        Some((depth, ls)) => {
                            if dist_to_loops(p, ls) > 0.6 {
                                floor_total += 1;
                                if (h + depth).abs() < 0.02 {
                                    floor_ok += 1;
                                }
                                if h < -depth - 0.02 {
                                    gouged += 1;
                                }
                            }
                        }
                        None => {
                            if h < -0.02 && floors.iter().all(|(_, ls)| dist_to_loops(p, ls) > 0.6) {
                                gouged += 1;
                            }
                        }
                    }
                }
                x += 0.5;
            }
            y += 0.5;
        }
    }
    (floor_ok as f64 / floor_total.max(1) as f64, gouged)
}

#[test]
fn dado_box_lays_out_on_two_sheets() {
    let (parts, cam) = setup();
    assert_eq!(parts.len(), 5);
    assert_eq!(cam.sheets.len(), 2);
    assert!((cam.sheets[0].thickness - 12.0).abs() < 1e-6 && (cam.sheets[1].thickness - 6.0).abs() < 1e-6);
    // Four 12 mm panels with floors, the 6 mm back plain.
    for p in &parts {
        let pl = &cam.parts[&p.name];
        assert_eq!(pl.sheet, if p.name == "Back" { 1 } else { 0 }, "{}", p.name);
        assert_eq!(p.floors.is_empty(), p.name == "Back", "{}", p.name);
    }
}

#[test]
fn narrow_grooves_get_the_eighth_inch_bit() {
    let (parts, cam) = setup();
    let s = toolpaths::solve(&parts, &cam, library().as_ref(), "dado-box-16x16");
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    let s1 = &s.sheets[0];
    let names: Vec<(&str, u32)> = s1.ops.iter().map(|o| (o.name.as_str(), o.tool)).collect();
    assert_eq!(names, vec![("S1 Narrow Grooves 6 mm deep", 3), ("S1 Pockets & Rabbets 6 mm deep", 2), ("S1 Cut-outs", 2)]);
    // Every 12 mm panel has a back groove, so all four get the small bit.
    assert_eq!(s1.ops[0].parts.len(), 4, "{:?}", s1.ops[0].parts);
    assert_eq!(s1.tool_order, vec![3, 2]);
    assert_eq!(s1.tabs.len(), 16, "4 tabs x 4 panels");
    let s2 = &s.sheets[1];
    assert_eq!(s2.ops.len(), 1);
    assert_eq!(s2.tabs.len(), 4);
    // Masso ATC program shape.
    for sh in &s.sheets {
        let g = &sh.gcode;
        assert!(g.contains("G21") && g.contains("M30") && g.contains("G28 G91 Z0."), "{}", sh.file_name);
        assert!(g.lines().any(|l| l.starts_with("T2 M6")));
        assert!(g.contains("G4 P4500"), "spindle wait");
        assert!(sh.warnings.is_empty(), "{:?}", sh.warnings);
        // Cuts stay on the 48 x 96 sheet.
        let p = gcode::parse(g, 30.0);
        for m in p.moves.iter().filter(|m| m.kind != gcode::RAPID) {
            for q in [m.a, m.b] {
                assert!(q[0] >= -1e-6 && q[0] <= 1219.2 && q[1] >= -1e-6 && q[1] <= 2438.4, "off the sheet at line {}", m.line);
            }
        }
        let deepest = p.moves.iter().map(|m| m.b[2]).fold(0.0, f64::min);
        assert!((deepest + sh.thickness + 0.25).abs() < 1e-6, "0.25 mm into the spoilboard: {deepest}");
    }
}

#[test]
fn simulated_cut_matches_the_design() {
    let (parts, cam) = setup();
    let s = toolpaths::solve(&parts, &cam, library().as_ref(), "dado-box-16x16");
    let (share, gouged) = check_sheet(&parts, &cam, &s.sheets[0]);
    assert_eq!(gouged, 0, "material cut where the design keeps it");
    assert!(share > 0.995, "only {:.2}% of the floors reached depth", share * 100.0);
}

#[test]
fn turned_parts_still_cut_right_and_layout_survives_reimport() {
    let (parts, mut cam) = setup();
    // Turn the Top a quarter and move it right; turn the Left Side half way.
    {
        let t = cam.parts.get_mut("Top").unwrap();
        t.rot = 1;
        t.x = 500.0;
        t.y = 100.0;
    }
    cam.parts.get_mut("Left Side").unwrap().rot = 2;
    let s = toolpaths::solve(&parts, &cam, library().as_ref(), "dado-box-16x16");
    assert!(s.sheets[0].warnings.is_empty(), "{:?}", s.sheets[0].warnings);
    let (share, gouged) = check_sheet(&parts, &cam, &s.sheets[0]);
    assert_eq!(gouged, 0);
    assert!(share > 0.995, "{:.2}%", share * 100.0);
    // Re-import: saved placements stay.
    let (parts2, auto, _) = parts::build(&design(), &Settings::default(), 40.0);
    let (cam2, notes) = project::merge(Some(cam.clone()), &auto, &parts2, "dado-box-16x16");
    assert_eq!(cam2.parts, cam.parts, "{notes:?}");
}

#[test]
fn overlaps_and_flips_are_reported() {
    let (parts, mut cam) = setup();
    let y = cam.parts["Left Side"].y;
    cam.parts.get_mut("Right Side").unwrap().y = y + 5.0;
    cam.parts.get_mut("Bottom").unwrap().flip = true;
    let s = toolpaths::solve(&parts, &cam, library().as_ref(), "dado-box-16x16");
    let w = s.sheets[0].warnings.join(" | ");
    assert!(w.contains("overlap"), "{w}");
    assert!(w.contains("turned over"), "{w}");
}

#[test]
fn rest_machining_regions_exist_for_side_panels() {
    let (parts, _) = setup();
    let side = parts.iter().find(|p| p.name == "Left Side").unwrap();
    let mut pieces = 0;
    for f in &side.floors {
        for r in regions(f.loops.clone()) {
            pieces += rest::rest_regions(&r, 3.175, 1.6, 1.5875).len();
        }
    }
    assert!(pieces >= 1, "the back groove is narrower than the 1/4 in bit");
}
