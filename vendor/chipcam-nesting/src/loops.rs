//! The outline of a face drawn as sketch geometry, from the body's own edges, with no
//! sketch.project: SolidCraft's model.edges names every edge by the two faces it joins
//! ("F1:-x|F1:-z", a repeat marked "~2"), so a face's boundary is the edges that name it, chained
//! end to end into closed loops. A rectangle is one rectangle.two_point call and any other loop of
//! straight edges one closed sketch.line call, which keeps a whole job inside SolidCraft's 256
//! host calls.

use crate::faceup::{self, Face};
use crate::geom::{Mat34, V3};
use serde::Serialize;

/// A point in the sheet's plane: world X and Y (the flat copies lie square to Z).
pub type P2 = [f64; 2];

/// One edge from model.edges: its name, ends and mid point, and its length along the curve.
#[derive(Clone, Debug)]
pub struct Edge {
    pub name: String,
    pub start: V3,
    pub mid: V3,
    pub end: V3,
    pub length: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum Seg {
    Line { a: P2, b: P2 },
    /// Three points on the arc: both ends and one between.
    Arc { a: P2, m: P2, b: P2 },
    Circle { c: P2, r: f64 },
}

/// A closed chain of edges.
pub type Loop = Vec<Seg>;

/// Ends this close (mm) are one point.
const JOIN: f64 = 1e-4;

fn parts(name: &str) -> impl Iterator<Item = &str> {
    name.split('|').map(|p| match p.rfind('~') {
        Some(i) if i + 1 < p.len() && p[i + 1..].bytes().all(|b| b.is_ascii_digit()) => &p[..i],
        _ => p,
    })
}

fn xy(p: V3) -> P2 {
    [p[0], p[1]]
}

fn near(a: P2, b: P2) -> bool {
    (a[0] - b[0]).abs() < JOIN && (a[1] - b[1]).abs() < JOIN
}

fn reversed(s: &Seg) -> Seg {
    match s {
        Seg::Line { a, b } => Seg::Line { a: *b, b: *a },
        Seg::Arc { a, m, b } => Seg::Arc { a: *b, m: *m, b: *a },
        c => c.clone(),
    }
}

fn ends(s: &Seg) -> Option<(P2, P2)> {
    match s {
        Seg::Line { a, b } | Seg::Arc { a, b, .. } => Some((*a, *b)),
        Seg::Circle { .. } => None,
    }
}

fn set_start(s: &mut Seg, p: P2) {
    if let Seg::Line { a, .. } | Seg::Arc { a, .. } = s {
        *a = p;
    }
}

/// The closed loops that bound the face named 'face', after moving the body by 'm'.
pub fn face_loops(edges: &[Edge], face: &str, m: &Mat34) -> Vec<Loop> {
    let mut open: Vec<Seg> = vec![];
    let mut out: Vec<Loop> = vec![];
    for e in edges.iter().filter(|e| parts(&e.name).any(|p| p == face)) {
        let (a, mid, b) = (xy(m.apply(e.start)), xy(m.apply(e.mid)), xy(m.apply(e.end)));
        if near(a, b) {
            // A whole circle: its mid point is the far side.
            if e.length > JOIN {
                let c = [(a[0] + mid[0]) / 2.0, (a[1] + mid[1]) / 2.0];
                let r = ((a[0] - c[0]).powi(2) + (a[1] - c[1]).powi(2)).sqrt();
                out.push(vec![Seg::Circle { c, r }]);
            }
            continue;
        }
        let len = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt();
        // In the plane's own length; a tilted edge has no business on a flat face.
        let straight = (e.length - len).abs() < 1e-6 * e.length.max(1.0) || {
            let d = ((mid[0] - (a[0] + b[0]) / 2.0).powi(2) + (mid[1] - (a[1] + b[1]) / 2.0).powi(2)).sqrt();
            d < 1e-6
        };
        open.push(if straight { Seg::Line { a, b } } else { Seg::Arc { a, m: mid, b } });
    }
    while let Some(first) = open.pop() {
        let mut chain = vec![first];
        loop {
            let Some((start, end)) = chain.first().and_then(ends).zip(chain.last().and_then(ends)).map(|((s, _), (_, e))| (s, e)) else { break };
            if near(start, end) && chain.len() > 1 {
                break;
            }
            let found = open.iter().position(|s| ends(s).is_some_and(|(a, b)| near(a, end) || near(b, end)));
            let Some(k) = found else { break };
            let mut next = open.swap_remove(k);
            if ends(&next).is_some_and(|(a, _)| !near(a, end)) {
                next = reversed(&next);
            }
            set_start(&mut next, end);
            chain.push(next);
        }
        // Close it exactly: the last end is the first start.
        if let (Some((s, _)), Some(last)) = (chain.first().and_then(ends), chain.last_mut()) {
            if let Some((_, e)) = ends(last) {
                if near(s, e) {
                    match last {
                        Seg::Line { b, .. } | Seg::Arc { b, .. } => *b = s,
                        Seg::Circle { .. } => {}
                    }
                }
            }
        }
        // Start a mixed loop just after an arc, so each run of lines is one call.
        let closed = chain.len() > 1 && chain.first().and_then(ends).zip(chain.last().and_then(ends)).is_some_and(|((s, _), (_, e))| near(s, e));
        if closed && chain.iter().any(|s| matches!(s, Seg::Arc { .. })) {
            let n = chain.len();
            if let Some(k) = (0..n).find(|&k| matches!(chain[k], Seg::Line { .. }) && !matches!(chain[(k + n - 1) % n], Seg::Line { .. })) {
                chain.rotate_left(k);
            }
        }
        out.push(chain);
    }
    out
}

/// What one flat part cuts: its outline loops (the faces on the sheet) and its floors, each
/// with its depth, all moved by 'm' with 'up' the side that faces up.
pub fn shapes(faces: &[Face], edges: &[Edge], up: V3, m: &Mat34) -> (Vec<Loop>, Vec<(f64, Vec<Loop>)>) {
    let outline = faceup::bottom_face_names(faces, up).iter().flat_map(|n| face_loops(edges, n, m)).collect();
    let floors = faceup::floors(faces, up).into_iter().map(|f| (f.depth, face_loops(edges, &f.face, m))).collect();
    (outline, floors)
}

/// The host calls it takes to draw a loop: one for a rectangle or a loop of straight edges, one
/// per arc and per run of lines otherwise.
pub fn draw_calls(l: &Loop) -> usize {
    if rectangle(l).is_some() || l.iter().all(|s| matches!(s, Seg::Line { .. })) || matches!(l.as_slice(), [Seg::Circle { .. }]) {
        return 1;
    }
    let mut calls = 0;
    let mut in_run = false;
    for s in l {
        match s {
            Seg::Line { .. } => {
                if !in_run {
                    calls += 1;
                }
                in_run = true;
            }
            _ => {
                calls += 1;
                in_run = false;
            }
        }
    }
    calls
}

/// The two opposite corners when the loop is an axis-aligned rectangle.
pub fn rectangle(l: &Loop) -> Option<(P2, P2)> {
    if l.len() != 4 {
        return None;
    }
    let mut xs: Vec<f64> = vec![];
    let mut ys: Vec<f64> = vec![];
    for s in l {
        let Seg::Line { a, b } = s else { return None };
        if (a[0] - b[0]).abs() > JOIN && (a[1] - b[1]).abs() > JOIN {
            return None;
        }
        for p in [a, b] {
            if !xs.iter().any(|x| (x - p[0]).abs() < JOIN) {
                xs.push(p[0]);
            }
            if !ys.iter().any(|y| (y - p[1]).abs() < JOIN) {
                ys.push(p[1]);
            }
        }
    }
    (xs.len() == 2 && ys.len() == 2).then(|| ([xs[0].min(xs[1]), ys[0].min(ys[1])], [xs[0].max(xs[1]), ys[0].max(ys[1])]))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id() -> Mat34 {
        Mat34 { r: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t: [0.0; 3] }
    }

    fn line(name: &str, a: V3, b: V3) -> Edge {
        let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0];
        let length = ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt();
        Edge { name: name.into(), start: a, mid, end: b, length }
    }

    #[test]
    fn a_square_face_is_one_rectangle() {
        // edges of a 10 x 5 face "F1:-z", listed scrambled and with mixed directions
        let e = vec![
            line("F1:-z|F1:+y", [10.0, 5.0, 0.0], [0.0, 5.0, 0.0]),
            line("F1:-x|F1:-z", [0.0, 0.0, 0.0], [0.0, 5.0, 0.0]),
            line("F1:-y|F1:-z", [0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
            line("F1:+x|F1:-z", [10.0, 0.0, 0.0], [10.0, 5.0, 0.0]),
            line("F1:+z|F1:-x", [0.0, 0.0, 9.0], [0.0, 5.0, 9.0]),
        ];
        let l = face_loops(&e, "F1:-z", &id());
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].len(), 4);
        assert_eq!(rectangle(&l[0]), Some(([0.0, 0.0], [10.0, 5.0])));
        assert_eq!(draw_calls(&l[0]), 1);
    }

    #[test]
    fn repeats_and_hash_names_match_their_face() {
        let e = vec![
            line("F1:+y|F6:-x~2", [0.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
            line("F6:-x|F6:-z#[F1:+y,F8:+y]", [1.0, 0.0, 0.0], [1.0, 1.0, 0.0]),
            line("F6:-z#[F1:+y,F8:+y]|F8:+y", [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]),
            line("F1:+y|F6:-x~1", [0.0, 1.0, 0.0], [0.0, 0.0, 0.0]),
        ];
        assert_eq!(face_loops(&e, "F6:-x", &id())[0].len(), 3, "the three edges that name F6:-x (open: the fourth joins F8:+y)");
        assert_eq!(face_loops(&e, "F1:+y", &id())[0].len(), 2, "two edges, both on F1:+y (the loop is left open)");
        assert_eq!(face_loops(&e, "F6:-z#[F1:+y,F8:+y]", &id()).iter().map(Vec::len).sum::<usize>(), 2);
    }

    #[test]
    fn an_l_shape_is_one_closed_polyline_and_a_hole_is_a_second_loop() {
        let pts = [[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [10.0, 10.0], [10.0, 20.0], [0.0, 20.0]];
        let mut e: Vec<Edge> = (0..6).map(|i| line("A|F", [pts[i][0], pts[i][1], 0.0], [pts[(i + 1) % 6][0], pts[(i + 1) % 6][1], 0.0])).collect();
        // reverse one edge's direction
        let last = e.len() - 1;
        e.swap(1, last);
        e.push(Edge { name: "B|F".into(), start: [3.0, 3.0, 0.0], mid: [5.0, 3.0, 0.0], end: [3.0, 3.0, 0.0], length: 6.283185307179586 });
        let l = face_loops(&e, "F", &id());
        assert_eq!(l.len(), 2);
        let poly = l.iter().find(|x| x.len() == 6).expect("the L");
        assert!(rectangle(poly).is_none());
        assert_eq!(draw_calls(poly), 1);
        for w in 0..poly.len() {
            let (_, e1) = ends(&poly[w]).expect("ends");
            let (s2, _) = ends(&poly[(w + 1) % poly.len()]).expect("ends");
            assert_eq!(e1, s2, "chained end to end exactly");
        }
        let hole = l.iter().find(|x| x.len() == 1).expect("the hole");
        assert_eq!(hole[0], Seg::Circle { c: [4.0, 3.0], r: 1.0 });
    }

    #[test]
    fn a_rounded_corner_costs_an_arc_call() {
        let arc = Edge { name: "A|F".into(), start: [10.0, 0.0, 0.0], mid: [10.0 - 2.0 + 2.0 * 0.7071067811865476, 2.0 - 2.0 * 0.7071067811865476, 0.0], end: [12.0, 2.0, 0.0], length: 3.14159 };
        let e = vec![
            line("B|F", [0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
            arc,
            line("C|F", [12.0, 2.0, 0.0], [12.0, 10.0, 0.0]),
            line("D|F", [12.0, 10.0, 0.0], [0.0, 10.0, 0.0]),
            line("E|F", [0.0, 10.0, 0.0], [0.0, 0.0, 0.0]),
        ];
        let l = face_loops(&e, "F", &id());
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].iter().filter(|s| matches!(s, Seg::Arc { .. })).count(), 1);
        assert_eq!(draw_calls(&l[0]), 2, "one polyline run (wrapping round the start) and one arc... or two runs");
    }

    #[test]
    fn a_move_carries_the_loop() {
        let e = vec![
            line("F|X", [0.0, 0.0, 0.0], [4.0, 0.0, 0.0]),
            line("F|Y", [4.0, 0.0, 0.0], [4.0, 2.0, 0.0]),
            line("F|Z", [4.0, 2.0, 0.0], [0.0, 2.0, 0.0]),
            line("F|W", [0.0, 2.0, 0.0], [0.0, 0.0, 0.0]),
        ];
        // a quarter turn about Z, then 100 along X
        let m = Mat34 { r: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]], t: [100.0, 0.0, 0.0] };
        let l = face_loops(&e, "F", &m);
        assert_eq!(rectangle(&l[0]), Some(([98.0, 0.0], [100.0, 4.0])));
    }
}
