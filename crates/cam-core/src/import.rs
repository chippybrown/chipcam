//! Reads a SolidCraft design through `solidcraft-cli`, read-only: the .sc file is never saved or
//! changed. Two CLI runs: `document.inspect` for the bodies, then one script that asks for every
//! body's faces and edges, measures them and exports one OBJ mesh (`o <body name>` per body).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;

pub type V3 = [f64; 3];

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RawFace {
    pub name: String,
    pub normal: Option<V3>,
    pub centroid: V3,
    pub point: V3,
    pub area: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RawEdge {
    pub name: String,
    pub start: V3,
    pub mid: V3,
    pub end: V3,
    pub length: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Mesh {
    /// x, y, z per vertex, mm.
    pub positions: Vec<f32>,
    pub indices: Vec<u32>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BodyData {
    pub name: String,
    pub faces: Vec<RawFace>,
    pub edges: Vec<RawEdge>,
    pub bbox_min: V3,
    pub bbox_max: V3,
    pub mesh: Mesh,
}

/// Everything ChipCAM reads from a design. Serializable, so tests run from a captured copy
/// without SolidCraft installed.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ImportedDesign {
    pub name: String,
    pub source: String,
    pub bodies: Vec<BodyData>,
    /// Bodies left out (CAM copies from older workflows, hidden bodies) and why.
    pub skipped: Vec<(String, String)>,
}

/// Where solidcraft-cli is: `SOLIDCRAFT_CLI`, then PATH, then the usual install folders.
pub fn find_cli(explicit: Option<&Path>) -> Option<PathBuf> {
    if let Some(p) = explicit {
        return Some(p.to_path_buf());
    }
    if let Ok(p) = std::env::var("SOLIDCRAFT_CLI") {
        return Some(PathBuf::from(p));
    }
    let exe = if cfg!(windows) { "solidcraft-cli.exe" } else { "solidcraft-cli" };
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let c = dir.join(exe);
            if c.is_file() {
                return Some(c);
            }
        }
    }
    let mut guesses: Vec<PathBuf> = vec![];
    if cfg!(windows) {
        for base in ["ProgramFiles", "LOCALAPPDATA"] {
            if let Ok(b) = std::env::var(base) {
                guesses.push(Path::new(&b).join("SolidCraft").join(exe));
                guesses.push(Path::new(&b).join("Programs").join("SolidCraft").join(exe));
                guesses.push(Path::new(&b).join("SolidCraft").join("bin").join(exe));
            }
        }
    } else {
        guesses.push(PathBuf::from("/usr/local/bin").join(exe));
        guesses.push(PathBuf::from("/opt/solidcraft/bin").join(exe));
    }
    guesses.into_iter().find(|p| p.is_file())
}

fn run_cli(cli: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new(cli).args(args).output().map_err(|e| format!("couldn't start {}: {e}", cli.display()))?;
    if !out.status.success() {
        return Err(format!("solidcraft-cli {} failed: {}", args.first().unwrap_or(&""), String::from_utf8_lossy(&out.stderr).chars().take(2000).collect::<String>()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn v3(v: Option<&Value>) -> Option<V3> {
    let a = v?.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

/// True for bodies that are CAM copies made inside the design by older workflows (Arrange
/// Sheets' "Machining Sheets"), which ChipCAM replaces: "Left Side (Sheet 1)".
fn is_sheet_copy(name: &str) -> bool {
    let Some(open) = name.rfind(" (Sheet ") else { return false };
    let rest = &name[open + 8..];
    rest.ends_with(')') && rest[..rest.len() - 1].chars().all(|c| c.is_ascii_digit())
}

pub fn import_sc(cli: &Path, design: &Path) -> Result<ImportedDesign, String> {
    let d = design.to_string_lossy().to_string();
    let inspect: Value = serde_json::from_str(&run_cli(cli, &["exec", "--in", &d, "document.inspect", "{}"])?).map_err(|e| format!("document.inspect: {e}"))?;
    let mut names = vec![];
    let mut skipped = vec![];
    for b in inspect.get("bodies").and_then(Value::as_array).into_iter().flatten() {
        let Some(n) = b.get("name").and_then(Value::as_str) else { continue };
        if is_sheet_copy(n) {
            skipped.push((n.to_string(), "a machining-sheet copy from an older CAM run".to_string()));
        } else if b.get("visible").and_then(Value::as_bool) == Some(false) {
            skipped.push((n.to_string(), "hidden in the design".to_string()));
        } else {
            names.push(n.to_string());
        }
    }
    if names.is_empty() {
        return Err("the design has no visible bodies".into());
    }
    let tmp = std::env::temp_dir().join(format!("chipcam-{}-{}", std::process::id(), now_ms()));
    std::fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    let mut cmds = vec![];
    for n in &names {
        cmds.push(json!({"command": "model.faces", "params": {"body": n}}));
        cmds.push(json!({"command": "model.edges", "params": {"body": n}}));
    }
    cmds.push(json!({"command": "inspect.measure", "params": {"bodies": names}}));
    let script = tmp.join("read.json");
    std::fs::write(&script, json!({"commands": cmds}).to_string()).map_err(|e| e.to_string())?;
    let (obj, res) = (tmp.join("bodies.obj"), tmp.join("results.json"));
    let args = ["run", &script.to_string_lossy(), "--in", &d, "--results", "--quiet", "--json-out", &res.to_string_lossy(), "--out", &obj.to_string_lossy()].map(|s| s.to_string());
    run_cli(cli, &args.iter().map(String::as_str).collect::<Vec<_>>())?;
    let results: Value = serde_json::from_str(&std::fs::read_to_string(&res).map_err(|e| format!("results: {e}"))?).map_err(|e| format!("results: {e}"))?;
    let obj_text = std::fs::read_to_string(&obj).map_err(|e| format!("mesh: {e}"))?;
    let _ = std::fs::remove_dir_all(&tmp);
    let name = inspect.get("name").and_then(Value::as_str).unwrap_or("design").to_string();
    from_results(&name, &d, &names, &results, &obj_text, skipped)
}

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

/// Builds the design from the script's results (one entry per command) and the OBJ text.
pub fn from_results(name: &str, source: &str, names: &[String], results: &Value, obj: &str, skipped: Vec<(String, String)>) -> Result<ImportedDesign, String> {
    let steps: Vec<&Value> = match results {
        Value::Array(a) => a.iter().collect(),
        Value::Object(o) => o.get("results").and_then(Value::as_array).map(|a| a.iter().collect()).unwrap_or_default(),
        _ => vec![],
    };
    let res = |v: &Value| -> Value { v.get("result").cloned().unwrap_or_else(|| v.clone()) };
    let meshes = parse_obj(obj);
    let measure = steps.last().map(|v| res(v)).unwrap_or(Value::Null);
    let mut bodies = vec![];
    for (i, n) in names.iter().enumerate() {
        let (f, e) = (steps.get(2 * i).map(|v| res(v)), steps.get(2 * i + 1).map(|v| res(v)));
        let faces = f.as_ref().and_then(|f| f.get("faces")).and_then(Value::as_array).into_iter().flatten().filter_map(|f| {
            let planar = f.get("surface_type").and_then(Value::as_str) == Some("plane");
            Some(RawFace {
                name: f.get("name").and_then(Value::as_str).unwrap_or("").to_string(),
                normal: if planar { v3(f.get("plane_normal")) } else { None },
                centroid: v3(f.get("centroid"))?,
                point: v3(f.get("point")).or_else(|| v3(f.get("centroid")))?,
                area: f.get("area").and_then(Value::as_f64).unwrap_or(0.0),
            })
        }).collect();
        let edges = e.as_ref().and_then(|e| e.get("edges")).and_then(Value::as_array).into_iter().flatten().filter_map(|e| {
            let (start, end) = (v3(e.get("start"))?, v3(e.get("end"))?);
            let mid = v3(e.get("mid")).unwrap_or([(start[0] + end[0]) / 2.0, (start[1] + end[1]) / 2.0, (start[2] + end[2]) / 2.0]);
            let length = e.get("length").and_then(Value::as_f64).unwrap_or_else(|| ((end[0] - start[0]).powi(2) + (end[1] - start[1]).powi(2) + (end[2] - start[2]).powi(2)).sqrt());
            Some(RawEdge { name: e.get("name").and_then(Value::as_str).unwrap_or("").to_string(), start, mid, end, length })
        }).collect();
        let bb = measure.get("bodies").and_then(Value::as_array).into_iter().flatten().find(|b| b.get("name").or_else(|| b.get("body")).and_then(Value::as_str) == Some(n)).and_then(|b| b.get("bbox"));
        let mesh = meshes.iter().find(|(m, _)| m == n).map(|(_, m)| m.clone()).unwrap_or_default();
        let (lo, hi) = match (v3(bb.and_then(|b| b.get("min"))), v3(bb.and_then(|b| b.get("max")))) {
            (Some(lo), Some(hi)) => (lo, hi),
            _ => mesh_bounds(&mesh),
        };
        bodies.push(BodyData { name: n.clone(), faces, edges, bbox_min: lo, bbox_max: hi, mesh });
    }
    Ok(ImportedDesign { name: name.to_string(), source: source.to_string(), bodies, skipped })
}

pub fn mesh_bounds(m: &Mesh) -> (V3, V3) {
    let mut lo = [f64::MAX; 3];
    let mut hi = [f64::MIN; 3];
    for v in m.positions.chunks(3) {
        for k in 0..3 {
            lo[k] = lo[k].min(v[k] as f64);
            hi[k] = hi[k].max(v[k] as f64);
        }
    }
    (lo, hi)
}

/// OBJ to one mesh per `o` object, triangulating polygons as fans.
pub fn parse_obj(text: &str) -> Vec<(String, Mesh)> {
    let mut verts: Vec<[f32; 3]> = vec![];
    let mut out: Vec<(String, Vec<[usize; 3]>)> = vec![];
    for line in text.lines() {
        let line = line.trim();
        if let Some(n) = line.strip_prefix("o ").or_else(|| line.strip_prefix("g ")) {
            out.push((n.trim().to_string(), vec![]));
        } else if let Some(r) = line.strip_prefix("v ") {
            let c: Vec<f32> = r.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            if c.len() >= 3 {
                verts.push([c[0], c[1], c[2]]);
            }
        } else if let Some(r) = line.strip_prefix("f ") {
            let idx: Vec<usize> = r.split_whitespace().filter_map(|t| t.split('/').next()?.parse::<i64>().ok()).map(|i| if i < 0 { (verts.len() as i64 + i) as usize } else { (i - 1) as usize }).collect();
            if out.is_empty() {
                out.push(("Body".into(), vec![]));
            }
            if let Some((_, tris)) = out.last_mut() {
                for k in 1..idx.len().saturating_sub(1) {
                    tris.push([idx[0], idx[k], idx[k + 1]]);
                }
            }
        }
    }
    out.into_iter().map(|(n, tris)| {
        // Re-index each object's vertices from 0.
        let mut map = std::collections::HashMap::new();
        let mut m = Mesh::default();
        for t in tris {
            for v in t {
                let k = *map.entry(v).or_insert_with(|| {
                    let p = verts.get(v).copied().unwrap_or([0.0; 3]);
                    m.positions.extend_from_slice(&p);
                    (m.positions.len() / 3 - 1) as u32
                });
                m.indices.push(k);
            }
        }
        (n, m)
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sheet_copies_are_recognised() {
        assert!(is_sheet_copy("Left Side (Sheet 1)"));
        assert!(is_sheet_copy("Back (Sheet 12)"));
        assert!(!is_sheet_copy("Left Side"));
        assert!(!is_sheet_copy("Shelf (Sheet A)"));
    }
    #[test]
    fn obj_objects_split() {
        let m = parse_obj("o A\nv 0 0 0\nv 1 0 0\nv 0 1 0\nv 1 1 0\nf 1 2 4 3\no B\nv 5 5 5\nv 6 5 5\nv 5 6 5\nf 5 6 7\n");
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].1.indices.len(), 6);
        assert_eq!(m[1].1.positions.len(), 9);
    }
}
