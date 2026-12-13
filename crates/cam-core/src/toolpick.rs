//! The automatic tool pick. From the flat end mills the library really has on the job's machine it
//! chooses three working bits, by the shop's usual convention:
//!
//! * the **primary** bit, nearest 1/4 in: cut-outs, pockets, dados, and open-edge rabbets (which
//!   overcut into the waste with it);
//! * a **big** bit, nearest 1/2 in, when one exists: used for a pocket only when the pocket is wide
//!   enough for it, the 1/4 in then cleans what it left;
//! * a **fine** bit, nearest 1/8 in, when one exists: used only when nothing bigger fits, such as a
//!   small hole or a narrow enclosed groove, and for corner clean-up the primary bit cannot reach.
//!
//! The job's material decides between bits of the same size: a downcut or compression bit for
//! sheet goods, an upcut for solid wood, an O-flute for plastic, read from the bit's name.

use crate::material::Material;
use crate::project::CamFile;
use chipcam_engine::library::Library;
use chipcam_engine::ops::ToolKind;
use serde::Serialize;

/// The working bits, by tool number.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Pick {
    pub primary: u32,
    pub big: Option<u32>,
    pub fine: Option<u32>,
}

impl Pick {
    /// The pocket tools, biggest first.
    pub fn pocket_numbers(&self) -> Vec<u32> {
        self.big.into_iter().chain(Some(self.primary)).chain(self.fine).collect()
    }
}

#[derive(Clone, Debug)]
struct Bit {
    number: u32,
    diameter: f64,
    name: String,
}

/// Every plain flat end mill with a number on the job's machine (the three built-in bits when there
/// is no library).
fn flat_end_mills(cam: &CamFile, lib: Option<&Library>) -> Vec<Bit> {
    match lib {
        Some(l) => l
            .tools()
            .filter(|(_, t)| t.geometry.kind == ToolKind::EndMill && t.geometry.corner_radius <= 0.0 && t.geometry.diameter > 0.0)
            .filter_map(|(_, t)| Some(Bit { number: t.number_on(&cam.machine.name)?, diameter: t.geometry.diameter, name: t.name.clone() }))
            .collect(),
        None => [(1, 12.7, "1/2 in flat end mill"), (2, 6.35, "1/4 in flat end mill"), (3, 3.175, "1/8 in flat end mill")]
            .into_iter()
            .map(|(number, diameter, name)| Bit { number, diameter, name: name.into() })
            .collect(),
    }
}

/// Of the bits whose diameter is within the range, the size nearest the target, and among bits of
/// that size the one that suits the material best (then the lowest number).
fn nearest(bits: &[Bit], material: Material, target: f64, lo: f64, hi: f64) -> Option<u32> {
    let near = bits.iter().filter(|b| b.diameter >= lo && b.diameter <= hi).min_by(|a, b| {
        let da = (a.diameter / target).ln().abs();
        let db = (b.diameter / target).ln().abs();
        da.total_cmp(&db).then(b.diameter.total_cmp(&a.diameter))
    })?;
    bits.iter()
        .filter(|b| (b.diameter - near.diameter).abs() <= 0.03 * near.diameter)
        .min_by_key(|b| (material.bit_rank(&b.name), b.number))
        .map(|b| b.number)
}

/// The three working bits, or `None` when the library has no flat end mill on this machine.
pub fn auto_pick(cam: &CamFile, lib: Option<&Library>) -> Option<Pick> {
    let bits = flat_end_mills(cam, lib);
    let material = Material::of(&cam.rules.material);
    let primary = nearest(&bits, material, 6.35, 0.0, f64::MAX)?;
    let pd = bits.iter().find(|b| b.number == primary)?.diameter;
    let big = nearest(&bits, material, 12.7, pd * 1.6, 20.0);
    let fine = nearest(&bits, material, 3.175, 1.0, pd * 0.65);
    Some(Pick { primary, big, fine })
}

#[cfg(test)]
mod tests {
    use super::*;
    use chipcam_engine::library::{Geometry, Group, LibTool, Number};

    fn tool(name: &str, d: f64, n: u32) -> LibTool {
        LibTool { id: name.into(), name: name.into(), geometry: Geometry { diameter: d, ..Geometry::default() }, numbers: vec![Number { machine: "Router".into(), number: n }], ..LibTool::default() }
    }
    fn lib(tools: Vec<LibTool>) -> Library {
        Library { groups: vec![Group { name: "g".into(), tools }], ..Library::default() }
    }
    fn cam(material: &str) -> CamFile {
        let mut c = CamFile::default();
        c.machine.name = "Router".into();
        c.rules.material = material.into();
        c
    }

    #[test]
    fn picks_by_the_quarter_half_eighth_convention() {
        let l = lib(vec![tool("1/8in", 3.175, 3), tool("1/2in", 12.7, 1), tool("1/4in", 6.35, 2), tool("1/16in", 1.5875, 9)]);
        let p = auto_pick(&cam("Plywood"), Some(&l)).unwrap();
        assert_eq!(p, Pick { primary: 2, big: Some(1), fine: Some(3) });
        assert_eq!(p.pocket_numbers(), vec![1, 2, 3]);
    }

    #[test]
    fn uses_only_what_the_library_has() {
        // No 1/2 in and no 1/8 in: only the 1/4 in, so nothing else can be picked.
        let l = lib(vec![tool("1/4in", 6.35, 2)]);
        assert_eq!(auto_pick(&cam("MDF"), Some(&l)).unwrap(), Pick { primary: 2, big: None, fine: None });
        // A metric library: 6 mm is the primary, 12 mm the big bit, 3 mm the fine one.
        let l = lib(vec![tool("3 mm", 3.0, 7), tool("6 mm", 6.0, 8), tool("12 mm", 12.0, 5)]);
        assert_eq!(auto_pick(&cam("MDF"), Some(&l)).unwrap(), Pick { primary: 8, big: Some(5), fine: Some(7) });
        // Without end mills there is nothing to pick.
        let mut ball = tool("ball", 6.35, 4);
        ball.geometry.kind = ToolKind::BallNose;
        assert_eq!(auto_pick(&cam("MDF"), Some(&lib(vec![ball]))), None);
        // No library at all: the built-in T1-T3.
        assert_eq!(auto_pick(&cam("MDF"), None).unwrap(), Pick { primary: 2, big: Some(1), fine: Some(3) });
    }

    #[test]
    fn tool_numbers_are_per_machine() {
        let mut t = tool("1/4in", 6.35, 2);
        t.numbers[0].machine = "Other".into();
        assert_eq!(auto_pick(&cam("Plywood"), Some(&lib(vec![t]))), None);
    }

    #[test]
    fn the_material_picks_between_bits_of_one_size() {
        let l = lib(vec![tool("1/4in upcut", 6.35, 4), tool("1/4in downcut", 6.35, 5), tool("1/4in O-flute", 6.35, 6)]);
        let pick = |m: &str| auto_pick(&cam(m), Some(&l)).unwrap().primary;
        assert_eq!(pick("Plywood"), 5);
        assert_eq!(pick("MDF"), 5);
        assert_eq!(pick("Hardwood"), 4);
        assert_eq!(pick("Plastic / acrylic"), 6);
        // A bit whose name says nothing: the lowest number.
        let l = lib(vec![tool("a", 6.35, 9), tool("b", 6.35, 3)]);
        assert_eq!(auto_pick(&cam("Plywood"), Some(&l)).unwrap().primary, 3);
    }
}
