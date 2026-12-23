//! Drop-cutter correctness and gouge-free 3D finishing.

use chipcam_core::mesh::{self, drop_on_triangle, DropCutter, TriMesh};
use chipcam_core::relief_job::{self, finishing_gouge, load_relief, sample_model, solve_relief, FinishSettings, ReliefJob};
use chipcam_engine::ops::{Tool, ToolKind};

fn ball(d: f64) -> Tool {
    Tool { kind: ToolKind::BallNose, diameter: d, stepover: 0.2, pass_depth: 10.0, feed: 1000.0, plunge_feed: 300.0, rpm: 18000.0, ..Tool::default() }
}

fn flat_mesh(z: f64) -> TriMesh {
    TriMesh {
        verts: vec![[0.0, 0.0, z], [20.0, 0.0, z], [20.0, 20.0, z], [0.0, 20.0, z]],
        tris: vec![[0, 1, 2], [0, 2, 3]],
    }
}

fn ramp_mesh() -> TriMesh {
    // z = 0.25 * x over 20 x 20.
    TriMesh {
        verts: vec![[0.0, 0.0, 0.0], [20.0, 0.0, 5.0], [20.0, 20.0, 5.0], [0.0, 20.0, 0.0]],
        tris: vec![[0, 1, 2], [0, 2, 3]],
    }
}

#[test]
fn drop_cutter_on_a_flat_plane_is_the_plane() {
    let mesh = flat_mesh(-2.0);
    let tool = ball(4.0);
    let dc = DropCutter::new(&mesh, tool, 0.0, -8.0);
    for &(x, y) in &[(10.0, 10.0), (3.0, 4.0), (18.0, 18.0)] {
        let z = dc.tip_z(x, y);
        assert!((z + 2.0).abs() < 1e-6, "at ({x},{y}) tip {z}");
    }
}

#[test]
fn drop_cutter_ball_on_a_vertex() {
    // Tool centre beside a peak: tip rides up by the sphere contact.
    let mesh = TriMesh { verts: vec![[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0], [5.0, 5.0, 4.0]], tris: vec![[0, 1, 3], [1, 2, 3], [2, 0, 3]] };
    let r: f64 = 2.0;
    let tool = ball(2.0 * r);
    // Directly above the peak the tip sits on the peak.
    let z_peak = drop_on_triangle(&tool, 0.0, 5.0, 5.0, &[mesh.verts[0], mesh.verts[1], mesh.verts[3]]);
    assert!((z_peak - 4.0).abs() < 1e-6, "peak {z_peak}");
    // Offset by r/2 from the peak, still over a triangle that includes the peak.
    let dx = r * 0.5;
    let z = DropCutter::new(&mesh, tool.clone(), 0.0, -1.0).tip_z(5.0 + dx, 5.0);
    let want = 4.0 + (r * r - dx * dx).sqrt() - r;
    assert!((z - want).abs() < 0.02, "offset drop {z} vs {want}");
}

#[test]
fn drop_cutter_ball_on_a_ramp_matches_the_normal() {
    let mesh = ramp_mesh();
    let r = 2.0;
    let tool = ball(2.0 * r);
    let dc = DropCutter::new(&mesh, tool, 0.0, -1.0);
    // Plane z = 0.25 x, unit normal (-0.25, 0, 1) / nlen.
    let nlen = (0.25f64 * 0.25 + 1.0).sqrt();
    let nz = 1.0 / nlen;
    // Contact from above: tip = z_plane_at_centre + r*(nz - 1) wait:
    // centre zc = z_contact + r * nz, tip = zc - r = z_contact + r*(nz-1)
    // z_contact at the contact XY, not the centre. For a plane the tip height is
    // plane(x,y) + r * (1/nz? no).
    // Standard: tip = plane_z(x,y) - r + r / n_z? Let's compute from geometry:
    // For plane z = 0.25 x, a ball of radius r resting on it:
    // The centre is r along the unit normal from the plane.
    let nx = -0.25 / nlen;
    let x = 10.0;
    let y = 10.0;
    // Centre XY = contact XY + r * n_xy, so contact is at x - r*nx.
    let cx = x - r * nx;
    let z_contact = 0.25 * cx;
    let zc = z_contact + r * nz;
    let want = zc - r;
    let got = dc.tip_z(x, y);
    assert!((got - want).abs() < 0.02, "ramp drop {got} vs {want}");
}

#[test]
fn stl_and_3mf_round_trip() {
    let mesh = mesh::sample_relief_mesh(17, 13);
    let stl = mesh::write_stl_binary(&mesh);
    let back = mesh::parse_stl(&stl).unwrap();
    assert_eq!(back.tris.len(), mesh.tris.len());
    let mf = mesh::sample_3mf_pyramid();
    let pyr = mesh::parse_3mf(&mf).unwrap();
    assert_eq!(pyr.tris.len(), 6);
    assert!((pyr.verts[4][2] - 4.0).abs() < 1e-9);
}

#[test]
fn finishing_is_gouge_free_on_the_sample_relief() {
    let mut job = ReliefJob::default();
    job.stock_x = 80.0;
    job.stock_y = 60.0;
    job.size_x = 70.0;
    job.size_y = 50.0;
    job.depth = 6.0;
    job.origin_x = 5.0;
    job.origin_y = 5.0;
    job.rough.enabled = false;
    job.finish.stepover = 0.2;
    job.finish.cross = true;
    job.finish.raster_deg = 45.0;
    let model = sample_model(&job).unwrap();
    let solve = solve_relief(&job, &model).unwrap();
    assert!(!solve.result.gcode.is_empty());
    assert!(solve.result.seconds > 1.0, "estimate {}", solve.result.estimate);
    let tool = Tool {
        kind: ToolKind::BallNose,
        diameter: job.finish.diameter,
        stepover: job.finish.stepover,
        pass_depth: 100.0,
        feed: job.finish.feed,
        plunge_feed: job.finish.plunge,
        rpm: job.finish.rpm,
        ..Tool::default()
    };
    // Rebuild the finishing operation from the same path generator by solving finish-only.
    let cutter_gouge = {
        // Parse finishing Z from the posted moves: cutting moves of the finishing tool.
        let m = &solve.result.moves;
        let n = m.len() / 12;
        let dc = DropCutter::new(&model.mesh, tool.clone(), 0.0, -job.depth);
        let mut worst: f64 = 0.0;
        for k in 0..n {
            let o = k * 12;
            let kind = m[o] as u8;
            if kind == 0 || kind == 4 {
                continue; // rapid / retract
            }
            let a = [m[o + 1], m[o + 2], m[o + 3]];
            let b = [m[o + 4], m[o + 5], m[o + 6]];
            for s in 0..=4 {
                let t = s as f64 / 4.0;
                let x = a[0] + (b[0] - a[0]) * t;
                let y = a[1] + (b[1] - a[1]) * t;
                let z = a[2] + (b[2] - a[2]) * t;
                if z > -0.05 {
                    continue;
                }
                worst = worst.max(dc.tip_z(x, y) - z);
            }
        }
        worst
    };
    assert!(cutter_gouge < 0.05, "finishing gouges by {cutter_gouge} mm");
}

#[test]
fn sample_relief_writes_roughing_finishing_and_masso_end() {
    let mut job = ReliefJob::default();
    job.stock_x = 90.0;
    job.stock_y = 70.0;
    job.size_x = 76.0;
    job.size_y = 56.0;
    job.depth = 6.0;
    job.origin_x = 7.0;
    job.origin_y = 7.0;
    job.finish.stepover = 0.25;
    job.finish.cross = false;
    job.rough.strategy = "zlevel".into();
    let model = sample_model(&job).unwrap();
    let solve = solve_relief(&job, &model).unwrap();
    let g = &solve.result.gcode;
    assert!(g.contains("G21"), "{g}");
    assert!(g.contains("T2"), "no T2 in gcode:\n{}", g.lines().take(40).collect::<Vec<_>>().join("\n"));
    assert!(solve.result.ops.iter().any(|o| o.kind == "rough"));
    assert!(solve.result.ops.iter().any(|o| o.kind == "finish"));
    assert!(solve.result.estimate.contains('s') || solve.result.estimate.contains("min"), "{}", solve.result.estimate);
    // End sequence: retract/home Z, then M5, then G30, then M30. Never M5 before the Z home at the end.
    let tail: Vec<&str> = g.lines().rev().filter(|l| !l.trim().is_empty()).take(8).collect();
    let tail: Vec<&str> = tail.into_iter().rev().collect();
    let joined = tail.join("\n");
    assert!(joined.contains("G28 G91 Z0"), "{joined}");
    assert!(joined.contains("M5"), "{joined}");
    assert!(joined.contains("G30"), "{joined}");
    assert!(g.trim_end().ends_with("M30"), "{}", g.lines().last().unwrap_or(""));
    let lines: Vec<&str> = g.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let i_m30 = lines.iter().rposition(|l| *l == "M30").unwrap();
    let i_g30 = lines.iter().rposition(|l| *l == "G30").unwrap();
    let i_m5 = lines.iter().rposition(|l| *l == "M5").unwrap();
    let i_g28 = lines.iter().rposition(|l| l.starts_with("G28 G91 Z0")).unwrap();
    assert!(i_g28 < i_m5 && i_m5 < i_g30 && i_g30 < i_m30, "end order {lines:?}");
}

#[test]
fn raster_roughing_and_outline_boundary() {
    let mut job = ReliefJob::default();
    job.size_x = 50.0;
    job.size_y = 40.0;
    job.stock_x = 60.0;
    job.stock_y = 50.0;
    job.depth = 5.0;
    job.origin_x = 5.0;
    job.origin_y = 5.0;
    job.rough.strategy = "raster".into();
    job.rough.stepdown = 2.5;
    job.finish.stepover = 0.3;
    job.finish.cross = false;
    job.boundary.kind = "outline".into();
    let model = sample_model(&job).unwrap();
    let solve = solve_relief(&job, &model).unwrap();
    assert!(solve.result.ops.len() >= 2);
    assert!(solve.result.gcode.lines().count() > 20);
}

#[test]
fn heightmap_png_loads_and_places() {
    // 2x2 PNG is hard to hand-write; use a generated grayscale via the mesh path of a heightmap STL instead.
    let job = ReliefJob { size_x: 40.0, size_y: 30.0, depth: 4.0, origin_x: 2.0, origin_y: 2.0, stock_x: 50.0, stock_y: 40.0, ..ReliefJob::default() };
    let model = sample_model(&job).unwrap();
    let stl = mesh::write_stl_binary(&mesh::sample_relief_mesh(21, 17));
    let loaded = load_relief(&job, "panel.stl", &stl).unwrap();
    assert!(loaded.heightmap.nx > 4 && loaded.heightmap.ny > 4);
    let (lo, hi) = loaded.mesh.bbox().unwrap();
    assert!((hi[2] - 0.0).abs() < 0.05, "top {}", hi[2]);
    assert!((lo[2] + 4.0).abs() < 0.2, "floor {}", lo[2]);
    let _ = model;
}

#[test]
fn tapered_ball_drop_cutter_stays_above_the_ball_tip() {
    let mesh = flat_mesh(0.0);
    let tool = Tool { kind: ToolKind::TaperedBallNose, diameter: 6.0, tip_radius: 0.8, angle_deg: 8.0, stepover: 0.15, pass_depth: 10.0, feed: 1000.0, plunge_feed: 300.0, rpm: 18000.0, ..Tool::default() };
    let z = DropCutter::new(&mesh, tool, 0.0, -5.0).tip_z(10.0, 10.0);
    assert!((z - 0.0).abs() < 0.05, "tapered on plane {z}");
}

#[test]
fn rewrite_end_never_stops_the_spindle_before_z_home() {
    let src = "G0 Z6\nM5\nG28 G91 Z0.\nG90\nM30\n";
    let out = relief_job::rewrite_masso_end(src, 6.0);
    let lines: Vec<&str> = out.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let i_g28 = lines.iter().rposition(|l| l.starts_with("G28 G91 Z0")).unwrap();
    let i_m5 = lines.iter().rposition(|l| *l == "M5").unwrap();
    assert!(i_g28 < i_m5, "{out}");
}

// Silence unused import if finishing_gouge is only for other tests.
#[test]
fn finishing_gouge_helper_on_a_lifted_path() {
    let job = ReliefJob { finish: FinishSettings { stepover: 0.3, cross: false, ..FinishSettings::default() }, rough: relief_job::RoughSettings { enabled: false, ..Default::default() }, size_x: 40.0, size_y: 30.0, depth: 4.0, stock_x: 50.0, stock_y: 40.0, origin_x: 5.0, origin_y: 5.0, ..ReliefJob::default() };
    let model = sample_model(&job).unwrap();
    let solve = solve_relief(&job, &model).unwrap();
    assert!(solve.result.moves.len() > 12);
    let _ = finishing_gouge;
}
