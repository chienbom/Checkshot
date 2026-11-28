//! Pentax / Ricoh maker notes.
//!
//! Tag 0x005D `ShutterCount` is a big-endian 32-bit value encrypted with the
//! capture date (tag 0x0006) and time (tag 0x0007):
//! `count = raw ^ date ^ (0xFFFFFFFF - time)`.

use super::{CameraCtx, Findings};
use crate::engine::bytes::{Endian, be_u32};
use crate::engine::container::MakerNote;
use crate::engine::report::{Confidence, CounterKind};
use crate::engine::tiff::{Tiff, guess_endian};

pub fn decode(mn: &MakerNote<'_>, _cam: &CameraCtx<'_>) -> Findings {
    let mut f = Findings::default();
    let hdr = mn.header(10);

    // (ifd position, base for offsets, declared byte order)
    let (ifd_pos, base, declared) = if hdr.starts_with(b"AOC\0") {
        // "AOC\0" + byte order ("MM"/"II", or blanks) ; offsets relative to parent TIFF
        (mn.start + 6, mn.parent.base, Endian::from_marker(&hdr[4..]))
    } else if hdr.starts_with(b"PENTAX \0") || hdr.starts_with(b"SAMSUNG\0") {
        (mn.start + 10, mn.start as i64, Endian::from_marker(&hdr[8..]))
    } else if hdr.starts_with(b"RICOH\0") {
        (mn.start + 8, mn.start as i64, Endian::from_marker(&hdr[6..]))
    } else {
        (mn.start, mn.parent.base, None)
    };
    let endian = declared.unwrap_or_else(|| guess_endian(mn.data, ifd_pos, mn.parent.endian));
    let tiff = Tiff::new(mn.data, base, endian);
    let Some(ifd) = tiff.ifd_at(ifd_pos) else {
        f.missing_reason = Some("MakerNote của Pentax/Ricoh bị hỏng hoặc không đọc được.".into());
        return f;
    };

    f.serial = tiff.tag_string(&ifd, 0x0229);

    let date = tiff.tag_bytes(&ifd, 0x0006);
    let time = tiff.tag_bytes(&ifd, 0x0007);
    let raw = tiff.tag_bytes(&ifd, 0x005d);
    if let (Some(date), Some(time), Some(raw)) = (date, time, raw) {
        if let Some(v) = decrypt(raw, date, time) {
            if v > 0 {
                f.push(
                    CounterKind::Total,
                    "Tổng số lần chụp",
                    v as u64,
                    "Pentax MakerNote 0x005D (ShutterCount, giải mã bằng Date/Time)".into(),
                    Confidence::High,
                );
                f.notes.push(
                    "Bộ đếm Pentax không tính các lần nhả màn trập khi Live View/quay phim và có \
                     thể bị đặt lại khi bảo hành/sửa chữa. Máy mới có thể đã có sẵn vài chục \
                     lần chụp thử tại nhà máy."
                        .into(),
                );
            }
        }
    }
    if f.counters.is_empty() {
        f.missing_reason = Some(
            "File không chứa bộ đếm shutter (một số model Pentax/Ricoh không ghi số này, hoặc \
             file đã bị phần mềm chỉnh sửa làm mất ngày giờ gốc)."
                .into(),
        );
    }
    f
}

/// ExifTool `CryptShutterCount`: value ^ date ^ (0xffffffff - time)
pub fn decrypt(raw: &[u8], date: &[u8], time: &[u8]) -> Option<u32> {
    if raw.len() != 4 || date.len() != 4 || time.len() < 3 {
        return None;
    }
    let v = be_u32(raw, 0)?;
    let d = be_u32(date, 0)?;
    let t = u32::from_be_bytes([time[0], time[1], time[2], *time.get(3).unwrap_or(&0)]);
    Some(v ^ d ^ (0xffff_ffff - t))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decrypt_roundtrip() {
        let date = [0x07, 0xe8, 0x05, 0x14]; // 2024-05-20
        let time = [0x0e, 0x1e, 0x2d]; // 14:30:45
        let count: u32 = 12345;
        let d = u32::from_be_bytes(date);
        let t = u32::from_be_bytes([time[0], time[1], time[2], 0]);
        let raw = (count ^ d ^ (0xffff_ffff - t)).to_be_bytes();
        assert_eq!(decrypt(&raw, &date, &time), Some(count));
    }
}
