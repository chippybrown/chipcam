//! Grain-aware MaxRects packing of rectangles onto sheets, in the machine's own coordinates.
//!
//! Chip's router loads a sheet with its short side along X (48 in) and its long side along Y (96 in),
//! (0, 0) at the bottom-left corner. `SheetSize::width` is the X extent, `SheetSize::length` the Y
//! extent. A part's own size is `w` along its grain axis and `h` across it. Each part keeps
//! `spacing` (the bit's kerf plus a web) to its neighbours and `margin` to the sheet's edges.
//! Parts go largest first, each into the first sheet with room, and a new sheet starts when none has.
//! `Fill` says how a sheet fills up: in columns along Y, in rows along X, or best fit.

use serde::{Deserialize, Serialize};

const EPS: f64 = 1e-6;

/// Which way the grain of a part runs on the sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grain {
    /// The part's grain (long) axis along the sheet's long side (Y, 96 in).
    #[default]
    Length,
    /// The part's grain axis across the sheet (X, 48 in).
    Width,
    /// Either way: whichever fits best (0 or 90 degrees).
    Free,
}

impl Grain {
    pub fn parse(s: &str) -> Option<Grain> {
        match s.trim().to_ascii_lowercase().as_str() {
            "length" | "along_length" | "y" | "long" | "along_y" => Some(Grain::Length),
            "width" | "along_width" | "x" | "across" | "along_x" => Some(Grain::Width),
            "free" | "any" | "none" | "rotate" => Some(Grain::Free),
            _ => None,
        }
    }
}

/// How parts are packed onto a sheet from its (0, 0) corner.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    /// Fill the left column up along Y first, then the next column to its right.
    #[default]
    Columns,
    /// Fill the bottom row along X first, then the next row above it.
    Rows,
    /// Tightest fit wherever it is: the most parts per sheet.
    Best,
}

impl Fill {
    pub fn parse(s: &str) -> Option<Fill> {
        match s.trim().to_ascii_lowercase().as_str() {
            "columns" | "column" | "along_y" | "y" => Some(Fill::Columns),
            "rows" | "row" | "along_x" | "x" => Some(Fill::Rows),
            "best" | "compact" | "best_fit" => Some(Fill::Best),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetSize {
    /// Along Y (mm): 2438.4 for 96 in.
    pub length: f64,
    /// Along X (mm): 1219.2 for 48 in.
    pub width: f64,
    /// Clear edge around the sheet (mm).
    pub margin: f64,
    /// Gap between parts (mm).
    pub spacing: f64,
}

impl Default for SheetSize {
    fn default() -> Self {
        SheetSize { length: 2438.4, width: 1219.2, margin: 12.7, spacing: 12.7 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item {
    pub id: usize,
    /// Along the part's grain axis.
    pub w: f64,
    /// Across it.
    pub h: f64,
    pub grain: Grain,
}

/// Where a part went: its lower-left corner on the sheet (from the sheet's (0, 0), margin included),
/// its extent along X (dx) and Y (dy), and whether its grain runs along X (turned from the usual
/// grain along Y).
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Placement {
    pub id: usize,
    pub sheet: usize,
    pub x: f64,
    pub y: f64,
    pub dx: f64,
    pub dy: f64,
    pub rotated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl Rect {
    fn contains(&self, o: &Rect) -> bool {
        o.x >= self.x - EPS && o.y >= self.y - EPS && o.x + o.w <= self.x + self.w + EPS && o.y + o.h <= self.y + self.h + EPS
    }
    fn overlaps(&self, o: &Rect) -> bool {
        o.x < self.x + self.w - EPS && o.x + o.w > self.x + EPS && o.y < self.y + self.h - EPS && o.y + o.h > self.y + EPS
    }
}

fn q(v: f64) -> f64 {
    (v * 1e4).round()
}

struct Bin {
    free: Vec<Rect>,
}

impl Bin {
    fn new(w: f64, h: f64) -> Bin {
        Bin { free: vec![Rect { x: 0.0, y: 0.0, w, h }] }
    }

    /// The best spot for one of the sizes given: (rect, which size).
    fn find(&self, sizes: &[(f64, f64)], fill: Fill) -> Option<(Rect, usize)> {
        let mut best: Option<([f64; 4], Rect, usize)> = None;
        for f in &self.free {
            for (k, &(w, h)) in sizes.iter().enumerate() {
                if w <= f.w + EPS && h <= f.h + EPS {
                    let (dw, dh) = (f.w - w, f.h - h);
                    let fit = (q(dw.min(dh)), q(dw.max(dh)));
                    let score = match fill {
                        Fill::Columns => [q(f.x), q(f.y), fit.0, fit.1],
                        Fill::Rows => [q(f.y), q(f.x), fit.0, fit.1],
                        Fill::Best => [fit.0, fit.1, q(f.y), q(f.x)],
                    };
                    if best.as_ref().is_none_or(|(s, _, _)| score < *s) {
                        best = Some((score, Rect { x: f.x, y: f.y, w, h }, k));
                    }
                }
            }
        }
        best.map(|(_, r, k)| (r, k))
    }

    fn take(&mut self, used: Rect) {
        let mut next = Vec::with_capacity(self.free.len() + 4);
        for f in self.free.drain(..) {
            if !f.overlaps(&used) {
                next.push(f);
                continue;
            }
            if used.x > f.x + EPS {
                next.push(Rect { x: f.x, y: f.y, w: used.x - f.x, h: f.h });
            }
            if used.x + used.w < f.x + f.w - EPS {
                next.push(Rect { x: used.x + used.w, y: f.y, w: f.x + f.w - used.x - used.w, h: f.h });
            }
            if used.y > f.y + EPS {
                next.push(Rect { x: f.x, y: f.y, w: f.w, h: used.y - f.y });
            }
            if used.y + used.h < f.y + f.h - EPS {
                next.push(Rect { x: f.x, y: used.y + used.h, w: f.w, h: f.y + f.h - used.y - used.h });
            }
        }
        // Drop free rectangles inside others (keep the first of equal ones).
        let mut kept: Vec<Rect> = Vec::with_capacity(next.len());
        for (i, r) in next.iter().enumerate() {
            let inside = next.iter().enumerate().any(|(j, o)| j != i && o.contains(r) && (!r.contains(o) || j < i));
            if !inside {
                kept.push(*r);
            }
        }
        self.free = kept;
    }
}

/// The result of packing: placements, parts too big for an empty sheet, and the sheet count.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Packing {
    pub placements: Vec<Placement>,
    pub too_big: Vec<usize>,
    pub sheets: usize,
}

/// Pack the items onto as many sheets of one size as they need.
pub fn pack(items: &[Item], sheet: &SheetSize, fill: Fill) -> Packing {
    let s = sheet.spacing.max(0.0);
    // The bin is X (width) by Y (length); each part carries one spacing, the bin gets one back.
    let (bx, by) = (sheet.width - 2.0 * sheet.margin + s, sheet.length - 2.0 * sheet.margin + s);
    let mut order: Vec<&Item> = items.iter().collect();
    // Largest first: longest side, then area, then the caller's order.
    order.sort_by(|a, b| {
        let ka = (a.w.max(a.h), a.w * a.h);
        let kb = (b.w.max(b.h), b.w * b.h);
        kb.0.total_cmp(&ka.0).then(kb.1.total_cmp(&ka.1)).then(a.id.cmp(&b.id))
    });
    let mut bins: Vec<Bin> = Vec::new();
    let mut out = Packing::default();
    for it in order {
        // Sizes as (extent along X, extent along Y); the grain axis is the part's w.
        let mut sizes = Vec::with_capacity(2);
        let mut turned = Vec::with_capacity(2);
        if matches!(it.grain, Grain::Length | Grain::Free) {
            sizes.push((it.h + s, it.w + s));
            turned.push(false);
        }
        if matches!(it.grain, Grain::Width | Grain::Free) {
            sizes.push((it.w + s, it.h + s));
            turned.push(true);
        }
        if !sizes.iter().any(|&(w, h)| w <= bx + EPS && h <= by + EPS) {
            out.too_big.push(it.id);
            continue;
        }
        let place = |sheet_ix: usize, r: Rect, k: usize| Placement {
            id: it.id,
            sheet: sheet_ix,
            x: sheet.margin + r.x,
            y: sheet.margin + r.y,
            dx: r.w - s,
            dy: r.h - s,
            rotated: turned[k],
        };
        let mut placed = None;
        for (bi, bin) in bins.iter_mut().enumerate() {
            if let Some((r, k)) = bin.find(&sizes, fill) {
                bin.take(r);
                placed = Some(place(bi, r, k));
                break;
            }
        }
        if placed.is_none() {
            let mut bin = Bin::new(bx, by);
            if let Some((r, k)) = bin.find(&sizes, fill) {
                bin.take(r);
                placed = Some(place(bins.len(), r, k));
                bins.push(bin);
            }
        }
        match placed {
            Some(p) => out.placements.push(p),
            None => out.too_big.push(it.id),
        }
    }
    out.sheets = bins.len();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// No two parts closer than the spacing, all inside the margins.
    fn check(p: &Packing, sheet: &SheetSize) {
        for a in &p.placements {
            assert!(a.x >= sheet.margin - 1e-6 && a.y >= sheet.margin - 1e-6, "{a:?} in the margin");
            assert!(a.x + a.dx <= sheet.width - sheet.margin + 1e-6, "{a:?} off the sheet's X (width)");
            assert!(a.y + a.dy <= sheet.length - sheet.margin + 1e-6, "{a:?} off the sheet's Y (length)");
            for b in &p.placements {
                if a.id == b.id || a.sheet != b.sheet {
                    continue;
                }
                let gap_x = (b.x - (a.x + a.dx)).max(a.x - (b.x + b.dx));
                let gap_y = (b.y - (a.y + a.dy)).max(a.y - (b.y + b.dy));
                assert!(gap_x >= sheet.spacing - 1e-6 || gap_y >= sheet.spacing - 1e-6, "{a:?} and {b:?} too close");
            }
        }
    }

    fn squares(n: usize) -> Vec<Item> {
        (0..n).map(|id| Item { id, w: 406.4, h: if id < 2 { 406.4 } else { 394.4 }, grain: Grain::Length }).collect()
    }

    #[test]
    fn default_sheet_is_48_x_by_96_y() {
        let s = SheetSize::default();
        assert!((s.width - 48.0 * 25.4).abs() < 1e-9 && (s.length - 96.0 * 25.4).abs() < 1e-9);
    }

    #[test]
    fn columns_fill_up_y_from_the_corner() {
        let sheet = SheetSize::default();
        let p = pack(&squares(4), &sheet, Fill::Columns);
        assert_eq!((p.sheets, p.placements.len()), (1, 4));
        check(&p, &sheet);
        // One column at the left margin, stacked along +Y from the bottom.
        assert!(p.placements.iter().all(|a| (a.x - 12.7).abs() < 1e-9), "{:?}", p.placements);
        let mut ys: Vec<f64> = p.placements.iter().map(|a| a.y).collect();
        ys.sort_by(f64::total_cmp);
        assert!((ys[0] - 12.7).abs() < 1e-9 && ys.windows(2).all(|w| w[1] > w[0]));
    }

    #[test]
    fn rows_fill_along_x_first() {
        let sheet = SheetSize::default();
        let p = pack(&squares(4), &sheet, Fill::Rows);
        check(&p, &sheet);
        // 48 in holds two 16 in parts across: the bottom row has two, the rest start the next row.
        let bottom = p.placements.iter().filter(|a| (a.y - 12.7).abs() < 1e-9).count();
        assert_eq!(bottom, 2, "{:?}", p.placements);
        assert!(p.placements.iter().filter(|a| a.y > 12.7 + 1.0).all(|a| a.y >= 12.7 + 406.4 + 12.7 - 1e-6));
        assert!(p.placements.iter().any(|a| (a.x - 12.7).abs() < 1e-9 && (a.y - 12.7).abs() < 1e-9));
    }

    #[test]
    fn grain_is_respected() {
        let sheet = SheetSize::default();
        // A 30 x 4 in rail with grain along Y stays 762 long in Y; grain across X it lies along X.
        let along = pack(&[Item { id: 0, w: 762.0, h: 101.6, grain: Grain::Length }], &sheet, Fill::Columns);
        let a = along.placements[0];
        assert!(!a.rotated && (a.dy - 762.0).abs() < 1e-9 && (a.dx - 101.6).abs() < 1e-9);
        let across = pack(&[Item { id: 0, w: 762.0, h: 101.6, grain: Grain::Width }], &sheet, Fill::Columns);
        let a = across.placements[0];
        assert!(a.rotated && (a.dx - 762.0).abs() < 1e-9 && (a.dy - 101.6).abs() < 1e-9);
        // 60 in of grain across a 48 in X can't fit; free rotation lays it along the 96 in Y.
        let long = Item { id: 0, w: 1524.0, h: 300.0, grain: Grain::Width };
        assert_eq!(pack(&[long], &sheet, Fill::Columns).too_big, vec![0]);
        let free = pack(&[Item { grain: Grain::Free, ..long }], &sheet, Fill::Columns);
        assert_eq!(free.placements.len(), 1);
        assert!(!free.placements[0].rotated && (free.placements[0].dy - 1524.0).abs() < 1e-9);
    }

    #[test]
    fn overflow_makes_more_sheets() {
        let sheet = SheetSize::default();
        // 30 cabinet sides of 30 x 23 1/4 in, grain along Y: 3 along the 96 in and 2 across the
        // 48 in fit a sheet, so 6 a sheet and 5 sheets, whichever way the sheet fills.
        let items: Vec<Item> = (0..30).map(|id| Item { id, w: 762.0, h: 590.55, grain: Grain::Length }).collect();
        for fill in [Fill::Columns, Fill::Rows, Fill::Best] {
            let p = pack(&items, &sheet, fill);
            assert_eq!(p.placements.len(), 30);
            check(&p, &sheet);
            assert_eq!(p.sheets, 5, "{fill:?}");
        }
    }

    #[test]
    fn mixed_sizes_stay_apart() {
        let sheet = SheetSize { spacing: 19.05, margin: 12.7, ..Default::default() };
        let sizes = [(900.0, 600.0), (700.0, 120.0), (300.0, 300.0), (1200.0, 80.0), (450.0, 450.0), (60.0, 60.0), (2000.0, 100.0), (800.0, 560.0)];
        let items: Vec<Item> = sizes
            .iter()
            .enumerate()
            .map(|(id, &(w, h))| Item { id, w, h, grain: if id % 3 == 0 { Grain::Free } else { Grain::Length } })
            .collect();
        for fill in [Fill::Columns, Fill::Rows, Fill::Best] {
            let p = pack(&items, &sheet, fill);
            assert_eq!(p.placements.len(), sizes.len());
            check(&p, &sheet);
            for a in &p.placements {
                if items[a.id].grain == Grain::Length {
                    assert!(!a.rotated);
                }
            }
        }
    }

    #[test]
    fn words() {
        assert_eq!(Grain::parse("Along_Width"), Some(Grain::Width));
        assert_eq!(Grain::parse("free"), Some(Grain::Free));
        assert_eq!(Grain::parse("y"), Some(Grain::Length));
        assert_eq!(Grain::parse("diagonal"), None);
        assert_eq!(Fill::parse("Columns"), Some(Fill::Columns));
        assert_eq!(Fill::parse("along_x"), Some(Fill::Rows));
        assert_eq!(Fill::parse("best"), Some(Fill::Best));
        assert_eq!(Fill::parse("spiral"), None);
    }
}
