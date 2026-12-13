//! The tool library manager: a view of the rack (T1-T16, T111 and any other numbers in the
//! library) and edits written back into the user's chipcam-tools.json.
//!
//! Edits are made on the file's own JSON, not on a re-serialised Library, so every field this
//! code doesn't know about, every other material preset and every other tool stays as it was
//! (apart from pretty-printing). The result must still read as a chipcam Library and pass its
//! check before it is written. Sizes are mm, feeds mm/min, as the file keeps them.

use crate::project::{CamFile, Feed};
use crate::toolpaths;
use chipcam_engine::library::Library;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// Rack slots always shown: the 16-tool ATC and the laser.
pub const RACK: &[u32] = &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 111];

/// Tool types the library knows, with the group a new tool of that type goes in.
pub const KINDS: &[(&str, &str, &str)] = &[
    ("end_mill", "Flat End Mill", "End Mills"),
    ("ball_nose", "Ball Nose", "Ball Nose"),
    ("bull_nose", "Bull Nose (corner radius)", "Bull Nose"),
    ("v_bit", "V-Bit", "V-Bits"),
    ("tapered_ball_nose", "Tapered Ball Nose", "Tapered Ball Nose"),
    ("drill", "Drill", "Drills"),
    ("thread_mill", "Thread Mill", "Thread Mills"),
    ("laser", "Laser", "Laser"),
];

/// One slot's edit, as the manager sends it (mm, mm/min). Absent fields are left as they are.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ToolEdit {
    pub number: u32,
    pub id: Option<String>,
    pub remove: bool,
    pub name: Option<String>,
    pub notes: Option<String>,
    pub kind: Option<String>,
    pub units: Option<String>,
    pub diameter: Option<f64>,
    pub flutes: Option<f64>,
    pub flute_length: Option<f64>,
    pub angle_deg: Option<f64>,
    pub tip_diameter: Option<f64>,
    pub tip_radius: Option<f64>,
    pub corner_radius: Option<f64>,
    pub rpm: Option<f64>,
    pub feed: Option<f64>,
    pub plunge_feed: Option<f64>,
    pub pass_depth: Option<f64>,
    pub stepover: Option<f64>,
    pub power_pct: Option<f64>,
    pub passes: Option<f64>,
    /// The job's cut-out pass depth (kept in the .cam.json, not the library).
    pub profile_step: Option<f64>,
}

fn eq(a: &str, b: &str) -> bool {
    a.trim().eq_ignore_ascii_case(b.trim())
}

/// ChipCAM's own data folder: %LOCALAPPDATA%\ChipCAM on Windows, else $XDG_DATA_HOME/chipcam
/// or ~/.local/share/chipcam.
pub fn data_dir() -> PathBuf {
    if cfg!(windows) {
        if let Ok(b) = std::env::var("LOCALAPPDATA") {
            return Path::new(&b).join("ChipCAM");
        }
    } else if let Ok(b) = std::env::var("XDG_DATA_HOME") {
        if !b.is_empty() {
            return Path::new(&b).join("chipcam");
        }
    }
    let home = std::env::var(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_else(|_| ".".into());
    if cfg!(windows) { Path::new(&home).join("AppData").join("Local").join("ChipCAM") } else { Path::new(&home).join(".local").join("share").join("chipcam") }
}

/// ChipCAM's own tool library file: <data folder>/chipcam-tools.json.
pub fn own_library_path() -> PathBuf {
    data_dir().join("chipcam-tools.json")
}

/// Where the library file is, or should be made: the one ChipCAM loaded, else its own
/// chipcam-tools.json.
pub fn library_path(loaded: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = loaded {
        return Some(p.to_path_buf());
    }
    Some(own_library_path())
}

fn tool_number(t: &Value, machine: &str) -> Option<u32> {
    t.get("numbers")?.as_array()?.iter().find(|n| n.get("machine").and_then(Value::as_str).is_some_and(|m| eq(m, machine)))?.get("number")?.as_u64().map(|n| n as u32)
}

/// The rack as the manager shows it: every slot with its tool's settings and the feeds the job
/// actually uses (and where they come from).
pub fn view(raw: Option<&Value>, lib: Option<&Library>, cam: &CamFile, file: Option<&Path>) -> Value {
    let machine = cam.machine.name.as_str();
    let material = cam.rules.material.as_str();
    let mut numbers: Vec<u32> = RACK.to_vec();
    let mut by_num: std::collections::BTreeMap<u32, (String, Value)> = Default::default();
    if let Some(groups) = raw.and_then(|r| r.get("groups")).and_then(Value::as_array) {
        for g in groups {
            let gname = g.get("name").and_then(Value::as_str).unwrap_or("").to_string();
            for t in g.get("tools").and_then(Value::as_array).into_iter().flatten() {
                if let Some(n) = tool_number(t, machine) {
                    numbers.push(n);
                    by_num.entry(n).or_insert((gname.clone(), t.clone()));
                }
            }
        }
    }
    numbers.sort();
    numbers.dedup();
    let slots: Vec<Value> = numbers
        .iter()
        .map(|&n| {
            let Some((group, t)) = by_num.get(&n) else {
                // An empty slot; T1-T3 still cut with ChipCAM's built-in bits when the library has none.
                return match toolpaths::tool(n, cam, lib) {
                    Some((tl, _)) => json!({"number": n, "empty": true, "builtin": true, "name": tl.library_name, "kind": "end_mill", "diameter": tl.diameter,
                        "rpm": tl.rpm, "feed": tl.feed, "plunge_feed": tl.plunge_feed, "pass_depth": tl.pass_depth, "stepover": tl.stepover,
                        "profile_step": cam.feeds.get(&n.to_string()).map_or(tl.pass_depth, |f| f.profile_step), "source": "ChipCAM built-in (not in your library)"}),
                    None => json!({"number": n, "empty": true}),
                };
            };
            let g = t.get("geometry").cloned().unwrap_or(Value::Null);
            let gf = |k: &str| g.get(k).cloned().unwrap_or(Value::Null);
            let presets: Vec<&str> = t.get("cutting").and_then(Value::as_array).into_iter().flatten().filter_map(|c| c.get("material").and_then(Value::as_str)).collect();
            let exact = presets.iter().any(|m| eq(m, material));
            let (tl, _) = toolpaths::tool(n, cam, lib).unwrap_or_default();
            let job_feed = cam.feeds.get(&n.to_string());
            let source = if exact {
                format!("library preset \"{material}\"")
            } else if job_feed.is_some() {
                "this job's feeds (.cam.json); Save writes them into the library".to_string()
            } else {
                format!("library preset \"{}\" (no \"{material}\" preset yet; Save adds one)", presets.first().copied().unwrap_or("default"))
            };
            json!({
                "number": n, "empty": false, "id": t.get("id"), "name": t.get("name"), "notes": t.get("notes").cloned().unwrap_or(json!("")),
                "group": group, "units": t.get("units"), "kind": gf("kind"), "diameter": gf("diameter"), "flutes": gf("flutes"),
                "flute_length": gf("flute_length"), "angle_deg": gf("angle_deg"), "tip_diameter": gf("tip_diameter"),
                "tip_radius": gf("tip_radius"), "corner_radius": gf("corner_radius"),
                "rpm": tl.rpm, "feed": tl.feed, "plunge_feed": tl.plunge_feed, "pass_depth": tl.pass_depth, "stepover": tl.stepover,
                "power_pct": tl.power_pct, "passes": tl.passes,
                "profile_step": job_feed.map_or(tl.pass_depth, |f| f.profile_step),
                "presets": presets.len(), "source": source,
            })
        })
        .collect();
    json!({
        "file": file.map(|p| p.display().to_string()),
        "machine": machine, "material": material,
        "kinds": KINDS.iter().map(|(k, label, _)| json!({"kind": k, "label": label})).collect::<Vec<_>>(),
        "slots": slots,
    })
}

fn positive(v: Option<f64>, what: &str, n: u32, allow_zero: bool) -> Result<Option<f64>, String> {
    match v {
        None => Ok(None),
        Some(x) if !x.is_finite() => Err(format!("T{n}: {what} isn't a number")),
        Some(x) if x < 0.0 || (!allow_zero && x == 0.0) => Err(format!("T{n}: {what} must be above 0")),
        Some(x) => Ok(Some(x)),
    }
}

fn set(obj: &mut Map<String, Value>, key: &str, v: Option<f64>) {
    if let Some(x) = v {
        // Counts are whole numbers in the file (chipcam reads them as u32).
        let val = if key == "flutes" || key == "passes" { json!(x.round().max(0.0) as u64) } else { json!(x) };
        obj.insert(key.into(), val);
    }
}

/// Applies the edits to the library file's JSON text (empty: a new library) and returns the new
/// text, checked by chipcam. The job's profile steps go into cam.feeds.
pub fn apply(text: &str, edits: &[ToolEdit], cam: &mut CamFile) -> Result<String, String> {
    let machine = cam.machine.name.clone();
    let material = cam.rules.material.clone();
    let mut root: Value = if text.trim().is_empty() { json!({"version": chipcam_engine::library::VERSION, "materials": [], "machines": [], "groups": []}) } else { serde_json::from_str(text).map_err(|e| format!("the tool library can't be read: {e}"))? };
    let lib_now = Library::parse(text)?;
    let mut taken_ids: Vec<String> = lib_now.tools().map(|(_, t)| t.id.clone()).collect();
    let rootm = root.as_object_mut().ok_or("the tool library isn't a JSON object")?;
    for key in ["materials", "machines", "groups"] {
        if !rootm.get(key).is_some_and(Value::is_array) {
            rootm.insert(key.into(), json!([]));
        }
    }
    let mut touched_material = false;
    for e in edits {
        let n = e.number;
        if n == 0 {
            return Err("tool numbers start at 1".into());
        }
        // Find the tool: by id, else by its number on this machine.
        let groups = rootm.get_mut("groups").and_then(Value::as_array_mut).ok_or("groups")?;
        let mut at: Option<(usize, usize)> = None;
        for (gi, g) in groups.iter().enumerate() {
            for (ti, t) in g.get("tools").and_then(Value::as_array).into_iter().flatten().enumerate() {
                let id_hit = e.id.as_deref().is_some_and(|id| t.get("id").and_then(Value::as_str) == Some(id));
                if id_hit || (at.is_none() && tool_number(t, &machine) == Some(n)) {
                    at = Some((gi, ti));
                }
            }
        }
        if e.remove {
            if let Some((gi, ti)) = at {
                if let Some(ts) = groups[gi].get_mut("tools").and_then(Value::as_array_mut) {
                    ts.remove(ti);
                }
            }
            cam.feeds.remove(&n.to_string());
            continue;
        }
        let kind = e.kind.clone();
        if let Some(k) = &kind {
            if !KINDS.iter().any(|(kk, _, _)| kk == k) {
                return Err(format!("T{n}: unknown tool type {k}"));
            }
        }
        let laser = kind.as_deref() == Some("laser");
        let diameter = positive(e.diameter, "the diameter", n, false)?;
        let flutes = positive(e.flutes, "flutes", n, laser)?;
        let rpm = positive(e.rpm, "RPM", n, laser)?;
        let feed = positive(e.feed, "the feed", n, false)?;
        let plunge = positive(e.plunge_feed, "the plunge feed", n, laser)?;
        let pass = positive(e.pass_depth, "the pass depth", n, laser)?;
        let stepover = positive(e.stepover, "the stepover", n, laser)?;
        if stepover.is_some_and(|s| s > 1.0) {
            return Err(format!("T{n}: the stepover is a fraction of the diameter, at most 1 (100%)"));
        }
        let geo: Vec<(&str, Option<f64>)> = vec![
            ("diameter", diameter),
            ("flutes", flutes.map(f64::round)),
            ("flute_length", positive(e.flute_length, "the flute length", n, true)?),
            ("angle_deg", positive(e.angle_deg, "the V angle", n, true)?),
            ("tip_diameter", positive(e.tip_diameter, "the tip diameter", n, true)?),
            ("tip_radius", positive(e.tip_radius, "the tip radius", n, true)?),
            ("corner_radius", positive(e.corner_radius, "the corner radius", n, true)?),
        ];
        let (gi, ti) = match at {
            Some(x) => x,
            None => {
                // A new tool in the group for its type.
                let name = e.name.clone().filter(|s| !s.trim().is_empty()).ok_or(format!("T{n}: give the new tool a name"))?;
                if diameter.is_none() {
                    return Err(format!("T{n}: give the new tool a diameter"));
                }
                let k = kind.clone().unwrap_or_else(|| "end_mill".into());
                let gname = KINDS.iter().find(|(kk, _, _)| *kk == k).map_or("Tools", |(_, _, g)| *g);
                let base: String = format!("t{n}-{name}").to_ascii_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
                let base = base.split('-').filter(|s| !s.is_empty()).collect::<Vec<_>>().join("-");
                let id = if taken_ids.contains(&base) { (2..).map(|k| format!("{base}-{k}")).find(|i| !taken_ids.contains(i)).unwrap_or(base) } else { base };
                taken_ids.push(id.clone());
                let mut t = json!({"id": id, "name": name.trim(), "notes": "", "geometry": {"kind": k, "diameter": 6.35, "angle_deg": 90.0, "tip_diameter": 0.0, "tip_radius": 0.0, "corner_radius": 0.0, "flutes": if laser {1} else {2}, "flute_length": 0.0}, "cutting": [], "numbers": [{"machine": machine, "number": n}]});
                if let Some(u) = e.units.as_deref().filter(|u| *u == "in" || *u == "mm") {
                    t["units"] = json!(u);
                }
                let gi = match groups.iter().position(|g| g.get("name").and_then(Value::as_str).is_some_and(|x| eq(x, gname))) {
                    Some(i) => i,
                    None => {
                        groups.push(json!({"name": gname, "tools": []}));
                        groups.len() - 1
                    }
                };
                let ts = groups[gi].get_mut("tools").and_then(Value::as_array_mut).ok_or("group tools")?;
                ts.push(t);
                (gi, ts.len() - 1)
            }
        };
        let t = groups[gi].get_mut("tools").and_then(Value::as_array_mut).and_then(|ts| ts.get_mut(ti)).and_then(Value::as_object_mut).ok_or("tool")?;
        if let Some(name) = &e.name {
            if name.trim().is_empty() {
                return Err(format!("T{n}: the name can't be blank"));
            }
            t.insert("name".into(), json!(name.trim()));
        }
        if let Some(notes) = &e.notes {
            t.insert("notes".into(), json!(notes));
        }
        // Its number on this machine (other machines' numbers stay).
        let nums = t.entry("numbers").or_insert(json!([]));
        if let Some(a) = nums.as_array_mut() {
            match a.iter_mut().find(|x| x.get("machine").and_then(Value::as_str).is_some_and(|m| eq(m, &machine))) {
                Some(x) => x["number"] = json!(n),
                None => a.push(json!({"machine": machine, "number": n})),
            }
        }
        let g = t.entry("geometry").or_insert(json!({}));
        if let Some(gm) = g.as_object_mut() {
            if let Some(k) = &kind {
                gm.insert("kind".into(), json!(k));
            }
            for (k, v) in &geo {
                set(gm, k, *v);
            }
        }
        // The feeds and speeds: the job material's preset on this machine, made when missing.
        let cut_vals = [("rpm", rpm), ("feed", feed), ("plunge_feed", plunge), ("pass_depth", pass), ("stepover", stepover), ("power_pct", positive(e.power_pct, "the power", n, true)?), ("passes", positive(e.passes, "passes", n, true)?.map(f64::round))];
        if cut_vals.iter().any(|(_, v)| v.is_some()) {
            let cutting = t.entry("cutting").or_insert(json!([]));
            let arr = cutting.as_array_mut().ok_or("cutting")?;
            let pos = arr.iter().position(|c| c.get("material").and_then(Value::as_str).is_some_and(|m| eq(m, &material)) && c.get("machine").and_then(Value::as_str).is_none_or(|m| m.is_empty() || eq(m, &machine)));
            let i = match pos {
                Some(i) => i,
                None => {
                    // Start from what the job cuts with now, so fields not sent keep their values.
                    let (tl, _) = toolpaths::tool(n, cam, Some(&lib_now)).unwrap_or_default();
                    let mut c = json!({"material": material, "machine": machine, "pass_depth": tl.pass_depth, "stepover": tl.stepover, "rpm": tl.rpm, "feed": tl.feed, "plunge_feed": tl.plunge_feed});
                    if tl.power_pct > 0.0 {
                        c["power_pct"] = json!(tl.power_pct);
                    }
                    arr.push(c);
                    touched_material = true;
                    arr.len() - 1
                }
            };
            if let Some(c) = arr[i].as_object_mut() {
                for (k, v) in cut_vals {
                    if (k == "power_pct" || k == "passes") && v == Some(0.0) {
                        c.remove(k);
                        continue;
                    }
                    set(c, k, v);
                }
            }
        }
        // The job's cut-out pass depth lives in the .cam.json.
        if let Some(ps) = positive(e.profile_step, "the cut-out pass depth", n, false)? {
            let f = cam.feeds.entry(n.to_string()).or_insert_with(Feed::default);
            f.profile_step = ps;
        }
    }
    if touched_material {
        let mats = rootm.get_mut("materials").and_then(Value::as_array_mut).ok_or("materials")?;
        if !mats.iter().any(|m| m.as_str().is_some_and(|m| eq(m, &material))) {
            mats.push(json!(material));
        }
    }
    let machines = rootm.get_mut("machines").and_then(Value::as_array_mut).ok_or("machines")?;
    if !machines.iter().any(|m| m.as_str().is_some_and(|m| eq(m, &machine))) {
        machines.push(json!(machine));
    }
    let out = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    let lib = Library::parse(&out)?;
    lib.check()?;
    Ok(out + "\n")
}

/// Writes the library: a one-time <library>.bak of the original first, then the new
/// text through a temporary file, so a failed write never leaves half a library.
pub fn write(path: &Path, text: &str) -> Result<Option<PathBuf>, String> {
    let mut backup = None;
    if path.is_file() {
        let bak = PathBuf::from(format!("{}.bak", path.display()));
        if !bak.exists() {
            std::fs::copy(path, &bak).map_err(|e| format!("couldn't back up {}: {e}", path.display()))?;
            backup = Some(bak);
        }
    } else if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("couldn't make {}: {e}", dir.display()))?;
    }
    let tmp = PathBuf::from(format!("{}.chipcam-tmp", path.display()));
    std::fs::write(&tmp, text).map_err(|e| format!("couldn't write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        format!("couldn't replace {}: {e}", path.display())
    })?;
    Ok(backup)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn starter() -> String {
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/chipcam-tools-starter.json")).unwrap()
    }

    #[test]
    fn rack_shows_every_slot() {
        let text = starter();
        let raw: Value = serde_json::from_str(&text).unwrap();
        let lib = Library::parse(&text).unwrap();
        let cam = CamFile::default();
        let v = view(Some(&raw), Some(&lib), &cam, None);
        let nums: Vec<u64> = v["slots"].as_array().unwrap().iter().map(|s| s["number"].as_u64().unwrap()).collect();
        assert_eq!(nums, vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 111]);
        let t5 = &v["slots"][4];
        assert_eq!(t5["empty"], false);
        assert_eq!(t5["name"], "1/4\" Ball Nose");
        assert_eq!(v["slots"][7]["empty"], true);
    }

    #[test]
    fn edits_round_trip_and_keep_everything_else() {
        let text = starter();
        let before: Value = serde_json::from_str(&text).unwrap();
        let mut cam = CamFile::default();
        let edits = vec![
            ToolEdit { number: 5, rpm: Some(16000.0), feed: Some(3000.0), plunge_feed: Some(900.0), ..Default::default() },
            ToolEdit { number: 4, name: Some("3/8\" Compression".into()), kind: Some("end_mill".into()), diameter: Some(9.525), flutes: Some(2.0), flute_length: Some(28.6), rpm: Some(18000.0), feed: Some(4000.0), plunge_feed: Some(1200.0), pass_depth: Some(6.0), stepover: Some(0.45), units: Some("in".into()), ..Default::default() },
            ToolEdit { number: 16, name: Some("1/4\" Downcut".into()), diameter: Some(6.35), ..Default::default() },
            ToolEdit { number: 2, profile_step: Some(4.5), ..Default::default() },
        ];
        let out = apply(&text, &edits, &mut cam).unwrap();
        let lib = Library::parse(&out).unwrap();
        lib.check().unwrap();
        // T5's Plywood preset changed.
        let t5 = lib.find("T5", "Masso").unwrap();
        let c = t5.cutting_for("Plywood", "Masso");
        assert_eq!((c.rpm, c.feed, c.plunge_feed), (16000.0, 3000.0, 900.0));
        assert_eq!(t5.cutting.len(), 1);
        let before_t5 = before["groups"][1]["tools"][0]["cutting"].as_array().unwrap();
        let after: Value = serde_json::from_str(&out).unwrap();
        // The starter library has one preset per tool, the edited Plywood one.
        // The new T4 and T16.
        let t4 = lib.find("T4", "Masso").unwrap();
        assert_eq!(t4.name, "3/8\" Compression");
        assert_eq!(t4.geometry.diameter, 9.525);
        assert_eq!(t4.cutting_for("Plywood", "Masso").rpm, 18000.0);
        assert!(lib.find("T16", "Masso").is_some());
        assert!(lib.materials.iter().any(|m| m == "Plywood"));
        // Untouched tools are unchanged, field for field.
        for gi in [2usize] {
            for (ti, t) in before["groups"][gi]["tools"].as_array().unwrap().iter().enumerate() {
                assert_eq!(&after["groups"][gi]["tools"][ti], t);
            }
        }
        assert_eq!(&after["groups"][0]["tools"][0], &before["groups"][0]["tools"][0]);
        assert_eq!(cam.feeds["2"].profile_step, 4.5);
        // Saving again with the same edit is stable; reading it back shows the new values.
        let again = apply(&out, &edits[..1], &mut cam).unwrap();
        assert_eq!(Library::parse(&again).unwrap().find("T5", "Masso").unwrap().cutting.len(), 1);
        let raw: Value = serde_json::from_str(&again).unwrap();
        let v = view(Some(&raw), Some(&Library::parse(&again).unwrap()), &cam, None);
        assert_eq!(v["slots"][4]["rpm"], 16000.0);
        assert_eq!(v["slots"][3]["empty"], false);
        // The library's preset now wins over the job's old .cam.json feeds.
        let (t, _) = toolpaths::tool(5, &cam, Some(&Library::parse(&again).unwrap())).unwrap();
        assert_eq!(t.rpm, 16000.0);
    }

    #[test]
    fn bad_values_and_removal() {
        let text = starter();
        let mut cam = CamFile::default();
        assert!(apply(&text, &[ToolEdit { number: 5, rpm: Some(0.0), ..Default::default() }], &mut cam).unwrap_err().contains("RPM"));
        assert!(apply(&text, &[ToolEdit { number: 8, diameter: Some(3.0), ..Default::default() }], &mut cam).unwrap_err().contains("name"));
        assert!(apply(&text, &[ToolEdit { number: 5, stepover: Some(40.0), ..Default::default() }], &mut cam).is_err());
        let out = apply(&text, &[ToolEdit { number: 12, remove: true, ..Default::default() }], &mut cam).unwrap();
        let lib = Library::parse(&out).unwrap();
        assert!(lib.find("T12", "Masso").is_none());
        assert!(lib.find("T10", "Masso").is_some());
        // An empty library file grows a new tool.
        let fresh = apply("", &[ToolEdit { number: 1, name: Some("1/2 in".into()), diameter: Some(12.7), rpm: Some(18000.0), feed: Some(4500.0), plunge_feed: Some(1500.0), pass_depth: Some(4.0), ..Default::default() }], &mut cam).unwrap();
        assert_eq!(Library::parse(&fresh).unwrap().find("T1", "Masso").unwrap().cutting_for("Plywood", "Masso").feed, 4500.0);
    }

    #[test]
    fn write_backs_up_once() {
        let dir = std::env::temp_dir().join(format!("cam-tools-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("chipcam-tools.json");
        std::fs::write(&p, "original").unwrap();
        assert!(write(&p, "one").unwrap().is_some());
        assert!(write(&p, "two").unwrap().is_none());
        assert_eq!(std::fs::read_to_string(dir.join("chipcam-tools.json.bak")).unwrap(), "original");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "two");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
