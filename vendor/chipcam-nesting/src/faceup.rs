//! Which side of a flat panel faces up on the sheet.
//!
//! A panel is cut from one side: its dadoes, rabbets, grooves and pockets must face the spindle.
//! From the panel's faces (as SolidCraft's model.faces lists them) each side gets a score: the
//! planar faces that face that way but sit below that side's surface are pocket, dado or rabbet
//! floors, cut from that side. The side with more (and more floor area) goes up. A plain panel
//! with nothing cut ties; it then goes up with its inside face (the one looking toward the middle
//! of the assembly), where later joinery usually goes, so a whole cabinet reads consistently.

use crate::geom::{clean, dot, scale, sub, unit, V3};
use serde::{Deserialize, Serialize};

/// Two directions count as the same within this cosine.
const PARALLEL: f64 = 1.0 - 1e-6;
/// A floor this far (mm) below the surface counts as cut.
const RECESS_MM: f64 = 0.01;

/// One face of a body, from model.faces.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Face {
    pub name: String,
    /// The unit normal of a flat face, pointing out of the material.
    pub normal: Option<V3>,
    pub centroid: V3,
    /// A point on the face that picks it.
    pub point: V3,
    pub area: f64,
}

/// How much of a panel is cut from one side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct SideScore {
    /// Floors below that side's surface: dado, groove, rabbet and pocket bottoms.
    pub recessed_faces: usize,
    pub recessed_area: f64,
    /// That side's surface, along the side's direction.
    pub surface: f64,
}

impl SideScore {
    pub fn value(&self, total_area: f64) -> f64 {
        self.recessed_faces as f64 + if total_area > 0.0 { self.recessed_area / total_area } else { 0.0 }
    }
}

fn facing(f: &Face, d: V3) -> bool {
    f.normal.is_some_and(|n| dot(n, d) > PARALLEL)
}

/// The panel's thin direction: the flat-face direction (either sense) with the most face area.
pub fn panel_normal(faces: &[Face]) -> Option<V3> {
    let mut dirs: Vec<(V3, f64)> = Vec::new();
    for f in faces {
        let Some(n) = f.normal.and_then(unit) else { continue };
        match dirs.iter_mut().find(|(d, _)| dot(*d, n).abs() > PARALLEL) {
            Some((_, a)) => *a += f.area,
            None => dirs.push((n, f.area)),
        }
    }
    // Largest total area; ties go to the earlier direction so the answer is stable.
    let (mut best, mut best_a) = (None, -1.0);
    for (d, a) in dirs {
        if a > best_a + 1e-6 {
            best = Some(d);
            best_a = a;
        }
    }
    best.map(|d| {
        // Prefer the positive sense of a world axis, so +X/+Y/+Z rather than -X.
        let d = clean(d);
        let s = d.iter().copied().find(|x| x.abs() > 1e-9).unwrap_or(1.0);
        if s < 0.0 { scale(d, -1.0) } else { d }
    })
}

/// The surface of the side facing `d` (its largest offset along `d`), if it has a flat face.
pub fn surface(faces: &[Face], d: V3) -> Option<f64> {
    faces.iter().filter(|f| facing(f, d)).map(|f| dot(f.centroid, d)).fold(None, |m, o| Some(m.map_or(o, |m: f64| m.max(o))))
}

/// The panel's thickness along `n`: the distance between its two outermost flat faces.
pub fn thickness(faces: &[Face], n: V3) -> Option<f64> {
    Some(surface(faces, n)? + surface(faces, scale(n, -1.0))?)
}

pub fn side_score(faces: &[Face], d: V3) -> SideScore {
    let Some(top) = surface(faces, d) else { return SideScore::default() };
    let mut s = SideScore { surface: top, ..Default::default() };
    for f in faces.iter().filter(|f| facing(f, d)) {
        if dot(f.centroid, d) < top - RECESS_MM {
            s.recessed_faces += 1;
            s.recessed_area += f.area;
        }
    }
    s
}

/// Why a side went up, for the report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum UpReason {
    MoreMachining,
    InsideFace,
    Default,
}

/// The direction that goes up (+Z on the sheet), before any Flip.
pub fn choose_up(faces: &[Face], n: V3, body_center: V3, assembly_center: Option<V3>) -> (V3, UpReason) {
    let total: f64 = faces.iter().map(|f| f.area).sum();
    let neg = scale(n, -1.0);
    let (a, b) = (side_score(faces, n).value(total), side_score(faces, neg).value(total));
    if (a - b).abs() > 1e-9 {
        return (if a > b { n } else { neg }, UpReason::MoreMachining);
    }
    if let Some(c) = assembly_center {
        let toward = dot(sub(c, body_center), n);
        if toward.abs() > 1e-6 {
            return (if toward > 0.0 { n } else { neg }, UpReason::InsideFace);
        }
    }
    (n, UpReason::Default)
}

/// A recessed floor seen from the up side: where it is and how deep.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Floor {
    pub face: String,
    pub point: V3,
    pub depth: f64,
}

/// The floors cut from the up side, deepest last.
pub fn floors(faces: &[Face], up: V3) -> Vec<Floor> {
    let Some(top) = surface(faces, up) else { return vec![] };
    let mut out: Vec<Floor> = faces
        .iter()
        .filter(|f| facing(f, up))
        .filter_map(|f| {
            let depth = top - dot(f.centroid, up);
            (depth > RECESS_MM).then(|| Floor { face: f.name.clone(), point: f.point, depth })
        })
        .collect();
    out.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    out
}

/// The faces that lie on the sheet (the panel's outline from below): their names.
pub fn bottom_face_names(faces: &[Face], up: V3) -> Vec<String> {
    let down = scale(up, -1.0);
    let Some(bottom) = surface(faces, down) else { return vec![] };
    faces.iter().filter(|f| facing(f, down) && dot(f.centroid, down) > bottom - RECESS_MM).map(|f| f.name.clone()).collect()
}

/// The same faces as points that pick them.
pub fn bottom_faces(faces: &[Face], up: V3) -> Vec<V3> {
    let down = scale(up, -1.0);
    let Some(bottom) = surface(faces, down) else { return vec![] };
    faces.iter().filter(|f| facing(f, down) && dot(f.centroid, down) > bottom - RECESS_MM).map(|f| f.point).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub fn face(name: &str, n: V3, c: V3, area: f64) -> Face {
        Face { name: name.into(), normal: Some(n), centroid: c, point: c, area }
    }

    /// Left Side of Chip's 16 x 16 x 16 dado box, as SolidCraft lists it: 12 mm thick along X,
    /// rabbets/dadoes cut 6 mm into the +X (inside) face.
    pub fn left_side() -> Vec<Face> {
        vec![
            face("F1:-x", [-1.0, 0.0, 0.0], [0.0, 203.2, 203.2], 165160.96),
            face("F1:+z", [0.0, 0.0, 1.0], [3.0, 203.2, 406.4], 2438.4),
            face("F6:-x", [1.0, 0.0, 0.0], [6.0, 239.0, 203.2], 12048.0),
            face("F1:-z", [0.0, 0.0, -1.0], [3.0, 203.2, 0.0], 2438.4),
            face("F1:+y", [0.0, 1.0, 0.0], [5.9, 406.4, 203.2], 4732.8),
            face("F1:-y", [0.0, -1.0, 0.0], [5.9, 0.0, 203.2], 4732.8),
            face("F1:+x a", [1.0, 0.0, 0.0], [12.0, 400.4, 203.2], 4589.0),
            face("F1:+x b", [1.0, 0.0, 0.0], [12.0, 194.2, 203.2], 148524.0),
        ]
    }

    /// Top of the box: 12 mm along Z, its back groove cut 6 mm into the underside (-Z).
    pub fn top() -> Vec<Face> {
        vec![
            face("F3:+z", [0.0, 0.0, 1.0], [203.2, 203.2, 406.4], 160284.0),
            face("F3:+y", [0.0, 1.0, 0.0], [203.2, 406.4, 400.4], 4733.0),
            face("F3:-y", [0.0, -1.0, 0.0], [203.2, 0.0, 400.4], 4733.0),
            face("F3:-x", [-1.0, 0.0, 0.0], [6.0, 201.8, 400.4], 4841.0),
            face("F3:+x", [1.0, 0.0, 0.0], [400.4, 201.8, 400.4], 4841.0),
            face("F3:-z a", [0.0, 0.0, -1.0], [203.2, 400.4, 394.4], 4733.0),
            face("F3:-z b", [0.0, 0.0, -1.0], [203.2, 194.2, 394.4], 153185.0),
            face("F12:+z", [0.0, 0.0, -1.0], [203.2, 391.4, 400.4], 2366.0),
        ]
    }

    /// The 6 mm back: nothing cut.
    pub fn back() -> Vec<Face> {
        vec![
            face("F5:+y", [0.0, 1.0, 0.0], [203.2, 394.4, 203.2], 155551.0),
            face("F5:-y", [0.0, -1.0, 0.0], [203.2, 388.4, 203.2], 155551.0),
            face("F5:+z", [0.0, 0.0, 1.0], [203.2, 391.4, 400.4], 2366.0),
            face("F5:-z", [0.0, 0.0, -1.0], [203.2, 391.4, 6.0], 2366.0),
            face("F5:+x", [1.0, 0.0, 0.0], [400.4, 391.4, 203.2], 2366.0),
            face("F5:-x", [-1.0, 0.0, 0.0], [6.0, 391.4, 203.2], 2366.0),
        ]
    }

    #[test]
    fn normal_and_thickness() {
        assert_eq!(panel_normal(&left_side()), Some([1.0, 0.0, 0.0]));
        assert!((thickness(&left_side(), [1.0, 0.0, 0.0]).unwrap() - 12.0).abs() < 1e-9);
        assert_eq!(panel_normal(&top()), Some([0.0, 0.0, 1.0]));
        assert!((thickness(&top(), [0.0, 0.0, 1.0]).unwrap() - 12.0).abs() < 1e-9);
        assert_eq!(panel_normal(&back()), Some([0.0, 1.0, 0.0]));
        assert!((thickness(&back(), [0.0, 1.0, 0.0]).unwrap() - 6.0).abs() < 1e-9);
    }

    #[test]
    fn dado_side_goes_up() {
        let c = Some([203.2, 203.2, 203.2]);
        let (up, why) = choose_up(&left_side(), [1.0, 0.0, 0.0], [6.0, 203.2, 203.2], c);
        assert_eq!((up, why), ([1.0, 0.0, 0.0], UpReason::MoreMachining));
        // The Top's groove is on its underside: it turns over.
        let (up, why) = choose_up(&top(), [0.0, 0.0, 1.0], [203.2, 203.2, 400.4], c);
        assert_eq!((up, why), ([0.0, 0.0, -1.0], UpReason::MoreMachining));
        let f = floors(&top(), up);
        assert_eq!(f.len(), 1);
        assert!((f[0].depth - 6.0).abs() < 1e-9);
        assert_eq!(bottom_faces(&top(), up).len(), 1);
    }

    #[test]
    fn plain_panel_puts_inside_face_up() {
        // The back sits at the +Y end of the box: its inside face looks toward -Y.
        let (up, why) = choose_up(&back(), [0.0, 1.0, 0.0], [203.2, 391.4, 203.2], Some([203.2, 203.2, 203.2]));
        assert_eq!((up, why), ([0.0, -1.0, 0.0], UpReason::InsideFace));
        let (up, why) = choose_up(&back(), [0.0, 1.0, 0.0], [203.2, 391.4, 203.2], None);
        assert_eq!((up, why), ([0.0, 1.0, 0.0], UpReason::Default));
        assert!(floors(&back(), up).is_empty());
    }

    #[test]
    fn more_floors_beat_fewer() {
        // A panel with one pocket on +Z and two on -Z turns over.
        let mut f = vec![
            face("top", [0.0, 0.0, 1.0], [0.0, 0.0, 18.0], 1000.0),
            face("bottom", [0.0, 0.0, -1.0], [0.0, 0.0, 0.0], 1000.0),
            face("p1", [0.0, 0.0, 1.0], [0.0, 0.0, 12.0], 10.0),
        ];
        assert_eq!(choose_up(&f, [0.0, 0.0, 1.0], [0.0; 3], None).0, [0.0, 0.0, 1.0]);
        f.push(face("q1", [0.0, 0.0, -1.0], [0.0, 0.0, 5.0], 5.0));
        f.push(face("q2", [0.0, 0.0, -1.0], [0.0, 0.0, 3.0], 5.0));
        assert_eq!(choose_up(&f, [0.0, 0.0, 1.0], [0.0; 3], None).0, [0.0, 0.0, -1.0]);
        let fl = floors(&f, [0.0, 0.0, -1.0]);
        assert_eq!(fl.iter().map(|x| x.depth.round() as i64).collect::<Vec<_>>(), vec![3, 5]);
    }
}
