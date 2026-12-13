//! Open-edge rabbets: a pocket floor that runs out to the part's outer edge can be cut by a bit
//! wider than the rabbet, because the bit may overhang past the open outer edge into the waste.
//! Chip's rule: the 1/4" (T2) is the primary bit; the 1/8" (T3) is only for geometry that truly
//! needs it (small holes, enclosed grooves/dados). So an open rabbet stays on the bigger bit when
//! the bit's radius fits the rabbet's width, and its open boundary is pushed outward past the part
//! edge so the pocket clearing reaches the interior shoulder cleanly. Interior walls never move.

use crate::geom::edge_distance;
use chipcam_engine::{Region, P2};

fn on_outline(p: P2, outline: &[Region]) -> bool {
    outline.iter().any(|o| edge_distance(p, o) < 0.02)
}

/// True when the segment a-b runs along the part's outer boundary.
fn boundary_on_outline(a: P2, b: P2, outline: &[Region]) -> bool {
    [0.25, 0.5, 0.75].iter().all(|&t| on_outline([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], outline))
}

fn line_intersect(p: P2, d: P2, q: P2, e: P2) -> Option<P2> {
    let den = d[0] * e[1] - d[1] * e[0];
    if den.abs() < 1e-9 * (d[0].hypot(d[1]) * e[0].hypot(e[1])).max(1e-12) {
        return None;
    }
    let t = ((q[0] - p[0]) * e[1] - (q[1] - p[1]) * e[0]) / den;
    Some([p[0] + d[0] * t, p[1] + d[1] * t])
}

/// Push the region's open boundary (edges lying on the part outline) outward by `d` mm.
/// Interior edges stay on their lines. Returns the region unchanged when nothing is open.
pub fn extend_open_edges(reg: &Region, outline: &[Region], d: f64) -> Region {
    let l = &reg.outer;
    let n = l.len();
    if n < 3 || d <= 0.0 {
        return reg.clone();
    }
    // Outer is CCW: the outward side of edge i -> i+1 is to its right.
    let open: Vec<bool> = (0..n).map(|i| boundary_on_outline(l[i], l[(i + 1) % n], outline)).collect();
    if !open.iter().any(|&o| o) {
        return reg.clone();
    }
    // Line of each edge after offsetting open ones outward: (point on line, direction).
    let line = |i: usize| -> (P2, P2) {
        let a = l[i];
        let b = l[(i + 1) % n];
        let dir = [b[0] - a[0], b[1] - a[1]];
        let len = dir[0].hypot(dir[1]).max(1e-12);
        let nrm = [dir[1] / len, -dir[0] / len];
        let off = if open[i] { d } else { 0.0 };
        ([a[0] + nrm[0] * off, a[1] + nrm[1] * off], dir)
    };
    let project = |p: P2, a: P2, dir: P2| -> P2 {
        let ll = dir[0] * dir[0] + dir[1] * dir[1];
        let t = ((a[0] - p[0]) * dir[0] + (a[1] - p[1]) * dir[1]) / ll.max(1e-18);
        [p[0] + dir[0] * t, p[1] + dir[1] * t]
    };
    let mut out: Vec<P2> = Vec::with_capacity(n + 4);
    for i in 0..n {
        let prev = (i + n - 1) % n;
        let (p0, d0) = line(prev);
        let (p1, d1) = line(i);
        match line_intersect(p0, d0, p1, d1) {
            Some(x) => {
                if (x[0] - l[i][0]).hypot(x[1] - l[i][1]) <= 4.0 * d + 1.0 {
                    out.push(x);
                } else {
                    out.push(l[i]);
                }
            }
            None => {
                // Parallel edges meeting at this vertex (a step or a straight continuation).
                if open[prev] == open[i] {
                    out.push(project(p1, l[i], d1));
                } else {
                    // A step between an open and an interior edge: keep both offset endpoints so
                    // the joining edge stays where it was (never cuts into the part).
                    out.push(project(p0, l[i], d0));
                    out.push(project(p1, l[i], d1));
                }
            }
        }
    }
    Region { outer: out, holes: reg.holes.clone() }
}

/// Does any boundary edge of the region lie on the part outline?
pub fn has_open_edge(reg: &Region, outline: &[Region]) -> bool {
    let l = &reg.outer;
    (0..l.len()).any(|i| boundary_on_outline(l[i], l[(i + 1) % l.len()], outline))
}
