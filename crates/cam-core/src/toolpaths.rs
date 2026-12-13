//! From placed parts to machine programs, one per sheet. Feature rules pick the tools: each pocket
//! floor gets the biggest allowed flat end mill that fits its narrowest spot; cut-outs get the
//! profile tool with tabs. chipcam-engine computes every pass and writes Masso ATC G-code; the
//! program is then read back into typed moves for the viewer and simulator.

use crate::gcode;
use crate::post::{self, PostDef};
use crate::geom::{bbox, inscribed_diameter, regions};
use crate::rest::rest_regions;
use crate::parts::PartGeom;
use crate::project::{place_xy, placed_size, CamFile, Placement};
use chipcam_engine::estimate::{self, duration_text};
use chipcam_engine::library::Library;
use chipcam_engine::ops::{self, Direction, Operation, PocketParams, PocketStyle, ProfileParams, Side, TabShape, Tool, ToolKind};
use chipcam_engine::setup::{self, JobSetup, MachineSetup, OpNotes, PassNote, Post, Readable, Setup, SpindleStart};
use chipcam_engine::{Region, P2};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize)]
pub struct ToolInfo {
    pub number: u32,
    pub name: String,
    pub kind: String,
    pub diameter: f64,
    pub rpm: f64,
    pub feed: f64,
    pub plunge: f64,
    pub pocket_step: f64,
    pub profile_step: f64,
    pub from_library: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct OpSummary {
    pub name: String,
    pub kind: String,
    pub tool: u32,
    pub tool_name: String,
    pub diameter: f64,
    pub depth: f64,
    pub passes: usize,
    pub cut_length: f64,
    pub parts: Vec<String>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct SheetResult {
    pub index: usize,
    pub thickness: f64,
    pub width: f64,
    pub length: f64,
    pub parts: Vec<String>,
    pub ops: Vec<OpSummary>,
    pub file_name: String,
    #[serde(skip)]
    pub gcode: String,
    pub gcode_lines: usize,
    pub seconds: f64,
    pub estimate: String,
    pub tool_order: Vec<u32>,
    /// gcode::Program::flat(): 12 numbers per move.
    pub moves: Vec<f64>,
    /// Program op index -> name.
    pub move_ops: Vec<String>,
    /// [x0, y0, x1, y1, z_top, z_bottom] per tab (program Z).
    pub tabs: Vec<[f64; 6]>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Solve {
    pub sheets: Vec<SheetResult>,
    pub tools: Vec<ToolInfo>,
    pub warnings: Vec<String>,
}

fn builtin(n: u32) -> Option<(String, f64)> {
    match n {
        1 => Some(("1/2\" Flat Endmill".into(), 12.7)),
        2 => Some(("1/4\" Flat Endmill".into(), 6.35)),
        3 => Some(("1/8\" Flat Endmill".into(), 3.175)),
        _ => None,
    }
}

/// The tool with this number on the machine, with the job's wood feeds.
pub fn tool(n: u32, cam: &CamFile, lib: Option<&Library>) -> Option<(Tool, bool)> {
    let machine = &cam.machine.name;
    let from_lib = lib.and_then(|l| l.tools().map(|(_, t)| t).find(|t| t.number_on(machine) == Some(n)));
    let (mut t, found) = match from_lib {
        Some(lt) => (lt.tool_for(&cam.rules.material, machine), true),
        None => {
            let (name, d) = builtin(n)?;
            (Tool { kind: ToolKind::EndMill, diameter: d, library_name: Some(name), ..Tool::default() }, false)
        }
    };
    t.number = Some(n);
    // A library preset for the job's material wins (the Tool Library manager writes those);
    // otherwise the job's own feeds in the .cam.json, else the library's nearest preset.
    let exact = from_lib.is_some_and(|lt| lt.cutting.iter().any(|c| c.material.trim().eq_ignore_ascii_case(cam.rules.material.trim())));
    if let Some(f) = cam.feeds.get(&n.to_string()).filter(|_| !exact) {
        t.rpm = f.rpm;
        t.feed = f.feed;
        t.plunge_feed = f.plunge;
        t.pass_depth = f.pocket_step;
        t.stepover = f.stepover;
        t.material = Some(cam.rules.material.clone());
    }
    Some((t, found))
}

pub fn tool_infos(cam: &CamFile, lib: Option<&Library>) -> Vec<ToolInfo> {
    let mut nums: Vec<u32> = cam.rules.pocket_tools.clone();
    nums.push(cam.rules.profile_tool);
    if let Some(l) = lib {
        nums.extend(l.tools().filter_map(|(_, t)| t.number_on(&cam.machine.name)));
    }
    nums.sort();
    nums.dedup();
    nums.into_iter()
        .filter_map(|n| {
            let (t, found) = tool(n, cam, lib)?;
            let f = cam.feeds.get(&n.to_string());
            Some(ToolInfo {
                number: n,
                name: t.library_name.clone().unwrap_or_else(|| t.name()),
                kind: format!("{:?}", t.kind),
                diameter: t.diameter,
                rpm: t.rpm,
                feed: t.feed,
                plunge: t.plunge_feed,
                pocket_step: f.map_or(t.pass_depth, |f| f.pocket_step),
                profile_step: f.map_or(t.pass_depth, |f| f.profile_step),
                from_library: found,
            })
        })
        .collect()
}

struct PlacedPart<'a> {
    g: &'a PartGeom,
    p: &'a Placement,
}

impl PlacedPart<'_> {
    fn xy(&self, q: P2) -> P2 {
        place_xy(self.g.w, self.g.h, self.p, q)
    }
    fn outline(&self) -> Vec<Region> {
        regions(self.g.outline.iter().map(|l| l.iter().map(|&q| self.xy(q)).collect()).collect())
    }
    fn rect(&self) -> (P2, P2) {
        let (w, h) = placed_size(self.g.w, self.g.h, self.p);
        ([self.p.x, self.p.y], [self.p.x + w, self.p.y + h])
    }
}

/// For each line of `view` (1-based line minus 1), the line of `written` it is or comes next to, when
/// `written` is `view` without its comment lines. `None` when they don't match that way.
fn line_map(view: &str, written: &str) -> Option<Vec<usize>> {
    let is_comment = |l: &str| {
        let l = l.trim();
        l.is_empty() || l.starts_with('(') || l.starts_with(';')
    };
    let code: Vec<usize> = written.lines().enumerate().filter(|(_, l)| !is_comment(l)).map(|(i, _)| i + 1).collect();
    let mut k = 0;
    let mut map = vec![];
    for l in view.lines() {
        if !is_comment(l) {
            k += 1;
        }
        map.push(code.get(if is_comment(l) { k } else { k - 1 }).copied().unwrap_or(written.lines().count().max(1)));
    }
    (view.lines().filter(|l| !is_comment(l)).count() == code.len()).then_some(map)
}

/// The distance from `q` to a part's rectangle (0 inside it).
fn rect_distance(q: [f64; 2], r: (P2, P2)) -> f64 {
    let dx = (r.0[0] - q[0]).max(0.0).max(q[0] - r.1[0]);
    let dy = (r.0[1] - q[1]).max(0.0).max(q[1] - r.1[1]);
    dx.hypot(dy)
}

/// What the human-readable program says: the header, the operations and the part each pass cuts,
/// and the footer.
#[allow(clippy::too_many_arguments)]
fn readable(cam: &CamFile, def: &PostDef, date: &str, sheet: (usize, usize), title: &str, ops: &[Operation], summaries: &[OpSummary], placed: &[PlacedPart], est: &str) -> Readable {
    let inch = def.units == chipcam_engine::setup::Units::Inch;
    let len = |mm: f64| if inch { format!("{:.3} in", mm / 25.4) } else { format!("{} mm", fmt_mm(mm)) };
    let (si, n) = sheet;
    let thickness = cam.sheets.get(si).map_or(0.0, |s| s.thickness);
    let mut tools: Vec<String> = vec![];
    for o in ops {
        let label = match o.tool.number {
            Some(num) => format!("T{num}: {} {}", len(o.tool.diameter), o.tool.name()),
            None => format!("{} {}", len(o.tool.diameter), o.tool.name()),
        };
        if !tools.contains(&label) {
            tools.push(label);
        }
    }
    let mut header = vec![
        format!("JOB: {title}"),
        format!("Sheet {} of {}", si + 1, n),
        format!("Generated {date} by ChipCAM {}", env!("CARGO_PKG_VERSION")),
        format!("Post: {}", def.name),
        format!("Units: {}", if inch { "inches" } else { "millimetres" }),
        format!("Sheet size: {} x {} x {}", len(cam.sheet.width), len(cam.sheet.length), len(thickness)),
        format!("Material: {}", cam.rules.material),
        format!("Parts on this sheet: {}", placed.len()),
        format!("Estimated cut time: {est}"),
        "Tools:".to_string(),
    ];
    header.extend(tools.iter().map(|t| format!("- {t}")));
    let mut notes = vec![];
    for o in ops {
        let Some(s) = summaries.iter().find(|s| s.name == o.name) else { continue };
        let kind = match s.kind.as_str() {
            "profile" => "Profile (cut-out)".to_string(),
            "pocket" => "Pocket".to_string(),
            other => other.to_string(),
        };
        let mut depth = format!("Depth {}, {} passes", len(s.depth), s.passes);
        if s.kind == "profile" {
            depth.push_str(&format!(", {} tabs per part", cam.rules.tabs));
        }
        let lines = vec![format!("OPERATION: {kind} with T{} {}", s.tool, s.tool_name), depth, format!("Parts: {}", s.parts.len())];
        let passes = o
            .passes
            .iter()
            .map(|p| {
                let at = p.start()?;
                let (i, _) = placed.iter().enumerate().map(|(i, pp)| (i, rect_distance([at[0], at[1]], pp.rect()))).min_by(|a, b| a.1.total_cmp(&b.1))?;
                Some(PassNote { part: placed[i].g.name.clone(), text: format!("Part {} of {}: {}", i + 1, placed.len(), placed[i].g.name) })
            })
            .collect();
        notes.push(OpNotes { op: o.name.clone(), lines, passes });
    }
    let footer = vec![
        format!("END OF {title}"),
        format!("{} parts, estimated {est}", placed.len()),
        format!("Post: {}", def.name),
    ];
    Readable { header, footer, ops: notes }
}

fn fmt_mm(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// How a solve writes its programs.
#[derive(Clone, Debug)]
pub struct SolveOptions {
    pub post: PostDef,
    /// The date in the readable header, `2026-12-13`.
    pub date: String,
}

/// Everything for every sheet, written for the post the job names (a built-in one: a custom post
/// file needs [`solve_with`] and the design's folder to be found).
pub fn solve(parts: &[PartGeom], cam: &CamFile, lib: Option<&Library>, design_name: &str) -> Solve {
    let (def, why) = match post::resolve(&cam.machine.post, None) {
        Ok(d) => (d, None),
        Err(e) => (post::builtin(post::DEFAULT).expect("the default post exists"), Some(format!("{e}: using Masso"))),
    };
    let mut out = solve_with(parts, cam, lib, design_name, &SolveOptions { post: def, date: post::today() });
    if let Some(w) = why {
        out.warnings.insert(0, w);
    }
    out
}

/// [`solve`] with the post already resolved.
pub fn solve_with(parts: &[PartGeom], cam: &CamFile, lib: Option<&Library>, design_name: &str, opts: &SolveOptions) -> Solve {
    let def = &opts.post;
    let mut out = Solve { tools: tool_infos(cam, lib), ..Solve::default() };
    if !def.tested {
        out.warnings.push(format!("The {} post has not been tested on a real machine: check its G-code (a simulator or an air cut) before cutting", def.name));
    }
    let mut pocket_tools: Vec<(u32, Tool)> = cam.rules.pocket_tools.iter().filter_map(|&n| tool(n, cam, lib).map(|(t, _)| (n, t))).filter(|(_, t)| t.kind == ToolKind::EndMill).collect();
    pocket_tools.sort_by(|a, b| b.1.diameter.total_cmp(&a.1.diameter));
    let Some((profile_tool, _)) = tool(cam.rules.profile_tool, cam, lib) else {
        out.warnings.push(format!("profile tool T{} is not in the tool library", cam.rules.profile_tool));
        return out;
    };
    for (si, sheet) in cam.sheets.iter().enumerate() {
        let placed: Vec<PlacedPart> = parts
            .iter()
            .filter_map(|g| cam.parts.get(&g.name).map(|p| PlacedPart { g, p }))
            .filter(|pp| pp.p.sheet == si && !pp.p.excluded)
            .collect();
        let mut warnings = vec![];
        // Layout checks: inside the sheet, not overlapping (with room for the cut-out bit).
        for (i, a) in placed.iter().enumerate() {
            let (lo, hi) = a.rect();
            if lo[0] < -1e-6 || lo[1] < -1e-6 || hi[0] > cam.sheet.width + 1e-6 || hi[1] > cam.sheet.length + 1e-6 {
                warnings.push(format!("{} hangs off the sheet", a.g.name));
            } else if lo[0] < profile_tool.diameter - 1e-6 || lo[1] < profile_tool.diameter - 1e-6 || hi[0] > cam.sheet.width - profile_tool.diameter + 1e-6 || hi[1] > cam.sheet.length - profile_tool.diameter + 1e-6 {
                warnings.push(format!("{} is closer to the sheet edge than the cut-out bit is wide", a.g.name));
            }
            if (a.g.thickness - sheet.thickness).abs() > 0.1 {
                warnings.push(format!("{} is {} mm thick but Sheet {} is {} mm", a.g.name, fmt_mm(a.g.thickness), si + 1, fmt_mm(sheet.thickness)));
            }
            for b in &placed[i + 1..] {
                let (c, d) = b.rect();
                let gap = profile_tool.diameter;
                if lo[0] < d[0] + gap - 1e-6 && c[0] < hi[0] + gap - 1e-6 && lo[1] < d[1] + gap - 1e-6 && c[1] < hi[1] + gap - 1e-6 {
                    warnings.push(format!("{} and {} overlap or are closer than the {} mm bit", a.g.name, b.g.name, fmt_mm(gap)));
                }
            }
        }
        // Pocket floors grouped by (tool, depth, narrow).
        let mut groups: BTreeMap<(u32, i64, bool), (Tool, f64, Vec<Region>, Vec<String>, Vec<String>)> = BTreeMap::new();
        for pp in &placed {
            if pp.p.flip && !pp.g.floors.is_empty() {
                warnings.push(format!("{} is turned over: its {} pocket floor(s) face the spoilboard and are not cut", pp.g.name, pp.g.floors.len()));
                continue;
            }
            let part_outline = pp.outline();
            for f in &pp.g.floors {
                for reg in regions(f.loops.iter().map(|l| l.iter().map(|&q| pp.xy(q)).collect()).collect()) {
                    let width = inscribed_diameter(&reg);
                    let fit = |w: f64, from: usize| (from..pocket_tools.len()).find(|&k| pocket_tools[k].1.diameter <= w + cam.rules.fit_tolerance);
                    // Open-edge rabbet: the bit may overhang past the part's outer edge into the
                    // waste, so a bit fits when its radius (not diameter) fits the rabbet width.
                    let open = f.open && crate::rabbet::has_open_edge(&reg, &part_outline);
                    let mut reg = reg;
                    let mut k_open = None;
                    if open {
                        let fits_radius = |from: usize| (from..pocket_tools.len()).find(|&k| pocket_tools[k].1.diameter / 2.0 <= width + cam.rules.fit_tolerance);
                        if let Some(ko) = fits_radius(0) {
                            if ko <= fit(width, 0).unwrap_or(usize::MAX) {
                                // Keep it on the bigger bit and push the open boundary out past the
                                // part edge by a full diameter so the clearing reaches the shoulder.
                                let ext = pocket_tools[ko].1.diameter + 1.0;
                                reg = crate::rabbet::extend_open_edges(&reg, &part_outline, ext);
                                k_open = Some(ko);
                            }
                        }
                    }
                    let Some(k) = k_open.or_else(|| fit(width, 0)) else {
                        warnings.push(format!("{}: a {} mm wide pocket is narrower than every pocket tool", pp.g.name, fmt_mm(width)));
                        continue;
                    };
                    let mut jobs = vec![(k, reg.clone(), width)];
                    // Rest machining: what the chosen bit can't reach goes to the next smaller bit.
                    if let Some((_, next)) = pocket_tools.get(k + 1) {
                        let min_w = cam.rules.rest_min_width.max(0.5 * next.diameter);
                        for piece in rest_regions(&reg, pocket_tools[k].1.diameter / 2.0, min_w, next.diameter / 2.0) {
                            let w = inscribed_diameter(&piece);
                            match fit(w, k + 1) {
                                Some(k2) => jobs.push((k2, piece, w)),
                                None => warnings.push(format!("{}: a {} mm wide strip is narrower than every pocket tool", pp.g.name, fmt_mm(w))),
                            }
                        }
                    }
                    for (k, r, w) in jobs {
                        let (n, t) = &pocket_tools[k];
                        let key = (*n, (f.depth * 1000.0).round() as i64, k > 0);
                        let e = groups.entry(key).or_insert_with(|| (t.clone(), (f.depth * 1e6).round() / 1e6, vec![], vec![], vec![]));
                        e.2.push(r);
                        if !e.3.contains(&pp.g.name) {
                            e.3.push(pp.g.name.clone());
                        }
                        e.4.push(format!("{} mm wide", fmt_mm(w)));
                    }
                }
            }
        }
        let mut order: Vec<_> = groups.into_iter().collect();
        // Smallest tool first (narrow grooves before the bigger bit opens things up), then shallow first.
        order.sort_by(|a, b| a.1 .0.diameter.total_cmp(&b.1 .0.diameter).then(a.0 .1.cmp(&b.0 .1)));
        let mut ops: Vec<Operation> = vec![];
        let mut summaries = vec![];
        for ((n, _, narrow), (t, depth, regs, names, widths)) in order {
            let mut widths = widths;
            widths.sort();
            widths.dedup();
            let label = if narrow { "Narrow Grooves" } else { "Pockets & Rabbets" };
            let name = format!("S{} {} {} mm deep", si + 1, label, fmt_mm(depth));
            let params = PocketParams { tool: t.clone(), depth, style: PocketStyle::Offset, ramp_angle_deg: cam.rules.ramp_angle, final_pass: if narrow { 0.0 } else { cam.rules.finish_pass }, ..PocketParams::default() };
            match ops::pocket(&regs, &params) {
                Ok(mut o) => {
                    o.name = name.clone();
                    summaries.push(OpSummary { name, kind: "pocket".into(), tool: n, tool_name: t.library_name.clone().unwrap_or_default(), diameter: t.diameter, depth, passes: o.passes.len(), cut_length: o.cut_length(), parts: names, warnings: [vec![format!("floors: {}", widths.join(", "))], o.warnings.clone()].concat() });
                    ops.push(o);
                }
                Err(e) => warnings.push(format!("{name}: {e}")),
            }
        }
        // Cut-outs.
        let outline: Vec<Region> = placed.iter().flat_map(|pp| pp.outline()).collect();
        let tab_t = cam.rules.tab_thickness.min(cam.rules.tab_max_fraction * sheet.thickness);
        let depth = sheet.thickness + cam.rules.cut_through;
        if !outline.is_empty() {
            let mut t = profile_tool.clone();
            if let Some(f) = cam.feeds.get(&cam.rules.profile_tool.to_string()) {
                t.pass_depth = f.profile_step;
            }
            let name = format!("S{} Cut-outs", si + 1);
            let params = ProfileParams { tool: t.clone(), depth, side: Side::Outside, direction: Direction::Climb, ramp_angle_deg: cam.rules.ramp_angle, tabs: cam.rules.tabs, tab_shape: TabShape::Flat, tab_avoid_corners: true, tab_length: cam.rules.tab_length, tab_thickness: tab_t, ..ProfileParams::default() };
            match ops::profile(&outline, &params) {
                Ok(mut o) => {
                    o.name = name.clone();
                    summaries.push(OpSummary { name, kind: "profile".into(), tool: cam.rules.profile_tool, tool_name: t.library_name.clone().unwrap_or_default(), diameter: t.diameter, depth, passes: o.passes.len(), cut_length: o.cut_length(), parts: placed.iter().map(|p| p.g.name.clone()).collect(), warnings: [vec![format!("{} tabs per part, {} x {} mm", cam.rules.tabs, fmt_mm(cam.rules.tab_length), fmt_mm(tab_t))], o.warnings.clone()].concat() });
                    ops.push(o);
                }
                Err(e) => warnings.push(format!("{name}: {e}")),
            }
        }
        let job = JobSetup { width: cam.sheet.width, height: cam.sheet.length, thickness: sheet.thickness, ..JobSetup::default() };
        let m = &cam.machine;
        let machine = MachineSetup {
            safe_z: m.safe_z,
            plunge_gap: Some(m.plunge_gap),
            return_home: m.return_home,
            units: def.units,
            tool_change: def.tool_change,
            spindle_delay_s: m.spindle_delay_s,
            spindle_start: Some(if m.spindle_delay_s > 0.0 { SpindleStart::Wait } else { SpindleStart::None }),
            dialect: def.dialect,
            coolant: m.coolant,
            ..MachineSetup::default()
        };
        let su = Setup { job: Some(job), machine: Some(machine), material_name: Some(cam.rules.material.clone()), machine_name: Some(m.name.clone()), ..Setup::default() };
        setup::place(&mut ops, &job);
        let mut notes: Vec<String> = setup::check_against(&ops, &job);
        notes.extend(setup::check_tools(&ops));
        let mut post = Post::from_setup(&su, m.safe_z);
        let post_warnings = post::apply(def, m, &mut post);
        warnings.extend(post_warnings);
        let title = format!("{} Sheet {} {}mm", design_name, si + 1, fmt_mm(sheet.thickness));
        let first = ops::job_gcode_notes(&ops, &title, &post, None, &notes);
        let est = estimate::estimate(&first, &post.syntax, estimate::RAPID);
        let mut notes2 = notes.clone();
        if m.compact {
            notes2.push(format!("ChipCAM: {} on {} x {} mm, {} parts", title, fmt_mm(cam.sheet.width), fmt_mm(cam.sheet.length), placed.len()));
            notes2.push(format!("Estimated {} cut time", duration_text(est.seconds)));
        } else {
            post.readable = Some(readable(cam, def, &opts.date, (si, cam.sheets.len()), &title, &ops, &summaries, &placed, &duration_text(est.seconds)));
        }
        if !def.tested {
            notes2.push(format!("WARNING: the {} post has not been tested on a real machine: check this program before cutting", def.name));
        }
        let write = |p: &Post| if ops.is_empty() { String::new() } else { ops::job_gcode_notes(&ops, &title, p, None, &notes2) };
        let program = write(&post);
        // The viewer reads the program with its comments (operation names, tools); with comments
        // off its line numbers are carried over to the program that is written.
        let (mut parsed, program_lines) = if post.comments || program.is_empty() {
            (gcode::parse(&program, m.safe_z + 20.0), None)
        } else {
            let view = write(&Post { comments: true, ..post.clone() });
            (gcode::parse(&view, m.safe_z + 20.0), Some(line_map(&view, &program)))
        };
        if let Some(map) = program_lines.flatten() {
            for mv in &mut parsed.moves {
                mv.line = map.get(mv.line - 1).copied().unwrap_or(mv.line);
            }
        }
        // Tabs: cut moves of a cut-out held at the tab top.
        let mut tabs = vec![];
        let (z_bottom, z_top) = (-depth, -depth + tab_t);
        for mv in &parsed.moves {
            let is_profile = parsed.ops.get(mv.op).is_some_and(|n| n.ends_with("Cut-outs"));
            if is_profile && mv.kind == gcode::CUT && (mv.a[2] - z_top).abs() < 1e-3 && (mv.b[2] - z_top).abs() < 1e-3 {
                tabs.push([mv.a[0], mv.a[1], mv.b[0], mv.b[1], z_top, z_bottom]);
            }
        }
        warnings.extend(notes.iter().filter(|n| !n.contains("into the bed")).cloned());
        let (lo, hi) = bbox(parsed.moves.iter().filter(|m| m.kind != gcode::RAPID).flat_map(|m| [[m.a[0], m.a[1]], [m.b[0], m.b[1]]]));
        if !parsed.moves.is_empty() && (lo[0] < -1e-6 || lo[1] < -1e-6 || hi[0] > cam.sheet.width + 1e-6 || hi[1] > cam.sheet.length + 1e-6) {
            warnings.push(format!("cutting moves leave the sheet: X {:.1}..{:.1}, Y {:.1}..{:.1} mm", lo[0], hi[0], lo[1], hi[1]));
        }
        out.sheets.push(SheetResult {
            index: si,
            thickness: sheet.thickness,
            width: cam.sheet.width,
            length: cam.sheet.length,
            parts: placed.iter().map(|p| p.g.name.clone()).collect(),
            ops: summaries,
            file_name: format!("{} Sheet {} ({}mm) {}.{}", design_name, si + 1, fmt_mm(sheet.thickness), def.label, def.extension()),
            gcode_lines: program.lines().count(),
            gcode: program,
            seconds: parsed.seconds(),
            estimate: duration_text(est.seconds),
            tool_order: parsed.tools.clone(),
            moves: parsed.flat(),
            move_ops: parsed.ops.clone(),
            tabs,
            warnings,
        });
    }
    out
}
