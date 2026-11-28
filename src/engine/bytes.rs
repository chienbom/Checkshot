//! Bounds-checked byte readers. Every read returns `None` instead of panicking
//! when the requested range falls outside the buffer, so a truncated or corrupt
//! file can never crash the program.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endian {
    Little,
    Big,
}

impl Endian {
    pub fn flip(self) -> Endian {
        match self {
            Endian::Little => Endian::Big,
            Endian::Big => Endian::Little,
        }
    }

    /// Byte order from a TIFF-style marker ("II" / "MM").
    pub fn from_marker(m: &[u8]) -> Option<Endian> {
        match m.get(..2)? {
            b"II" => Some(Endian::Little),
            b"MM" => Some(Endian::Big),
            _ => None,
        }
    }

    pub fn u16(self, d: &[u8], pos: usize) -> Option<u16> {
        let b: [u8; 2] = d.get(pos..pos.checked_add(2)?)?.try_into().ok()?;
        Some(match self {
            Endian::Little => u16::from_le_bytes(b),
            Endian::Big => u16::from_be_bytes(b),
        })
    }

    pub fn u32(self, d: &[u8], pos: usize) -> Option<u32> {
        let b: [u8; 4] = d.get(pos..pos.checked_add(4)?)?.try_into().ok()?;
        Some(match self {
            Endian::Little => u32::from_le_bytes(b),
            Endian::Big => u32::from_be_bytes(b),
        })
    }

    pub fn u64(self, d: &[u8], pos: usize) -> Option<u64> {
        let b: [u8; 8] = d.get(pos..pos.checked_add(8)?)?.try_into().ok()?;
        Some(match self {
            Endian::Little => u64::from_le_bytes(b),
            Endian::Big => u64::from_be_bytes(b),
        })
    }
}

pub fn be_u32(d: &[u8], pos: usize) -> Option<u32> {
    Endian::Big.u32(d, pos)
}

pub fn be_u64(d: &[u8], pos: usize) -> Option<u64> {
    Endian::Big.u64(d, pos)
}

pub fn le_u32(d: &[u8], pos: usize) -> Option<u32> {
    Endian::Little.u32(d, pos)
}

pub fn slice(d: &[u8], pos: usize, len: usize) -> Option<&[u8]> {
    d.get(pos..pos.checked_add(len)?)
}

/// Decode a C string: cut at the first NUL, drop control characters and trim.
pub fn c_string(raw: &[u8]) -> String {
    let end = raw.iter().position(|&b| b == 0).unwrap_or(raw.len());
    let s = String::from_utf8_lossy(&raw[..end]);
    s.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string()
}

pub fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || hay.len() < needle.len() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}
