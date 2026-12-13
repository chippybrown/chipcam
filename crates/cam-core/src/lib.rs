//! ChipCAM core: everything except the HTTP server and the browser UI.
//!
//! Pipeline: `import` (solidcraft-cli, read-only) -> `parts` (lay each panel flat, machined side
//! up, outline + pocket floors) -> `project` (the companion `<design>.cam.json`: placements and
//! rules) -> `toolpaths` (chipcam-engine operations + Masso ATC G-code) -> `gcode` (typed
//! segments for the viewer and simulator).

pub mod geom;
pub mod gcode;
pub mod import;
pub mod material;
pub mod parts;
pub mod platform;
pub mod post;
pub mod project;
pub mod rabbet;
pub mod rest;
pub mod tool_library;
pub mod toolpick;
pub mod tool_library_io;
pub mod toolpaths;

pub use import::ImportedDesign;
pub use parts::PartGeom;
pub use project::CamFile;
pub use toolpaths::{SheetResult, Solve};
