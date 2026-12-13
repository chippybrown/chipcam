
//! Reading tool libraries from other formats, and the starter library a fresh install begins with.
//!
//! ChipCAM keeps its library in chipcam-tools.json format. Import accepts that
//! format as it is, and converts a Fusion 360 tool library JSON export ({"data": [...], "version": n},
//! the tools.json inside a .tools file) into it. Fusion lengths are mm when the tool's "unit" is
//! millimeters and inches otherwise; Fusion feeds are mm/min or in/min to match.

use chipcam_engine::library::Library;
use serde_json::{json, Map, Value};

/// A small generic library: common inch and mm router bits with starting feeds for plywood.
pub const STARTER: &str = include_str!("../tests/fixtures/chipcam-tools-starter.json");

pub struct Imported {
    pub format: &'static str,
    pub root: Value,
    pub warnings: Vec<String>,
}

fn r4(x: f64) -> f64 {
    (x * 10000.0).round() / 10000.0
}

fn slug(s: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in s.to_lowercase().replace('"', " in ").chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
            dash = false;
        } else if !dash {
            out.push('-');
            dash = true;
        }
    }
    out.trim_matches('-').to_string()
}

/// Reads an uploaded library: ChipCAM JSON or a Fusion 360 tool library JSON export.
pub fn read_library(text: &str, machine: &str) -> Result<Imported, String> {
    let text = text.trim_start_matches('\u{feff}');
    let v: Value = serde_json::from_str(text).map_err(|e| format!("this isn't a JSON file ChipCAM can read: {e}"))?;
    let obj = v.as_object().ok_or("this JSON file isn't a tool library (it isn't a JSON object)")?;
    if obj.get("groups").is_some_and(Value::is_array) {
        let lib = Library::parse(text).map_err(|e| format!("not a valid ChipCAM tool library: {e}"))?;
        lib.check().map_err(|e| format!("not a valid ChipCAM tool library: {e}"))?;
        if count_tools(&v) == 0 {
            return Err("this tool library has no tools in it".into());
        }
        return Ok(Imported { format: "ChipCAM tool library", root: v, warnings: vec![] });
    }
    if obj.get("data").is_some_and(Value::is_array) {
        return from_fusion(&v, machine);
    }
    Err("this JSON file isn't a tool library ChipCAM knows: expected a ChipCAM library or a Fusion 360 tool library export".into())
}

pub fn count_tools(root: &Value) -> usize {
    root.get("groups").and_then(Value::as_array).into_iter().flatten().map(|g| g.get("tools").and_then(Value::as_array).map_or(0, Vec::len)).sum()
}

/// number on the machine, name, diameter, kind and group for each tool, for the import preview.
pub fn tool_list(root: &Value, machine: &str) -> Vec<Value> {
    let mut out = vec![];
    for g in root.get("groups").and_then(Value::as_array).into_iter().flatten() {
        for t in g.get("tools").and_then(Value::as_array).into_iter().flatten() {
            let number = t.get("numbers").and_then(Value::as_array).into_iter().flatten().find(|n| n.get("machine").and_then(Value::as_str).is_some_and(|m| m.eq_ignore_ascii_case(machine))).and_then(|n| n.get("number")).and_then(Value::as_u64);
            out.push(json!({"number": number, "name": t.get("name"), "diameter": t.get("geometry").and_then(|g| g.get("diameter")), "kind": t.get("geometry").and_then(|g| g.get("kind")), "group": g.get("name")}));
        }
    }
    out.sort_by_key(|t| t["number"].as_u64().unwrap_or(u64::MAX));
    out
}

fn num(g: &Value, k: &str) -> Option<f64> {
    g.get(k).and_then(Value::as_f64)
}

fn from_fusion(v: &Value, machine: &str) -> Result<Imported, String> {
    let data = v["data"].as_array().unwrap();
    let mut warnings = vec![];
    let mut materials: Vec<String> = vec![];
    let mut groups: Vec<(String, Vec<Value>)> = vec![];
    let mut unnumbered = 0;
    for (i, t) in data.iter().enumerate() {
        let ftype = t.get("type").and_then(Value::as_str).unwrap_or("").to_lowercase();
        let name = t.get("description").and_then(Value::as_str).filter(|s| !s.trim().is_empty()).map(str::to_string).unwrap_or_else(|| format!("Fusion tool {}", i + 1));
        let unit = t.get("unit").and_then(Value::as_str).unwrap_or("millimeters").to_lowercase();
        let k = if unit.starts_with("milli") { 1.0 } else { 25.4 };
        let Some(g) = t.get("geometry") else {
            warnings.push(format!("{name}: no geometry, left out"));
            continue;
        };
        let dc = num(g, "DC").unwrap_or(0.0) * k;
        let re = num(g, "RE").unwrap_or(0.0) * k;
        let ta = num(g, "TA").unwrap_or(0.0);
        let mut geo = Map::new();
        let (kind, group) = match ftype.as_str() {
            "flat end mill" | "slot mill" | "face mill" => ("end_mill", "End Mills"),
            "bull nose end mill" => ("bull_nose", "Bull Nose"),
            "ball end mill" | "lollipop mill" => ("ball_nose", "Ball Nose"),
            "chamfer mill" | "engrave/chamfer mill" => ("v_bit", "V-Bits"),
            "tapered mill" => ("tapered_ball_nose", "Tapered"),
            "radius mill" => ("end_mill", "Radius Tools"),
            "drill" | "spot drill" | "center drill" | "counter sink" | "counter bore" | "reamer" | "tap right hand" | "tap left hand" | "boring bar" => ("drill", "Drills"),
            "thread mill" => ("thread_mill", "Thread Mills"),
            "laser cutter" | "laser" => ("laser", "Laser"),
            other => {
                warnings.push(format!("{name}: Fusion type '{other}' isn't supported, left out"));
                continue;
            }
        };
        let mut notes = format!("Imported from a Fusion 360 library; Fusion type '{ftype}'.");
        let mut dia = dc;
        match kind {
            "v_bit" => {
                geo.insert("angle_deg".into(), json!(r4(2.0 * ta)));
                geo.insert("tip_diameter".into(), json!(r4(num(g, "tip-diameter").unwrap_or(0.0) * k)));
            }
            "tapered_ball_nose" => {
                geo.insert("angle_deg".into(), json!(r4(2.0 * ta)));
                geo.insert("tip_radius".into(), json!(r4(re)));
            }
            "bull_nose" => {
                geo.insert("corner_radius".into(), json!(r4(re)));
            }
            _ => {}
        }
        if ftype == "radius mill" {
            dia = dc + 2.0 * re;
            notes.push_str(&format!(" Radius mill stored as end_mill with diameter = DC+2*RE = {} mm.", r4(dia)));
        }
        if !(dia > 0.0) {
            warnings.push(format!("{name}: no diameter, left out"));
            continue;
        }
        geo.insert("diameter".into(), json!(r4(dia)));
        if let Some(n) = num(g, "NOF") {
            geo.insert("flutes".into(), json!(n.round().max(0.0) as u64));
        }
        if let Some(n) = num(g, "LCF") {
            geo.insert("flute_length".into(), json!(r4(n * k)));
        }
        let mut geometry = Map::new();
        geometry.insert("kind".into(), json!(kind));
        for (a, b) in geo {
            geometry.insert(a, b);
        }
        let mut cutting = vec![];
        for p in t.get("start-values").and_then(|s| s.get("presets")).and_then(Value::as_array).into_iter().flatten() {
            let m = p.get("name").and_then(Value::as_str).unwrap_or("Default preset").to_string();
            if !materials.contains(&m) {
                materials.push(m.clone());
            }
            let mut c = Map::new();
            c.insert("material".into(), json!(m));
            c.insert("machine".into(), json!(machine));
            if let Some(x) = num(p, "stepdown") {
                c.insert("pass_depth".into(), json!(r4(x * k)));
            }
            if let Some(x) = num(p, "stepover") {
                if dia > 0.0 {
                    c.insert("stepover".into(), json!(r4(x * k / dia)));
                }
            }
            let rpm = num(p, "n").unwrap_or(0.0);
            let feed = num(p, "v_f").unwrap_or(0.0) * k;
            let plunge = num(p, "v_f_plunge").unwrap_or(feed) * k;
            if kind != "laser" && !(rpm > 0.0 && feed > 0.0) {
                continue;
            }
            c.insert("rpm".into(), json!((rpm * 10.0).round() / 10.0));
            c.insert("feed".into(), json!((feed * 100.0).round() / 100.0));
            c.insert("plunge_feed".into(), json!((if plunge > 0.0 { plunge } else { feed } * 100.0).round() / 100.0));
            cutting.push(Value::Object(c));
        }
        let number = t.get("post-process").and_then(|p| p.get("number")).and_then(Value::as_u64).filter(|n| *n > 0);
        if number.is_none() {
            unnumbered += 1;
        }
        let mut lt = Map::new();
        lt.insert("id".into(), json!(match number { Some(n) => format!("t{n}-{}", slug(&name)), None => format!("fusion-{}", slug(&name)) }));
        lt.insert("name".into(), json!(name));
        lt.insert("notes".into(), json!(notes));
        lt.insert("geometry".into(), Value::Object(geometry));
        lt.insert("cutting".into(), Value::Array(cutting));
        if let Some(n) = number {
            lt.insert("numbers".into(), json!([{"machine": machine, "number": n}]));
        }
        lt.insert("units".into(), json!(if name.contains('"') || !unit.starts_with("milli") { "in" } else { "mm" }));
        match groups.iter_mut().find(|(n, _)| n == group) {
            Some((_, ts)) => ts.push(Value::Object(lt)),
            None => groups.push((group.to_string(), vec![Value::Object(lt)])),
        }
    }
    if unnumbered > 0 {
        warnings.push(format!("{unnumbered} tool(s) have no tool number in Fusion; they come in without a rack slot."));
    }
    let root = json!({
        "version": 1,
        "materials": materials,
        "machines": [machine],
        "groups": groups.into_iter().map(|(n, ts)| json!({"name": n, "tools": ts})).collect::<Vec<_>>(),
    });
    if count_tools(&root) == 0 {
        return Err(format!("no usable tools found in this Fusion 360 library{}", if warnings.is_empty() { String::new() } else { format!(" ({})", warnings.join("; ")) }));
    }
    let text = serde_json::to_string(&root).unwrap();
    let lib = Library::parse(&text).map_err(|e| format!("the converted Fusion library isn't valid: {e}"))?;
    lib.check().map_err(|e| format!("the converted Fusion library isn't valid: {e}"))?;
    Ok(Imported { format: "Fusion 360 tool library", root, warnings })
}

fn tool_number(t: &Value, machine: &str) -> Option<u64> {
    t.get("numbers")?.as_array()?.iter().find(|n| n.get("machine").and_then(Value::as_str).is_some_and(|m| m.eq_ignore_ascii_case(machine)))?.get("number")?.as_u64()
}

/// Merge incoming into current: a tool with the same number on the machine (or the same id) is
/// replaced by the incoming one; other incoming tools are added. Returns the new text and
/// (replaced, added).
pub fn merge(current: &str, incoming: &Value, machine: &str) -> Result<(String, usize, usize), String> {
    let mut root: Value = if current.trim().is_empty() { json!({"version": 1, "materials": [], "machines": [], "groups": []}) } else { serde_json::from_str(current).map_err(|e| format!("the current tool library can't be read: {e}"))? };
    let (mut replaced, mut added) = (0, 0);
    {
        let obj = root.as_object_mut().ok_or("the current tool library isn't a JSON object")?;
        for key in ["materials", "machines", "groups"] {
            if !obj.get(key).is_some_and(Value::is_array) {
                obj.insert(key.into(), json!([]));
            }
        }
        for key in ["materials", "machines"] {
            let mut list: Vec<String> = obj[key].as_array().unwrap().iter().filter_map(Value::as_str).map(str::to_string).collect();
            for m in incoming.get(key).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                if !list.iter().any(|h| h.eq_ignore_ascii_case(m)) {
                    list.push(m.to_string());
                }
            }
            obj.insert(key.into(), json!(list));
        }
    }
    for g in incoming.get("groups").and_then(Value::as_array).into_iter().flatten() {
        let gname = g.get("name").and_then(Value::as_str).unwrap_or("Tools").to_string();
        for t in g.get("tools").and_then(Value::as_array).into_iter().flatten() {
            let num = tool_number(t, machine);
            let id = t.get("id").and_then(Value::as_str).map(str::to_string);
            let mut hit = false;
            for cg in root["groups"].as_array_mut().unwrap() {
                if let Some(ts) = cg.get_mut("tools").and_then(Value::as_array_mut) {
                    let before = ts.len();
                    ts.retain(|c| {
                        let same_num = num.is_some() && tool_number(c, machine) == num;
                        let same_id = id.is_some() && c.get("id").and_then(Value::as_str).map(str::to_string) == id;
                        !(same_num || same_id)
                    });
                    if ts.len() != before {
                        hit = true;
                    }
                }
            }
            if hit { replaced += 1 } else { added += 1 }
            let groups = root["groups"].as_array_mut().unwrap();
            let gi = match groups.iter().position(|cg| cg.get("name").and_then(Value::as_str) == Some(gname.as_str())) {
                Some(i) => i,
                None => {
                    groups.push(json!({"name": gname, "tools": []}));
                    groups.len() - 1
                }
            };
            groups[gi]["tools"].as_array_mut().ok_or("group tools")?.push(t.clone());
        }
    }
    let groups = root["groups"].as_array_mut().unwrap();
    groups.retain(|g| g.get("tools").and_then(Value::as_array).is_some_and(|t| !t.is_empty()));
    let mut seen = std::collections::BTreeSet::new();
    for g in groups.iter_mut() {
        for t in g["tools"].as_array_mut().unwrap() {
            let id = t.get("id").and_then(Value::as_str).unwrap_or("tool").to_string();
            let mut new = id.clone();
            let mut k = 2;
            while !seen.insert(new.clone()) {
                new = format!("{id}-{k}");
                k += 1;
            }
            if new != id {
                t["id"] = json!(new);
            }
        }
    }
    let text = serde_json::to_string_pretty(&root).map_err(|e| e.to_string())?;
    let lib = Library::parse(&text).map_err(|e| format!("the merged library isn't valid: {e}"))?;
    lib.check().map_err(|e| format!("the merged library isn't valid: {e}"))?;
    Ok((text + "\n", replaced, added))
}
