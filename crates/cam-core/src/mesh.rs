//! Triangle meshes for 3D relief machining: STL and 3MF reading, placement on
//! the stock, sampling from above, and a drop-cutter that sets the lowest
//! gouge-free tip height of a ball-nose, tapered ball-nose or flat end mill.

use chipcam_engine::ops::{Tool, ToolKind};
use chipcam_engine::relief::Heightmap;
use std::collections::HashMap;

/// A triangle mesh in millimetres.
#[derive(Clone, Debug, Default)]
pub struct TriMesh {
    pub verts: Vec<[f64; 3]>,
    pub tris: Vec<[usize; 3]>,
}

impl TriMesh {
    pub fn bbox(&self) -> Option<([f64; 3], [f64; 3])> {
        if self.verts.is_empty() {
            return None;
        }
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for v in &self.verts {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        Some((lo, hi))
    }

    /// Scale and shift so the XY box fills `[x, x+sx] × [y, y+sy]` and Z runs
    /// from `z_top - depth` to `z_top` (the relief's highest point).
    pub fn place_on_stock(&self, x: f64, y: f64, sx: f64, sy: f64, depth: f64, z_top: f64) -> Result<TriMesh, String> {
        let (lo, hi) = self.bbox().ok_or("the mesh has no vertices")?;
        let (wx, wy, wz) = (hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]);
        if !(wx > 0.0 && wy > 0.0) {
            return Err("the mesh has no extent in X or Y".into());
        }
        if !(sx > 0.0 && sy > 0.0 && depth > 0.0) {
            return Err("X/Y size and Z depth must be above 0".into());
        }
        let zx = if wz > 1e-12 { depth / wz } else { 1.0 };
        let verts = self
            .verts
            .iter()
            .map(|v| {
                [
                    x + (v[0] - lo[0]) / wx * sx,
                    y + (v[1] - lo[1]) / wy * sy,
                    z_top - depth + (v[2] - lo[2]) * zx,
                ]
            })
            .collect();
        Ok(TriMesh { verts, tris: self.tris.clone() })
    }

    /// Highest surface Z at each grid point, `None` where no triangle covers it.
    pub fn sample_z(&self, nx: usize, ny: usize, x0: f64, y0: f64, d: f64) -> Vec<Option<f64>> {
        let mut s = vec![None; nx * ny];
        for t in &self.tris {
            let p = t.map(|i| self.verts[i]);
            raster_tri(&p, nx, ny, x0, y0, d, |i, j, z| {
                let c = &mut s[j * nx + i];
                *c = Some(c.map_or(z, |o: f64| o.max(z)));
            });
        }
        s
    }
}

fn raster_tri(p: &[[f64; 3]; 3], nx: usize, ny: usize, x0: f64, y0: f64, d: f64, mut hit: impl FnMut(usize, usize, f64)) {
    let (x, y) = (p.map(|v| v[0]), p.map(|v| v[1]));
    let det = (y[1] - y[2]) * (x[0] - x[2]) + (x[2] - x[1]) * (y[0] - y[2]);
    if det.abs() < 1e-18 {
        return;
    }
    let lo = |v: [f64; 3]| v.iter().copied().fold(f64::MAX, f64::min);
    let hi = |v: [f64; 3]| v.iter().copied().fold(f64::MIN, f64::max);
    let i0 = ((lo(x) - x0) / d).ceil().max(0.0);
    let i1 = ((hi(x) - x0) / d).floor().min(nx as f64 - 1.0);
    let j0 = ((lo(y) - y0) / d).ceil().max(0.0);
    let j1 = ((hi(y) - y0) / d).floor().min(ny as f64 - 1.0);
    if i1 < i0 || j1 < j0 {
        return;
    }
    for j in j0 as usize..=j1 as usize {
        let py = y0 + j as f64 * d;
        for i in i0 as usize..=i1 as usize {
            let px = x0 + i as f64 * d;
            let l0 = ((y[1] - y[2]) * (px - x[2]) + (x[2] - x[1]) * (py - y[2])) / det;
            let l1 = ((y[2] - y[0]) * (px - x[2]) + (x[0] - x[2]) * (py - y[2])) / det;
            let l2 = 1.0 - l0 - l1;
            if l0 < -1e-9 || l1 < -1e-9 || l2 < -1e-9 {
                continue;
            }
            hit(i, j, l0 * p[0][2] + l1 * p[1][2] + l2 * p[2][2]);
        }
    }
}

/// Read an STL (binary or ASCII) or 3MF file.
pub fn load_mesh_bytes(name: &str, bytes: &[u8]) -> Result<TriMesh, String> {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".3mf") || bytes.starts_with(b"PK") {
        parse_3mf(bytes)
    } else {
        parse_stl(bytes)
    }
}

pub fn parse_stl(bytes: &[u8]) -> Result<TriMesh, String> {
    if looks_ascii_stl(bytes) {
        parse_stl_ascii(bytes)
    } else {
        parse_stl_binary(bytes)
    }
}

fn looks_ascii_stl(bytes: &[u8]) -> bool {
    let head = std::str::from_utf8(&bytes[..bytes.len().min(80)]).unwrap_or("");
    let t = head.trim_start();
    if !t.to_ascii_lowercase().starts_with("solid") {
        return false;
    }
    // Binary STLs can start with "solid" in the 80-byte header. A real ASCII
    // file has "facet" in the first kilobyte and a length that is not a binary STL.
    let probe = std::str::from_utf8(&bytes[..bytes.len().min(1024)]).unwrap_or("");
    probe.to_ascii_lowercase().contains("facet")
}

fn parse_stl_binary(bytes: &[u8]) -> Result<TriMesh, String> {
    if bytes.len() < 84 {
        return Err("STL is too short".into());
    }
    let n = u32::from_le_bytes(bytes[80..84].try_into().unwrap()) as usize;
    let need = 84 + n.saturating_mul(50);
    if bytes.len() < need {
        return Err(format!("binary STL claims {n} triangles but the file is truncated"));
    }
    let f = |o: usize| f32::from_le_bytes(bytes[o..o + 4].try_into().unwrap()) as f64;
    let mut mesh = TriMesh::default();
    let mut index: HashMap<(i64, i64, i64), usize> = HashMap::new();
    let key = |v: [f64; 3]| ((v[0] * 1e6).round() as i64, (v[1] * 1e6).round() as i64, (v[2] * 1e6).round() as i64);
    for t in 0..n {
        let b = 84 + 50 * t + 12;
        let mut ids = [0usize; 3];
        for v in 0..3 {
            let p = [f(b + 12 * v), f(b + 12 * v + 4), f(b + 12 * v + 8)];
            let k = key(p);
            ids[v] = *index.entry(k).or_insert_with(|| {
                mesh.verts.push(p);
                mesh.verts.len() - 1
            });
        }
        if ids[0] != ids[1] && ids[1] != ids[2] && ids[2] != ids[0] {
            mesh.tris.push(ids);
        }
    }
    if mesh.tris.is_empty() {
        return Err("STL has no triangles".into());
    }
    Ok(mesh)
}

fn parse_stl_ascii(bytes: &[u8]) -> Result<TriMesh, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "ASCII STL is not UTF-8")?;
    let mut mesh = TriMesh::default();
    let mut verts = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        let lower = l.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("vertex") {
            let nums: Vec<f64> = rest.split_whitespace().filter_map(|s| s.parse().ok()).collect();
            if nums.len() >= 3 {
                verts.push([nums[0], nums[1], nums[2]]);
            }
        } else if lower.starts_with("endfacet") || lower.starts_with("endloop") {
            if verts.len() >= 3 {
                let i = mesh.verts.len();
                mesh.verts.extend_from_slice(&verts[..3]);
                mesh.tris.push([i, i + 1, i + 2]);
            }
            verts.clear();
        }
    }
    if mesh.tris.is_empty() {
        return Err("ASCII STL has no triangles".into());
    }
    Ok(mesh)
}

/// 3MF: a ZIP whose `3D/*.model` holds vertices and triangles.
pub fn parse_3mf(bytes: &[u8]) -> Result<TriMesh, String> {
    let files = unzip(bytes)?;
    let model = files
        .iter()
        .find(|(n, _)| {
            let l = n.replace('\\', "/").to_ascii_lowercase();
            l.ends_with(".model") || l.contains("3dmodel.model")
        })
        .ok_or_else(|| format!("3MF has no 3D model part (files: {})", files.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ")))?;
    parse_3mf_model(std::str::from_utf8(&model.1).map_err(|_| "3MF model is not UTF-8")?)
}

fn parse_3mf_model(xml: &str) -> Result<TriMesh, String> {
    let mut mesh = TriMesh::default();
    // Objects are concatenated; each object's vertices are local to that object.
    let mut obj_base = 0usize;
    let mut in_vertices = false;
    for raw in xml.split('<') {
        let tag = raw.split('>').next().unwrap_or("").trim();
        if tag.starts_with("vertices") {
            in_vertices = true;
            obj_base = mesh.verts.len();
            continue;
        }
        if tag.starts_with("/vertices") {
            in_vertices = false;
            continue;
        }
        if in_vertices && (tag.starts_with("vertex ") || tag.starts_with("vertex/")) {
            let x = attr(tag, "x").ok_or("3MF vertex missing x")?;
            let y = attr(tag, "y").ok_or("3MF vertex missing y")?;
            let z = attr(tag, "z").ok_or("3MF vertex missing z")?;
            mesh.verts.push([x, y, z]);
        } else if tag.starts_with("triangle ") || tag.starts_with("triangle/") {
            let v1 = attr_u(tag, "v1").ok_or("3MF triangle missing v1")? + obj_base;
            let v2 = attr_u(tag, "v2").ok_or("3MF triangle missing v2")? + obj_base;
            let v3 = attr_u(tag, "v3").ok_or("3MF triangle missing v3")? + obj_base;
            if v1 < mesh.verts.len() && v2 < mesh.verts.len() && v3 < mesh.verts.len() {
                mesh.tris.push([v1, v2, v3]);
            }
        } else if tag.starts_with("object ") || tag == "object" {
            obj_base = mesh.verts.len();
        }
    }
    if mesh.tris.is_empty() {
        return Err("3MF has no triangles".into());
    }
    Ok(mesh)
}

fn attr(tag: &str, name: &str) -> Option<f64> {
    attr_str(tag, name)?.parse().ok()
}
fn attr_u(tag: &str, name: &str) -> Option<usize> {
    attr_str(tag, name)?.parse().ok()
}
fn attr_str<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    for quote in ['"', '\''] {
        let key = format!("{name}={quote}");
        if let Some(i) = tag.find(&key) {
            let rest = &tag[i + key.len()..];
            if let Some(j) = rest.find(quote) {
                return Some(&rest[..j]);
            }
        }
    }
    None
}

/// Minimal ZIP reader: stored (0) and deflate (8) entries.
fn unzip(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 30 <= bytes.len() {
        if &bytes[i..i + 4] != b"PK\x03\x04" {
            break;
        }
        let method = u16::from_le_bytes(bytes[i + 8..i + 10].try_into().unwrap());
        let comp = u32::from_le_bytes(bytes[i + 18..i + 22].try_into().unwrap()) as usize;
        let uncomp = u32::from_le_bytes(bytes[i + 22..i + 26].try_into().unwrap()) as usize;
        let nlen = u16::from_le_bytes(bytes[i + 26..i + 28].try_into().unwrap()) as usize;
        let xlen = u16::from_le_bytes(bytes[i + 28..i + 30].try_into().unwrap()) as usize;
        let name_at = i + 30;
        let data_at = name_at + nlen + xlen;
        if data_at + comp > bytes.len() {
            return Err("3MF ZIP is truncated".into());
        }
        let name = String::from_utf8_lossy(&bytes[name_at..name_at + nlen]).into_owned();
        let payload = &bytes[data_at..data_at + comp];
        let data = match method {
            0 => payload.to_vec(),
            8 => miniz_oxide::inflate::decompress_to_vec_with_limit(payload, uncomp.max(1) * 2 + 1024)
                .map_err(|e| format!("3MF deflate: {e:?}"))?,
            other => return Err(format!("3MF ZIP compression {other} is not supported")),
        };
        if !name.ends_with('/') {
            out.push((name, data));
        }
        i = data_at + comp;
    }
    if out.is_empty() {
        return Err("not a 3MF/ZIP file".into());
    }
    Ok(out)
}

/// Height map of the mesh from above, floor where nothing is hit.
pub fn heightmap_from_mesh(mesh: &TriMesh, x0: f64, y0: f64, sx: f64, sy: f64, d: f64, floor: f64) -> Heightmap {
    let nx = (sx / d).ceil().max(1.0) as usize + 1;
    let ny = (sy / d).ceil().max(1.0) as usize + 1;
    let samples = mesh.sample_z(nx, ny, x0, y0, d);
    let z: Vec<f64> = samples.into_iter().map(|s| s.unwrap_or(floor)).collect();
    Heightmap { nx, ny, x0, y0, d, floor, z }
}

/// Height map from a grayscale image: white at `z_top`, black `depth` below.
pub fn heightmap_from_gray(px: &[u16], w: usize, h: usize, x: f64, y: f64, sx: f64, sy: f64, depth: f64, z_top: f64, d: f64) -> Heightmap {
    let nx = (sx / d).ceil().max(1.0) as usize + 1;
    let ny = (sy / d).ceil().max(1.0) as usize + 1;
    let floor = z_top - depth;
    let mut z = Vec::with_capacity(nx * ny);
    for j in 0..ny {
        for i in 0..nx {
            let u = if sx > 0.0 { (i as f64 * d / sx) * (w.saturating_sub(1) as f64) } else { 0.0 };
            // Image rows run top-down; stock Y runs bottom-up.
            let v = if sy > 0.0 { (1.0 - j as f64 * d / sy) * (h.saturating_sub(1) as f64) } else { 0.0 };
            let g = sample_gray(px, w, h, u, v);
            z.push(floor + g * depth);
        }
    }
    Heightmap { nx, ny, x0: x, y0: y, d, floor, z }
}

fn sample_gray(px: &[u16], w: usize, h: usize, x: f64, y: f64) -> f64 {
    if w == 0 || h == 0 {
        return 0.0;
    }
    let x = x.clamp(0.0, (w - 1) as f64);
    let y = y.clamp(0.0, (h - 1) as f64);
    let (i, j) = (x.floor() as usize, y.floor() as usize);
    let (i1, j1) = ((i + 1).min(w - 1), (j + 1).min(h - 1));
    let (tx, ty) = (x - i as f64, y - j as f64);
    let p = |i: usize, j: usize| px[j * w + i] as f64 / 65535.0;
    let a = p(i, j) * (1.0 - tx) + p(i1, j) * tx;
    let b = p(i, j1) * (1.0 - tx) + p(i1, j1) * tx;
    a * (1.0 - ty) + b * ty
}

/// Convert a height map into a triangle mesh (two triangles per cell).
pub fn mesh_from_heightmap(hm: &Heightmap) -> TriMesh {
    let mut verts = Vec::with_capacity(hm.nx * hm.ny);
    for j in 0..hm.ny {
        for i in 0..hm.nx {
            verts.push([hm.x(i), hm.y(j), hm.z[j * hm.nx + i]]);
        }
    }
    let mut tris = Vec::with_capacity((hm.nx - 1) * (hm.ny - 1) * 2);
    for j in 0..hm.ny - 1 {
        for i in 0..hm.nx - 1 {
            let a = j * hm.nx + i;
            let b = a + 1;
            let c = a + hm.nx;
            let d = c + 1;
            tris.push([a, b, d]);
            tris.push([a, d, c]);
        }
    }
    TriMesh { verts, tris }
}

// ----------------------------------------------------------- drop-cutter ----

/// Spatial hash of triangles, for drop-cutter queries.
pub struct DropCutter<'a> {
    mesh: &'a TriMesh,
    tool: Tool,
    allowance: f64,
    cell: f64,
    bins: HashMap<(i32, i32), Vec<usize>>,
    floor: f64,
}

impl<'a> DropCutter<'a> {
    pub fn new(mesh: &'a TriMesh, tool: Tool, allowance: f64, floor: f64) -> Self {
        let reach = tool_reach(&tool) + allowance.max(0.0);
        let cell = (reach * 2.0).max(1.0);
        let mut bins: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (ti, t) in mesh.tris.iter().enumerate() {
            let p = t.map(|i| mesh.verts[i]);
            let minx = p.iter().map(|v| v[0]).fold(f64::MAX, f64::min) - reach;
            let maxx = p.iter().map(|v| v[0]).fold(f64::MIN, f64::max) + reach;
            let miny = p.iter().map(|v| v[1]).fold(f64::MAX, f64::min) - reach;
            let maxy = p.iter().map(|v| v[1]).fold(f64::MIN, f64::max) + reach;
            let i0 = (minx / cell).floor() as i32;
            let i1 = (maxx / cell).floor() as i32;
            let j0 = (miny / cell).floor() as i32;
            let j1 = (maxy / cell).floor() as i32;
            for j in j0..=j1 {
                for i in i0..=i1 {
                    bins.entry((i, j)).or_default().push(ti);
                }
            }
        }
        DropCutter { mesh, tool, allowance: allowance.max(0.0), cell, bins, floor }
    }

    /// Lowest gouge-free tip Z at `(x, y)`. Outside the mesh the tip may go to `floor`.
    pub fn tip_z(&self, x: f64, y: f64) -> f64 {
        let i = (x / self.cell).floor() as i32;
        let j = (y / self.cell).floor() as i32;
        let mut best = self.floor + self.allowance;
        let Some(list) = self.bins.get(&(i, j)) else { return best };
        for &ti in list {
            let t = self.mesh.tris[ti];
            let p = t.map(|k| self.mesh.verts[k]);
            best = best.max(drop_on_triangle(&self.tool, self.allowance, x, y, &p));
        }
        best
    }
}

fn tool_reach(tool: &Tool) -> f64 {
    match tool.kind {
        ToolKind::TaperedBallNose => tool.radius().max(tool.tip_radius),
        _ => tool.radius(),
    }
}

/// Tip Z so the tool, grown by `allowance`, just touches the triangle.
pub fn drop_on_triangle(tool: &Tool, allowance: f64, x: f64, y: f64, p: &[[f64; 3]; 3]) -> f64 {
    let a = allowance.max(0.0);
    match tool.kind {
        ToolKind::BallNose => drop_ball(tool.radius() + a, x, y, p) - a,
        ToolKind::TaperedBallNose => drop_tapered(tool, a, x, y, p),
        ToolKind::EndMill | ToolKind::BullNose | ToolKind::Drill => drop_flat(tool.radius() + a, x, y, p) + a,
        _ => drop_ball(tool.radius() + a, x, y, p) - a,
    }
}

fn drop_flat(r: f64, x: f64, y: f64, p: &[[f64; 3]; 3]) -> f64 {
    // Highest surface point of the triangle inside the tool disk.
    let mut best = f64::NEG_INFINITY;
    for v in p {
        if (v[0] - x).hypot(v[1] - y) <= r + 1e-12 {
            best = best.max(v[2]);
        }
    }
    for e in 0..3 {
        best = best.max(edge_max_in_disk(p[e], p[(e + 1) % 3], x, y, r));
    }
    if point_in_tri_xy(x, y, p) {
        if let Some(z) = plane_z(p, x, y) {
            best = best.max(z);
        }
    }
    best
}

fn edge_max_in_disk(a: [f64; 3], b: [f64; 3], x: f64, y: f64, r: f64) -> f64 {
    // Sample the segment; the height is linear so endpoints of the clipped
    // segment hold the max, plus any vertex already checked.
    let mut best = f64::NEG_INFINITY;
    let n = 8;
    for k in 0..=n {
        let t = k as f64 / n as f64;
        let px = a[0] + (b[0] - a[0]) * t;
        let py = a[1] + (b[1] - a[1]) * t;
        if (px - x).hypot(py - y) <= r + 1e-12 {
            best = best.max(a[2] + (b[2] - a[2]) * t);
        }
    }
    best
}

fn drop_ball(r: f64, x: f64, y: f64, p: &[[f64; 3]; 3]) -> f64 {
    let mut best = f64::NEG_INFINITY;
    for v in p {
        best = best.max(ball_vertex(r, x, y, *v));
    }
    for e in 0..3 {
        best = best.max(ball_edge(r, x, y, p[e], p[(e + 1) % 3]));
    }
    best = best.max(ball_face(r, x, y, p));
    best
}

fn ball_vertex(r: f64, x: f64, y: f64, v: [f64; 3]) -> f64 {
    let d2 = (x - v[0]).powi(2) + (y - v[1]).powi(2);
    if d2 > r * r {
        return f64::NEG_INFINITY;
    }
    v[2] + (r * r - d2).max(0.0).sqrt() - r
}

fn ball_edge(r: f64, x: f64, y: f64, a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let dd = d[0] * d[0] + d[1] * d[1] + d[2] * d[2];
    if dd < 1e-24 {
        return ball_vertex(r, x, y, a);
    }
    // | (C - A) × D |^2 = r^2 |D|^2, C = (x, y, zc), quadratic in zc.
    let ux = x - a[0];
    let uy = y - a[1];
    // cross = (uy*dz - uz*dy, uz*dx - ux*dz, ux*dy - uy*dx), uz = zc - az
    // |c|^2 = A uz^2 + B uz + C
    let (dx, dy, dz) = (d[0], d[1], d[2]);
    let qa = dy * dy + dx * dx;
    let qb = -2.0 * (uy * dz * dy + ux * dz * dx);
    let qc = (uy * dz).powi(2) + (ux * dz).powi(2) + (ux * dy - uy * dx).powi(2);
    // Wait: |cross|^2 expansion:
    // cx = uy*dz - uz*dy
    // cy = uz*dx - ux*dz
    // cz = ux*dy - uy*dx
    // |c|^2 = (uy dz - uz dy)^2 + (uz dx - ux dz)^2 + cz^2
    // = uz^2 (dy^2+dx^2) + uz (-2 uy dz dy - 2 ux dz dx) + (uy dz)^2 + (ux dz)^2 + cz^2
    let rhs = r * r * dd;
    let aa = qa;
    let bb = qb;
    let cc = qc - rhs;
    let mut best = f64::NEG_INFINITY;
    if aa.abs() < 1e-18 {
        if bb.abs() > 1e-18 {
            let uz = -cc / bb;
            best = best.max(consider_edge_hit(r, x, y, a, d, dd, uz));
        }
    } else {
        let disc = bb * bb - 4.0 * aa * cc;
        if disc >= 0.0 {
            let s = disc.sqrt();
            for uz in [(-bb + s) / (2.0 * aa), (-bb - s) / (2.0 * aa)] {
                best = best.max(consider_edge_hit(r, x, y, a, d, dd, uz));
            }
        }
    }
    best
}

fn consider_edge_hit(r: f64, x: f64, y: f64, a: [f64; 3], d: [f64; 3], dd: f64, uz: f64) -> f64 {
    let zc = uz + a[2];
    let c = [x, y, zc];
    let t = ((c[0] - a[0]) * d[0] + (c[1] - a[1]) * d[1] + (c[2] - a[2]) * d[2]) / dd;
    if !(0.0..=1.0).contains(&t) {
        return f64::NEG_INFINITY;
    }
    let q = [a[0] + t * d[0], a[1] + t * d[1], a[2] + t * d[2]];
    // Contact from above: centre at or above the contact.
    if zc + 1e-9 < q[2] {
        return f64::NEG_INFINITY;
    }
    zc - r
}

fn ball_face(r: f64, x: f64, y: f64, p: &[[f64; 3]; 3]) -> f64 {
    let n = tri_normal(p);
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if len < 1e-18 {
        return f64::NEG_INFINITY;
    }
    let mut nn = [n[0] / len, n[1] / len, n[2] / len];
    if nn[2] < 0.0 {
        nn = [-nn[0], -nn[1], -nn[2]];
    }
    if nn[2] < 1e-8 {
        return f64::NEG_INFINITY;
    }
    // Sphere centre sits r along the outward normal from the contact.
    let cx = x;
    let cy = y;
    let contact = [cx - r * nn[0], cy - r * nn[1]];
    if !point_in_tri_xy(contact[0], contact[1], p) {
        return f64::NEG_INFINITY;
    }
    let Some(cz) = plane_z(p, contact[0], contact[1]) else { return f64::NEG_INFINITY };
    let zc = cz + r * nn[2];
    zc - r
}

fn drop_tapered(tool: &Tool, allowance: f64, x: f64, y: f64, p: &[[f64; 3]; 3]) -> f64 {
    // Gouge-free: tip_z >= z_s - profile_height(d) over the grown tool.
    // Sample the triangle densely and take the max. Combined with the ball-tip
    // analytic drop this stays on the safe side of the surface.
    let rt = tool.tip_radius.max(1e-6) + allowance;
    let mut best = drop_ball(rt, x, y, p) - allowance;
    let reach = tool.radius() + allowance;
    let steps = 10;
    for i in 0..=steps {
        for j in 0..=steps - i {
            let b0 = i as f64 / steps as f64;
            let b1 = j as f64 / steps as f64;
            let b2 = 1.0 - b0 - b1;
            let sx = b0 * p[0][0] + b1 * p[1][0] + b2 * p[2][0];
            let sy = b0 * p[0][1] + b1 * p[1][1] + b2 * p[2][1];
            let sz = b0 * p[0][2] + b1 * p[1][2] + b2 * p[2][2];
            let d = (sx - x).hypot(sy - y);
            if d <= reach + 1e-12 {
                let grown = profile_height_grown(tool, d, allowance);
                best = best.max(sz - grown);
            }
        }
    }
    best
}

fn profile_height_grown(tool: &Tool, dist: f64, allowance: f64) -> f64 {
    if allowance <= 1e-12 {
        return tool.profile_height(dist);
    }
    // Offset the cutter by `allowance` (Minkowski sum with a ball).
    let r = tool.radius();
    let (lo, hi) = ((dist - allowance).max(0.0), (dist + allowance).min(r));
    let n = 16;
    (0..=n)
        .map(|k| lo + (hi - lo) * k as f64 / n as f64)
        .map(|q| tool.profile_height(q) - (allowance * allowance - (dist - q).powi(2)).max(0.0).sqrt())
        .fold(f64::MAX, f64::min)
        .max(0.0)
}

fn tri_normal(p: &[[f64; 3]; 3]) -> [f64; 3] {
    let u = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let v = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
}

fn plane_z(p: &[[f64; 3]; 3], x: f64, y: f64) -> Option<f64> {
    let n = tri_normal(p);
    if n[2].abs() < 1e-18 {
        return None;
    }
    Some(p[0][2] - (n[0] * (x - p[0][0]) + n[1] * (y - p[0][1])) / n[2])
}

fn point_in_tri_xy(x: f64, y: f64, p: &[[f64; 3]; 3]) -> bool {
    let (x0, y0) = (p[0][0], p[0][1]);
    let (x1, y1) = (p[1][0], p[1][1]);
    let (x2, y2) = (p[2][0], p[2][1]);
    let det = (y1 - y2) * (x0 - x2) + (x2 - x1) * (y0 - y2);
    if det.abs() < 1e-18 {
        return false;
    }
    let l0 = ((y1 - y2) * (x - x2) + (x2 - x1) * (y - y2)) / det;
    let l1 = ((y2 - y0) * (x - x2) + (x0 - x2) * (y - y2)) / det;
    let l2 = 1.0 - l0 - l1;
    l0 >= -1e-9 && l1 >= -1e-9 && l2 >= -1e-9
}

/// Write a binary STL (for samples and tests).
pub fn write_stl_binary(mesh: &TriMesh) -> Vec<u8> {
    let mut b = vec![0u8; 80];
    b.extend_from_slice(&(mesh.tris.len() as u32).to_le_bytes());
    for t in &mesh.tris {
        let p = t.map(|i| mesh.verts[i]);
        let n = tri_normal(&p);
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-18);
        for k in 0..3 {
            b.extend_from_slice(&((n[k] / len) as f32).to_le_bytes());
        }
        for v in p {
            for k in 0..3 {
                b.extend_from_slice(&(v[k] as f32).to_le_bytes());
            }
        }
        b.extend_from_slice(&0u16.to_le_bytes());
    }
    b
}

/// A carved plaque: rounded panel with a raised beast-like relief (sample job).
pub fn sample_relief_mesh(nx: usize, ny: usize) -> TriMesh {
    let nx = nx.max(8);
    let ny = ny.max(8);
    let mut hm_z = vec![0.0; nx * ny];
    for j in 0..ny {
        for i in 0..nx {
            let u = i as f64 / (nx - 1) as f64;
            let v = j as f64 / (ny - 1) as f64;
            hm_z[j * nx + i] = sample_relief_height(u, v);
        }
    }
    let mut verts = Vec::new();
    for j in 0..ny {
        for i in 0..nx {
            verts.push([i as f64, j as f64, hm_z[j * nx + i]]);
        }
    }
    let mut tris = Vec::new();
    for j in 0..ny - 1 {
        for i in 0..nx - 1 {
            let a = j * nx + i;
            tris.push([a, a + 1, a + 1 + nx]);
            tris.push([a, a + 1 + nx, a + nx]);
        }
    }
    TriMesh { verts, tris }
}

/// Height 0..1 of the sample relief in unit UV.
pub fn sample_relief_height(u: f64, v: f64) -> f64 {
    let x = u * 2.0 - 1.0;
    let y = v * 2.0 - 1.0;
    // Plaque dome.
    let plaque = (1.0 - (x * x * 0.85 + y * y * 1.05)).max(0.0).powf(0.65) * 0.22;
    // Body.
    let body = ((x + 0.05) / 0.42).powi(2) + ((y + 0.02) / 0.28).powi(2);
    let body_h = (1.0 - body).max(0.0).sqrt() * 0.55;
    // Head.
    let head = ((x - 0.38) / 0.20).powi(2) + ((y - 0.10) / 0.18).powi(2);
    let head_h = (1.0 - head).max(0.0).sqrt() * 0.62;
    // Mane / ruff.
    let mane = ((x - 0.22) / 0.28).powi(2) + ((y - 0.08) / 0.30).powi(2);
    let mane_h = (1.0 - mane).max(0.0) * 0.28;
    // Haunch.
    let haunch = ((x + 0.38) / 0.22).powi(2) + ((y + 0.06) / 0.24).powi(2);
    let haunch_h = (1.0 - haunch).max(0.0).sqrt() * 0.48;
    // Legs.
    let mut legs: f64 = 0.0;
    for (lx, ly) in [(-0.22, -0.32), (0.05, -0.34), (-0.40, -0.28), (0.28, -0.30)] {
        let d = ((x - lx) / 0.07).powi(2) + ((y - ly) / 0.16).powi(2);
        legs = legs.max((1.0 - d).max(0.0) * 0.32);
    }
    // Tail curl.
    let tail = ((x + 0.62) / 0.16).powi(2) + ((y - 0.18) / 0.10).powi(2);
    let tail_h = (1.0 - tail).max(0.0) * 0.30;
    // Ear.
    let ear = ((x - 0.42) / 0.07).powi(2) + ((y - 0.28) / 0.10).powi(2);
    let ear_h = (1.0 - ear).max(0.0) * 0.40;
    (plaque + body_h + head_h + mane_h + haunch_h + legs + tail_h + ear_h).clamp(0.0, 1.0)
}

/// Build a stored (uncompressed) ZIP, used to write a tiny 3MF in tests.
pub fn write_zip_stored(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let off = out.len() as u32;
        let crc = crc32(data);
        out.extend_from_slice(b"PK\x03\x04");
        out.extend_from_slice(&20u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&crc.to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(&(name.len() as u16).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        central.extend_from_slice(b"PK\x01\x02");
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(name.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&off.to_le_bytes());
        central.extend_from_slice(name.as_bytes());
    }
    let central_off = out.len() as u32;
    let n = files.len() as u16;
    out.extend_from_slice(&central);
    out.extend_from_slice(b"PK\x05\x06");
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&n.to_le_bytes());
    out.extend_from_slice(&(central.len() as u32).to_le_bytes());
    out.extend_from_slice(&central_off.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data {
        c ^= b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
        }
    }
    !c
}

/// Tiny 3MF of a unit tetra-like roof, for tests.
pub fn sample_3mf_pyramid() -> Vec<u8> {
    let model = br#"<?xml version="1.0"?>
<model unit="millimeter">
 <resources>
  <object id="1" type="model">
   <mesh>
    <vertices>
     <vertex x="0" y="0" z="0"/>
     <vertex x="10" y="0" z="0"/>
     <vertex x="10" y="10" z="0"/>
     <vertex x="0" y="10" z="0"/>
     <vertex x="5" y="5" z="4"/>
    </vertices>
    <triangles>
     <triangle v1="0" v2="1" v3="4"/>
     <triangle v1="1" v2="2" v3="4"/>
     <triangle v1="2" v2="3" v3="4"/>
     <triangle v1="3" v2="0" v3="4"/>
     <triangle v1="0" v2="2" v3="1"/>
     <triangle v1="0" v2="3" v3="2"/>
    </triangles>
   </mesh>
  </object>
 </resources>
</model>"#;
    write_zip_stored(&[("3D/3dmodel.model", model)])
}
