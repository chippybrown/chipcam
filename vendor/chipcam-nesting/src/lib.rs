//! ChipCAM nesting core: everything that doesn't talk to SolidCraft, so it can be unit tested.
//!
//! - [units]: lengths typed the way a woodworker types them ("48", "3/4", "1 1/2 in", "12 mm").
//! - [geom]: small vector / rigid-transform helpers.
//! - [faceup]: which side of a flat panel is machined (dadoes, rabbets, pockets) and goes up.
//! - [pack]: grain-aware MaxRects packing onto 48 x 96 (or any) sheets, many sheets per thickness.
//! - [plan]: ties it together: panels in, sheets with a rigid placement per panel out.

pub mod faceup;
pub mod geom;
pub mod loops;
pub mod pack;
pub mod plan;
pub mod units;

pub use faceup::{Face, SideScore};
pub use geom::{Mat34, V3};
pub use loops::{Edge, Loop, Seg};
pub use pack::{Grain, Item, Placement, SheetSize};
pub use plan::{Panel, Plan, PlannedPart, PlannedSheet, Settings};
