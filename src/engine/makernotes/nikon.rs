//! Nikon maker notes.
//!
//! * Tag 0x00A7 `ShutterCount` – total actuations (mechanical + electronic).
//! * Tag 0x0037 `MechanicalShutterCount` – mechanical only (newer bodies).
//!
//! Nikon maker notes start with "Nikon\0\x02" followed by a complete TIFF
//! header at offset 10; all offsets are relative to that header.

use super::{CameraCtx, Findings};
use crate::engine::container::MakerNote;
use crate::engine::report::{Confidence, CounterKind};
use crate::engine::tiff::{Tiff, guess_endian};

const NA: u64 = 4_294_965_247; // value Nikon uses for "n/a"

pub fn decode(mn: &MakerNote<'_>, _cam: &CameraCtx<'_>) -> Findings {
    let mut f = Findings::default();
    let hdr = mn.header(10);
    let located = if hdr.starts_with(b"Nikon\0\x02") {
        // Embedded TIFF header at +10.
        Tiff::from_header(mn.data, mn.start + 10)
    } else if hdr.starts_with(b"Nikon\0\x01") {
        f.missing_reason = Some(
            "Máy Nikon đời cũ (định dạng MakerNote Type 2) không ghi số lần chụp.".into(),
        );
        return f;
    } else {
        // Header-less maker notes (very old models such as the D1).
        let endian = guess_endian(mn.data, mn.start, mn.parent.endian);
        Some((Tiff::new(mn.data, mn.parent.base, endian), mn.start))
    };
    let Some((tiff, ifd_pos)) = located else {
        f.missing_reason = Some("MakerNote của Nikon bị hỏng hoặc không đọc được.".into());
        return f;
    };
    let Some(ifd) = tiff.ifd_at(ifd_pos) else {
        f.missing_reason = Some("MakerNote của Nikon bị hỏng hoặc không đọc được.".into());
        return f;
    };

    f.serial = tiff
        .tag_string(&ifd, 0x001d)
        .or_else(|| tiff.tag_string(&ifd, 0x00a0));

    if let Some(mode) = tiff.tag_uint(&ifd, 0x0034) {
        f.shutter_mode = Some(
            match mode {
                0 => "Cơ (Mechanical)",
                16 => "Điện tử (Electronic)",
                48 => "Màn trập trước điện tử (EFCS)",
                64 => "Điện tử (Movie)",
                80 => "Tự động (Cơ)",
                81 => "Tự động (EFCS)",
                96 => "Điện tử tốc độ cao",
                _ => "Không rõ",
            }
            .to_string(),
        );
    }

    if let Some(v) = tiff.tag_uint(&ifd, 0x00a7) {
        if v != NA && v > 0 {
            f.push(
                CounterKind::Total,
                "Tổng số lần chụp (cơ + điện tử)",
                v,
                "Nikon MakerNote 0x00A7 (ShutterCount)".into(),
                Confidence::High,
            );
        }
    }
    if let Some(v) = tiff.tag_uint(&ifd, 0x0037) {
        if v != NA && v > 0 {
            f.push(
                CounterKind::Mechanical,
                "Số lần chụp màn trập cơ",
                v,
                "Nikon MakerNote 0x0037 (MechanicalShutterCount)".into(),
                Confidence::High,
            );
        }
    }
    // D2X/D2Hs/D200 also store image/deleted-image counts (their sum = ShutterCount).
    if let (Some(img), Some(del)) = (tiff.tag_uint(&ifd, 0x00a5), tiff.tag_uint(&ifd, 0x00a6)) {
        if img > 0 && img != NA {
            f.push(
                CounterKind::ImageCount,
                "Số ảnh đã lưu",
                img,
                "Nikon MakerNote 0x00A5 (ImageCount)".into(),
                Confidence::High,
            );
            if del != NA {
                f.push(
                    CounterKind::Secondary,
                    "Số ảnh đã xóa",
                    del,
                    "Nikon MakerNote 0x00A6 (DeletedImageCount)".into(),
                    Confidence::High,
                );
            }
        }
    }

    if f.counters.iter().any(|c| c.kind == CounterKind::Total) {
        f.notes.push(
            "Với máy có màn trập điện tử, số này gồm cả lần chụp điện tử (Silent).".into(),
        );
    } else {
        f.missing_reason = Some(
            "File không chứa bộ đếm shutter. Một số dòng Nikon (Coolpix, Nikon 1…) không ghi số \
             lần chụp."
                .into(),
        );
    }
    f
}
