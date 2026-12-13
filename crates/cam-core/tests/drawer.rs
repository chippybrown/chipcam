//! Chip's drawer: 12 mm sides with 6 mm open-edge rabbets (bottom rabbet and corner rabbets) along
//! the outside of each part. Those stay on the primary 1/4" bit (T2), which overhangs past the
//! open outer edge; the 1/8" (T3) is not needed. Interior shoulders must stay exact.

use chipcam_core::geom::{bbox, point_in};
use chipcam_core::import::ImportedDesign;
use chipcam_core::parts::{self, PartGeom, Settings};
use chipcam_core::project::{place_xy, CamFile};
use chipcam_core::{gcode, toolpaths};

fn parts_and_cam() -> (Vec<PartGeom>, CamFile) {
    let d: ImportedDesign = serde_json::from_str(include_str!("fixtures/drawer.import.json")).unwrap();
    let (parts, auto, skipped) = parts::build(&d, &Settings::default(), 40.0);
    assert!(skipped.is_empty(), "{skipped:?}");
    let saved: CamFile = serde_json::from_str(include_str!("fixtures/drawer.cam.json")).unwrap();
    let (cam, _) = project::merge(Some(saved), &auto, &parts, "Drawer");
    (parts, cam)
}
use chipcam_core::project;

fn library() -> Option<chipcam_engine::library::Library> {
    chipcam_engine::library::Library::parse(include_str!("fixtures/chipcam-tools-starter.json")).ok()
}

#[test]
fn drawer_open_rabbets_stay_on_the_quarter_inch_bit() {
    let (parts, cam) = parts_and_cam();
    assert_eq!(parts.len(), 5);
    // The four 12 mm panels have open 6 mm rabbets.
    for p in parts.iter().filter(|p| p.name != "Bottom") {
        assert!(!p.floors.is_empty() && p.floors.iter().all(|f| f.open), "{} should have open rabbets", p.name);
    }
    let s = toolpaths::solve(&parts, &cam, library().as_ref(), "Drawer");
    for sh in &s.sheets {
        let tools: Vec<u32> = sh.ops.iter().map(|o| o.tool).collect();
        assert!(tools.iter().all(|&t| t == 2), "sheet {} uses {:?}: {:?}", sh.index + 1, tools, sh.ops.iter().map(|o| &o.name).collect::<Vec<_>>());
        assert_eq!(sh.tool_order, vec![2], "no tool change on sheet {}", sh.index + 1);
        assert!(!sh.gcode.contains("T3 M6"), "sheet {} posts a T3 change", sh.index + 1);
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

#[test]
fn drawer_rabbet_shoulders_stay_exact_and_floors_are_cleared() {
    let (parts, cam) = parts_and_cam();
    let s = toolpaths::solve(&parts, &cam, library().as_ref(), "Drawer");
    let sh = &s.sheets[0];
    let cell = 0.25;
    let (nx, ny) = ((sh.width / cell) as usize + 1, (sh.length / cell) as usize + 1);
    let mut h = vec![0.0f32; nx * ny];
    let prog = gcode::parse(&sh.gcode, 30.0);
    // Only the pocket/rabbet operation (before the cut-outs).
    let pocket_ops: Vec<usize> = sh.move_ops.iter().enumerate().filter(|(_, n)| n.contains("Pockets")).map(|(i, _)| i).collect();
    assert!(!pocket_ops.is_empty(), "{:?}", sh.move_ops);
    for m in &prog.moves {
        if !pocket_ops.contains(&m.op) || m.a[2].min(m.b[2]) < -6.5 {
            continue;
        }
        if m.kind == gcode::RAPID || m.kind == gcode::RETRACT {
            continue;
        }
        let r = 3.175;
        let len = ((m.b[0] - m.a[0]).powi(2) + (m.b[1] - m.a[1]).powi(2)).sqrt();
        let n = (len / (cell * 0.5)).ceil().max(1.0) as usize;
        for k in 0..=n {
            let t = k as f64 / n as f64;
            let q = [0, 1, 2].map(|i| m.a[i] + (m.b[i] - m.a[i]) * t);
            let (i0, i1) = (((q[0] - r) / cell).floor().max(0.0) as usize, (((q[0] + r) / cell).ceil() as usize).min(nx - 1));
            let (j0, j1) = (((q[1] - r) / cell).floor().max(0.0) as usize, (((q[1] + r) / cell).ceil() as usize).min(ny - 1));
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let (x, y) = (i as f64 * cell, j as f64 * cell);
                    if (x - q[0]).powi(2) + (y - q[1]).powi(2) <= r * r {
                        let c = &mut h[j * nx + i];
                        *c = c.min(q[2] as f32);
                    }
                }
            }
        }
    }
    let at = |x: f64, y: f64| h[((y / cell).round() as usize).min(ny - 1) * nx + ((x / cell).round() as usize).min(nx - 1)] as f64;
    let (mut floor_total, mut floor_ok, mut gouged, mut outside_deep) = (0usize, 0usize, 0usize, 0usize);
    for pg in &parts {
        let Some(pl) = cam.parts.get(&pg.name) else { continue };
        if pl.sheet != 0 || pl.excluded {
            continue;
        }
        let outline: Vec<Vec<[f64; 2]>> = pg.outline.iter().map(|l| l.iter().map(|&q| place_xy(pg.w, pg.h, pl, q)).collect()).collect();
        let floors: Vec<(f64, Vec<Vec<[f64; 2]>>)> = pg.floors.iter().map(|f| (f.depth, f.loops.iter().map(|l| l.iter().map(|&q| place_xy(pg.w, pg.h, pl, q)).collect()).collect())).collect();
        let (lo, hi) = bbox(outline.iter().flatten().copied());
        let mut y = lo[1] - 12.0;
        while y <= hi[1] + 12.0 {
            let mut x = lo[0] - 12.0;
            while x <= hi[0] + 12.0 {
                let p = [x, y];
                let in_part = outline.iter().filter(|l| point_in(p, l)).count() % 2 == 1;
                let d_out = dist_to_loops(p, &outline);
                if in_part && d_out > 0.4 {
                    let hv = at(x, y);
                    match floors.iter().find(|(_, ls)| ls.iter().filter(|l| point_in(p, l)).count() % 2 == 1) {
                        Some((depth, ls)) => {
                            if dist_to_loops(p, ls) > 0.4 {
                                floor_total += 1;
                                if (hv + depth).abs() < 0.02 {
                                    floor_ok += 1;
                                }
                            }
                            if hv < -depth - 0.02 {
                                gouged += 1;
                            }
                        }
                        None => {
                            // Solid part beside the rabbet shoulder: must not be cut.
                            if hv < -0.02 && floors.iter().all(|(_, ls)| dist_to_loops(p, ls) > 0.4) {
                                gouged += 1;
                            }
                        }
                    }
                } else if !in_part && d_out > 8.0 && at(x, y) < -0.02 {
                    // Far outside the part (beyond the neighbouring part spacing) nothing is cut by pockets.
                    outside_deep += 1;
                }
                x += cell;
            }
            y += cell;
        }
    }
    let share = floor_ok as f64 / floor_total.max(1) as f64;
    println!("floor cleared {:.1}% of {floor_total}, gouged {gouged}, overhang cells beyond 8 mm outside a part {outside_deep}", share * 100.0);
    assert!(share > 0.97, "rabbet floors cleared only {:.1}%", share * 100.0);
    assert_eq!(gouged, 0, "the 1/4\" bit cut into the part beside a rabbet shoulder");
}
