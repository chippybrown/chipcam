//! ChipCAM: a local web app (http://127.0.0.1:7842) over chipcam-core, plus headless
//! subcommands. One self-contained binary: the web UI and Three.js are compiled in.
//!
//!   chipcam [design.sc] [--port 7842] [--cli PATH] [--tools chipcam-tools.json] [--web DIR] [--no-open]
//!   chipcam --watch [--handoff DIR]   (also load whatever SolidCraft's "ChipCAM" button hands over)
//!   chipcam export <design.sc> [--out DIR] [--cli PATH] [--tools FILE] [--post NAME|FILE] [--compact]
//!   chipcam capture <design.sc> <fixture.json>      (save the import for offline tests)

use chipcam_core::import::{self, ImportedDesign};
use chipcam_core::parts::{self, AutoNest, PartGeom};
use chipcam_core::project::{self, CamFile, Placement};
use chipcam_core::tool_library::{self, ToolEdit};
use chipcam_core::tool_library_io;
use chipcam_core::post;
use chipcam_core::relief_job::{self, ReliefJob, ReliefModel, ReliefSolve};
use chipcam_core::toolpaths::{self, Solve, SolveOptions};
use chipcam_engine::library::Library;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const VERSION: &str = env!("CARGO_PKG_VERSION");

struct Asset {
    path: &'static str,
    mime: &'static str,
    body: &'static [u8],
}

macro_rules! asset {
    ($p:literal, $m:literal) => {
        Asset { path: $p, mime: $m, body: include_bytes!(concat!("../../../web", $p)) }
    };
}

const ASSETS: &[Asset] = &[
    asset!("/index.html", "text/html; charset=utf-8"),
    asset!("/style.css", "text/css; charset=utf-8"),
    asset!("/chip-theme.css", "text/css; charset=utf-8"),
    asset!("/app.js", "text/javascript; charset=utf-8"),
    asset!("/icons.js", "text/javascript; charset=utf-8"),
    asset!("/sim.js", "text/javascript; charset=utf-8"),
    asset!("/favicon.svg", "image/svg+xml"),
    asset!("/favicon-32.png", "image/png"),
    asset!("/chip-logo.png", "image/png"),
    asset!("/vendor/three/three.module.min.js", "text/javascript; charset=utf-8"),
    asset!("/vendor/three/addons/controls/OrbitControls.js", "text/javascript; charset=utf-8"),
];

#[derive(Default)]
struct App {
    design: Option<PathBuf>,
    cli: Option<PathBuf>,
    tools_path: Option<PathBuf>,
    /// --tools FILE, if given: always read first.
    tools_arg: Option<PathBuf>,
    /// Where the library came from: "file", "starter" (no library found) or "none".
    lib_source: String,
    lib: Option<Library>,
    /// The library file as JSON, for the Tool Library manager, and when it was read.
    lib_raw: Option<Value>,
    lib_mtime: Option<std::time::SystemTime>,
    imported: Option<ImportedDesign>,
    parts: Vec<PartGeom>,
    auto: AutoNest,
    skipped: Vec<(String, String)>,
    cam: CamFile,
    solve: Solve,
    log: Vec<String>,
    /// Bumped every time a different design is loaded, so an open browser tab knows to reload.
    rev: u64,
    relief_job: ReliefJob,
    relief_model: Option<ReliefModel>,
    relief_solve: Option<ReliefSolve>,
    /// Last time a browser asked for state: tells the watcher whether a tab is already open.
    last_ui: Option<Instant>,
    notice: Option<String>,
}

fn settings(cam: &CamFile) -> sheet_settings::Settings {
    sheet_settings::of(cam)
}

/// ChipCAM nesting settings from the .cam.json sheet size (kept in a module to keep imports tidy).
mod sheet_settings {
    pub use chipcam_core::parts::Settings;
    pub fn of(cam: &chipcam_core::CamFile) -> Settings {
        let mut s = Settings::default();
        s.sheet.width = cam.sheet.width;
        s.sheet.length = cam.sheet.length;
        s.sheet.margin = cam.sheet.margin;
        s.sheet.spacing = cam.sheet.spacing;
        s
    }
}

impl App {
    fn note(&mut self, s: impl Into<String>) {
        let s = s.into();
        eprintln!("[chipcam] {s}");
        self.log.push(s);
        if self.log.len() > 200 {
            self.log.remove(0);
        }
    }

    /// Picks up the library file again when something else (another program) changed it.
    fn refresh_library(&mut self) {
        let Some(p) = self.tools_path.clone() else { return };
        let m = std::fs::metadata(&p).and_then(|m| m.modified()).ok();
        if m.is_none() || m == self.lib_mtime {
            return;
        }
        if let Ok(text) = std::fs::read_to_string(&p) {
            if let Ok(l) = Library::parse(&text) {
                self.note(format!("tool library changed on disk: re-read {}", p.display()));
                self.lib_raw = serde_json::from_str(&text).ok();
                self.lib = Some(l);
                self.lib_mtime = m;
                self.recompute();
            }
        }
    }

    /// The Tool Library manager's Save: edits written into chipcam-tools.json (backed up once),
    /// read back, and the toolpaths worked out again.
    fn save_tools(&mut self, edits: &[ToolEdit]) -> Result<(), String> {
        let path = tool_library::library_path(self.tools_path.as_deref()).ok_or("no folder for the tool library")?;
        // On the starter library, the first save starts chipcam-tools.json from it.
        let text = if path.is_file() { std::fs::read_to_string(&path).map_err(|e| format!("couldn't read {}: {e}", path.display()))? } else if self.lib_source == "starter" { tool_library_io::STARTER.to_string() } else { String::new() };
        let mut cam = self.cam.clone();
        let new = tool_library::apply(&text, edits, &mut cam)?;
        let backup = tool_library::write(&path, &new)?;
        if let Some(b) = backup {
            self.note(format!("backed up the tool library to {}", b.display()));
        }
        self.lib = Some(Library::parse(&new)?);
        self.lib_raw = serde_json::from_str(&new).ok();
        self.lib_mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        self.tools_path = Some(path.clone());
        self.lib_source = "file".into();
        self.cam = cam;
        let nums: Vec<String> = edits.iter().map(|e| format!("T{}{}", e.number, if e.remove { " (removed)" } else { "" })).collect();
        self.note(format!("saved {} to {}", nums.join(", "), path.display()));
        self.recompute();
        Ok(())
    }

    fn design_name(&self) -> String {
        self.design.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "design".into())
    }

    fn library_view(&self) -> Value {
        let mut v = tool_library::view(self.lib_raw.as_ref(), self.lib.as_ref(), &self.cam, tool_library::library_path(self.tools_path.as_deref()).as_deref());
        v["source"] = json!(if self.lib_source.is_empty() { "none" } else { self.lib_source.as_str() });
        v["count"] = json!(self.lib_raw.as_ref().map(tool_library_io::count_tools).unwrap_or(0));
        v
    }

    fn load_library(&mut self) {
        let own = tool_library::own_library_path();
        let mut candidates: Vec<PathBuf> = vec![];
        if let Some(p) = &self.tools_arg {
            candidates.push(p.clone());
        }
        if let Ok(p) = std::env::var("CHIPCAM_TOOLS").or_else(|_| std::env::var("CAM_STUDIO_TOOLS")) {
            candidates.push(PathBuf::from(p));
        }
        candidates.push(own.clone());
        if let Some(d) = &self.design {
            candidates.push(d.with_file_name("chipcam-tools.json"));
        }
        for c in candidates {
            let Ok(text) = std::fs::read_to_string(&c) else { continue };
            match Library::parse(&text) {
                Ok(l) => {
                    let used = c.clone();
                    self.note(format!("tool library: {}", used.display()));
                    self.lib_raw = serde_json::from_str(&text).ok();
                    self.lib_mtime = std::fs::metadata(&used).and_then(|m| m.modified()).ok();
                    self.tools_path = Some(used);
                    self.lib = Some(l);
                    self.lib_source = "file".into();
                    return;
                }
                Err(e) => self.note(format!("tool library {} unreadable: {e}", c.display())),
            }
        }
        // Nothing found: the built-in starter library (generic inch and mm bits).
        let text = tool_library_io::STARTER;
        self.lib = Library::parse(text).ok();
        self.lib_raw = serde_json::from_str(text).ok();
        self.tools_path = None;
        self.lib_mtime = None;
        self.lib_source = "starter".into();
        self.note("no tool library found: using the built-in starter library (Import tool library in the Tool Library manager to use your own)");
    }

    /// The library text as it is now: the file, or the starter library.
    fn library_text(&self) -> String {
        match &self.tools_path {
            Some(p) if p.is_file() => std::fs::read_to_string(p).unwrap_or_default(),
            _ if self.lib_source == "starter" => tool_library_io::STARTER.to_string(),
            _ => self.lib_raw.as_ref().map(|v| serde_json::to_string_pretty(v).unwrap_or_default()).unwrap_or_default(),
        }
    }

    /// Writes a new library text to ChipCAM's library file (the starter library is saved as a new
    /// chipcam-tools.json), keeps a timestamped copy of what was there, and reloads.
    fn write_library(&mut self, text: &str) -> Result<PathBuf, String> {
        let path = match &self.tools_path {
            Some(p) => p.clone(),
            None => tool_library::own_library_path(),
        };
        if path.is_file() {
            let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
            let bak = PathBuf::from(format!("{}.before-import-{stamp}", path.display()));
            std::fs::copy(&path, &bak).map_err(|e| format!("couldn't back up {}: {e}", path.display()))?;
            self.note(format!("backed up the tool library to {}", bak.display()));
        }
        tool_library::write(&path, text)?;
        self.lib = Some(Library::parse(text)?);
        self.lib_raw = serde_json::from_str(text).ok();
        self.lib_mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        self.tools_path = Some(path.clone());
        self.lib_source = "file".into();
        self.recompute();
        Ok(path)
    }

    fn import(&mut self, path: &Path) -> Result<(), String> {
        self.import_from(path, path)
    }

    /// Reads the geometry from `source`, but treats the design as `design`: its name, its folder
    /// and its <design>.cam.json. the ChipCAM plugin hands over a copy of the current design
    /// (unsaved changes included) as `source`, with the design's own file as `design`.
    fn import_from(&mut self, source: &Path, design: &Path) -> Result<(), String> {
        let path = plain_path(std::fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf()));
        let design = plain_path(std::fs::canonicalize(design).unwrap_or_else(|_| design.to_path_buf()));
        let cli = import::find_cli(self.cli.as_deref()).ok_or("solidcraft-cli not found: pass --cli PATH, set SOLIDCRAFT_CLI or put it on PATH (run chipcam paths to see where ChipCAM looks)")?;
        if path != design {
            self.note(format!("importing {} (read-only) with {}", path.display(), cli.display()));
        }
        let t0 = std::time::Instant::now();
        let d = import::import_sc(&cli, &path)?;
        self.cli = Some(cli);
        self.design = Some(design);
        self.rev += 1;
        if self.lib.is_none() {
            self.load_library();
        }
        self.set_design(d);
        self.note(format!("imported {} parts in {:.1} s", self.parts.len(), t0.elapsed().as_secs_f64()));
        Ok(())
    }

    fn set_design(&mut self, d: ImportedDesign) {
        let saved = self.design.as_ref().and_then(|p| project::load(&project::cam_path(p)));
        let base = saved.clone().unwrap_or_default();
        let (parts, auto, skipped) = parts::build(&d, &settings(&base), base.rules.max_panel_thickness);
        let (cam, notes) = project::merge(saved, &auto, &parts, &self.design_name());
        for n in notes {
            self.note(n);
        }
        for (n, why) in &skipped {
            self.note(format!("left out {n}: {why}"));
        }
        self.parts = parts;
        self.auto = auto;
        self.skipped = skipped;
        self.cam = cam;
        self.imported = Some(d);
        self.recompute();
    }

    fn recompute(&mut self) {
        let t0 = std::time::Instant::now();
        let (def, why) = self.post_def();
        self.solve = toolpaths::solve_with(&self.parts, &self.cam, self.lib.as_ref(), &self.design_name(), &SolveOptions { post: def, date: post::today() });
        if let Some(w) = why {
            self.solve.warnings.insert(0, w);
        }
        let ms = t0.elapsed().as_millis();
        self.note(format!("toolpaths for {} sheets in {ms} ms", self.solve.sheets.len()));
        if let Some(p) = &self.design {
            let cp = project::cam_path(p);
            if let Err(e) = project::save(&cp, &self.cam) {
                self.note(e);
            }
        }
    }

    /// The post the job names (a built-in one, or a custom post file beside the design or in ChipCAM's
    /// posts folder), or Masso with a warning when it can't be found or read.
    fn post_def(&self) -> (post::PostDef, Option<String>) {
        let dir = self.design.as_ref().and_then(|p| p.parent().map(Path::to_path_buf));
        match post::resolve(&self.cam.machine.post, dir.as_deref()) {
            Ok(d) => (d, None),
            Err(e) => (post::builtin(post::DEFAULT).expect("the default post exists"), Some(format!("{e}: using Masso"))),
        }
    }

    fn export(&mut self, dir: Option<&Path>) -> Result<Vec<String>, String> {
        let base = dir.map(Path::to_path_buf).or_else(|| self.design.as_ref().and_then(|p| p.parent().map(Path::to_path_buf))).ok_or("no design")?;
        let mut out = vec![];
        for s in &self.solve.sheets {
            if s.gcode.is_empty() {
                continue;
            }
            let p = base.join(&s.file_name);
            std::fs::write(&p, &s.gcode).map_err(|e| format!("{}: {e}", p.display()))?;
            out.push(p.display().to_string());
        }
        for p in &out {
            self.note(format!("wrote {p}"));
        }
        Ok(out)
    }

    fn state(&self) -> Value {
        let parts: Vec<Value> = self
            .parts
            .iter()
            .map(|g| {
                let mut v = serde_json::to_value(g).unwrap_or(Value::Null);
                v["placement"] = serde_json::to_value(self.cam.parts.get(&g.name).cloned().unwrap_or_default()).unwrap_or(Value::Null);
                v
            })
            .collect();
        json!({
            "app": {"name": "ChipCAM", "version": VERSION},
            "design": self.design.as_ref().map(|p| p.display().to_string()),
            "design_name": self.design_name(),
            "cam_file": self.design.as_ref().map(|p| project::cam_path(p).display().to_string()),
            "cli": self.cli.as_ref().map(|p| p.display().to_string()),
            "tools_file": self.tools_path.as_ref().map(|p| p.display().to_string()),
            "sheet": self.cam.sheet,
            "sheet_defs": self.cam.sheets,
            "rules": self.cam.rules,
            "machine": self.cam.machine,
            "post": self.post_def().0.info(),
            "posts": post::list(self.design.as_ref().and_then(|p| p.parent()).map(Path::to_path_buf).as_deref()),
            "posts_dir": post::posts_dir().display().to_string(),
            "feeds": self.cam.feeds,
            "parts": parts,
            "skipped": self.skipped,
            "solve": self.solve,
            "log": self.log,
            "library": self.library_view(),
            "rev": self.rev,
            "notice": self.notice,
            "relief": self.relief_state(),
        })
    }

    fn relief_state(&self) -> Value {
        json!({
            "job": self.relief_job,
            "name": self.relief_model.as_ref().map(|m| m.name.clone()),
            "loaded": self.relief_model.is_some(),
            "result": self.relief_solve.as_ref().map(|s| &s.result),
            "warnings": self.relief_solve.as_ref().map(|s| s.warnings.clone()).unwrap_or_default(),
        })
    }

    fn relief_solve_now(&mut self) -> Result<(), String> {
        let model = self.relief_model.as_ref().ok_or("load a relief mesh, 3MF or heightmap first")?;
        let solve = relief_job::solve_relief(&self.relief_job, model)?;
        self.note(format!(
            "relief {}: {} ops, {}, {} G-code lines",
            model.name,
            solve.result.ops.len(),
            solve.result.estimate,
            solve.result.gcode_lines
        ));
        self.relief_solve = Some(solve);
        self.rev += 1;
        Ok(())
    }
}

/// Windows canonicalize() gives \\?\C:\... paths; show and store the plain spelling.
fn plain_path(p: PathBuf) -> PathBuf {
    let t = p.to_string_lossy();
    match t.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => p,
    }
}

/// Where "ChipCAM" in SolidCraft leaves its request: the handoff folder inside ChipCAM's data folder.
fn default_handoff_dir() -> PathBuf {
    chipcam_core::platform::handoff_dir()
}

const REQUEST_FILE: &str = "chipcam.json";

fn open_browser(url: &str) {
    let _ = if cfg!(windows) {
        std::process::Command::new("cmd").args(["/C", "start", "", url]).spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
}

/// One look at the handoff folder. A request file is consumed (deleted) before the design is
/// loaded, so a failure can never loop. Returns true when a design was loaded.
fn poll_handoff(app: &mut App, dir: &Path) -> bool {
    let file = dir.join(REQUEST_FILE);
    let Ok(meta) = std::fs::metadata(&file) else { return false };
    let text = std::fs::read_to_string(&file).unwrap_or_default();
    let req: Option<Value> = serde_json::from_str(&text).ok();
    let fresh = meta.modified().ok().and_then(|m| m.elapsed().ok()).map(|e| e < Duration::from_secs(3)).unwrap_or(false);
    if req.is_none() && fresh {
        return false; // still being written
    }
    let _ = std::fs::remove_file(&file);
    let Some(design) = req.as_ref().and_then(|r| r.get("design")).and_then(Value::as_str) else {
        app.note("handoff request ignored: no design path in it");
        return false;
    };
    let path = PathBuf::from(design);
    let unsaved = req.as_ref().and_then(|r| r.get("unsaved")).and_then(Value::as_bool).unwrap_or(false);
    // ChipCAM plugin: "snapshot" names a copy of the current design in the handoff folder.
    let snapshot = req
        .as_ref()
        .and_then(|r| r.get("snapshot"))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(|s| if Path::new(s).is_absolute() { PathBuf::from(s) } else { dir.join(s) })
        .filter(|p| p.is_file());
    app.note(format!("handoff from SolidCraft: {design}"));
    let result = match &snapshot {
        Some(snap) => {
            // Never saved: the copy stands in for the design itself.
            let identity = if design.is_empty() { snap.clone() } else { path.clone() };
            app.import_from(snap, &identity)
        }
        None => {
            if !path.is_file() {
                app.note(format!("handoff: {design} is not a file on this computer"));
                app.notice = Some(format!("SolidCraft sent {design}, but that file wasn't found"));
                app.rev += 1;
                return false;
            }
            app.import(&path)
        }
    };
    match result {
        Ok(()) => {
            let name = app.design_name();
            app.notice = Some(if snapshot.is_some() {
                format!("Opened {name} from SolidCraft, with your latest changes")
            } else if unsaved {
                format!("Opened {name} from SolidCraft. It has unsaved changes; ChipCAM uses the saved file.")
            } else {
                format!("Opened {name} from SolidCraft")
            });
            true
        }
        Err(e) => {
            app.note(format!("import failed: {e}"));
            app.notice = Some(format!("Couldn't open {design}: {e}"));
            app.rev += 1;
            false
        }
    }
}

fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

fn positional(args: &[String]) -> Vec<String> {
    let with_value = ["--port", "--cli", "--tools", "--web", "--out", "--handoff", "--post", "--job"];
    let mut out = vec![];
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
            continue;
        }
        if with_value.contains(&a.as_str()) {
            skip = true;
            continue;
        }
        if !a.starts_with("--") {
            out.push(a.clone());
        }
    }
    out
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("ChipCAM {VERSION}\n\n  chipcam [design.sc] [--port 7842] [--cli PATH] [--tools FILE] [--web DIR] [--no-open]\n  chipcam --watch [--handoff DIR]   also load designs sent from SolidCraft (ChipCAM)\n  chipcam export <design.sc> [--out DIR] [--cli PATH] [--tools FILE] [--post NAME|FILE] [--compact]\n                       --post: masso (default), linuxcnc, mach, grbl, fanuc, or a custom .post.json; kept in the job's .cam.json\n                       --compact: no header or part comments (for very large files)\n  chipcam capture <design.sc> <fixture.json>\n  chipcam relief [model.stl|model.3mf|heightmap.png] [--out FILE] [--job job.json]\n                       3D relief: rough + finish, Masso G-code. No file: the built-in sample panel.\n");
        return;
    }
    let tools_arg = arg_value(&args, "--tools").map(PathBuf::from);
    let mut app = App { cli: arg_value(&args, "--cli").map(PathBuf::from), tools_path: None, tools_arg, ..App::default() };
    let pos = positional(&args);
    match pos.first().map(String::as_str) {
        Some("relief") => {
            let mut job = ReliefJob::default();
            if let Some(p) = arg_value(&args, "--job") {
                match std::fs::read_to_string(&p).ok().and_then(|t| serde_json::from_str(&t).ok()) {
                    Some(j) => job = j,
                    None => die(&format!("couldn't read relief job {p}")),
                }
            }
            let model = if let Some(path) = pos.get(1) {
                let bytes = std::fs::read(path).unwrap_or_else(|e| die(&format!("{path}: {e}")));
                let name = Path::new(path).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
                relief_job::load_relief(&job, &name, &bytes).unwrap_or_else(|e| die(&e))
            } else {
                relief_job::sample_model(&job).unwrap_or_else(|e| die(&e))
            };
            let solve = relief_job::solve_relief(&job, &model).unwrap_or_else(|e| die(&e));
            let out = arg_value(&args, "--out").unwrap_or_else(|| solve.result.file_name.clone());
            std::fs::write(&out, &solve.result.gcode).unwrap_or_else(|e| die(&e.to_string()));
            println!("{}", serde_json::to_string_pretty(&json!({
                "file": out,
                "model": model.name,
                "ops": solve.result.ops.iter().map(|o| json!({"name": o.name, "kind": o.kind, "tool": o.tool, "passes": o.passes, "depth": o.depth})).collect::<Vec<_>>(),
                "estimate": solve.result.estimate,
                "seconds": solve.result.seconds,
                "lines": solve.result.gcode_lines,
                "warnings": solve.warnings,
            })).unwrap_or_default());
        }
        Some("export") => {
            let Some(design) = pos.get(1) else { die("export needs a design.sc") };
            if let Err(e) = app.import(Path::new(design)) {
                die(&e);
            }
            let out = arg_value(&args, "--out").map(PathBuf::from);
            let (post_arg, compact) = (arg_value(&args, "--post"), args.iter().any(|a| a == "--compact"));
            if post_arg.is_some() || compact {
                if let Some(id) = post_arg {
                    let dir = app.design.as_ref().and_then(|p| p.parent().map(Path::to_path_buf));
                    if let Err(e) = post::resolve(&id, dir.as_deref()) {
                        die(&e);
                    }
                    app.cam.machine.post = id;
                }
                app.cam.machine.compact |= compact;
                app.recompute();
            }
            match app.export(out.as_deref()) {
                Ok(files) => {
                    let summary: Vec<Value> = app.solve.sheets.iter().map(|s| json!({"sheet": s.index + 1, "thickness": s.thickness, "parts": s.parts, "ops": s.ops.iter().map(|o| json!({"name": o.name, "tool": o.tool, "depth": o.depth, "passes": o.passes})).collect::<Vec<_>>(), "tools": s.tool_order, "estimate": s.estimate, "lines": s.gcode_lines, "tabs": s.tabs.len(), "warnings": s.warnings})).collect();
                    println!("{}", serde_json::to_string_pretty(&json!({"files": files, "post": app.post_def().0.name, "sheets": summary, "warnings": app.solve.warnings, "skipped": app.skipped})).unwrap_or_default());
                }
                Err(e) => die(&e),
            }
        }
        Some("paths") => {
            use chipcam_core::platform as pf;
            let cli = import::find_cli(app.cli.as_deref());
            println!("ChipCAM {VERSION}");
            println!("data folder:          {}", pf::data_dir().display());
            println!("tool library:         {}", tool_library::own_library_path().display());
            println!("handoff folder:       {}", pf::handoff_dir().display());
            println!("SolidCraft plugins:   {}", pf::solidcraft_plugins_dir().display());
            match cli {
                Some(c) => println!("solidcraft-cli:       {}", c.display()),
                None => println!("solidcraft-cli:       not found (put it on PATH or set SOLIDCRAFT_CLI)"),
            }
        }
        Some("capture") => {
            let (Some(design), Some(out)) = (pos.get(1), pos.get(2)) else { die("capture needs <design.sc> <fixture.json>") };
            let cli = import::find_cli(app.cli.as_deref()).unwrap_or_else(|| die("solidcraft-cli not found"));
            match import::import_sc(&cli, Path::new(design)) {
                Ok(d) => {
                    std::fs::write(out, serde_json::to_string(&d).unwrap_or_default()).unwrap_or_else(|e| die(&e.to_string()));
                    println!("captured {} bodies to {out}", d.bodies.len());
                }
                Err(e) => die(&e),
            }
        }
        other => {
            if let Some(d) = other {
                if let Err(e) = app.import(Path::new(d)) {
                    app.note(format!("import failed: {e}"));
                }
            } else {
                app.load_library();
            }
            let port: u16 = arg_value(&args, "--port").and_then(|p| p.parse().ok()).unwrap_or(7842);
            let web = arg_value(&args, "--web").map(PathBuf::from);
            let watch = args.iter().any(|a| a == "--watch").then(|| arg_value(&args, "--handoff").map(PathBuf::from).unwrap_or_else(default_handoff_dir));
            serve(app, port, web, !args.iter().any(|a| a == "--no-open"), watch);
        }
    }
}

fn die(msg: &str) -> ! {
    eprintln!("chipcam: {msg}");
    std::process::exit(1)
}

fn serve(mut app: App, port: u16, web: Option<PathBuf>, open: bool, watch: Option<PathBuf>) {
    let addr = format!("127.0.0.1:{port}");
    let listener = TcpListener::bind(&addr).unwrap_or_else(|e| die(&format!("can't listen on {addr}: {e}")));
    let url = format!("http://{addr}/");
    println!("ChipCAM {VERSION} running at {url}  (Ctrl+C to stop)");
    if open {
        open_browser(&url);
    }
    let Some(dir) = watch else {
        for stream in listener.incoming().flatten() {
            if let Err(e) = handle(&mut app, stream, web.as_deref()) {
                eprintln!("[chipcam] request failed: {e}");
            }
        }
        return;
    };
    // Watch mode: the same loop, but it looks at the handoff folder twice a second between requests.
    if let Err(e) = std::fs::create_dir_all(&dir) {
        eprintln!("[chipcam] can't create the handoff folder {}: {e}", dir.display());
    }
    println!("watching {} for ChipCAM requests", dir.display());
    if app.lib.is_none() {
        app.load_library();
    }
    listener.set_nonblocking(true).unwrap_or_else(|e| die(&format!("can't poll the socket: {e}")));
    let mut last_look = Instant::now();
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(false);
                if let Err(e) = handle(&mut app, stream, web.as_deref()) {
                    eprintln!("[chipcam] request failed: {e}");
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(40)),
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
        if last_look.elapsed() >= Duration::from_millis(500) {
            last_look = Instant::now();
            if poll_handoff(&mut app, &dir) {
                let tab_open = app.last_ui.map(|t| t.elapsed() < Duration::from_secs(6)).unwrap_or(false);
                if !tab_open {
                    open_browser(&url);
                }
            }
        }
    }
}

struct Req {
    method: String,
    path: String,
    query: BTreeMap<String, String>,
    body: Vec<u8>,
}

fn read_req(stream: &mut TcpStream) -> std::io::Result<Req> {
    let mut r = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    r.read_line(&mut line)?;
    let mut it = line.split_whitespace();
    let method = it.next().unwrap_or("").to_string();
    let target = it.next().unwrap_or("/").to_string();
    let mut len = 0usize;
    loop {
        let mut h = String::new();
        if r.read_line(&mut h)? == 0 || h == "\r\n" || h == "\n" {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                len = v.trim().parse().unwrap_or(0);
            }
        }
    }
    let mut body = vec![0; len.min(64 << 20)];
    r.read_exact(&mut body)?;
    let (path, q) = target.split_once('?').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((target.clone(), String::new()));
    let query = q.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.to_string(), url_decode(v))).collect();
    Ok(Req { method, path: url_decode(&path), query, body })
}

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                    out.push(v);
                    i += 2;
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn respond(stream: &mut TcpStream, status: &str, mime: &str, body: &[u8], extra: &str) -> std::io::Result<()> {
    write!(stream, "HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n{extra}\r\n", body.len())?;
    stream.write_all(body)?;
    stream.flush()
}

fn json_ok(stream: &mut TcpStream, v: &Value) -> std::io::Result<()> {
    respond(stream, "200 OK", "application/json", v.to_string().as_bytes(), "")
}

fn json_err(stream: &mut TcpStream, e: &str) -> std::io::Result<()> {
    respond(stream, "400 Bad Request", "application/json", json!({"error": e}).to_string().as_bytes(), "")
}

fn handle(app: &mut App, mut stream: TcpStream, web: Option<&Path>) -> std::io::Result<()> {
    let req = read_req(&mut stream)?;
    let body: Value = serde_json::from_slice(&req.body).unwrap_or(Value::Null);
    match (req.method.as_str(), req.path.as_str()) {
        ("GET", "/api/state") => {
            app.last_ui = Some(Instant::now());
            app.refresh_library();
            json_ok(&mut stream, &app.state())
        }
        ("GET", "/api/rev") => {
            app.last_ui = Some(Instant::now());
            json_ok(&mut stream, &json!({"rev": app.rev}))
        }
        ("POST", "/api/import") => {
            let path = body.get("path").and_then(Value::as_str).map(PathBuf::from).or_else(|| app.design.clone());
            match path {
                Some(p) => match app.import(&p) {
                    Ok(()) => json_ok(&mut stream, &app.state()),
                    Err(e) => {
                        app.note(format!("import failed: {e}"));
                        json_err(&mut stream, &e)
                    }
                },
                None => json_err(&mut stream, "give the path of a .sc file"),
            }
        }
        ("POST", "/api/layout") => {
            // Apply on a copy, then refuse any part that was moved, turned or re-sheeted into the
            // edge margin or closer than the part spacing to another part (Arrange rules).
            let before = app.cam.clone();
            let mut next = before.clone();
            if let Some(ps) = body.get("parts").and_then(Value::as_object) {
                for (name, v) in ps {
                    if let (Some(slot), Ok(p)) = (next.parts.get_mut(name), serde_json::from_value::<Placement>(v.clone())) {
                        *slot = p;
                    }
                }
            }
            let mut problem = None;
            for (name, p) in &next.parts {
                let changed = before.parts.get(name).map(|b| (b.x, b.y, b.rot, b.flip, b.sheet, b.excluded) != (p.x, p.y, p.rot, p.flip, p.sheet, p.excluded)).unwrap_or(true);
                if changed {
                    if let Some(why) = project::placement_problem(&app.parts, &next, name, p) {
                        problem = Some(why);
                        break;
                    }
                }
            }
            if let Some(why) = problem {
                app.note(format!("layout refused: {why}"));
                return json_err(&mut stream, &why);
            } else {
                app.cam = next;
                app.recompute();
                json_ok(&mut stream, &app.state())
            }
        }
        ("GET", "/api/tools") => {
            app.refresh_library();
            json_ok(&mut stream, &app.state()["library"])
        }
        ("GET", "/api/tools/export") => {
            app.refresh_library();
            let text = app.library_text();
            respond(&mut stream, "200 OK", "application/json; charset=utf-8", text.as_bytes(), "Content-Disposition: attachment; filename=\"chipcam-tools.json\"\r\n")
        }
        // Preview an uploaded library (ChipCAM JSON or a Fusion 360 JSON export).
        ("POST", "/api/tools/import/preview") => {
            let text = body.get("text").and_then(Value::as_str).unwrap_or("");
            let machine = app.cam.machine.name.clone();
            match tool_library_io::read_library(text, &machine) {
                Ok(imp) => {
                    let tools = tool_library_io::tool_list(&imp.root, &machine);
                    let current: Vec<u64> = app.lib_raw.as_ref().map(|r| tool_library_io::tool_list(r, &machine)).unwrap_or_default().iter().filter_map(|t| t["number"].as_u64()).collect();
                    let same = tools.iter().filter(|t| t["number"].as_u64().is_some_and(|n| current.contains(&n))).count();
                    json_ok(&mut stream, &json!({"format": imp.format, "count": tools.len(), "tools": tools, "warnings": imp.warnings, "same_numbers": same, "current_count": current.len(), "current_source": app.lib_source}))
                }
                Err(e) => json_err(&mut stream, &e),
            }
        }
        // Import: mode "replace" or "merge". The library being replaced is backed up first.
        ("POST", "/api/tools/import") => {
            let text = body.get("text").and_then(Value::as_str).unwrap_or("");
            let mode = body.get("mode").and_then(Value::as_str).unwrap_or("merge").to_string();
            let machine = app.cam.machine.name.clone();
            let result = tool_library_io::read_library(text, &machine).and_then(|imp| {
                let (new, msg) = if mode == "replace" {
                    let n = tool_library_io::count_tools(&imp.root);
                    (serde_json::to_string_pretty(&imp.root).map_err(|e| e.to_string())? + "\n", format!("Replaced the tool library with {n} tools from the {}", imp.format))
                } else {
                    let (t, rep, add) = tool_library_io::merge(&app.library_text(), &imp.root, &machine)?;
                    (t, format!("Merged the {}: {rep} replaced, {add} added", imp.format))
                };
                let path = app.write_library(&new)?;
                app.note(format!("{msg}; saved to {}", path.display()));
                Ok(msg)
            });
            match result {
                Ok(msg) => {
                    let mut st = app.state();
                    st["import_message"] = json!(msg);
                    json_ok(&mut stream, &st)
                }
                Err(e) => {
                    app.note(format!("tool library not imported: {e}"));
                    json_err(&mut stream, &e)
                }
            }
        }
        ("POST", "/api/tools") => {
            let edits: Result<Vec<ToolEdit>, _> = serde_json::from_value(body.get("tools").cloned().unwrap_or(json!([])));
            match edits {
                Ok(edits) if !edits.is_empty() => match app.save_tools(&edits) {
                    Ok(()) => json_ok(&mut stream, &app.state()),
                    Err(e) => {
                        app.note(format!("tool library not saved: {e}"));
                        json_err(&mut stream, &e)
                    }
                },
                Ok(_) => json_err(&mut stream, "nothing to save"),
                Err(e) => json_err(&mut stream, &format!("bad tool edit: {e}")),
            }
        }
        ("POST", "/api/autonest") => {
            let auto = app.auto.clone();
            project::apply_auto(&mut app.cam, &auto);
            app.note("auto-nested every part");
            app.recompute();
            json_ok(&mut stream, &app.state())
        }
        ("POST", "/api/settings") => {
            let mut cam = app.cam.clone();
            let merge = |key: &str, cam: &mut CamFile| -> Result<(), String> {
                if let Some(v) = body.get(key) {
                    let mut cur = serde_json::to_value(&*cam).map_err(|e| e.to_string())?;
                    deep_merge(&mut cur[key], v);
                    *cam = serde_json::from_value(cur).map_err(|e| e.to_string())?;
                }
                Ok(())
            };
            let r = ["rules", "feeds", "machine", "sheet"].iter().try_for_each(|k| merge(k, &mut cam));
            match r {
                Ok(()) => {
                    let resheet = cam.sheet != app.cam.sheet;
                    app.cam = cam;
                    if resheet {
                        if let Some(d) = app.imported.clone() {
                            app.set_design(d);
                        }
                    } else {
                        app.recompute();
                    }
                    json_ok(&mut stream, &app.state())
                }
                Err(e) => json_err(&mut stream, &e),
            }
        }
        ("POST", "/api/export") => {
            let dir = body.get("dir").and_then(Value::as_str).map(PathBuf::from);
            match app.export(dir.as_deref()) {
                Ok(files) => json_ok(&mut stream, &json!({"files": files})),
                Err(e) => json_err(&mut stream, &e),
            }
        }
        ("GET", "/api/relief") => json_ok(&mut stream, &app.relief_state()),
        ("POST", "/api/relief/sample") => {
            if body.get("job").is_some() {
                if let Ok(j) = serde_json::from_value::<ReliefJob>(body["job"].clone()) {
                    app.relief_job = j;
                }
            }
            match relief_job::sample_model(&app.relief_job) {
                Ok(m) => {
                    app.relief_model = Some(m);
                    match app.relief_solve_now() {
                        Ok(()) => json_ok(&mut stream, &app.state()),
                        Err(e) => json_err(&mut stream, &e),
                    }
                }
                Err(e) => json_err(&mut stream, &e),
            }
        }
        ("POST", "/api/relief/load") => {
            if let Some(j) = body.get("job") {
                if let Ok(job) = serde_json::from_value::<ReliefJob>(j.clone()) {
                    app.relief_job = job;
                }
            }
            let path = body.get("path").and_then(Value::as_str).unwrap_or("");
            match std::fs::read(path) {
                Ok(bytes) => {
                    let name = Path::new(path).file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "relief".into());
                    match relief_job::load_relief(&app.relief_job, &name, &bytes) {
                        Ok(m) => {
                            app.relief_model = Some(m);
                            match app.relief_solve_now() {
                                Ok(()) => json_ok(&mut stream, &app.state()),
                                Err(e) => json_err(&mut stream, &e),
                            }
                        }
                        Err(e) => json_err(&mut stream, &e),
                    }
                }
                Err(e) => json_err(&mut stream, &format!("couldn't read {path}: {e}")),
            }
        }
        ("POST", "/api/relief/file") => {
            let name = req.query.get("name").cloned().unwrap_or_else(|| "relief.stl".into());
            match relief_job::load_relief(&app.relief_job, &name, &req.body) {
                Ok(m) => {
                    app.relief_model = Some(m);
                    match app.relief_solve_now() {
                        Ok(()) => json_ok(&mut stream, &app.state()),
                        Err(e) => json_err(&mut stream, &e),
                    }
                }
                Err(e) => json_err(&mut stream, &e),
            }
        }
        ("POST", "/api/relief/solve") => {
            if let Ok(j) = serde_json::from_value::<ReliefJob>(body.get("job").cloned().unwrap_or(body.clone())) {
                app.relief_job = j;
            }
            // Re-place the model if size/depth/origin changed: reload from the kept mesh by resampling the sample, or keep the current mesh if it was a file.
            if app.relief_model.as_ref().is_some_and(|m| m.name == "sample-lion-panel") {
                match relief_job::sample_model(&app.relief_job) {
                    Ok(m) => app.relief_model = Some(m),
                    Err(e) => return json_err(&mut stream, &e),
                }
            }
            match app.relief_solve_now() {
                Ok(()) => json_ok(&mut stream, &app.state()),
                Err(e) => json_err(&mut stream, &e),
            }
        }
        ("GET", "/api/relief/gcode") => match &app.relief_solve {
            Some(s) => {
                let cd = format!("Content-Disposition: attachment; filename=\"{}\"\r\n", s.result.file_name.replace('"', ""));
                respond(&mut stream, "200 OK", "text/plain; charset=utf-8", s.result.gcode.as_bytes(), if req.query.contains_key("download") { &cd } else { "" })
            }
            None => respond(&mut stream, "404 Not Found", "text/plain", b"no relief program", ""),
        },
        ("GET", "/api/gcode") => {
            let i: usize = req.query.get("sheet").and_then(|s| s.parse().ok()).unwrap_or(0);
            match app.solve.sheets.get(i) {
                Some(s) => {
                    let cd = format!("Content-Disposition: attachment; filename=\"{}\"\r\n", s.file_name.replace('"', ""));
                    respond(&mut stream, "200 OK", "text/plain; charset=utf-8", s.gcode.as_bytes(), if req.query.contains_key("download") { &cd } else { "" })
                }
                None => respond(&mut stream, "404 Not Found", "text/plain", b"no such sheet", ""),
            }
        }
        ("GET", p) => {
            let p = if p == "/" { "/index.html" } else { p };
            if let Some(dir) = web {
                let f = dir.join(p.trim_start_matches('/'));
                if !p.contains("..") {
                    if let Ok(b) = std::fs::read(&f) {
                        let mime = ASSETS.iter().find(|a| a.path == p).map(|a| a.mime).unwrap_or("application/octet-stream");
                        return respond(&mut stream, "200 OK", mime, &b, "");
                    }
                }
            }
            match ASSETS.iter().find(|a| a.path == p) {
                Some(a) => respond(&mut stream, "200 OK", a.mime, a.body, ""),
                None => respond(&mut stream, "404 Not Found", "text/plain", b"not found", ""),
            }
        }
        _ => respond(&mut stream, "405 Method Not Allowed", "text/plain", b"", ""),
    }
}

fn deep_merge(dst: &mut Value, src: &Value) {
    match (dst, src) {
        (Value::Object(d), Value::Object(s)) => {
            for (k, v) in s {
                deep_merge(d.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (d, s) => *d = s.clone(),
    }
}
