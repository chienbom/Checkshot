//! File container detection and metadata extraction.
//!
//! Turns raw file bytes into a [`Meta`]: the basic EXIF fields (make, model,
//! date, serial, lens...) plus the location of the maker-note block, which is
//! where camera makers store the shutter counter.

use super::bytes::{Endian, be_u32, be_u64, slice};
use super::tiff::{Ifd, Tiff};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileKind {
    Jpeg,
    Cr2,
    Cr3,
    Crw,
    Nef,
    Nrw,
    Arw,
    Sr2,
    Srf,
    Pef,
    Dng,
    Raf,
    Orf,
    Rw2,
    Srw,
    Iiq,
    Fff,
    Erf,
    X3f,
    Mrw,
    Heif,
    Tiff,
    Unknown,
}

impl FileKind {
    pub fn label(self) -> &'static str {
        match self {
            FileKind::Jpeg => "JPEG",
            FileKind::Cr2 => "Canon CR2",
            FileKind::Cr3 => "Canon CR3",
            FileKind::Crw => "Canon CRW",
            FileKind::Nef => "Nikon NEF",
            FileKind::Nrw => "Nikon NRW",
            FileKind::Arw => "Sony ARW",
            FileKind::Sr2 => "Sony SR2",
            FileKind::Srf => "Sony SRF",
            FileKind::Pef => "Pentax PEF",
            FileKind::Dng => "DNG",
            FileKind::Raf => "Fujifilm RAF",
            FileKind::Orf => "Olympus/OM ORF",
            FileKind::Rw2 => "Panasonic RW2",
            FileKind::Srw => "Samsung SRW",
            FileKind::Iiq => "Phase One IIQ",
            FileKind::Fff => "Hasselblad 3FR/FFF",
            FileKind::Erf => "Epson ERF",
            FileKind::X3f => "Sigma X3F",
            FileKind::Mrw => "Minolta MRW",
            FileKind::Heif => "HEIF/HIF",
            FileKind::Tiff => "TIFF",
            FileKind::Unknown => "Không xác định",
        }
    }
}

/// Location of a maker-note block inside the file buffer.
#[derive(Clone, Copy, Debug)]
pub struct MakerNote<'a> {
    pub data: &'a [u8],
    /// Absolute start of the maker-note bytes.
    pub start: usize,
    pub len: usize,
    /// The TIFF structure the maker note belongs to. Maker notes whose offsets
    /// are "parent relative" (Canon, Sony, Pentax AOC) resolve against
    /// `parent.base`; others (Nikon, Fujifilm...) carry their own base.
    pub parent: Tiff<'a>,
    /// Absolute position of an already located IFD (Canon CR3 CMT3 box).
    pub preset_ifd: Option<usize>,
}

impl<'a> MakerNote<'a> {
    pub fn header(&self, n: usize) -> &'a [u8] {
        let end = (self.start + n.min(self.len)).min(self.data.len());
        &self.data[self.start.min(end)..end]
    }
}

#[derive(Clone, Debug)]
pub struct Meta<'a> {
    pub kind: FileKind,
    pub make: Option<String>,
    pub model: Option<String>,
    pub software: Option<String>,
    pub datetime: Option<String>,
    pub body_serial: Option<String>,
    pub lens_make: Option<String>,
    pub lens_model: Option<String>,
    pub makernote: Option<MakerNote<'a>>,
    /// Maker note recovered from DNGPrivateData (Adobe "MakN" or Pentax DNG).
    pub dng_makernote: Option<MakerNote<'a>>,
    /// Additional maker-note blocks (Canon CR3 timed metadata "CTMD").
    pub extra_makernotes: Vec<MakerNote<'a>>,
}

impl<'a> Meta<'a> {
    fn new(kind: FileKind) -> Self {
        Meta {
            kind,
            make: None,
            model: None,
            software: None,
            datetime: None,
            body_serial: None,
            lens_make: None,
            lens_model: None,
            makernote: None,
            dng_makernote: None,
            extra_makernotes: Vec::new(),
        }
    }
}

/// Identify the container from its magic bytes (and the extension as a hint
/// for TIFF-based RAW formats that share the same header).
pub fn sniff(data: &[u8], ext: &str) -> FileKind {
    let h = |n: usize| data.get(..n).unwrap_or(&[]);
    if h(3) == [0xff, 0xd8, 0xff] {
        return FileKind::Jpeg;
    }
    if h(16) == b"FUJIFILMCCD-RAW " {
        return FileKind::Raf;
    }
    if data.len() >= 14 && &data[6..14] == b"HEAPCCDR" {
        return FileKind::Crw;
    }
    if h(4) == b"FOVb" {
        return FileKind::X3f;
    }
    if h(4) == b"\0MRM" {
        return FileKind::Mrw;
    }
    if data.len() >= 12 && &data[4..8] == b"ftyp" {
        let brand = &data[8..12];
        if brand == b"crx " {
            return FileKind::Cr3;
        }
        if matches!(brand, b"heic" | b"heix" | b"mif1" | b"msf1" | b"heim" | b"heis" | b"avif") {
            return FileKind::Heif;
        }
    }
    match h(4) {
        b"IIRO" | b"IIRS" | b"MMOR" => return FileKind::Orf,
        b"IIU\0" => return FileKind::Rw2,
        b"II*\0" | b"MM\0*" => {}
        _ => return FileKind::Unknown,
    }
    if data.len() >= 10 && &data[8..10] == b"CR" {
        return FileKind::Cr2;
    }
    match ext {
        "nef" => FileKind::Nef,
        "nrw" => FileKind::Nrw,
        "arw" => FileKind::Arw,
        "sr2" => FileKind::Sr2,
        "srf" => FileKind::Srf,
        "pef" => FileKind::Pef,
        "dng" => FileKind::Dng,
        "srw" => FileKind::Srw,
        "iiq" => FileKind::Iiq,
        "3fr" | "fff" => FileKind::Fff,
        "erf" => FileKind::Erf,
        "cr2" => FileKind::Cr2,
        _ => FileKind::Tiff,
    }
}

pub fn extract<'a>(data: &'a [u8], kind: FileKind) -> Result<Meta<'a>, &'static str> {
    let mut meta = Meta::new(kind);
    match kind {
        FileKind::Jpeg => {
            if !read_jpeg(data, 0, data.len(), &mut meta) {
                return Err("File JPEG không chứa dữ liệu EXIF.");
            }
        }
        FileKind::Raf => {
            // RAF header: offset 84 = embedded JPEG offset/length (big-endian).
            let jpos = be_u32(data, 84).ok_or("File RAF bị hỏng.")? as usize;
            let jlen = be_u32(data, 88).ok_or("File RAF bị hỏng.")? as usize;
            let end = jpos.saturating_add(jlen).min(data.len());
            if !read_jpeg(data, jpos, end, &mut meta) {
                return Err("Không tìm thấy EXIF trong file RAF.");
            }
            if meta.model.is_none() {
                // Fallback: camera name stored in the RAF header.
                if let Some(raw) = slice(data, 28, 32) {
                    let s = super::bytes::c_string(raw);
                    if !s.is_empty() {
                        meta.model = Some(s);
                    }
                }
                meta.make.get_or_insert_with(|| "FUJIFILM".into());
            }
        }
        FileKind::Cr3 => read_cr3(data, &mut meta)?,
        FileKind::Crw => {
            return Err(
                "Định dạng CRW (Canon đời cũ: D30, D60, 10D, 300D...) không lưu số lần chụp.",
            );
        }
        FileKind::X3f => return Err("Định dạng Sigma X3F không lưu số lần chụp trong file."),
        FileKind::Mrw => return Err("Định dạng Minolta MRW không lưu số lần chụp trong file."),
        FileKind::Heif => {
            return Err("Chưa hỗ trợ file HEIF/HIF. Hãy dùng file RAW hoặc JPEG chụp cùng máy.");
        }
        FileKind::Unknown => {
            return Err("Không nhận dạng được định dạng file (không phải file ảnh RAW/JPEG).");
        }
        _ => {
            if !read_tiff(data, 0, &mut meta) {
                return Err("Không đọc được cấu trúc TIFF/EXIF của file.");
            }
        }
    }
    Ok(meta)
}

/// Parse a TIFF structure at `pos` (IFD0 -> EXIF IFD -> MakerNote).
fn read_tiff<'a>(data: &'a [u8], pos: usize, meta: &mut Meta<'a>) -> bool {
    let Some((tiff, ifd0_pos)) = Tiff::from_header(data, pos) else {
        return false;
    };
    let Some(ifd0) = tiff.ifd_at(ifd0_pos) else {
        return false;
    };
    read_ifd0(&tiff, &ifd0, meta);
    if let Some(exif) = ifd0.get(0x8769).and_then(|e| tiff.uint(e)).and_then(|o| tiff.ifd(o as u32)) {
        read_exif_ifd(&tiff, &exif, meta);
    }
    true
}

fn set_if_none(slot: &mut Option<String>, v: Option<String>) {
    if slot.is_none() {
        *slot = v;
    }
}

fn read_ifd0<'a>(tiff: &Tiff<'a>, ifd: &Ifd, meta: &mut Meta<'a>) {
    set_if_none(&mut meta.make, tiff.tag_string(ifd, 0x010f));
    set_if_none(&mut meta.model, tiff.tag_string(ifd, 0x0110));
    set_if_none(&mut meta.software, tiff.tag_string(ifd, 0x0131));
    set_if_none(&mut meta.datetime, tiff.tag_string(ifd, 0x0132));
    // Some RAW files (e.g. DNG) store the body serial in IFD0.
    set_if_none(&mut meta.body_serial, tiff.tag_string(ifd, 0xc62f));
    if meta.dng_makernote.is_none() {
        if let Some(e) = ifd.get(0xc634) {
            if let (Some(p), Some(len)) = (tiff.value_pos(e), e.byte_len()) {
                meta.dng_makernote = dng_private_makernote(tiff.data, p, len);
            }
        }
    }
}

fn read_exif_ifd<'a>(tiff: &Tiff<'a>, ifd: &Ifd, meta: &mut Meta<'a>) {
    // DateTimeOriginal is preferred over IFD0 DateTime.
    if let Some(dt) = tiff.tag_string(ifd, 0x9003) {
        meta.datetime = Some(dt);
    }
    if let Some(s) = tiff.tag_string(ifd, 0xa431) {
        meta.body_serial = Some(s);
    }
    set_if_none(&mut meta.lens_make, tiff.tag_string(ifd, 0xa433));
    set_if_none(&mut meta.lens_model, tiff.tag_string(ifd, 0xa434));
    if meta.makernote.is_none() {
        if let Some(e) = ifd.get(0x927c) {
            if let (Some(p), Some(len)) = (tiff.value_pos(e), e.byte_len()) {
                if len >= 8 {
                    meta.makernote = Some(MakerNote {
                        data: tiff.data,
                        start: p,
                        len,
                        parent: *tiff,
                        preset_ifd: None,
                    });
                }
            }
        }
    }
}

/// DNGPrivateData (tag 0xC634): Adobe "MakN" blocks or Pentax/Samsung DNG maker notes.
fn dng_private_makernote(data: &[u8], p: usize, len: usize) -> Option<MakerNote<'_>> {
    let block = slice(data, p, len)?;
    if block.starts_with(b"PENTAX \0")
        || block.starts_with(b"SAMSUNG\0")
        || block.starts_with(b"RICOH\0II")
        || block.starts_with(b"RICOH\0MM")
    {
        return Some(MakerNote {
            data,
            start: p,
            len,
            parent: Tiff::new(data, p as i64, Endian::Big),
            preset_ifd: None,
        });
    }
    if !block.starts_with(b"Adobe\0") {
        return None;
    }
    let mut pos = 6usize;
    while pos + 8 <= block.len() {
        let tag = &block[pos..pos + 4];
        let size = be_u32(block, pos + 4)? as usize;
        let content = pos + 8;
        let end = content.checked_add(size)?.min(block.len());
        if tag == b"MakN" && end >= content + 6 {
            let endian = Endian::from_marker(&block[content..])?;
            let orig = be_u32(block, content + 2)? as i64;
            let mut mn_start = content + 6;
            // Work-around for Camera Raw adding 12 bytes (see ExifTool DNG.pm).
            if end >= mn_start + 12 && block[mn_start..mn_start + 4] == [0, 0, 0, 1] {
                mn_start += 12;
            }
            let abs = p + mn_start;
            return Some(MakerNote {
                data,
                start: abs,
                len: end - mn_start,
                parent: Tiff::new(data, abs as i64 - orig, endian),
                preset_ifd: None,
            });
        }
        pos = end;
    }
    None
}

/// Walk JPEG segments looking for the APP1 "Exif" block.
fn read_jpeg<'a>(data: &'a [u8], start: usize, end: usize, meta: &mut Meta<'a>) -> bool {
    let end = end.min(data.len());
    if slice(data, start, 2) != Some(&[0xff, 0xd8]) {
        return false;
    }
    let mut pos = start + 2;
    while pos + 4 <= end {
        if data[pos] != 0xff {
            return false;
        }
        let marker = data[pos + 1];
        if marker == 0xff {
            pos += 1; // fill byte
            continue;
        }
        if marker == 0xd9 || marker == 0xda {
            break; // EOI / start of scan: no more metadata
        }
        if (0xd0..=0xd7).contains(&marker) || marker == 0x01 {
            pos += 2;
            continue;
        }
        let seg_len = Endian::Big.u16(data, pos + 2).unwrap_or(0) as usize;
        if seg_len < 2 {
            return false;
        }
        let content = pos + 4;
        if marker == 0xe1 && slice(data, content, 6) == Some(b"Exif\0\0") {
            if read_tiff(data, content + 6, meta) {
                return true;
            }
        }
        pos = pos + 2 + seg_len;
    }
    false
}

/// ISO-BMFF box iterator: yields (type, content_start, content_end).
fn boxes(data: &[u8], start: usize, end: usize) -> Vec<([u8; 4], usize, usize)> {
    let mut out = Vec::new();
    let end = end.min(data.len());
    let mut pos = start;
    while pos + 8 <= end {
        let Some(size32) = be_u32(data, pos) else { break };
        let typ: [u8; 4] = data[pos + 4..pos + 8].try_into().unwrap_or([0; 4]);
        let (header, size) = match size32 {
            0 => (8usize, (end - pos) as u64),
            1 => match be_u64(data, pos + 8) {
                Some(s) => (16, s),
                None => break,
            },
            s => (8, s as u64),
        };
        if size < header as u64 {
            break;
        }
        let box_end = (pos as u64).saturating_add(size).min(end as u64) as usize;
        out.push((typ, pos + header, box_end));
        if box_end <= pos {
            break;
        }
        pos = box_end;
    }
    out
}

const CANON_UUID: [u8; 16] = [
    0x85, 0xc0, 0xb6, 0x87, 0x82, 0x0f, 0x11, 0xe0, 0x81, 0x11, 0xf4, 0xce, 0x46, 0x2b, 0x6a, 0x48,
];

/// Canon CR3: moov / uuid(Canon) / CMT1 (IFD0), CMT2 (EXIF), CMT3 (MakerNotes).
fn read_cr3<'a>(data: &'a [u8], meta: &mut Meta<'a>) -> Result<(), &'static str> {
    let moov = boxes(data, 0, data.len())
        .into_iter()
        .find(|b| &b.0 == b"moov")
        .ok_or("File CR3 không có khối 'moov'.")?;
    let canon = boxes(data, moov.1, moov.2)
        .into_iter()
        .find(|b| &b.0 == b"uuid" && slice(data, b.1, 16) == Some(&CANON_UUID[..]))
        .ok_or("File CR3 không có khối metadata Canon.")?;
    let mut found = false;
    for (typ, s, e) in boxes(data, canon.1 + 16, canon.2) {
        match &typ {
            b"CMT1" => {
                if let Some((tiff, ifd_pos)) = Tiff::from_header(data, s) {
                    if let Some(ifd) = tiff.ifd_at(ifd_pos) {
                        read_ifd0(&tiff, &ifd, meta);
                        found = true;
                    }
                }
            }
            b"CMT2" => {
                if let Some((tiff, ifd_pos)) = Tiff::from_header(data, s) {
                    if let Some(ifd) = tiff.ifd_at(ifd_pos) {
                        read_exif_ifd(&tiff, &ifd, meta);
                    }
                }
            }
            b"CMT3" => {
                if let Some((tiff, ifd_pos)) = Tiff::from_header(data, s) {
                    meta.makernote = Some(MakerNote {
                        data,
                        start: s,
                        len: e - s,
                        parent: tiff,
                        preset_ifd: Some(ifd_pos),
                    });
                }
            }
            _ => {}
        }
    }
    if !found {
        return Err("Không đọc được metadata trong file CR3.");
    }
    // Canon writes part of the maker notes (incl. CameraInfo, where the shutter
    // counter lives) only in the timed-metadata track ("CTMD").
    if let Some((off, size)) = ctmd_sample(data, moov.1, moov.2) {
        read_ctmd(data, off, size, meta);
    }
    Ok(())
}

fn child(data: &[u8], parent: (usize, usize), name: &[u8; 4]) -> Option<(usize, usize)> {
    boxes(data, parent.0, parent.1)
        .into_iter()
        .find(|b| &b.0 == name)
        .map(|b| (b.1, b.2))
}

/// Locate the sample of the CR3 track whose sample description is "CTMD".
fn ctmd_sample(data: &[u8], moov_start: usize, moov_end: usize) -> Option<(usize, usize)> {
    for (typ, s, e) in boxes(data, moov_start, moov_end) {
        if &typ != b"trak" {
            continue;
        }
        let Some(stbl) = child(data, (s, e), b"mdia")
            .and_then(|m| child(data, m, b"minf"))
            .and_then(|m| child(data, m, b"stbl"))
        else {
            continue;
        };
        let Some(stsd) = child(data, stbl, b"stsd") else { continue };
        // full box (4) + entry count (4) + first entry: size (4) + format (4)
        if slice(data, stsd.0 + 12, 4) != Some(b"CTMD") {
            continue;
        }
        let stsz = child(data, stbl, b"stsz")?;
        let fixed = be_u32(data, stsz.0 + 4)?;
        let size = if fixed != 0 { fixed } else { be_u32(data, stsz.0 + 12)? } as usize;
        let off = if let Some(stco) = child(data, stbl, b"stco") {
            be_u32(data, stco.0 + 8)? as usize
        } else {
            let co64 = child(data, stbl, b"co64")?;
            usize::try_from(be_u64(data, co64.0 + 8)?).ok()?
        };
        return Some((off, size));
    }
    None
}

/// Parse CTMD records; types 7/8/9 hold TIFF-formatted EXIF/MakerNote blocks.
fn read_ctmd<'a>(data: &'a [u8], off: usize, size: usize, meta: &mut Meta<'a>) {
    let le = Endian::Little;
    let end = off.saturating_add(size).min(data.len());
    let mut pos = off;
    while pos + 12 <= end {
        let (Some(rsize), Some(rtype)) = (le.u32(data, pos), le.u16(data, pos + 4)) else { break };
        let rsize = rsize as usize;
        if rsize < 12 || pos + rsize > end {
            break;
        }
        if matches!(rtype, 7..=9) {
            let rend = pos + rsize;
            let mut p = pos + 12;
            while p + 8 < rend {
                let (Some(len), Some(tag)) = (le.u32(data, p), le.u32(data, p + 4)) else { break };
                let len = len as usize;
                if len < 8 || p + len > rend || !(tag == 0x8769 || tag == 0x927c) {
                    break;
                }
                if tag == 0x927c {
                    if let Some((tiff, ifd_pos)) = Tiff::from_header(data, p + 8) {
                        meta.extra_makernotes.push(MakerNote {
                            data,
                            start: p + 8,
                            len: len - 8,
                            parent: tiff,
                            preset_ifd: Some(ifd_pos),
                        });
                    }
                }
                p += len;
            }
        }
        pos += rsize;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniff_basic() {
        assert_eq!(sniff(b"\xff\xd8\xff\xe1....", "jpg"), FileKind::Jpeg);
        assert_eq!(sniff(b"II*\0\x10\0\0\0CR\x02\0", "cr2"), FileKind::Cr2);
        assert_eq!(sniff(b"II*\0\x08\0\0\0", "nef"), FileKind::Nef);
        assert_eq!(sniff(b"IIU\0\x08\0\0\0", "rw2"), FileKind::Rw2);
        assert_eq!(sniff(b"\0\0\0\x18ftypcrx \0\0\0\x01", "cr3"), FileKind::Cr3);
        assert_eq!(sniff(b"hello world", "txt"), FileKind::Unknown);
    }

    #[test]
    fn truncated_input_is_safe() {
        for kind in [FileKind::Jpeg, FileKind::Raf, FileKind::Cr3, FileKind::Nef] {
            for n in 0..64 {
                let junk = vec![0xffu8; n];
                let _ = extract(&junk, kind);
            }
        }
    }
}
