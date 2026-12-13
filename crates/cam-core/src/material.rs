//! The six sheet materials a job can be cut from, and what ChipCAM knows about each: which bits suit
//! it (the automatic tool pick) and conservative starting feeds and speeds (hints).
//!
//! The job stores the material as a plain name in `rules.material` ("Plywood", "MDF", ...), as it
//! always did; a name this list does not know (a custom material in a tool library) is kept and
//! treated like plywood.

use crate::project::Feed;
use chipcam_engine::library::Library;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Plywood,
    Mdf,
    Melamine,
    Hardwood,
    Softwood,
    Plastic,
}

pub const ALL: [Material; 6] = [Material::Plywood, Material::Mdf, Material::Melamine, Material::Hardwood, Material::Softwood, Material::Plastic];

impl Material {
    /// The name saved in the job and shown in the picker.
    pub fn label(self) -> &'static str {
        match self {
            Material::Plywood => "Plywood",
            Material::Mdf => "MDF",
            Material::Melamine => "Melamine / particleboard",
            Material::Hardwood => "Hardwood",
            Material::Softwood => "Softwood",
            Material::Plastic => "Plastic / acrylic",
        }
    }

    /// Which material a name means: its own label, or common words ("birch ply", "chipboard",
    /// "acrylic", "oak", "pine"). `None` when it is not one of the six.
    pub fn from_name(name: &str) -> Option<Material> {
        let n = name.trim().to_lowercase();
        let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
        if n.is_empty() {
            None
        } else if has(&["mdf", "fibreboard", "fiberboard", "hdf"]) {
            Some(Material::Mdf)
        } else if has(&["melamine", "particle", "chipboard", "laminate"]) {
            Some(Material::Melamine)
        } else if has(&["plastic", "acrylic", "plexi", "pvc", "hdpe", "abs", "delrin", "polycarb", "uhmw"]) {
            Some(Material::Plastic)
        } else if has(&["ply", "osb"]) {
            Some(Material::Plywood)
        } else if has(&["soft", "pine", "fir", "cedar", "spruce"]) {
            Some(Material::Softwood)
        } else if has(&["hard", "oak", "maple", "walnut", "cherry", "ash", "birch", "beech", "mahogany"]) {
            Some(Material::Hardwood)
        } else {
            None
        }
    }

    /// The job's material, plywood when the name is empty or unknown.
    pub fn of(name: &str) -> Material {
        Material::from_name(name).unwrap_or(Material::Plywood)
    }

    /// Words in a bit's name that make it a better choice for this material, best first. Sheet
    /// goods and veneers chip on the top face, so a downcut or compression bit leaves it clean;
    /// solid wood clears chips best with an upcut; plastics want a single-flute "O-flute" bit.
    pub fn bit_words(self) -> &'static [&'static str] {
        match self {
            Material::Plywood | Material::Melamine => &["compression", "downcut", "down cut", "down-cut"],
            Material::Mdf => &["downcut", "down cut", "down-cut", "compression"],
            Material::Hardwood | Material::Softwood => &["upcut", "up cut", "up-cut", "spiral"],
            Material::Plastic => &["o-flute", "o flute", "single", "plastic", "acrylic"],
        }
    }

    /// How well a bit's name suits this material: 0 is best, larger is worse, `bit_words().len()` is "no clue".
    pub fn bit_rank(self, bit_name: &str) -> usize {
        let n = bit_name.to_lowercase();
        self.bit_words().iter().position(|w| n.contains(w)).unwrap_or(self.bit_words().len())
    }

    /// Chip load for a 1/4 in (6.35 mm) two-flute bit, mm per tooth. Deliberately on the cautious
    /// side: slow enough to be safe on a hobby or shop router, and a tested setting beats it.
    fn chipload_quarter_inch(self) -> f64 {
        match self {
            Material::Plywood => 0.080,
            Material::Mdf => 0.100,
            Material::Melamine => 0.070,
            Material::Hardwood => 0.065,
            Material::Softwood => 0.090,
            Material::Plastic => 0.060,
        }
    }

    fn rpm(self) -> f64 {
        match self {
            Material::Hardwood => 16000.0,
            Material::Plastic => 12000.0,
            _ => 18000.0,
        }
    }

    /// Deepest pass per bit diameter.
    fn step_down_ratio(self) -> f64 {
        match self {
            Material::Mdf => 0.6,
            Material::Plywood | Material::Melamine | Material::Softwood => 0.5,
            Material::Hardwood | Material::Plastic => 0.3,
        }
    }

    /// Starting speeds and feeds for a flat end mill of this diameter (mm) and flute count: feed is
    /// rpm x flutes x chip load, the chip load growing a little slower than the bit does. A hint to
    /// start from, never a promise: ChipCAM only uses it when asked.
    pub fn hint(self, diameter: f64, flutes: u32) -> Feed {
        let d = diameter.clamp(1.0, 25.0);
        let flutes = flutes.max(1) as f64;
        let rpm = if d >= 12.0 { self.rpm() * 0.9 } else { self.rpm() };
        let chip = (self.chipload_quarter_inch() * (d / 6.35).powf(0.8)).max(0.02);
        let feed = (rpm * flutes * chip / 10.0).round() * 10.0;
        let pocket_step = ((self.step_down_ratio() * d) * 10.0).round() / 10.0;
        let pocket_step = pocket_step.clamp(0.5, 12.0);
        Feed {
            rpm: (rpm / 100.0).round() * 100.0,
            feed,
            plunge: (feed * 0.4 / 10.0).round() * 10.0,
            pocket_step,
            profile_step: ((pocket_step * 1.5).min(d) * 10.0).round() / 10.0,
            stepover: if self == Material::Hardwood { 0.35 } else { 0.4 },
        }
    }
}

/// The material name as the tool library spells it, so its cutting data is found: the name itself
/// when the library has it, else the library's material that means the same thing ("Melamine" for
/// "Melamine / particleboard"), else the name unchanged.
pub fn library_name(name: &str, lib: Option<&Library>) -> String {
    let Some(lib) = lib else { return name.to_string() };
    let names: Vec<&str> = lib.materials.iter().map(String::as_str).chain(lib.tools().flat_map(|(_, t)| t.cutting.iter().map(|c| c.material.as_str()))).collect();
    if let Some(m) = names.iter().find(|m| m.trim().eq_ignore_ascii_case(name.trim())) {
        return (*m).to_string();
    }
    if let Some(want) = Material::from_name(name) {
        if let Some(m) = names.iter().find(|m| Material::from_name(m) == Some(want)) {
            return (*m).to_string();
        }
    }
    name.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_map_to_the_six_materials() {
        for m in ALL {
            assert_eq!(Material::from_name(m.label()), Some(m), "{}", m.label());
        }
        assert_eq!(Material::from_name("Baltic birch plywood"), Some(Material::Plywood));
        assert_eq!(Material::from_name("chipboard"), Some(Material::Melamine));
        assert_eq!(Material::from_name("White Oak"), Some(Material::Hardwood));
        assert_eq!(Material::from_name("Aluminium"), None);
        assert_eq!(Material::of(""), Material::Plywood);
        assert_eq!(Material::of("Aluminium"), Material::Plywood);
    }

    #[test]
    fn hints_are_chipload_based_and_conservative() {
        let h = Material::Plywood.hint(6.35, 2);
        assert_eq!(h.rpm, 18000.0);
        // 18000 rpm x 2 flutes x 0.08 mm = 2880 mm/min, below the 3800 the shop runs.
        assert_eq!(h.feed, 2880.0);
        assert_eq!(h.plunge, 1150.0);
        assert!((h.pocket_step - 3.2).abs() < 1e-9);
        // Harder or stickier materials go slower, bigger bits go faster, smaller bits slower.
        assert!(Material::Hardwood.hint(6.35, 2).feed < h.feed);
        assert!(Material::Plastic.hint(6.35, 2).rpm < h.rpm);
        assert!(Material::Plywood.hint(12.7, 2).feed > h.feed);
        assert!(Material::Plywood.hint(3.175, 2).feed < h.feed);
        assert!(Material::Plywood.hint(6.35, 1).feed < h.feed);
        for m in ALL {
            for d in [1.0, 3.175, 6.35, 12.7, 25.0] {
                let f = m.hint(d, 2);
                assert!(f.feed > 0.0 && f.plunge > 0.0 && f.pocket_step >= 0.5 && f.profile_step >= f.pocket_step.min(d), "{m:?} {d}");
            }
        }
    }

    #[test]
    fn bit_names_rank_by_material() {
        assert!(Material::Plywood.bit_rank("1/4in downcut") < Material::Plywood.bit_rank("1/4in upcut"));
        assert!(Material::Hardwood.bit_rank("1/4in upcut") < Material::Hardwood.bit_rank("1/4in downcut"));
        assert!(Material::Plastic.bit_rank("1/4in O-flute") < Material::Plastic.bit_rank("1/4in compression"));
    }
}
