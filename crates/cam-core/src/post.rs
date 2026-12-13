//! Post processors: how the program is written for a controller. The G-code writer itself is
//! chipcam-engine's (`setup::Syntax` says how each dialect spells things); this module names the
//! built-in posts, reads custom ones from a small JSON file, and applies the job's post options
//! (`machine` in the .cam.json) on top.

use crate::project::Machine;
use chipcam_engine::setup::{Comment, Coolant, Dust, Dialect, Dwell, Pause, Post, Syntax, ToolChange, Units};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The post a job uses when its .cam.json names none.
pub const DEFAULT: &str = "masso";
/// File name ending of a custom post: `<id>.post.json`.
pub const CUSTOM_SUFFIX: &str = ".post.json";

/// One post: its dialect, spelling and the machine habits that go with it.
#[derive(Clone, Debug)]
pub struct PostDef {
    pub id: String,
    /// Shown in the picker.
    pub name: String,
    /// In the exported file's name: `<design> Sheet 1 (12mm) <label>.<ext>`.
    pub label: String,
    pub dialect: Dialect,
    pub syntax: Syntax,
    pub tool_change: ToolChange,
    pub units: Units,
    /// Write arcs as G2/G3 (else short line segments).
    pub arcs: bool,
    /// Run on a real machine by the author. Only Masso so far.
    pub tested: bool,
    /// Read from a file the user edits.
    pub custom: bool,
    /// The dust collector's default codes, and why the controller can't do it (then they are only commented).
    pub dust_default: (String, String),
    pub dust_note: Option<String>,
    /// A line for the picker.
    pub note: String,
}

/// What the web UI shows about a post.
#[derive(Clone, Debug, Serialize)]
pub struct PostInfo {
    pub id: String,
    pub name: String,
    pub extension: String,
    pub tested: bool,
    pub custom: bool,
    pub atc: bool,
    pub manual_tool_change: bool,
    pub line_numbers: bool,
    pub dust: bool,
    pub note: String,
}

impl PostDef {
    pub fn info(&self) -> PostInfo {
        PostInfo {
            id: self.id.clone(),
            name: self.name.clone(),
            extension: self.syntax.extension.to_string(),
            tested: self.tested,
            custom: self.custom,
            atc: self.syntax.atc,
            manual_tool_change: self.tool_change == ToolChange::Pause,
            line_numbers: self.syntax.line_numbers,
            dust: self.dust_note.is_none(),
            note: self.note.clone(),
        }
    }
    /// The ending of the exported files, without the dot.
    pub fn extension(&self) -> &str {
        self.syntax.extension
    }
}

const BUILTIN: [&str; 5] = ["masso", "linuxcnc", "mach", "grbl", "fanuc"];

fn def(id: &str, name: &str, label: &str, dialect: Dialect, tool_change: ToolChange, tested: bool, note: &str) -> PostDef {
    PostDef {
        id: id.into(),
        name: name.into(),
        label: label.into(),
        dialect,
        syntax: dialect.syntax(),
        tool_change,
        units: Units::Mm,
        arcs: true,
        tested,
        custom: false,
        dust_default: ("M64 P1".into(), "M65 P1".into()),
        dust_note: None,
        note: note.into(),
    }
}

/// A built-in post by id (or a common spelling of it).
pub fn builtin(id: &str) -> Option<PostDef> {
    let id = id.trim().to_ascii_lowercase().replace([' ', '_', '-'], "");
    Some(match id.as_str() {
        "masso" | "massog3" => def("masso", "Masso", "Masso", Dialect::Masso, ToolChange::M6, true, "Masso G3 with the 16-tool changer: T# M6, G28 homing. The only post run on a real machine."),
        "linuxcnc" | "emc2" => def("linuxcnc", "LinuxCNC", "LinuxCNC", Dialect::LinuxCnc, ToolChange::M6, false, "LinuxCNC: T# M6 then G43 H#, M2 at the end, .ngc files."),
        "mach" | "mach3" | "mach4" | "mach34" | "mach3mach4" => def("mach", "Mach3 / Mach4", "Mach", Dialect::Mach, ToolChange::M6, false, "Mach3 and Mach4 (and UCCNC): T# M6 then G43 H#, .tap files."),
        "grbl" | "grblhal" | "fluidnc" => {
            let mut d = def("grbl", "GRBL", "GRBL", Dialect::Grbl, ToolChange::Pause, false, "GRBL, grblHAL and FluidNC: no tool changer, so the program stops (M0) at each tool change with a comment.");
            d.dust_note = Some("GRBL has no output codes besides coolant: switch it on by hand".into());
            d
        }
        "fanuc" | "genericfanuc" | "generic" => {
            let mut d = def("fanuc", "Generic Fanuc-style", "Fanuc", Dialect::Fanuc, ToolChange::M6, false, "Fanuc-style: % and an O number, numbered lines, G28 parking, M30. For controllers that read Fanuc G-code.");
            d.dust_default = ("M64 P1".into(), "M65 P1".into());
            d
        }
        _ => return None,
    })
}

/// Where custom posts are looked for, besides the design's own folder: ChipCAM's data folder, `posts`.
pub fn posts_dir() -> PathBuf {
    crate::tool_library::data_dir().join("posts")
}

fn custom_dirs(design_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = design_dir.map(|d| vec![d.to_path_buf()]).unwrap_or_default();
    v.push(posts_dir());
    v
}

/// Resolves a post: a built-in id, a path to a post file, or the name of a `<name>.post.json` in the
/// design's folder or ChipCAM's `posts` folder.
pub fn resolve(id: &str, design_dir: Option<&Path>) -> Result<PostDef, String> {
    if let Some(d) = builtin(id) {
        return Ok(d);
    }
    let name = id.trim();
    let as_path = Path::new(name);
    let file = if name.ends_with(".json") || name.contains('/') || name.contains('\\') {
        let p = if as_path.is_absolute() { as_path.to_path_buf() } else { design_dir.map(|d| d.join(as_path)).unwrap_or_else(|| as_path.to_path_buf()) };
        p.is_file().then_some(p)
    } else {
        custom_dirs(design_dir).into_iter().map(|d| d.join(format!("{name}{CUSTOM_SUFFIX}"))).find(|p| p.is_file())
    };
    let file = file.ok_or_else(|| format!("post \"{name}\" is not a built-in post ({}) and no {name}{CUSTOM_SUFFIX} was found", BUILTIN.join(", ")))?;
    let stem = file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let stem = stem.strip_suffix(CUSTOM_SUFFIX).or_else(|| stem.strip_suffix(".json")).unwrap_or(&stem).to_string();
    let text = std::fs::read_to_string(&file).map_err(|e| format!("couldn't read {}: {e}", file.display()))?;
    parse_custom(&stem, &text).map_err(|e| format!("{}: {e}", file.display()))
}

/// Every post to offer: the built-ins, then each `*.post.json` found.
pub fn list(design_dir: Option<&Path>) -> Vec<PostInfo> {
    let mut out: Vec<PostInfo> = BUILTIN.iter().filter_map(|id| builtin(id)).map(|d| d.info()).collect();
    let mut seen: HashSet<String> = out.iter().map(|p| p.id.clone()).collect();
    for dir in custom_dirs(design_dir) {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        let mut names: Vec<String> = rd.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.ends_with(CUSTOM_SUFFIX)).collect();
        names.sort();
        for n in names {
            let id = n.trim_end_matches(CUSTOM_SUFFIX).to_string();
            if seen.contains(&id) {
                continue;
            }
            if let Ok(d) = resolve(&id, design_dir) {
                seen.insert(id);
                out.push(d.info());
            }
        }
    }
    out
}

/// A custom post file: a built-in post (`base`) with some of its spellings changed. Every key is optional.
/// See docs/post-processors.md.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CustomPost {
    /// Shown in the picker.
    pub name: Option<String>,
    /// `masso`, `linuxcnc`, `mach`, `grbl`, `fanuc` or `marlin`. Default `grbl`.
    pub base: Option<String>,
    /// File ending without the dot: `nc`, `ngc`, `tap`, `gcode`.
    pub extension: Option<String>,
    /// `paren` or `semicolon`.
    pub comment: Option<String>,
    /// How a stop shows its message: `msg_m0` ((MSG, text) then M0) or `m117_m0`.
    pub pause: Option<String>,
    /// `p_seconds` (G4 P2.5), `p_millis` (G4 P2500) or `s_seconds` (G4 S2.5).
    pub dwell: Option<String>,
    pub line_numbers: Option<bool>,
    /// A % line first and last.
    pub percent: Option<bool>,
    /// An O number after the first %, Fanuc style.
    pub program_number: Option<u32>,
    /// The last line: `M30`, `M2` or `none`.
    pub end: Option<String>,
    /// `m6` (T# M6) or `pause` (stop for a hand change).
    pub tool_change: Option<String>,
    /// G43 H# after a tool change.
    pub tool_offset: Option<bool>,
    /// One command per line (G21 and G90 on lines of their own).
    pub one_code_per_line: Option<bool>,
    /// Decimal places of coordinates, 1 to 6.
    pub decimals: Option<usize>,
    /// `ij` (centre offsets, I J), `r` (radius) or `lines` (no arcs).
    pub arcs: Option<String>,
    /// `mm` or `inch`.
    pub units: Option<String>,
    /// `S18000 M3` rather than `M3 S18000`.
    pub spindle_speed_first: Option<bool>,
    /// End at the machine's home with G91 G28.
    pub park_g28: Option<bool>,
    /// A line of codes after the units, like `G54 G40 G49 G80 G94`.
    pub safety_line: Option<String>,
    /// The dust collector's codes, like `M64 P1`.
    pub dust_on: Option<String>,
    pub dust_off: Option<String>,
    /// `false`: the controller can't switch a dust collector; the program only comments it.
    pub dust_supported: Option<bool>,
}

fn intern(s: &str) -> &'static str {
    static SET: OnceLock<Mutex<HashSet<&'static str>>> = OnceLock::new();
    let mut set = SET.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&x) = set.get(s) {
        return x;
    }
    let x: &'static str = Box::leak(s.to_string().into_boxed_str());
    set.insert(x);
    x
}

/// Codes allowed in a safety line or dust code: letters, digits, spaces, `.` and `-`.
pub fn clean_code(s: &str, what: &str) -> Result<String, String> {
    let t = s.split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_uppercase();
    if t.len() > 40 || !t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '.' | '-')) {
        return Err(format!("{what} \"{s}\" can only hold letters, digits, spaces, . and - (40 characters at most)"));
    }
    Ok(t)
}

pub fn parse_custom(id: &str, text: &str) -> Result<PostDef, String> {
    let c: CustomPost = serde_json::from_str(text).map_err(|e| format!("not a post file: {e}"))?;
    let base_id = c.base.clone().unwrap_or_else(|| "grbl".into());
    let mut d = if base_id.trim().eq_ignore_ascii_case("marlin") {
        let mut d = def("marlin", "Marlin", "Marlin", Dialect::Marlin, ToolChange::Pause, false, "");
        d.dust_note = Some("Marlin has no dust collector code".into());
        d
    } else {
        builtin(&base_id).ok_or_else(|| format!("base \"{base_id}\" is not masso, linuxcnc, mach, grbl, fanuc or marlin"))?
    };
    let one_of = |v: &Option<String>, key: &str, ok: &[&str]| -> Result<Option<String>, String> {
        match v {
            Some(x) if ok.contains(&x.as_str()) => Ok(Some(x.clone())),
            Some(x) => Err(format!("{key}: \"{x}\" is not one of {}", ok.join(", "))),
            None => Ok(None),
        }
    };
    d.id = id.to_string();
    d.custom = true;
    d.tested = false;
    d.name = c.name.clone().unwrap_or_else(|| id.to_string());
    d.label = d.name.chars().filter(|ch| ch.is_ascii_alphanumeric() || *ch == ' ' || *ch == '-').collect::<String>().trim().to_string();
    if d.label.is_empty() {
        d.label = id.to_string();
    }
    d.note = format!("Custom post from {id}{CUSTOM_SUFFIX} (based on {base_id}).");
    let s = &mut d.syntax;
    if let Some(x) = &c.extension {
        if x.is_empty() || x.len() > 8 || !x.chars().all(|ch| ch.is_ascii_alphanumeric()) {
            return Err("extension: letters and digits only, 8 at most (nc, ngc, tap, gcode)".into());
        }
        s.extension = intern(&x.to_ascii_lowercase());
    }
    match one_of(&c.comment, "comment", &["paren", "semicolon"])?.as_deref() {
        Some("paren") => s.comment = Comment::Paren,
        Some("semicolon") => s.comment = Comment::Semicolon,
        _ => {}
    }
    match one_of(&c.pause, "pause", &["msg_m0", "m117_m0"])?.as_deref() {
        Some("msg_m0") => s.pause = Pause::MsgM0,
        Some("m117_m0") => s.pause = Pause::M117M0,
        _ => {}
    }
    match one_of(&c.dwell, "dwell", &["p_seconds", "p_millis", "s_seconds"])?.as_deref() {
        Some("p_seconds") => s.dwell = Dwell::PSeconds,
        Some("p_millis") => s.dwell = Dwell::PMillis,
        Some("s_seconds") => s.dwell = Dwell::SSeconds,
        _ => {}
    }
    if let Some(v) = c.line_numbers {
        s.line_numbers = v;
    }
    if let Some(v) = c.percent {
        s.percent = v;
    }
    if let Some(v) = c.program_number {
        if v == 0 || v > 9999 {
            return Err("program_number: 1 to 9999".into());
        }
        s.program_number = Some(v);
    }
    match one_of(&c.end, "end", &["M30", "M2", "none"])?.as_deref() {
        Some("M30") => s.end = Some("M30"),
        Some("M2") => s.end = Some("M2"),
        Some("none") => s.end = None,
        _ => {}
    }
    if let Some(v) = c.tool_offset {
        s.tool_offset = v;
    }
    if let Some(v) = c.one_code_per_line {
        s.one_code_per_line = v;
    }
    if let Some(v) = c.decimals {
        if !(1..=6).contains(&v) {
            return Err("decimals: 1 to 6".into());
        }
        s.places = v;
    }
    if let Some(v) = c.spindle_speed_first {
        s.speed_first = v;
    }
    if let Some(v) = c.park_g28 {
        s.park_g28 = v;
    }
    if let Some(v) = &c.safety_line {
        s.safety_line = if v.trim().is_empty() { None } else { Some(intern(&clean_code(v, "safety_line")?)) };
    }
    match one_of(&c.arcs, "arcs", &["ij", "r", "lines"])?.as_deref() {
        Some("ij") => {
            d.arcs = true;
            d.syntax.arc_radius = false;
        }
        Some("r") => {
            d.arcs = true;
            d.syntax.arc_radius = true;
        }
        Some("lines") => d.arcs = false,
        _ => {}
    }
    match one_of(&c.units, "units", &["mm", "inch"])?.as_deref() {
        Some("mm") => d.units = Units::Mm,
        Some("inch") => d.units = Units::Inch,
        _ => {}
    }
    match one_of(&c.tool_change, "tool_change", &["m6", "pause"])?.as_deref() {
        Some("m6") => {
            if !d.syntax.m6 {
                return Err("tool_change: the base post has no M6; pick another base".into());
            }
            d.tool_change = ToolChange::M6;
        }
        Some("pause") => d.tool_change = ToolChange::Pause,
        _ => {}
    }
    if let Some(v) = &c.dust_on {
        d.dust_default.0 = clean_code(v, "dust_on")?;
    }
    if let Some(v) = &c.dust_off {
        d.dust_default.1 = clean_code(v, "dust_off")?;
    }
    match c.dust_supported {
        Some(true) => d.dust_note = None,
        Some(false) => d.dust_note = Some("this post has no dust collector code: switch it on by hand".into()),
        None => {}
    }
    // The ATC base keeps its habits (G28 homing, the next tool preloaded) unless it is turned off by choosing another base.
    Ok(d)
}

/// Writes the job's options into the engine's `Post` and returns what a controller can't do, as
/// warnings for the user.
pub fn apply(def: &PostDef, m: &Machine, post: &mut Post) -> Vec<String> {
    let mut warn = vec![];
    post.syntax = def.syntax;
    post.tool_change = def.tool_change;
    post.units = def.units;
    post.arcs = def.arcs;
    if let Some(ln) = m.line_numbers {
        post.syntax.line_numbers = ln;
    }
    post.coolant = m.coolant;
    post.comments = m.comments;
    if m.park {
        post.park = Some([m.park_x, m.park_y]);
    }
    if m.pause_after_tool_change {
        if def.tool_change == ToolChange::Pause {
            warn.push(format!("Pause after tool change: {} already stops at every tool change", def.name));
        } else {
            post.pause_after_change = true;
        }
    }
    if m.dust {
        let code = |custom: &str, default: &str, what: &str, warn: &mut Vec<String>| match clean_code(custom, what) {
            Ok(c) if !c.is_empty() => c,
            Ok(_) => default.to_string(),
            Err(e) => {
                warn.push(format!("{e}: using {default}"));
                default.to_string()
            }
        };
        let on = code(&m.dust_on, &def.dust_default.0, "dust on code", &mut warn);
        let off = code(&m.dust_off, &def.dust_default.1, "dust off code", &mut warn);
        if let Some(why) = &def.dust_note {
            warn.push(format!("Dust collector: {} can't do it ({why}); the program only has it as a comment", def.name));
        }
        post.dust = Some(Dust { on, off, note: def.dust_note.clone() });
    }
    if m.coolant != Coolant::Off && post.syntax.one_code_per_line && post.syntax.end.is_none() {
        // Marlin-style controllers have no M7/M8/M9.
        warn.push(format!("Coolant: {} has no M7/M8/M9; check the output", def.name));
    }
    warn
}

/// Today's date in UTC, `2026-12-13`.
pub fn today() -> String {
    civil(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0))
}

/// The date of a Unix time, `YYYY-MM-DD`.
pub fn civil(secs: i64) -> String {
    let z = secs.div_euclid(86400) + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_civil() {
        assert_eq!(civil(0), "1970-01-01");
        assert_eq!(civil(1_700_000_000), "2023-11-14");
        assert_eq!(civil(1_709_164_800), "2024-02-29");
        assert_eq!(today().len(), 10);
    }

    #[test]
    fn built_ins_resolve_by_common_spellings() {
        for (spelling, id) in [("Masso", "masso"), ("LinuxCNC", "linuxcnc"), ("Mach3", "mach"), ("mach4", "mach"), ("GRBL", "grbl"), ("generic Fanuc", "fanuc"), ("grbl", "grbl")] {
            assert_eq!(resolve(spelling, None).unwrap().id, id, "{spelling}");
        }
        assert!(resolve("nope", None).is_err());
        assert!(builtin("masso").unwrap().tested);
        assert!(["linuxcnc", "mach", "grbl", "fanuc"].iter().all(|i| !builtin(i).unwrap().tested));
    }

    #[test]
    fn a_custom_post_changes_only_what_it_names() {
        let d = parse_custom("shop", r#"{"name": "Shop Mach", "base": "mach", "extension": "TAP", "decimals": 3, "arcs": "r", "line_numbers": true, "safety_line": "g54 g40 g49", "dust_on": "m64 p2"}"#).unwrap();
        assert_eq!(d.name, "Shop Mach");
        assert_eq!(d.extension(), "tap");
        assert_eq!(d.syntax.places, 3);
        assert!(d.syntax.arc_radius && d.syntax.line_numbers);
        assert_eq!(d.syntax.safety_line, Some("G54 G40 G49"));
        assert_eq!(d.dust_default.0, "M64 P2");
        assert!(d.custom && !d.tested);
        assert_eq!(d.tool_change, ToolChange::M6);
    }

    #[test]
    fn a_custom_post_with_a_typo_or_a_bad_value_is_refused() {
        assert!(parse_custom("x", r#"{"extention": "nc"}"#).is_err());
        assert!(parse_custom("x", r#"{"comment": "braces"}"#).is_err());
        assert!(parse_custom("x", r#"{"safety_line": "G54 (hello)"}"#).is_err());
        assert!(parse_custom("x", r#"{"base": "marlin", "tool_change": "m6"}"#).is_err());
        assert!(parse_custom("x", r#"{"decimals": 9}"#).is_err());
    }
}
