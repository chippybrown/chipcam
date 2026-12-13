//! From panels to sheets: orient each panel flat (machined side up, grain axis chosen), group
//! panels by thickness, pack each group onto sheets and give every panel the rigid transform
//! that puts a copy of it in its spot.

use crate::faceup::{self, Face, UpReason};
use crate::loops::{self, Edge, Loop};
use crate::geom::{axis_of, bounds, cross, dot, scale, sub, unit, Mat34, V3};
use crate::pack::{self, Fill, Grain, Item, SheetSize};
use serde::{Deserialize, Serialize};

/// Where Sheet 1 sits in the design.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    /// Beside the assembly (in front of it, toward -Y), so both can be seen at once.
    Beside,
    /// Sheet 1's bottom-left corner on the design origin (0, 0), X 0..48 in and Y 0..96 in, the way
    /// the router loads it; more sheets step along +X.
    #[default]
    Origin,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub sheet: SheetSize,
    pub default_grain: Grain,
    pub fill: Fill,
    pub position: Position,
    /// Between sheets, and between the assembly and Sheet 1 (mm).
    pub gap: f64,
    /// Thicknesses this close (mm) share sheets.
    pub thickness_tolerance: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { sheet: SheetSize::default(), default_grain: Grain::Length, fill: Fill::Columns, position: Position::Origin, gap: 76.2, thickness_tolerance: 0.1 }
    }
}

/// One body to lay flat.
#[derive(Clone, Debug)]
pub struct Panel {
    pub name: String,
    pub faces: Vec<Face>,
    /// Points that bound the body: its box's corners (exact when the panel is square to the
    /// world axes) or points along its edges.
    pub points: Vec<V3>,
    /// Straight edges (direction, length) to find a turned panel's long side; may be empty.
    pub edges: Vec<(V3, f64)>,
    /// Every edge of the body (model.edges): what the cut outline and the pocket floors are drawn from.
    pub rim: Vec<Edge>,
    pub grain: Option<Grain>,
    pub flip: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct PlannedFloor {
    /// A point on the floor face, after the move.
    pub point: V3,
    pub depth: f64,
    /// The floor's boundary on the sheet (X, Y), after the move.
    pub loops: Vec<Loop>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PlannedPart {
    pub name: String,
    /// 0-based index into Plan::sheets.
    pub sheet: usize,
    /// Lower-left corner on the sheet (from its (0, 0) corner) and the extent along X (w) and Y (h).
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub thickness: f64,
    pub rotated: bool,
    pub grain: Grain,
    /// The world direction (in the assembly) that faces up on the sheet.
    pub up: V3,
    pub up_reason: UpReason,
    pub flipped: bool,
    pub matrix: [[f64; 4]; 3],
    /// Points on the faces that lie on the sheet (the cut outline), after the move.
    pub outline: Vec<V3>,
    /// The same faces' boundaries on the sheet (X, Y), after the move: the Cut Outlines sketch.
    pub outline_loops: Vec<Loop>,
    pub floors: Vec<PlannedFloor>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PlannedSheet {
    pub thickness: f64,
    /// The sheet's corner in the design.
    pub origin: V3,
    pub length: f64,
    pub width: f64,
    pub parts: Vec<usize>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Plan {
    pub sheets: Vec<PlannedSheet>,
    pub parts: Vec<PlannedPart>,
    /// Bodies left out, and why.
    pub skipped: Vec<(String, String)>,
}

struct Flat {
    panel: usize,
    up: V3,
    reason: UpReason,
    u: V3,
    w: f64,
    h: f64,
    t: f64,
}

/// The panel's long in-plane direction, square to `up`.
fn long_axis(p: &Panel, up: V3) -> V3 {
    let inplane = |v: V3| unit(sub(v, scale(up, dot(v, up))));
    let extent = |d: V3| {
        let (lo, hi) = p.points.iter().map(|q| dot(*q, d)).fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
        hi - lo
    };
    if axis_of(up).is_some() || p.edges.is_empty() {
        // Square to the world (nearly every cabinet part): the longer of the two world axes in
        // the panel's plane; a square panel takes the first.
        let axes: Vec<V3> = (0..3)
            .map(|i| {
                let mut a = [0.0; 3];
                a[i] = 1.0;
                a
            })
            .filter_map(inplane)
            .filter(|a| dot(*a, up).abs() < 1e-6 && axis_of(*a).is_some())
            .collect();
        if axes.len() == 2 {
            return if extent(axes[1]) > extent(axes[0]) + 1e-6 { axes[1] } else { axes[0] };
        }
    }
    // Turned panel: along its longest straight edge in the panel's plane.
    p.edges
        .iter()
        .filter(|(d, _)| dot(*d, up).abs() < 1e-6)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .and_then(|(d, _)| inplane(*d))
        .or_else(|| {
            let least = (0..3).min_by(|&a, &b| up[a].abs().total_cmp(&up[b].abs())).unwrap_or(0);
            let mut a = [0.0; 3];
            a[least] = 1.0;
            unit(cross(up, a))
        })
        .unwrap_or([1.0, 0.0, 0.0])
}

/// The rotation that lays the panel flat: up to +Z, its long axis u to +X (or to +Y when along_y).
fn rotation(up: V3, u: V3, along_y: bool) -> Mat34 {
    if along_y {
        Mat34::from_rows(cross(u, up), u, up)
    } else {
        Mat34::from_rows(u, cross(up, u), up)
    }
}

pub fn plan(panels: &[Panel], settings: &Settings, assembly: Option<(V3, V3)>) -> Plan {
    let mut out = Plan::default();
    let center = assembly.map(|(lo, hi)| scale([lo[0] + hi[0], lo[1] + hi[1], lo[2] + hi[2]], 0.5));
    let mut flats: Vec<Flat> = Vec::new();
    for (i, p) in panels.iter().enumerate() {
        let Some(n) = faceup::panel_normal(&p.faces) else {
            out.skipped.push((p.name.clone(), "no flat faces to lay it on".into()));
            continue;
        };
        let Some((lo, hi)) = bounds(p.points.iter().copied()) else {
            out.skipped.push((p.name.clone(), "couldn't measure it".into()));
            continue;
        };
        let body_center = scale([lo[0] + hi[0], lo[1] + hi[1], lo[2] + hi[2]], 0.5);
        let (mut up, reason) = faceup::choose_up(&p.faces, n, body_center, center);
        if p.flip {
            up = scale(up, -1.0);
        }
        let u = long_axis(p, up);
        let r = rotation(up, u, false);
        let Some((a, b)) = bounds(p.points.iter().map(|q| r.rotate(*q))) else { continue };
        flats.push(Flat { panel: i, up, reason, u, w: b[0] - a[0], h: b[1] - a[1], t: b[2] - a[2] });
    }

    // Thickness groups, thickest first; each group packs onto its own sheets.
    let tol = settings.thickness_tolerance.max(1e-3);
    let mut groups: Vec<(f64, Vec<usize>)> = Vec::new();
    for (k, f) in flats.iter().enumerate() {
        match groups.iter_mut().find(|(t, _)| (t - f.t).abs() <= tol) {
            Some((_, v)) => v.push(k),
            None => groups.push((f.t, vec![k])),
        }
    }
    groups.sort_by(|a, b| b.0.total_cmp(&a.0));

    let sheet = &settings.sheet;
    // Sheets step along +X by their width (48 in) and a gap.
    let origin_of = |k: usize| -> V3 {
        let step = sheet.width + settings.gap;
        match (settings.position, assembly) {
            (Position::Beside, Some((lo, _))) => [lo[0] + k as f64 * step, lo[1] - settings.gap - sheet.length, 0.0],
            _ => [k as f64 * step, 0.0, 0.0],
        }
    };
    for (t, members) in &groups {
        let items: Vec<Item> = members
            .iter()
            .map(|&k| {
                let f = &flats[k];
                Item { id: k, w: f.w, h: f.h, grain: panels[f.panel].grain.unwrap_or(settings.default_grain) }
            })
            .collect();
        let packed = pack::pack(&items, sheet, settings.fill);
        for k in packed.too_big {
            let f = &flats[k];
            out.skipped.push((panels[f.panel].name.clone(), format!("{:.1} x {:.1} mm doesn't fit the sheet inside its margins", f.w, f.h)));
        }
        let first = out.sheets.len();
        for s in 0..packed.sheets {
            out.sheets.push(PlannedSheet { thickness: *t, origin: origin_of(first + s), length: sheet.length, width: sheet.width, parts: vec![] });
        }
        let mut placements = packed.placements;
        placements.sort_by_key(|pl| members.iter().position(|&m| m == pl.id));
        for pl in placements {
            let f = &flats[pl.id];
            let p = &panels[f.panel];
            let mut m = rotation(f.up, f.u, !pl.rotated);
            let Some((lo, _)) = bounds(p.points.iter().map(|q| m.rotate(*q))) else { continue };
            let o = out.sheets[first + pl.sheet].origin;
            m.t = [o[0] + pl.x - lo[0], o[1] + pl.y - lo[1], o[2] - lo[2]];
            let (outline_loops, floor_loops) = loops::shapes(&p.faces, &p.rim, f.up, &m);
            let floors = faceup::floors(&p.faces, f.up)
                .into_iter()
                .zip(floor_loops)
                .map(|(fl, (_, loops))| PlannedFloor { point: m.apply(fl.point), depth: fl.depth, loops })
                .collect();
            let outline = faceup::bottom_faces(&p.faces, f.up).into_iter().map(|q| m.apply(q)).collect();
            out.sheets[first + pl.sheet].parts.push(out.parts.len());
            out.parts.push(PlannedPart {
                name: p.name.clone(),
                sheet: first + pl.sheet,
                x: pl.x,
                y: pl.y,
                w: pl.dx,
                h: pl.dy,
                thickness: f.t,
                rotated: pl.rotated,
                grain: p.grain.unwrap_or(settings.default_grain),
                up: f.up,
                up_reason: f.reason,
                flipped: p.flip,
                matrix: m.rows(),
                outline,
                outline_loops,
                floors,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faceup::tests::{back, face, left_side, top};
    use crate::geom::corners;

    fn mirror(faces: Vec<Face>, axis: usize, at: f64) -> Vec<Face> {
        faces
            .into_iter()
            .map(|mut f| {
                f.centroid[axis] = at - f.centroid[axis];
                f.point[axis] = at - f.point[axis];
                if let Some(n) = f.normal.as_mut() {
                    n[axis] = -n[axis];
                }
                f
            })
            .collect()
    }

    fn panel(name: &str, faces: Vec<Face>, lo: V3, hi: V3) -> Panel {
        Panel { name: name.into(), faces, points: corners(lo, hi).to_vec(), edges: vec![], rim: vec![], grain: None, flip: false }
    }

    /// Chip's 16 x 16 x 16 in dado box: four 12 mm panels and a 6 mm back.
    fn dado_box() -> Vec<Panel> {
        vec![
            panel("Left Side", left_side(), [0.0, 0.0, 0.0], [12.0, 406.4, 406.4]),
            panel("Right Side", mirror(left_side(), 0, 406.4), [394.4, 0.0, 0.0], [406.4, 406.4, 406.4]),
            panel("Top", top(), [6.0, 0.0, 394.4], [400.4, 406.4, 406.4]),
            panel("Bottom", mirror(top(), 2, 406.4), [6.0, 0.0, 0.0], [400.4, 406.4, 12.0]),
            panel("Back", back(), [6.0, 388.4, 6.0], [400.4, 394.4, 400.4]),
        ]
    }

    fn assembly() -> Option<(V3, V3)> {
        Some(([0.0; 3], [406.4; 3]))
    }

    #[test]
    fn dado_box_lays_out_dado_side_up() {
        let panels = dado_box();
        let p = plan(&panels, &Settings::default(), assembly());
        assert!(p.skipped.is_empty(), "{:?}", p.skipped);
        assert_eq!(p.sheets.len(), 2, "a 12 mm sheet and a 6 mm sheet");
        assert!((p.sheets[0].thickness - 12.0).abs() < 1e-9 && p.sheets[0].parts.len() == 4);
        assert!((p.sheets[1].thickness - 6.0).abs() < 1e-9 && p.sheets[1].parts.len() == 1);
        for part in &p.parts {
            let src = panels.iter().find(|q| q.name == part.name).unwrap();
            let m = Mat34 { r: [0, 1, 2].map(|i| [part.matrix[i][0], part.matrix[i][1], part.matrix[i][2]]), t: [0, 1, 2].map(|i| part.matrix[i][3]) };
            assert!((m.det() - 1.0).abs() < 1e-9, "{} is mirrored", part.name);
            // The machined side faces +Z.
            let up = m.rotate(part.up);
            assert!((up[2] - 1.0).abs() < 1e-9, "{}: {:?}", part.name, up);
            // Flat on the sheet, inside it.
            let (lo, hi) = bounds(src.points.iter().map(|q| m.apply(*q))).unwrap();
            let sheet = &p.sheets[part.sheet];
            assert!(lo[2].abs() < 1e-9 && (hi[2] - part.thickness).abs() < 1e-9);
            // X is the sheet's 48 in width, Y its 96 in length.
            assert!(lo[0] >= sheet.origin[0] + 12.7 - 1e-6 && hi[0] <= sheet.origin[0] + sheet.width - 12.7 + 1e-6);
            assert!(lo[1] >= sheet.origin[1] + 12.7 - 1e-6 && hi[1] <= sheet.origin[1] + sheet.length - 12.7 + 1e-6);
            // Every dado / groove floor is below the top, open upward.
            for fl in &part.floors {
                assert!((fl.point[2] - (part.thickness - fl.depth)).abs() < 1e-9);
            }
            assert!(part.outline.iter().all(|q| q[2].abs() < 1e-9), "{} outline on the sheet", part.name);
        }
        let by = |n: &str| p.parts.iter().find(|q| q.name == n).unwrap();
        assert_eq!(by("Left Side").up, [1.0, 0.0, 0.0]);
        assert_eq!(by("Right Side").up, [-1.0, 0.0, 0.0]);
        assert_eq!(by("Top").up, [0.0, 0.0, -1.0]);
        assert_eq!(by("Bottom").up, [0.0, 0.0, 1.0]);
        assert_eq!(by("Back").up_reason, UpReason::InsideFace);
        for n in ["Left Side", "Right Side", "Top", "Bottom"] {
            assert_eq!(by(n).up_reason, UpReason::MoreMachining, "{n}");
            assert!(!by(n).floors.is_empty(), "{n} has its dadoes up");
        }
        // Default: Sheet 1's bottom-left corner on (0, 0), 48 in along X by 96 in along Y; the next
        // sheet steps along +X with a small gap.
        assert_eq!(p.sheets[0].origin, [0.0, 0.0, 0.0]);
        assert!((p.sheets[0].width - 1219.2).abs() < 1e-9 && (p.sheets[0].length - 2438.4).abs() < 1e-9);
        assert!((p.sheets[1].origin[0] - (1219.2 + 76.2)).abs() < 1e-9 && p.sheets[1].origin[1] == 0.0);
        // Columns: the four 12 mm panels stack up Y from the corner, at the left margin.
        let x0 = p.parts.iter().filter(|q| q.sheet == 0).map(|q| (q.x * 10.0).round() as i64).collect::<Vec<_>>();
        assert!(x0.iter().all(|&x| x == 127), "{x0:?}");
    }

    #[test]
    fn rows_make_a_grid_and_beside_keeps_clear_of_the_assembly() {
        let rows = plan(&dado_box(), &Settings { fill: Fill::Rows, ..Default::default() }, assembly());
        let bottom = rows.parts.iter().filter(|q| q.sheet == 0 && (q.y - 12.7).abs() < 1e-9).count();
        assert_eq!(bottom, 2, "two across the 48 in");
        let beside = plan(&dado_box(), &Settings { position: Position::Beside, ..Default::default() }, assembly());
        assert!(beside.sheets[0].origin[1] + beside.sheets[0].length < 0.0, "in front of the box (-Y)");
        assert!(beside.sheets[1].origin[0] > beside.sheets[0].origin[0], "the next sheet steps along +X");
    }

    #[test]
    fn flip_and_grain_overrides() {
        let mut panels = dado_box();
        panels[0].flip = true;
        // A long rail with its grain across the sheet.
        let rail_faces = vec![
            face("t", [0.0, 0.0, 1.0], [400.0, 50.0, 19.05], 800.0 * 100.0),
            face("b", [0.0, 0.0, -1.0], [400.0, 50.0, 0.0], 800.0 * 100.0),
        ];
        panels.push(Panel { grain: Some(Grain::Width), ..panel("Rail", rail_faces, [0.0, 0.0, 0.0], [800.0, 100.0, 19.05]) });
        let p = plan(&panels, &Settings { position: Position::Origin, ..Default::default() }, assembly());
        let by = |n: &str| p.parts.iter().find(|q| q.name == n).unwrap();
        assert_eq!(by("Left Side").up, [-1.0, 0.0, 0.0]);
        assert!(by("Left Side").flipped && by("Left Side").floors.is_empty());
        let rail = by("Rail");
        // Grain across the sheet: the 800 mm grain lies along X.
        assert!(rail.rotated && (rail.w - 800.0).abs() < 1e-9 && (rail.h - 100.0).abs() < 1e-9);
        // Thickest first: the 3/4 in rail gets Sheet 1, at the origin.
        assert!((p.sheets[0].thickness - 19.05).abs() < 1e-9);
        assert_eq!(p.sheets[0].origin, [0.0, 0.0, 0.0]);
        assert_eq!(p.sheets.len(), 3);
    }

    #[test]
    fn too_big_and_shapeless_are_reported() {
        let big = vec![face("t", [0.0, 0.0, 1.0], [0.0, 0.0, 18.0], 1.0), face("b", [0.0, 0.0, -1.0], [0.0, 0.0, 0.0], 1.0)];
        let ball = vec![Face { name: "s".into(), normal: None, centroid: [0.0; 3], point: [0.0; 3], area: 3.0 }];
        let panels = vec![panel("Table top", big, [0.0; 3], [3000.0, 1500.0, 18.0]), panel("Knob", ball, [0.0; 3], [30.0; 3])];
        let p = plan(&panels, &Settings::default(), None);
        assert!(p.parts.is_empty());
        assert_eq!(p.skipped.len(), 2);
        assert!(p.skipped.iter().any(|(n, why)| n == "Table top" && why.contains("doesn't fit")));
        assert!(p.skipped.iter().any(|(n, _)| n == "Knob"));
    }

    #[test]
    fn turned_panel_uses_its_edges() {
        // A 600 x 300 x 12 panel turned 30 degrees about Z, standing up.
        let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
        let along = [c, s, 0.0];
        let n = [-s, c, 0.0];
        let pt = |a: f64, b: f64, z: f64| [along[0] * a + n[0] * b, along[1] * a + n[1] * b, z];
        let faces = vec![face("in", n, pt(300.0, 12.0, 150.0), 180000.0), face("out", scale(n, -1.0), pt(300.0, 0.0, 150.0), 180000.0)];
        let mut points = vec![];
        for a in [0.0, 600.0] {
            for b in [0.0, 12.0] {
                for z in [0.0, 300.0] {
                    points.push(pt(a, b, z));
                }
            }
        }
        let p = Panel { name: "Angled".into(), faces, points, edges: vec![(along, 600.0), ([0.0, 0.0, 1.0], 300.0)], rim: vec![], grain: None, flip: false };
        let out = plan(&[p], &Settings::default(), None);
        let part = &out.parts[0];
        // Grain along Y by default: the 600 mm length runs along Y.
        assert!((part.h - 600.0).abs() < 1e-6 && (part.w - 300.0).abs() < 1e-6 && (part.thickness - 12.0).abs() < 1e-6);
    }
}
