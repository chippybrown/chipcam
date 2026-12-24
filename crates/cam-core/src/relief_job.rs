//! 3D relief jobs: place a mesh or heightmap on the stock, rough and finish it
//! on a 3-axis router, and write Masso G-code.

use crate::gcode;
use crate::mesh::{self, DropCutter, TriMesh};
use crate::toolpaths::{OpSummary, SheetResult};
use chipcam_engine::estimate::{self, duration_text};
use chipcam_engine::ops::{self, Direction, Move, Operation, Pass, ProfileParams, Side, TabShape, Tool, ToolKind};
use chipcam_engine::relief::{self, FinishParams, Heightmap, RasterDir, RoughParams};
use chipcam_engine::setup::{Dialect, Post};
use chipcam_engine::{simplify, Region, P2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ReliefJob {
    pub name: String,
    /// Stock size, mm. Z0 is the stock top.
    pub stock_x: f64,
    pub stock_y: f64,
    pub stock_z: f64,
    /// Relief size on the stock, mm, and how deep it is cut.
    pub size_x: f64,
    pub size_y: f64,
    pub depth: f64,
    /// Lower-left of the relief on the stock.
    pub origin_x: f64,
    pub origin_y: f64,
    pub rough: RoughSettings,
    pub finish: FinishSettings,
    pub boundary: BoundarySettings,
    pub safe_z: f64,
    pub spindle_delay_s: f64,
}

impl Default for ReliefJob {
    fn default() -> Self {
        ReliefJob {
            name: "relief".into(),
            stock_x: 160.0,
            stock_y: 120.0,
            stock_z: 18.0,
            size_x: 140.0,
            size_y: 100.0,
            depth: 8.0,
            origin_x: 10.0,
            origin_y: 10.0,
            rough: RoughSettings::default(),
            finish: FinishSettings::default(),
            boundary: BoundarySettings::default(),
            safe_z: 6.0,
            spindle_delay_s: 4.5,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct RoughSettings {
    pub enabled: bool,
    /// `zlevel` (waterline) or `raster`.
    pub strategy: String,
    /// `endmill` or `ballnose`.
    pub tool: String,
    pub diameter: f64,
    pub stepdown: f64,
    /// Step-over as a fraction of diameter.
    pub stepover: f64,
    pub allowance: f64,
    pub feed: f64,
    pub plunge: f64,
    pub rpm: f64,
    pub number: u32,
}

impl Default for RoughSettings {
    fn default() -> Self {
        RoughSettings {
            enabled: true,
            strategy: "zlevel".into(),
            tool: "endmill".into(),
            diameter: 6.35,
            stepdown: 2.0,
            stepover: 0.4,
            allowance: 0.4,
            feed: 2800.0,
            plunge: 900.0,
            rpm: 18000.0,
            number: 2,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct FinishSettings {
    pub enabled: bool,
    /// `ballnose` or `tapered`.
    pub tool: String,
    pub diameter: f64,
    pub tip_radius: f64,
    pub angle_deg: f64,
    /// Raster angle: 0, 45 or 90.
    pub raster_deg: f64,
    pub cross: bool,
    /// Step-over as a fraction of diameter (tapered: of the ball tip).
    pub stepover: f64,
    pub feed: f64,
    pub plunge: f64,
    pub rpm: f64,
    pub number: u32,
}

impl Default for FinishSettings {
    fn default() -> Self {
        FinishSettings {
            enabled: true,
            tool: "ballnose".into(),
            diameter: 3.175,
            tip_radius: 0.5,
            angle_deg: 6.2,
            raster_deg: 0.0,
            cross: true,
            stepover: 0.1,
            feed: 2200.0,
            plunge: 700.0,
            rpm: 18000.0,
            number: 5,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct BoundarySettings {
    /// `rect` or `outline`.
    pub kind: String,
    pub cutout: bool,
    pub cutout_tool: f64,
    pub cutout_number: u32,
    pub tabs: usize,
}

impl Default for BoundarySettings {
    fn default() -> Self {
        BoundarySettings { kind: "rect".into(), cutout: false, cutout_tool: 6.35, cutout_number: 2, tabs: 4 }
    }
}

/// Loaded relief geometry, already placed on the stock (Z0 = stock top).
#[derive(Clone, Debug)]
pub struct ReliefModel {
    pub name: String,
    pub mesh: TriMesh,
    pub heightmap: Heightmap,
    pub outline: Vec<P2>,
}

#[derive(Clone, Debug, Serialize)]
pub struct ReliefSolve {
    pub result: SheetResult,
    pub warnings: Vec<String>,
}

pub fn load_relief(job: &ReliefJob, filename: &str, bytes: &[u8]) -> Result<ReliefModel, String> {
    job_ok(job)?;
    let lower = filename.to_ascii_lowercase();
    let (mesh, hm) = if lower.ends_with(".png") || lower.ends_with(".jpg") || lower.ends_with(".jpeg") || bytes.starts_with(&[0x89, b'P', b'N', b'G']) || bytes.starts_with(&[0xFF, 0xD8]) {
        let g = chipcam_engine::image::Gray::decode(bytes).map_err(|e| e.0)?;
        let d = sample_spacing(job);
        let hm = mesh::heightmap_from_gray(&g.px, g.w, g.h, job.origin_x, job.origin_y, job.size_x, job.size_y, job.depth, 0.0, d);
        let mesh = mesh::mesh_from_heightmap(&hm);
        (mesh, hm)
    } else {
        let raw = mesh::load_mesh_bytes(filename, bytes)?;
        let placed = raw.place_on_stock(job.origin_x, job.origin_y, job.size_x, job.size_y, job.depth, 0.0)?;
        let d = sample_spacing(job);
        let hm = mesh::heightmap_from_mesh(&placed, job.origin_x, job.origin_y, job.size_x, job.size_y, d, -job.depth);
        (placed, hm)
    };
    let outline = relief_outline(&hm);
    Ok(ReliefModel { name: filename.to_string(), mesh, heightmap: hm, outline })
}

pub fn sample_model(job: &ReliefJob) -> Result<ReliefModel, String> {
    job_ok(job)?;
    let raw = mesh::sample_relief_mesh(81, 61);
    let placed = raw.place_on_stock(job.origin_x, job.origin_y, job.size_x, job.size_y, job.depth, 0.0)?;
    let d = sample_spacing(job);
    let hm = mesh::heightmap_from_mesh(&placed, job.origin_x, job.origin_y, job.size_x, job.size_y, d, -job.depth);
    let outline = relief_outline(&hm);
    Ok(ReliefModel { name: "sample-lion-panel".into(), mesh: placed, heightmap: hm, outline })
}

fn sample_spacing(job: &ReliefJob) -> f64 {
    let tool = job.finish.diameter.min(job.rough.diameter).max(0.5);
    (job.size_x.max(job.size_y) / 280.0).max(tool / 16.0).max(0.15)
}

fn job_ok(job: &ReliefJob) -> Result<(), String> {
    if !(job.stock_x > 0.0 && job.stock_y > 0.0 && job.stock_z > 0.0) {
        return Err("stock size must be above 0".into());
    }
    if !(job.size_x > 0.0 && job.size_y > 0.0 && job.depth > 0.0) {
        return Err("relief X/Y size and Z depth must be above 0".into());
    }
    if job.depth > job.stock_z + 1e-9 {
        return Err("relief depth is deeper than the stock".into());
    }
    Ok(())
}

fn relief_outline(hm: &Heightmap) -> Vec<P2> {
    let thresh = hm.floor + 0.15 * (0.0 - hm.floor).max(0.1);
    let loops = relief::contours(hm, |i, j| thresh - hm.z[j * hm.nx + i]);
    loops.into_iter().max_by(|a, b| relief::signed_area(a).abs().total_cmp(&relief::signed_area(b).abs())).unwrap_or_else(|| {
        vec![[hm.x0, hm.y0], [hm.x_max(), hm.y0], [hm.x_max(), hm.y_max()], [hm.x0, hm.y_max()]]
    })
}

fn rect_loop(job: &ReliefJob) -> Vec<P2> {
    let (x0, y0, x1, y1) = (job.origin_x, job.origin_y, job.origin_x + job.size_x, job.origin_y + job.size_y);
    vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
}

fn boundary_loop(job: &ReliefJob, model: &ReliefModel) -> Vec<P2> {
    if job.boundary.kind == "outline" { model.outline.clone() } else { rect_loop(job) }
}

fn inside_boundary(loop_: &[P2], x: f64, y: f64, pad: f64) -> bool {
    if loop_.len() < 3 {
        return true;
    }
    if (Region { outer: loop_.to_vec(), holes: vec![] }).contains([x, y]) {
        return true;
    }
    // Allow a tool-radius of overshoot so the outline itself is cut.
    let mut best = f64::MAX;
    for i in 0..loop_.len() {
        best = best.min(seg_dist([x, y], loop_[i], loop_[(i + 1) % loop_.len()]));
    }
    best <= pad
}

fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 == 0.0 { 0.0 } else { (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0) };
    (p[0] - (a[0] + t * dx)).hypot(p[1] - (a[1] + t * dy))
}

fn rough_tool(s: &RoughSettings) -> Tool {
    Tool {
        kind: if s.tool == "ballnose" { ToolKind::BallNose } else { ToolKind::EndMill },
        diameter: s.diameter,
        feed: s.feed,
        plunge_feed: s.plunge,
        rpm: s.rpm,
        pass_depth: s.stepdown,
        stepover: s.stepover,
        number: Some(s.number),
        library_name: Some(format!("{} mm {}", fmt(s.diameter), if s.tool == "ballnose" { "ball nose" } else { "end mill" })),
        ..Tool::default()
    }
}

fn finish_tool(s: &FinishSettings) -> Tool {
    if s.tool == "tapered" {
        Tool {
            kind: ToolKind::TaperedBallNose,
            diameter: s.diameter,
            tip_radius: s.tip_radius,
            angle_deg: s.angle_deg,
            feed: s.feed,
            plunge_feed: s.plunge,
            rpm: s.rpm,
            pass_depth: 100.0,
            stepover: s.stepover,
            number: Some(s.number),
            library_name: Some(format!("{}deg tapered ball nose", fmt(s.angle_deg))),
            ..Tool::default()
        }
    } else {
        Tool {
            kind: ToolKind::BallNose,
            diameter: s.diameter,
            feed: s.feed,
            plunge_feed: s.plunge,
            rpm: s.rpm,
            pass_depth: 100.0,
            stepover: s.stepover,
            number: Some(s.number),
            library_name: Some(format!("{} mm ball nose", fmt(s.diameter))),
            ..Tool::default()
        }
    }
}

fn fmt(x: f64) -> String {
    let s = format!("{x:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

pub fn solve_relief(job: &ReliefJob, model: &ReliefModel) -> Result<ReliefSolve, String> {
    job_ok(job)?;
    let mut ops: Vec<Operation> = Vec::new();
    let mut summaries = Vec::new();
    let mut warnings = Vec::new();
    let bound = boundary_loop(job, model);

    if job.rough.enabled {
        let tool = rough_tool(&job.rough);
        let op = if job.rough.strategy == "raster" {
            raster_rough(job, model, &tool, &bound)?
        } else {
            zlevel_rough(job, model, &tool)?
        };
        summaries.push(summary(&op, "rough"));
        ops.push(op);
    }
    if job.finish.enabled {
        let tool = finish_tool(&job.finish);
        let op = raster_finish(job, model, &tool, &bound)?;
        summaries.push(summary(&op, "finish"));
        ops.push(op);
    }
    if job.boundary.cutout {
        match profile_cutout(job, &bound) {
            Ok(op) => {
                summaries.push(summary(&op, "cutout"));
                ops.push(op);
            }
            Err(e) => warnings.push(e),
        }
    }
    if ops.is_empty() {
        return Err("nothing to cut: enable roughing, finishing or a cut-out".into());
    }

    let program = masso_relief_gcode(job, &ops);
    let parsed = gcode::parse(&program, job.safe_z + 20.0);
    let est = estimate::estimate(&program, &Dialect::Masso.syntax(), estimate::RAPID);
    let result = SheetResult {
        index: 0,
        thickness: job.stock_z,
        width: job.stock_x,
        length: job.stock_y,
        parts: vec![model.name.clone()],
        ops: summaries,
        file_name: format!("{} relief Masso.nc", job.name),
        gcode_lines: program.lines().count(),
        gcode: program,
        seconds: parsed.seconds(),
        estimate: duration_text(est.seconds),
        tool_order: parsed.tools.clone(),
        moves: parsed.flat(),
        move_ops: parsed.ops.clone(),
        tabs: vec![],
        warnings: warnings.clone(),
    };
    Ok(ReliefSolve { result, warnings })
}

fn summary(op: &Operation, kind: &str) -> OpSummary {
    OpSummary {
        name: op.name.clone(),
        kind: kind.into(),
        tool: op.tool.number.unwrap_or(0),
        tool_name: op.tool.name(),
        diameter: op.tool.diameter,
        depth: op.deepest(),
        passes: op.passes.len(),
        cut_length: op.cut_length(),
        parts: vec![],
        warnings: op.warnings.clone(),
    }
}

fn zlevel_rough(job: &ReliefJob, model: &ReliefModel, tool: &Tool) -> Result<Operation, String> {
    let hm = model.heightmap.with_border(tool.diameter + job.rough.allowance + 2.0 * model.heightmap.d);
    let p = RoughParams {
        tool: tool.clone(),
        allowance: job.rough.allowance,
        ramp_angle_deg: 3.0,
        source: relief::ReliefSource { resolution: hm.d, ..Default::default() },
        image: None,
    };
    let mut op = relief::roughing(&hm, &p).map_err(|e| e.0)?;
    op.name = "3D Roughing".into();
    op.tool = tool.clone();
    clip_operation(&mut op, &boundary_loop(job, model), tool.radius());
    Ok(op)
}

fn raster_rough(job: &ReliefJob, model: &ReliefModel, tool: &Tool, bound: &[P2]) -> Result<Operation, String> {
    let cutter = DropCutter::new(&model.mesh, tool.clone(), job.rough.allowance, -job.depth);
    let step = (tool.stepover * tool.diameter).max(0.2);
    let floor = -job.depth + job.rough.allowance;
    let depths = ops::pass_depths(job.depth - job.rough.allowance, tool.pass_depth);
    let mut passes = Vec::new();
    for depth in depths {
        let level = -depth;
        let lines = raster_lines(job, bound, step, 0.0, false);
        for line in lines {
            let mut run: Vec<[f64; 3]> = Vec::new();
            for [x, y] in line {
                if !inside_boundary(bound, x, y, tool.radius()) {
                    flush_run(&mut run, &mut passes);
                    continue;
                }
                let z = cutter.tip_z(x, y).max(level).min(0.0);
                if z > -1e-4 {
                    flush_run(&mut run, &mut passes);
                    continue;
                }
                run.push([x, y, z.max(floor.min(level))]);
            }
            flush_run(&mut run, &mut passes);
        }
    }
    if passes.is_empty() {
        return Err("raster roughing produced no passes".into());
    }
    Ok(Operation { name: "3D Roughing".into(), tool: tool.clone(), passes, warnings: vec![], dwell_s: 0.0 })
}

fn raster_finish(job: &ReliefJob, model: &ReliefModel, tool: &Tool, bound: &[P2]) -> Result<Operation, String> {
    if !(tool.stepover > 0.0 && tool.stepover <= 1.0) {
        return Err("finishing step-over must be a fraction of the diameter, above 0 and at most 1".into());
    }
    let cutter = DropCutter::new(&model.mesh, tool.clone(), 0.0, -job.depth);
    let step = tool.stepover_width().max(0.05);
    let angle = snap_angle(job.finish.raster_deg);
    let mut passes = Vec::new();
    let mut dirs = vec![angle];
    if job.finish.cross {
        dirs.push(snap_angle(angle + 90.0));
    }
    for deg in dirs {
        let along_y = (deg - 90.0).abs() < 1.0;
        let lines = raster_lines(job, bound, step, deg, along_y);
        let mut zig = true;
        for mut line in lines {
            if !zig {
                line.reverse();
            }
            zig = !zig;
            let mut run: Vec<[f64; 3]> = Vec::new();
            let mut prev: Option<[f64; 2]> = None;
            for [x, y] in line {
                if !inside_boundary(bound, x, y, tool.radius()) {
                    flush_run(&mut run, &mut passes);
                    prev = None;
                    continue;
                }
                if let Some(p) = prev {
                    // Keep the chord from gouging: lift to the drop-cutter at samples along it.
                    let dist = (x - p[0]).hypot(y - p[1]);
                    let n = (dist / (step * 0.5).max(0.2)).ceil().max(1.0) as usize;
                    for k in 1..=n {
                        let t = k as f64 / n as f64;
                        let qx = p[0] + (x - p[0]) * t;
                        let qy = p[1] + (y - p[1]) * t;
                        let qz = cutter.tip_z(qx, qy).min(0.0);
                        run.push([qx, qy, qz]);
                    }
                } else {
                    run.push([x, y, cutter.tip_z(x, y).min(0.0)]);
                }
                prev = Some([x, y]);
            }
            flush_run(&mut run, &mut passes);
        }
    }
    for pass in &mut passes {
        let pts: Vec<[f64; 3]> = pass.moves.iter().map(|m| m.to).collect();
        let thin = simplify(&pts, 0.012);
        pass.moves = thin.into_iter().map(|to| Move { to, rapid: false }).collect();
    }
    passes.retain(|p| p.moves.len() >= 2);
    if passes.is_empty() {
        return Err("finishing produced no passes".into());
    }
    // Gouge check against the drop-cutter, reported as a warning rather than silently shipping.
    let mut worst: f64 = 0.0;
    for p in &passes {
        for m in &p.moves {
            let want = cutter.tip_z(m.to[0], m.to[1]);
            worst = worst.max(want - m.to[2]);
        }
    }
    let mut warnings = Vec::new();
    if worst > 0.02 {
        warnings.push(format!("finishing path sits {worst:.3} mm below the drop-cutter"));
    }
    Ok(Operation { name: "3D Finishing".into(), tool: tool.clone(), passes, warnings, dwell_s: 0.0 })
}

fn snap_angle(deg: f64) -> f64 {
    let a = ((deg % 180.0) + 180.0) % 180.0;
    if (a - 45.0).abs() < 20.0 {
        45.0
    } else if (a - 90.0).abs() < 20.0 || (a - 0.0).abs() > 70.0 && a > 70.0 {
        90.0
    } else {
        0.0
    }
}

fn raster_lines(job: &ReliefJob, bound: &[P2], step: f64, deg: f64, _along_y: bool) -> Vec<Vec<[f64; 2]>> {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    let src = if bound.len() >= 3 { bound.to_vec() } else { rect_loop(job) };
    for p in &src {
        x0 = x0.min(p[0]);
        y0 = y0.min(p[1]);
        x1 = x1.max(p[0]);
        y1 = y1.max(p[1]);
    }
    let pad = 0.2;
    x0 -= pad;
    y0 -= pad;
    x1 += pad;
    y1 += pad;
    let rad = deg.to_radians();
    let (c, s) = (rad.cos(), rad.sin());
    // Lines run along `deg`; step across the perpendicular.
    let corners = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    let mut vmin = f64::MAX;
    let mut vmax = f64::MIN;
    let mut umin = f64::MAX;
    let mut umax = f64::MIN;
    for [x, y] in corners {
        let u = x * c + y * s;
        let v = -x * s + y * c;
        umin = umin.min(u);
        umax = umax.max(u);
        vmin = vmin.min(v);
        vmax = vmax.max(v);
    }
    let n = ((vmax - vmin) / step).ceil().max(1.0) as usize;
    let dv = if n > 0 { (vmax - vmin) / n as f64 } else { step };
    let du = (step * 0.85).max(0.35);
    let mut lines = Vec::new();
    for k in 0..=n {
        let v = vmin + k as f64 * dv;
        let mut line = Vec::new();
        let nu = ((umax - umin) / du).ceil().max(1.0) as usize;
        for i in 0..=nu {
            let u = umin + (umax - umin) * i as f64 / nu as f64;
            let x = u * c - v * s;
            let y = u * s + v * c;
            line.push([x, y]);
        }
        lines.push(line);
    }
    lines
}

fn flush_run(run: &mut Vec<[f64; 3]>, passes: &mut Vec<Pass>) {
    if run.len() >= 2 {
        passes.push(Pass { moves: run.iter().copied().map(|to| Move { to, rapid: false }).collect() });
    }
    run.clear();
}

fn clip_operation(op: &mut Operation, bound: &[P2], pad: f64) {
    for pass in &mut op.passes {
        pass.moves.retain(|m| inside_boundary(bound, m.to[0], m.to[1], pad + 0.5));
    }
    op.passes.retain(|p| p.moves.len() >= 2);
}

fn profile_cutout(job: &ReliefJob, bound: &[P2]) -> Result<Operation, String> {
    let mut loop_ = bound.to_vec();
    if relief::signed_area(&loop_) < 0.0 {
        loop_.reverse();
    }
    let region = Region { outer: loop_, holes: vec![] };
    let tool = Tool {
        kind: ToolKind::EndMill,
        diameter: job.boundary.cutout_tool,
        feed: job.rough.feed,
        plunge_feed: job.rough.plunge,
        rpm: job.rough.rpm,
        pass_depth: 3.0,
        stepover: 0.4,
        number: Some(job.boundary.cutout_number),
        library_name: Some(format!("{} mm end mill", fmt(job.boundary.cutout_tool))),
        ..Tool::default()
    };
    let params = ProfileParams {
        tool: tool.clone(),
        depth: job.stock_z + 0.2,
        side: Side::Outside,
        direction: Direction::Climb,
        ramp_angle_deg: 3.0,
        tabs: job.boundary.tabs,
        tab_shape: TabShape::Flat,
        tab_avoid_corners: true,
        tab_length: 8.0,
        tab_thickness: 1.5,
        ..ProfileParams::default()
    };
    let mut op = ops::profile(&[region], &params).map_err(|e| e.0)?;
    op.name = "Relief cut-out".into();
    Ok(op)
}

/// Masso program for a relief: existing dialect (G21, ATC tool change, G54),
/// with the required end: retract and home Z while the spindle still runs,
/// then M5, then G30 park, then M30.
pub fn masso_relief_gcode(job: &ReliefJob, ops: &[Operation]) -> String {
    let mut post = Post::plain(job.safe_z);
    post.syntax = Dialect::Masso.syntax();
    post.tool_change = chipcam_engine::setup::ToolChange::M6;
    post.spindle_delay_s = job.spindle_delay_s;
    post.spindle_start = chipcam_engine::setup::SpindleStart::Wait;
    post.return_home = false;
    post.comments = true;
    let raw = ops::job_gcode_notes(ops, &format!("{} relief", job.name), &post, None, &[]);
    rewrite_masso_end(&raw, job.safe_z)
}

/// Replace the engine's Masso ending (M5 then G28) with retract/home Z, M5, G30, M30.
pub fn rewrite_masso_end(program: &str, safe_z: f64) -> String {
    let mut lines: Vec<&str> = program.lines().collect();
    // Drop a trailing M30 and the ATC end block if present.
    while lines.last().is_some_and(|l| l.trim().is_empty() || l.trim() == "M30" || l.trim().starts_with("( Estimated")) {
        if lines.last().is_some_and(|l| l.trim() == "M30") {
            lines.pop();
            break;
        }
        if lines.last().is_some_and(|l| l.trim().is_empty()) {
            lines.pop();
            continue;
        }
        break;
    }
    // Strip a trailing Masso end sequence so we can write the required one.
    while let Some(last) = lines.last().map(|s| s.trim()) {
        if last == "M5" || last == "G90" || last.starts_with("G28") || last.starts_with("G91") || last == "M9" || last.starts_with("( dust") {
            lines.pop();
        } else {
            break;
        }
    }
    let mut out = lines.join("\n");
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&format!("G0 Z{safe_z:.3}\n"));
    out.push_str("G28 G91 Z0\n");
    out.push_str("G90\n");
    out.push_str("M5\n");
    out.push_str("G30\n");
    out.push_str("M30\n");
    out
}

/// Check finishing moves against the drop-cutter. Returns the worst gouge, mm (≤0 is clear).
pub fn finishing_gouge(model: &ReliefModel, tool: &Tool, op: &Operation) -> f64 {
    let cutter = DropCutter::new(&model.mesh, tool.clone(), 0.0, model.heightmap.floor);
    let mut worst: f64 = 0.0;
    for pass in &op.passes {
        for w in pass.moves.windows(2) {
            let (a, b) = (w[0].to, w[1].to);
            let n = 6;
            for k in 0..=n {
                let t = k as f64 / n as f64;
                let x = a[0] + (b[0] - a[0]) * t;
                let y = a[1] + (b[1] - a[1]) * t;
                let z = a[2] + (b[2] - a[2]) * t;
                worst = worst.max(cutter.tip_z(x, y) - z);
            }
        }
    }
    worst
}

#[allow(dead_code)]
fn _keep_finish_params() -> FinishParams {
    FinishParams { direction: RasterDir::X, ..Default::default() }
}
