//! Fujifilm maker notes.
//!
//! Fujifilm does not publish a true shutter counter, but tag 0x1438
//! `ImageCount` (lower 15 bits) counts the images taken by the body and is the
//! value commonly used as a shutter-count estimate.

use super::{CameraCtx, Findings};
use crate::engine::bytes::{Endian, le_u32};
use crate::engine::container::MakerNote;
use crate::engine::report::{Confidence, CounterKind};
use crate::engine::tiff::Tiff;

pub fn decode(mn: &MakerNote<'_>, _cam: &CameraCtx<'_>) -> Findings {
    let mut f = Findings::default();
    // "FUJIFILM" + LE u32 offset of the IFD, relative to the maker-note start.
    let Some(off) = le_u32(mn.data, mn.start + 8) else {
        f.missing_reason = Some("MakerNote của Fujifilm bị hỏng.".into());
        return f;
    };
    let tiff = Tiff::new(mn.data, mn.start as i64, Endian::Little);
    let Some(ifd) = tiff.ifd(off) else {
        f.missing_reason = Some("MakerNote của Fujifilm bị hỏng.".into());
        return f;
    };

    if let Some(v) = tiff.tag_uint(&ifd, 0x1438) {
        let v = v & 0x7fff;
        if v > 0 {
            f.push(
                CounterKind::ImageCount,
                "Số ảnh đã chụp (ImageCount)",
                v,
                "Fujifilm MakerNote 0x1438 (ImageCount)".into(),
                Confidence::Medium,
            );
            f.notes.push(
                "Fujifilm không ghi bộ đếm màn trập chính thức; đây là bộ đếm ảnh của thân máy \
                 (gần đúng với số lần chụp). Có thể bị đặt lại khi cập nhật firmware và chỉ lưu \
                 tối đa 15 bit (32.767)."
                    .into(),
            );
        }
    }
    if f.counters.is_empty() {
        f.missing_reason = Some(
            "File không chứa bộ đếm ảnh (ImageCount). Các máy Fujifilm đời cũ (trước X-T1 \
             firmware 3) không ghi số này."
                .into(),
        );
    }
    f
}
