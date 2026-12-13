//! Panels laid flat: ChipCAM nesting's face-up choice and loop extraction give each panel its cut
//! outline and pocket floors (with depths), in a canonical frame: machined side up (+Z), long
//! axis along Y (grain along the 96 in side), lower-left corner at (0, 0), bottom at Z 0.
//! Placements (`project::Placement`) turn and move that frame onto a sheet.

use crate::geom::{self, inscribed_diameter, loop_points, regions};
use crate::import::{BodyData, ImportedDesign, Mesh};
use chipcam_engine::{Region, P2};
use serde::Serialize;
use chipcam_nesting::geom::{axis_of, corners, Mat34, V3};
use chipcam_nesting::plan::{self, Panel};
pub use chipcam_nesting::plan::Settings;
use chipcam_nesting::{faceup, loops, Edge, Face};

#[derive(Clone, Debug, Serialize)]
pub struct Floor {
    /// Below the panel's top, mm.
    pub depth: f64,
    /// The floor's outline(s) in the canonical frame.
    pub loops: Vec<Vec<P2>>,
    /// The widest end mill that reaches all of it, mm.
    pub width: f64,
    /// True when the floor runs out to the panel's edge (a rabbet or through dado).
    pub open: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct PartGeom {
    pub name: String,
    pub thickness: f64,
    /// Canonical extents along X and Y, mm.
    pub w: f64,
    pub h: f64,
    pub mesh: Mesh,
    pub outline: Vec<Vec<P2>>,
    pub floors: Vec<Floor>,
    /// Why this side faces up (ChipCAM nesting's reason).
    pub up_reason: String,
}

/// An automatic layout: sheet thicknesses and, per part, its sheet, corner and quarter turns.
#[derive(Clone, Debug, Default)]
pub struct AutoNest {
    pub sheets: Vec<f64>,
    pub places: Vec<(String, usize, f64, f64, u8)>,
}

fn face(f: &crate::import::RawFace) -> Face {
    Face { name: f.name.clone(), normal: f.normal, centroid: f.centroid, point: f.point, area: f.area }
}
fn edge(e: &crate::import::RawEdge) -> Edge {
    Edge { name: e.name.clone(), start: e.start, mid: e.mid, end: e.end, length: e.length }
}

/// Flat panels only: thin (<= max_thickness) and at least 3x wider than thick.
fn panel_of(b: &BodyData, max_thickness: f64) -> Result<Panel, String> {
    let faces: Vec<Face> = b.faces.iter().map(face).collect();
    let n = faceup::panel_normal(&faces).ok_or("no flat faces to lay it on")?;
    let t = faceup::thickness(&faces, n).unwrap_or(f64::MAX);
    let mut d = [0, 1, 2].map(|k| b.bbox_max[k] - b.bbox_min[k]);
    d.sort_by(f64::total_cmp);
    if t > max_thickness + 1e-6 || d[1] < 3.0 * t {
        return Err(format!("not a flat panel ({t:.1} mm thick)"));
    }
    let rim: Vec<Edge> = b.edges.iter().map(edge).collect();
    let (points, edges) = if axis_of(n).is_some() {
        (corners(b.bbox_min, b.bbox_max).to_vec(), vec![])
    } else {
        let mut pts = vec![];
        let mut dirs = vec![];
        for e in &rim {
            pts.extend([e.start, e.mid, e.end]);
            let v = [e.end[0] - e.start[0], e.end[1] - e.start[1], e.end[2] - e.start[2]];
            let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            if len > 1e-6 && (e.length - len).abs() < 1e-6 * e.length.max(1.0) {
                dirs.push(([v[0] / len, v[1] / len, v[2] / len], len));
            }
        }
        (pts, dirs)
    };
    Ok(Panel { name: b.name.clone(), faces, points, edges, rim, grain: None, flip: false })
}

fn mat(rows: &[[f64; 4]; 3]) -> Mat34 {
    Mat34 { r: [0, 1, 2].map(|i| [rows[i][0], rows[i][1], rows[i][2]]), t: [0, 1, 2].map(|i| rows[i][3]) }
}

/// Lays every flat panel of the design flat. Returns the canonical parts, the automatic nest and
/// the bodies left out.
pub fn build(design: &ImportedDesign, settings: &Settings, max_thickness: f64) -> (Vec<PartGeom>, AutoNest, Vec<(String, String)>) {
    let mut skipped = design.skipped.clone();
    let mut panels = vec![];
    let mut src = vec![];
    for b in &design.bodies {
        match panel_of(b, max_thickness) {
            Ok(p) => {
                panels.push(p);
                src.push(b);
            }
            Err(e) => skipped.push((b.name.clone(), e)),
        }
    }
    let lo = design.bodies.iter().fold([f64::MAX; 3], |a, b| [0, 1, 2].map(|k| a[k].min(b.bbox_min[k])));
    let hi = design.bodies.iter().fold([f64::MIN; 3], |a, b| [0, 1, 2].map(|k| a[k].max(b.bbox_max[k])));
    let p = plan::plan(&panels, settings, Some((lo, hi)));
    skipped.extend(p.skipped.iter().cloned());
    let mut parts = vec![];
    let mut nest = AutoNest { sheets: p.sheets.iter().map(|s| s.thickness).collect(), places: vec![] };
    for pp in &p.parts {
        let Some(k) = panels.iter().position(|q| q.name == pp.name) else { continue };
        let (panel, body) = (&panels[k], src[k]);
        let m = mat(&pp.matrix);
        // Canonical: long axis along Y. ChipCAM nesting lays a "rotated" part along X, which is a
        // quarter turn clockwise of the canonical frame (placement rot 3).
        let r = if pp.rotated {
            let rz = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
            let mut o = [[0.0; 3]; 3];
            for i in 0..3 {
                for j in 0..3 {
                    o[i][j] = (0..3).map(|k| rz[i][k] * m.r[k][j]).sum();
                }
            }
            o
        } else {
            m.r
        };
        let rot = |v: V3| -> V3 { [0, 1, 2].map(|i| r[i][0] * v[0] + r[i][1] * v[1] + r[i][2] * v[2]) };
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for v in body.mesh.positions.chunks(3).map(|c| rot([c[0] as f64, c[1] as f64, c[2] as f64])).chain(panel.points.iter().map(|q| rot(*q))) {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        let m0 = Mat34 { r, t: [-lo[0], -lo[1], -lo[2]] };
        let mut mesh = Mesh { positions: Vec::with_capacity(body.mesh.positions.len()), indices: body.mesh.indices.clone() };
        for c in body.mesh.positions.chunks(3) {
            let v = m0.apply([c[0] as f64, c[1] as f64, c[2] as f64]);
            mesh.positions.extend(v.map(|x| x as f32));
        }
        let (outline_loops, floor_loops) = loops::shapes(&panel.faces, &panel.rim, pp.up, &m0);
        let outline: Vec<Vec<P2>> = outline_loops.iter().map(|l| loop_points(l)).filter(|l| l.len() >= 3).collect();
        let outline_regions = regions(outline.clone());
        let floors = floor_loops
            .into_iter()
            .map(|(depth, ls)| {
                let pls: Vec<Vec<P2>> = ls.iter().map(|l| loop_points(l)).filter(|l| l.len() >= 3).collect();
                let rs = regions(pls.clone());
                let width = rs.iter().map(inscribed_diameter).fold(f64::MAX, f64::min);
                let open = touches(&pls, &outline_regions);
                Floor { depth, loops: pls, width: if width == f64::MAX { 0.0 } else { width }, open }
            })
            .collect();
        nest.places.push((pp.name.clone(), pp.sheet, pp.x, pp.y, if pp.rotated { 3 } else { 0 }));
        parts.push(PartGeom {
            name: pp.name.clone(),
            thickness: pp.thickness,
            w: hi[0] - lo[0],
            h: hi[1] - lo[1],
            mesh,
            outline,
            floors,
            up_reason: format!("{:?}", pp.up_reason),
        });
    }
    (parts, nest, skipped)
}

/// Whether any floor vertex lies on the part's outer boundary.
fn touches(floor: &[Vec<P2>], outline: &[Region]) -> bool {
    floor.iter().flatten().any(|p| outline.iter().any(|r| geom::edge_distance(*p, &Region { outer: r.outer.clone(), holes: vec![] }) < 0.01))
}
