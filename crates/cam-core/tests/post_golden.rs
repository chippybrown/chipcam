//! The G-code a whole design posts to, compared with files in `tests/golden/`.
//! The Masso files were written by the program before post processors were selectable, so the
//! Masso post (the default) must stay byte-identical. After a deliberate change of output, run
//! with `CHIPCAM_BLESS=1` to rewrite the files, and review the diff.

use chipcam_core::import::ImportedDesign;
use chipcam_core::parts::{self, Settings};
use chipcam_core::project::{self, CamFile};
use chipcam_core::toolpaths;

fn solved() -> Vec<(String, String)> {
    let d: ImportedDesign = serde_json::from_str(include_str!("fixtures/dado-box-16x16.import.json")).unwrap();
    let (parts, auto, skipped) = parts::build(&d, &Settings::default(), 40.0);
    assert!(skipped.is_empty(), "{skipped:?}");
    let (cam, _) = project::merge(None, &auto, &parts, "dado-box-16x16");
    let lib = chipcam_engine::library::Library::parse(include_str!("fixtures/chipcam-tools-starter.json")).ok();
    let _: &CamFile = &cam;
    toolpaths::solve(&parts, &cam, lib.as_ref(), "dado-box-16x16").sheets.into_iter().map(|s| (s.file_name, s.gcode)).collect()
}

fn check(name: &str, text: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(name);
    if std::env::var_os("CHIPCAM_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
    }
    let want = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e} (run with CHIPCAM_BLESS=1)", path.display()));
    assert_eq!(text, want, "{name} changed");
}

#[test]
fn masso_is_byte_identical_to_before_post_processors() {
    let sheets = solved();
    assert!(!sheets.is_empty());
    for (i, (file, gcode)) in sheets.iter().enumerate() {
        assert!(file.ends_with("Masso.nc"), "{file}");
        check(&format!("masso-sheet-{}.nc", i + 1), gcode);
    }
}
