//! From placed parts to machine programs, one per sheet. Feature rules pick the tools: each pocket
//! floor gets the biggest allowed flat end mill that fits its narrowest spot; cut-outs get the
//! profile tool with tabs. chipcam-engine computes every pass and writes Masso ATC G-code; the
//! program is then read back into typed moves for the viewer and simulator.

use crate::gcode;
use crate::post::{self, PostDef};
use crate::geom::{bbox, inscribed_diameter, regions};
use crate::rest::rest_regions;
use crate::parts::PartGeom;
use crate::material::{self, Material};
use crate::project::{place_xy, placed_size, CamFile, Feed, Placement, ToolPick};
use crate::toolpick;
use chipcam_engine::estimate::{self, duration_text};
use chipcam_engine::library::Library;
use chipcam_engine::ops::{self, Direction, Operation, PocketParams, PocketStyle, ProfileParams, Side, TabShape, Tool, ToolKind};
use chipcam_engine::setup::{self, JobSetup, MachineSetup, OpNotes, PassNote, Post, Readable, Setup, SpindleStart};
use chipcam_engine::{Region, P2};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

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
    /// Conservative starting feeds and speeds for the job's material (chip load x rpm x flutes). Only
    /// a hint: what the job really cuts with is the feeds above.
    pub hint: Feed,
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
    /// The cut this belongs to, the key of a per-cut tool override (`S1 pocket 6 T1`, `S1 cut-outs`).
    pub key: String,
    /// The tool the automatic pick chose for the cut, whether or not an override replaced it.
    pub auto_tool: Option<u32>,
    /// A tool the user chose for this cut replaced the automatic pick.
    pub overridden: bool,
    /// Rest machining (the corners and strips a bigger bit left): follows the main operation's tool.
    pub rest: bool,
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
    let lib_material = material::library_name(&cam.rules.material, lib);
    let (mut t, found) = match from_lib {
        Some(lt) => (lt.tool_for(&lib_material, machine), true),
        None => {
            let (name, d) = builtin(n)?;
            (Tool { kind: ToolKind::EndMill, diameter: d, library_name: Some(name), ..Tool::default() }, false)
        }
    };
    t.number = Some(n);
    // A library preset for the job's material wins (the Tool Library manager writes those);
    // otherwise the job's own feeds in the .cam.json, else the library's nearest preset.
    let exact = from_lib.is_some_and(|lt| lt.cutting.iter().any(|c| c.material.trim().eq_ignore_ascii_case(lib_material.trim())));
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
    if cam.rules.tool_pick == ToolPick::Auto {
        nums.extend(toolpick::auto_pick(cam, lib).iter().flat_map(|p| p.pocket_numbers()));
    }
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
                hint: Material::of(&cam.rules.material).hint(t.diameter, t.flutes),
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

/// The key of a pocket cut in `tool_overrides`: the sheet, the depth, and the bit the automatic pick
/// gives it (`S1 pocket 6 T1`), so a 1/2 in pocket and a 1/8 in groove at one depth are two cuts.
fn pocket_key(sheet: usize, depth: f64, auto_tool: u32) -> String {
    format!("S{} pocket {} T{auto_tool}", sheet + 1, fmt_mm(depth))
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
    // Who picks the bits: the library's own flat end mills (automatic), or the Rules tab's lists.
    let auto = if cam.rules.tool_pick == ToolPick::Auto {
        let p = toolpick::auto_pick(cam, lib);
        if p.is_none() {
            out.warnings.push("Automatic tool pick: no flat end mill on this machine in the tool library, using the pocket and cut-out tools on the Rules tab".into());
        }
        p
    } else {
        None
    };
    let (pocket_nums, profile_num, big_num) = match &auto {
        Some(p) => (p.pocket_numbers(), p.primary, p.big),
        None => (cam.rules.pocket_tools.clone(), cam.rules.profile_tool, None),
    };
    let end_mill = |n: u32| tool(n, cam, lib).map(|(t, _)| t).filter(|t| t.kind == ToolKind::EndMill);
    let mut nums = pocket_nums.clone();
    for (key, &n) in &cam.tool_overrides {
        if end_mill(n).is_none() {
            out.warnings.push(format!("Tool override {key}: T{n} is not a flat end mill in the tool library, so the automatic pick is used"));
        } else if !nums.contains(&n) {
            nums.push(n);
        }
    }
    let mut pocket_tools: Vec<(u32, Tool)> = nums.iter().filter_map(|&n| end_mill(n).map(|t| (n, t))).collect();
    pocket_tools.sort_by(|a, b| b.1.diameter.total_cmp(&a.1.diameter));
    // The bit most pockets get; smaller ones are the narrow-groove and corner bits.
    let primary_d = match &auto {
        Some(p) => end_mill(p.primary).map_or(0.0, |t| t.diameter),
        None => pocket_nums.iter().filter_map(|&n| end_mill(n)).map(|t| t.diameter).fold(0.0, f64::max),
    };
    let Some((profile_default, _)) = tool(profile_num, cam, lib) else {
        out.warnings.push(format!("profile tool T{profile_num} is not in the tool library"));
        return out;
    };
    let mut seen_keys: BTreeSet<String> = BTreeSet::new();
    for (si, sheet) in cam.sheets.iter().enumerate() {
        let profile_key = format!("S{} cut-outs", si + 1);
        let (profile_n, profile_tool, profile_over) = match cam.tool_overrides.get(&profile_key).and_then(|&n| end_mill(n).map(|t| (n, t))) {
            Some((n, t)) => (n, t, true),
            None => (profile_num, profile_default.clone(), false),
        };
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
        let mut groups: BTreeMap<(u32, i64, bool, u32), (Tool, f64, Vec<Region>, Vec<String>, Vec<String>, bool)> = BTreeMap::new();
        for pp in &placed {
            if pp.p.flip && !pp.g.floors.is_empty() {
                warnings.push(format!("{} is turned over: its {} pocket floor(s) face the spoilboard and are not cut", pp.g.name, pp.g.floors.len()));
                continue;
            }
            let part_outline = pp.outline();
            for f in &pp.g.floors {
                for reg in regions(f.loops.iter().map(|l| l.iter().map(|&q| pp.xy(q)).collect()).collect()) {
                    let width = inscribed_diameter(&reg);
                    let tol = cam.rules.fit_tolerance;
                    let d_of = |k: usize| pocket_tools[k].1.diameter;
                    // The big bit is not for open-edge rabbets: those overcut into the waste with the
                    // primary bit.
                    let usable = |k: usize, skip_big: bool| !(skip_big && Some(pocket_tools[k].0) == big_num);
                    let fit = |w: f64, from: usize, skip_big: bool| (from..pocket_tools.len()).find(|&k| usable(k, skip_big) && d_of(k) <= w + tol);
                    // Open-edge rabbet: the bit may overhang past the part's outer edge into the
                    // waste, so a bit fits when its radius (not diameter) fits the rabbet width.
                    let open = f.open && crate::rabbet::has_open_edge(&reg, &part_outline);
                    let radius_fit = if open { (0..pocket_tools.len()).find(|&k| usable(k, true) && d_of(k) / 2.0 <= width + tol) } else { None };
                    let auto_k: Option<(usize, bool)> = match radius_fit {
                        Some(ko) => Some((ko, true)),
                        None => fit(width, 0, false).map(|k| (k, false)),
                    };
                    // A cut is the floors of one depth that the automatic pick gives one bit; a tool the
                    // user chose for it replaces the pick where that fits.
                    let auto_n = auto_k.map_or(0, |(ka, _)| pocket_tools[ka].0);
                    let cut_key = pocket_key(si, f.depth, auto_n);
                    if auto_k.is_some() {
                        seen_keys.insert(cut_key.clone());
                    }
                    let mut chosen = auto_k;
                    if let Some(&n) = cam.tool_overrides.get(&cut_key).filter(|_| auto_k.is_some()) {
                        if let Some(ko) = pocket_tools.iter().position(|(m, _)| *m == n) {
                            let (fits, overhang) = if open { (d_of(ko) / 2.0 <= width + tol, true) } else { (d_of(ko) <= width + tol, false) };
                            if fits {
                                chosen = Some((ko, overhang));
                            } else {
                                warnings.push(format!("{}: the T{n} tool chosen for {cut_key} does not fit a {} mm wide pocket, so the automatic pick is used there", pp.g.name, fmt_mm(width)));
                            }
                        }
                    }
                    let Some((k, overhang)) = chosen else {
                        warnings.push(format!("{}: a {} mm wide pocket is narrower than every pocket tool", pp.g.name, fmt_mm(width)));
                        continue;
                    };
                    let mut reg = reg;
                    if overhang {
                        // Push the open boundary out past the part edge by a full diameter so the
                        // clearing reaches the shoulder.
                        reg = crate::rabbet::extend_open_edges(&reg, &part_outline, d_of(k) + 1.0);
                    }
                    let mut jobs = vec![(k, reg.clone(), width, false, auto_n)];
                    // Rest machining: what the chosen bit can't reach goes to the next smaller bit.
                    if let Some((_, next)) = pocket_tools.get(k + 1) {
                        let min_w = cam.rules.rest_min_width.max(0.5 * next.diameter);
                        for piece in rest_regions(&reg, pocket_tools[k].1.diameter / 2.0, min_w, next.diameter / 2.0) {
                            let w = inscribed_diameter(&piece);
                            match fit(w, k + 1, false) {
                                Some(k2) => jobs.push((k2, piece, w, true, pocket_tools[k2].0)),
                                None => warnings.push(format!("{}: a {} mm wide strip is narrower than every pocket tool", pp.g.name, fmt_mm(w))),
                            }
                        }
                    }
                    for (k, r, w, rest, auto_n) in jobs {
                        let (n, t) = &pocket_tools[k];
                        let key = (*n, (f.depth * 1000.0).round() as i64, t.diameter < primary_d - 1e-6, auto_n);
                        let e = groups.entry(key).or_insert_with(|| (t.clone(), (f.depth * 1e6).round() / 1e6, vec![], vec![], vec![], false));
                        e.5 |= !rest;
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
        // Two operations with the same label and depth (a big and a primary bit side by side) say which bit.
        let label_of = |narrow: bool| if narrow { "Narrow Grooves" } else { "Pockets & Rabbets" };
        let mut same_name: BTreeMap<String, usize> = BTreeMap::new();
        for ((_, _, narrow, _), (_, depth, ..)) in &order {
            *same_name.entry(format!("S{} {} {} mm deep", si + 1, label_of(*narrow), fmt_mm(*depth))).or_default() += 1;
        }
        let mut used_names: BTreeSet<String> = BTreeSet::new();
        for ((n, _, narrow, auto_n), (t, depth, regs, names, widths, main)) in order {
            let mut widths = widths;
            widths.sort();
            widths.dedup();
            let mut name = format!("S{} {} {} mm deep", si + 1, label_of(narrow), fmt_mm(depth));
            if same_name.get(&name).is_some_and(|&c| c > 1) {
                name = format!("{name} with T{n}");
            }
            if !used_names.insert(name.clone()) {
                name = format!("{name} (automatic T{auto_n})");
                used_names.insert(name.clone());
            }
            let cut_key = pocket_key(si, depth, auto_n);
            let auto_tool = main.then_some(auto_n);
            let overridden = main && auto_n != n;
            let params = PocketParams { tool: t.clone(), depth, style: PocketStyle::Offset, ramp_angle_deg: cam.rules.ramp_angle, final_pass: if narrow { 0.0 } else { cam.rules.finish_pass }, ..PocketParams::default() };
            match ops::pocket(&regs, &params) {
                Ok(mut o) => {
                    o.name = name.clone();
                    summaries.push(OpSummary { name, kind: "pocket".into(), tool: n, tool_name: t.library_name.clone().unwrap_or_default(), diameter: t.diameter, depth, passes: o.passes.len(), cut_length: o.cut_length(), parts: names, warnings: [vec![format!("floors: {}", widths.join(", "))], o.warnings.clone()].concat(), key: cut_key, auto_tool, overridden, rest: !main });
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
            seen_keys.insert(profile_key.clone());
            let mut t = profile_tool.clone();
            if let Some(f) = cam.feeds.get(&profile_n.to_string()) {
                t.pass_depth = f.profile_step;
            }
            let name = format!("S{} Cut-outs", si + 1);
            let params = ProfileParams { tool: t.clone(), depth, side: Side::Outside, direction: Direction::Climb, ramp_angle_deg: cam.rules.ramp_angle, tabs: cam.rules.tabs, tab_shape: TabShape::Flat, tab_avoid_corners: true, tab_length: cam.rules.tab_length, tab_thickness: tab_t, ..ProfileParams::default() };
            match ops::profile(&outline, &params) {
                Ok(mut o) => {
                    o.name = name.clone();
                    summaries.push(OpSummary { name, kind: "profile".into(), tool: profile_n, tool_name: t.library_name.clone().unwrap_or_default(), diameter: t.diameter, depth, passes: o.passes.len(), cut_length: o.cut_length(), parts: placed.iter().map(|p| p.g.name.clone()).collect(), warnings: [vec![format!("{} tabs per part, {} x {} mm", cam.rules.tabs, fmt_mm(cam.rules.tab_length), fmt_mm(tab_t))], o.warnings.clone()].concat(), key: profile_key.clone(), auto_tool: Some(profile_num), overridden: profile_over, rest: false });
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
    for key in cam.tool_overrides.keys().filter(|k| !seen_keys.contains(*k)) {
        out.warnings.push(format!("Tool override {key} matches no cut in this job any more, so it is ignored"));
    }
    out
}
