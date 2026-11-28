//! Manufacturer-rated shutter durability and wear computation.
//!
//! Only values published by the manufacturer (or reputable spec sources that
//! quote the manufacturer) are included. Models that are not listed simply
//! show no wear indicator; the user can enter a value manually in the GUI.

use super::report::{CounterKind, Report};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rated {
    /// Rated mechanical shutter life in cycles.
    Cycles(u64),
    /// The body has no mechanical shutter (electronic / global shutter only).
    NoMechanicalShutter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RatedLife {
    pub rated: Rated,
    /// Where the number comes from (manufacturer spec page, press release...).
    pub source: &'static str,
}

/// (brand, normalised model key, cycles (0 = no mechanical shutter), source URL)
type Entry = (&'static str, &'static str, u64, &'static str);

include!("shutter_life_data.rs");

/// Normalise a model name for lookup: upper case, brand words removed, only
/// letters and digits kept ("NIKON Z 6_2" -> "Z62", "Canon EOS 5D Mark IV" ->
/// "5DMARKIV", "ILCE-7M3" -> "ILCE7M3", "PENTAX K-3 Mark III" -> "K3MARKIII").
pub fn normalize_model(model: &str) -> String {
    let mut s = model.to_ascii_uppercase();
    for w in [
        "NIKON", "CANON", "EOS", "SONY", "PENTAX", "FUJIFILM", "RICOH", "DIGITAL",
    ] {
        s = s.replace(w, " ");
    }
    let mut key: String = s.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    // Canon writes "R6m2"/"R5m2" for the Mark II bodies.
    for (short, long) in [
        ("R5M2", "R5MARKII"),
        ("R6M2", "R6MARKII"),
        ("R6M3", "R6MARKIII"),
    ] {
        if key == short {
            key = long.to_string();
        }
    }
    key
}

pub fn lookup(brand: &str, model: &str) -> Option<RatedLife> {
    let key = normalize_model(model);
    let brand = brand.to_ascii_lowercase();
    RATED_SHUTTER_LIFE
        .iter()
        .find(|(b, k, _, _)| brand.starts_with(&b.to_ascii_lowercase()) && *k == key)
        .map(|&(_, _, cycles, source)| RatedLife {
            rated: if cycles == 0 {
                Rated::NoMechanicalShutter
            } else {
                Rated::Cycles(cycles)
            },
            source,
        })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wear {
    /// Counter value compared with the rated life.
    pub value: u64,
    pub rated: u64,
    /// value / rated (can exceed 1.0).
    pub fraction: f64,
    /// True when the comparison uses a mechanical-only counter.
    pub mechanical_basis: bool,
}

impl Wear {
    pub fn remaining(&self) -> u64 {
        self.rated.saturating_sub(self.value)
    }
}

/// Wear relative to `rated`, using the mechanical counter when the file has one.
pub fn wear(report: &Report, rated: u64) -> Option<Wear> {
    if rated == 0 {
        return None;
    }
    let mech = report
        .counters
        .iter()
        .find(|c| c.kind == CounterKind::Mechanical);
    let (value, mechanical_basis) = match mech {
        Some(c) => (c.value, true),
        None => (report.primary.as_ref()?.value, false),
    };
    Some(Wear {
        value,
        rated,
        fraction: value as f64 / rated as f64,
        mechanical_basis,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization() {
        assert_eq!(normalize_model("NIKON Z 6_2"), "Z62");
        assert_eq!(normalize_model("NIKON Z6_3"), "Z63");
        assert_eq!(normalize_model("NIKON D850"), "D850");
        assert_eq!(normalize_model("Canon EOS 5D Mark IV"), "5DMARKIV");
        assert_eq!(normalize_model("Canon EOS R6m2"), "R6MARKII");
        assert_eq!(normalize_model("Canon EOS-1D X Mark II"), "1DXMARKII");
        assert_eq!(normalize_model("ILCE-7M3"), "ILCE7M3");
        assert_eq!(normalize_model("PENTAX K-3 Mark III"), "K3MARKIII");
        assert_eq!(normalize_model("X-T3"), "XT3");
        assert_eq!(normalize_model("GFX100 II"), "GFX100II");
    }

    #[test]
    fn lookups_from_real_exif_models() {
        let c = |b: &str, m: &str| lookup(b, m).map(|r| r.rated);
        assert_eq!(c("Nikon", "NIKON D850"), Some(Rated::Cycles(200_000)));
        assert_eq!(c("Nikon", "NIKON Z 6"), Some(Rated::Cycles(200_000)));
        assert_eq!(c("Nikon", "NIKON Z 9"), Some(Rated::NoMechanicalShutter));
        assert_eq!(c("Nikon", "NIKON Z 6_2"), None); // not published
        assert_eq!(c("Canon", "Canon EOS R6m2"), Some(Rated::Cycles(400_000)));
        assert_eq!(
            c("Canon", "Canon EOS 5D Mark IV"),
            Some(Rated::Cycles(150_000))
        );
        assert_eq!(c("Canon", "Canon EOS R"), Some(Rated::Cycles(200_000)));
        assert_eq!(
            c("Canon", "Canon EOS-1D X Mark II"),
            Some(Rated::Cycles(400_000))
        );
        assert_eq!(c("Sony", "ILCE-7RM4"), Some(Rated::Cycles(500_000)));
        assert_eq!(c("Sony", "ILCE-9M3"), Some(Rated::NoMechanicalShutter));
        assert_eq!(c("Sony", "ILCE-7M3"), None); // not published
        assert_eq!(c("Fujifilm", "X-T4"), Some(Rated::Cycles(300_000)));
        assert_eq!(c("Fujifilm", "GFX 100"), Some(Rated::Cycles(150_000)));
        assert_eq!(
            c("Pentax", "PENTAX K-3 Mark III"),
            Some(Rated::Cycles(300_000))
        );
        assert_eq!(c("Pentax", "PENTAX K-1"), Some(Rated::Cycles(300_000)));
        // brand must match
        assert_eq!(c("Pentax", "D850"), None);
    }

    #[test]
    fn table_keys_are_normalized_and_unique() {
        let mut seen = std::collections::HashSet::new();
        for (b, k, _, src) in RATED_SHUTTER_LIFE {
            assert_eq!(*k, normalize_model(k), "key {k} is not normalized");
            assert!(seen.insert((b, k)), "duplicate entry {b} {k}");
            assert!(src.starts_with("http"), "missing source for {b} {k}");
        }
    }
}
