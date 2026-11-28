//! Maker-note decoders. Each camera maker stores its private data (including
//! the shutter counter) in its own format; this module routes the maker-note
//! block to the right decoder.
//!
//! Offsets, conditions and value transformations follow the public ExifTool
//! documentation/source (Phil Harvey and contributors), which is the
//! reference for this kind of data.

pub mod canon;
pub mod fujifilm;
pub mod nikon;
pub mod pentax;
pub mod sony;

use super::container::{FileKind, MakerNote};
use super::report::{Confidence, Counter, CounterKind};
use regex::Regex;

/// Information about the camera needed by the decoders.
pub struct CameraCtx<'s> {
    pub make: &'s str,
    pub model: &'s str,
    pub software: &'s str,
    pub kind: FileKind,
}

/// What a decoder found.
#[derive(Default, Debug)]
pub struct Findings {
    pub counters: Vec<Counter>,
    pub serial: Option<String>,
    /// Maker-internal body identifier (e.g. Sony InternalSerialNumber), used
    /// to tell bodies apart when no serial number is written.
    pub internal_id: Option<String>,
    pub firmware: Option<String>,
    pub lens: Option<String>,
    pub shutter_mode: Option<String>,
    pub notes: Vec<String>,
    /// Explanation used when no counter was found.
    pub missing_reason: Option<String>,
}

impl Findings {
    pub fn push(
        &mut self,
        kind: CounterKind,
        label: &str,
        value: u64,
        source: String,
        confidence: Confidence,
    ) {
        self.counters.push(Counter {
            kind,
            label: label.to_string(),
            value,
            source,
            confidence,
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Brand {
    Canon,
    Nikon,
    Sony,
    Pentax,
    Ricoh,
    Fujifilm,
    Olympus,
    Panasonic,
    Leica,
    Hasselblad,
    Sigma,
    Samsung,
    Other,
}

impl Brand {
    pub fn name(self) -> &'static str {
        match self {
            Brand::Canon => "Canon",
            Brand::Nikon => "Nikon",
            Brand::Sony => "Sony",
            Brand::Pentax => "Pentax",
            Brand::Ricoh => "Ricoh",
            Brand::Fujifilm => "Fujifilm",
            Brand::Olympus => "Olympus / OM System",
            Brand::Panasonic => "Panasonic",
            Brand::Leica => "Leica",
            Brand::Hasselblad => "Hasselblad",
            Brand::Sigma => "Sigma",
            Brand::Samsung => "Samsung",
            Brand::Other => "Khác",
        }
    }

    pub fn from_make(make: &str, model: &str) -> Brand {
        let m = make.to_ascii_uppercase();
        let model_u = model.to_ascii_uppercase();
        if m.starts_with("CANON") {
            Brand::Canon
        } else if m.starts_with("NIKON") {
            Brand::Nikon
        } else if m.starts_with("SONY") {
            Brand::Sony
        } else if m.starts_with("PENTAX") || m.starts_with("ASAHI") {
            Brand::Pentax
        } else if m.starts_with("RICOH") {
            // Pentax bodies made after 2013 report "RICOH IMAGING COMPANY, LTD.".
            if model_u.starts_with("PENTAX") {
                Brand::Pentax
            } else {
                Brand::Ricoh
            }
        } else if m.starts_with("FUJI") {
            Brand::Fujifilm
        } else if m.starts_with("OLYMPUS")
            || m.starts_with("OM DIGITAL")
            || m.starts_with("OM SYSTEM")
        {
            Brand::Olympus
        } else if m.starts_with("PANASONIC") {
            Brand::Panasonic
        } else if m.starts_with("LEICA") {
            Brand::Leica
        } else if m.starts_with("HASSELBLAD") {
            Brand::Hasselblad
        } else if m.starts_with("SIGMA") {
            Brand::Sigma
        } else if m.starts_with("SAMSUNG") {
            Brand::Samsung
        } else {
            Brand::Other
        }
    }
}

/// Decode the maker note for the given brand.
pub fn decode(brand: Brand, mn: &MakerNote<'_>, cam: &CameraCtx<'_>) -> Findings {
    let hdr = mn.header(12);
    // Dispatch on the maker-note signature first (more reliable than Make).
    if hdr.starts_with(b"Nikon\0") {
        return nikon::decode(mn, cam);
    }
    if hdr.starts_with(b"AOC\0")
        || hdr.starts_with(b"PENTAX \0")
        || hdr.starts_with(b"SAMSUNG\0")
        || hdr.starts_with(b"RICOH\0II")
        || hdr.starts_with(b"RICOH\0MM")
    {
        return pentax::decode(mn, cam);
    }
    if hdr.starts_with(b"FUJIFILM") || hdr.starts_with(b"GENERALE") {
        return fujifilm::decode(mn, cam);
    }
    match brand {
        Brand::Canon => canon::decode(std::slice::from_ref(mn), cam),
        Brand::Nikon => nikon::decode(mn, cam),
        Brand::Sony => sony::decode(mn, cam),
        Brand::Hasselblad if regex_match(r"^(HV|Stellar|Lusso|Lunar)", cam.model) => {
            sony::decode(mn, cam)
        }
        _ => Findings::default(),
    }
}

/// Explanation for brands that never write a shutter count into image files.
pub fn brand_without_counter(brand: Brand) -> Option<&'static str> {
    Some(match brand {
        Brand::Olympus => {
            "Olympus / OM System không ghi số lần chụp vào file ảnh. Số shutter chỉ xem được \
             trong menu ẩn (service menu) trên máy ảnh."
        }
        Brand::Panasonic => {
            "Panasonic không ghi số lần chụp vào file ảnh. Số shutter chỉ xem được qua menu ẩn \
             (service menu) trên máy ảnh."
        }
        Brand::Leica => "Leica không ghi số lần chụp vào file ảnh (theo dữ liệu hiện biết).",
        Brand::Hasselblad => {
            "Hasselblad không ghi số lần chụp vào file ảnh; xem trong menu thông tin của máy."
        }
        Brand::Sigma => "Sigma không ghi số lần chụp vào file ảnh (theo dữ liệu hiện biết).",
        Brand::Samsung => "Samsung không ghi số lần chụp vào file ảnh (theo dữ liệu hiện biết).",
        _ => return None,
    })
}

/// Perl-style regex match on the model string (patterns are copied from the
/// ExifTool conditions so behaviour matches exactly).
pub fn regex_match(pattern: &str, text: &str) -> bool {
    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex};
    static CACHE: LazyLock<Mutex<HashMap<String, Regex>>> =
        LazyLock::new(|| Mutex::new(HashMap::new()));
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(re) = cache.get(pattern) {
        return re.is_match(text);
    }
    match Regex::new(pattern) {
        Ok(re) => {
            let r = re.is_match(text);
            cache.insert(pattern.to_string(), re);
            r
        }
        Err(_) => false,
    }
}

/// Read a little/big-endian u32 from a binary blob at `off`.
pub fn blob_u32(blob: &[u8], off: usize, endian: super::bytes::Endian) -> Option<u32> {
    endian.u32(blob, off)
}
