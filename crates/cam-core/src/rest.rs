//! Rest machining for pocket floors that are wide in one place and narrow in another (a 6 mm back
//! groove running into a 12 mm rabbet is one floor face): the big bit clears what it can reach,
//! and only the strips it can't are handed to the next smaller bit.

use crate::geom::{inscribed_diameter, regions, signed_area};
use chipcam_engine::clearing::inset;
use chipcam_engine::{Region, P2};
use cavalier_contours::polyline::{BooleanOp, PlineSource, PlineSourceMut, Polyline};

const STEP: f64 = 0.05;

fn pline(l: &[P2]) -> Polyline<f64> {
    let mut pts = l.to_vec();
    if signed_area(&pts) < 0.0 {
        pts.reverse();
    }
    let mut p = Polyline::new_closed();
    for q in pts {
        p.add(q[0], q[1], 0.0);
    }
    p.remove_redundant(1e-7).unwrap_or(p)
}

fn points(p: &Polyline<f64>) -> Vec<P2> {
    (0..p.vertex_count()).map(|i| {
        let v = p.at(i);
        [v.x, v.y]
    }).collect()
}

/// `a` minus `b` (outer loops), as loops.
fn minus(a: &[Vec<P2>], b: &[P2]) -> Vec<Vec<P2>> {
    let pb = pline(b);
    a.iter().flat_map(|l| {
        let r = pline(l).boolean(&pb, BooleanOp::Not);
        let mut out: Vec<Vec<P2>> = r.pos_plines.iter().map(|x| points(&x.pline)).collect();
        // Not with b inside a returns a as positive and b as a hole: keep both, regions() nests them.
        out.extend(r.neg_plines.iter().map(|x| points(&x.pline)));
        out
    }).filter(|l| l.len() >= 3 && signed_area(l).abs() > 1e-4).collect()
}

fn and(a: &[P2], b: &[P2]) -> Vec<Vec<P2>> {
    let r = pline(a).boolean(&pline(b), BooleanOp::And);
    r.pos_plines.iter().map(|x| points(&x.pline)).filter(|l| l.len() >= 3 && signed_area(l).abs() > 1e-4).collect()
}

/// The areas of `region` a flat end mill of radius `r` can't reach, at least `min_width` wide,
/// grown by `grow` (the next bit's radius, so it overlaps what the big bit cleared) and
/// trimmed back to the region.
pub fn rest_regions(region: &Region, r: f64, min_width: f64, grow: f64) -> Vec<Region> {
    // Where the tool's centre can go, then everything the tool sweeps from there (a touch more,
    // so shared edges don't leave slivers).
    let centres = regions(inset(&region.outer, &region.holes, r, STEP));
    let swept: Vec<Region> = centres.iter().flat_map(|c| regions(inset(&c.outer, &c.holes, -(r + 0.01), STEP))).collect();
    let mut left: Vec<Vec<P2>> = vec![region.outer.clone()];
    for s in &swept {
        left = minus(&left, &s.outer);
    }
    for h in &region.holes {
        left = minus(&left, h);
    }
    let pieces: Vec<Region> = regions(left).into_iter().filter(|p| inscribed_diameter(p) >= min_width).collect();
    let mut out = vec![];
    for p in pieces {
        let grown = regions(inset(&p.outer, &p.holes, -grow, STEP));
        for g in grown {
            let mut clipped = and(&g.outer, &region.outer);
            for h in &region.holes {
                clipped = minus(&clipped, h);
            }
            out.extend(regions(clipped));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<P2> {
        vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]]
    }
    #[test]
    fn groove_running_into_a_rabbet_is_left_for_the_small_bit() {
        // A 12 mm rabbet along the bottom (y 0..12) and a 6 mm groove up the right side.
        let outer = vec![[0.0, 0.0], [400.0, 0.0], [400.0, 400.0], [394.0, 400.0], [394.0, 12.0], [0.0, 12.0]];
        let reg = Region { outer, holes: vec![] };
        let rest = rest_regions(&reg, 3.175, 1.6, 1.5875);
        assert_eq!(rest.len(), 1, "{} pieces", rest.len());
        let (lo, hi) = crate::geom::bbox(rest[0].outer.iter().copied());
        assert!(lo[0] >= 394.0 - 1.6 && hi[0] <= 400.0 + 1e-6, "inside the groove: {lo:?} {hi:?}");
        assert!(hi[1] > 399.0 && lo[1] < 20.0, "runs the groove's length: {lo:?} {hi:?}");
    }
    #[test]
    fn plain_rabbet_needs_no_rest() {
        let reg = Region { outer: rect(0.0, 0.0, 12.0, 406.4), holes: vec![] };
        // Only the corner cusps a round bit always leaves, which are not worth a tool change.
        assert!(rest_regions(&reg, 3.175, 1.6, 1.5875).is_empty());
    }
}
