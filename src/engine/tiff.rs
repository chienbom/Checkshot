//! Minimal, defensive TIFF / IFD reader.
//!
//! Almost every RAW format (CR2, NEF, ARW, PEF, DNG, ORF, RW2...) and the EXIF
//! block of JPEG files are TIFF structures. Maker notes are usually TIFF IFDs
//! too, but their value offsets can be relative to a different position, so
//! the "base" is kept explicit (and signed, because Adobe DNG relocates maker
//! notes and offsets must be shifted accordingly).

use super::bytes::{Endian, c_string};

/// Hard limits that protect against corrupt data.
const MAX_ENTRIES: usize = 1000;

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    pub tag: u16,
    pub typ: u16,
    pub count: u32,
    /// Absolute position (in the buffer) of the 4-byte value/offset field.
    pub field_pos: usize,
}

impl Entry {
    pub fn type_size(typ: u16) -> Option<usize> {
        Some(match typ {
            1 | 2 | 6 | 7 => 1,   // BYTE, ASCII, SBYTE, UNDEFINED
            3 | 8 => 2,           // SHORT, SSHORT
            4 | 9 | 11 | 13 => 4, // LONG, SLONG, FLOAT, IFD
            5 | 10 | 12 => 8,     // RATIONAL, SRATIONAL, DOUBLE
            16..=18 => 8,         // LONG8, SLONG8, IFD8 (BigTIFF)
            _ => return None,
        })
    }

    pub fn byte_len(&self) -> Option<usize> {
        Entry::type_size(self.typ)?.checked_mul(self.count as usize)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Ifd {
    pub pos: usize,
    pub entries: Vec<Entry>,
    pub next: u32,
}

impl Ifd {
    pub fn get(&self, tag: u16) -> Option<&Entry> {
        self.entries.iter().find(|e| e.tag == tag)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Tiff<'a> {
    pub data: &'a [u8],
    /// Absolute position that value offsets are relative to.
    pub base: i64,
    pub endian: Endian,
}

impl<'a> Tiff<'a> {
    pub fn new(data: &'a [u8], base: i64, endian: Endian) -> Self {
        Tiff { data, base, endian }
    }

    /// Parse a TIFF header located at `pos`. Accepts the standard magic (42)
    /// plus the Olympus ORF ("RO"/"RS"/"OR") and Panasonic RW2 (0x55) variants.
    /// Returns the reader and the absolute position of the first IFD.
    pub fn from_header(data: &'a [u8], pos: usize) -> Option<(Tiff<'a>, usize)> {
        let endian = Endian::from_marker(data.get(pos..)?)?;
        let magic = endian.u16(data, pos + 2)?;
        match magic {
            42 | 0x4f52 | 0x5352 | 0x55 => {}
            _ => return None,
        }
        let first = endian.u32(data, pos + 4)? as usize;
        let tiff = Tiff::new(data, pos as i64, endian);
        Some((tiff, pos.checked_add(first)?))
    }

    /// Convert an offset (relative to `base`) into an absolute position.
    pub fn abs(&self, offset: u32) -> Option<usize> {
        let p = self.base.checked_add(offset as i64)?;
        if p < 0 || p as usize >= self.data.len() {
            return None;
        }
        Some(p as usize)
    }

    /// Read the IFD at an absolute position.
    pub fn ifd_at(&self, pos: usize) -> Option<Ifd> {
        let n = self.endian.u16(self.data, pos)? as usize;
        if n == 0 || n > MAX_ENTRIES {
            return None;
        }
        let end = pos.checked_add(2 + n * 12)?;
        if end > self.data.len() {
            return None;
        }
        let mut entries = Vec::with_capacity(n);
        for i in 0..n {
            let p = pos + 2 + i * 12;
            entries.push(Entry {
                tag: self.endian.u16(self.data, p)?,
                typ: self.endian.u16(self.data, p + 2)?,
                count: self.endian.u32(self.data, p + 4)?,
                field_pos: p + 8,
            });
        }
        let next = self.endian.u32(self.data, end).unwrap_or(0);
        Some(Ifd { pos, entries, next })
    }

    /// Read the IFD at an offset relative to `base`.
    pub fn ifd(&self, offset: u32) -> Option<Ifd> {
        self.ifd_at(self.abs(offset)?)
    }

    /// Plausibility score of an IFD (used to guess byte order of maker notes
    /// that do not declare it). Higher is better; 0 means "not an IFD".
    pub fn ifd_score(&self, pos: usize) -> usize {
        match self.ifd_at(pos) {
            Some(ifd) => ifd
                .entries
                .iter()
                .filter(|e| Entry::type_size(e.typ).is_some())
                .count(),
            None => 0,
        }
    }

    /// Absolute position of an entry's value data.
    pub fn value_pos(&self, e: &Entry) -> Option<usize> {
        let len = e.byte_len()?;
        if len <= 4 {
            Some(e.field_pos)
        } else {
            let off = self.endian.u32(self.data, e.field_pos)?;
            let p = self.abs(off)?;
            p.checked_add(len).filter(|&end| end <= self.data.len())?;
            Some(p)
        }
    }

    pub fn bytes(&self, e: &Entry) -> Option<&'a [u8]> {
        let p = self.value_pos(e)?;
        let len = e.byte_len()?;
        self.data.get(p..p.checked_add(len)?)
    }

    /// First value of an integer-typed entry.
    pub fn uint(&self, e: &Entry) -> Option<u64> {
        let p = self.value_pos(e)?;
        if e.count == 0 {
            return None;
        }
        match e.typ {
            1 | 7 => self.data.get(p).map(|&b| b as u64),
            3 => self.endian.u16(self.data, p).map(u64::from),
            4 | 13 => self.endian.u32(self.data, p).map(u64::from),
            16 | 18 => self.endian.u64(self.data, p),
            _ => None,
        }
    }

    pub fn string(&self, e: &Entry) -> Option<String> {
        let s = c_string(self.bytes(e)?);
        if s.is_empty() { None } else { Some(s) }
    }

    pub fn rationals(&self, e: &Entry) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        if e.typ != 5 && e.typ != 10 {
            return out;
        }
        if let Some(p) = self.value_pos(e) {
            for i in 0..e.count as usize {
                let q = p + i * 8;
                match (
                    self.endian.u32(self.data, q),
                    self.endian.u32(self.data, q + 4),
                ) {
                    (Some(n), Some(d)) => out.push((n, d)),
                    _ => break,
                }
            }
        }
        out
    }

    /// Convenience helpers that look up a tag in an IFD.
    pub fn tag_string(&self, ifd: &Ifd, tag: u16) -> Option<String> {
        self.string(ifd.get(tag)?)
    }

    pub fn tag_uint(&self, ifd: &Ifd, tag: u16) -> Option<u64> {
        self.uint(ifd.get(tag)?)
    }

    pub fn tag_bytes(&self, ifd: &Ifd, tag: u16) -> Option<&'a [u8]> {
        self.bytes(ifd.get(tag)?)
    }
}

/// Locate a maker-note IFD whose byte order is not declared: try the preferred
/// order first and fall back to the opposite one.
pub fn guess_endian(data: &[u8], pos: usize, preferred: Endian) -> Endian {
    let a = Tiff::new(data, 0, preferred).ifd_score(pos);
    let b = Tiff::new(data, 0, preferred.flip()).ifd_score(pos);
    if b > a { preferred.flip() } else { preferred }
}
