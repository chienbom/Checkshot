//! Sony maker notes.
//!
//! Modern Sony bodies (NEX, SLT, ILCA, ILCE, ILME) store the shutter counter
//! in tag 0x9050, a binary block "encrypted" with a byte substitution cipher
//! (c = b³ mod 249). The layout changed over time, so one of four tables
//! (9050a/b/c/d) is selected from the model name, using the same model
//! patterns as ExifTool. Older DSLR-A bodies keep the counter in tag 0x0020.

use super::{CameraCtx, Findings, regex_match as re};
use crate::engine::bytes::Endian;
use crate::engine::container::MakerNote;
use crate::engine::report::{Confidence, CounterKind};
use crate::engine::tiff::{Tiff, guess_endian};
use std::sync::LazyLock;

/// Inverse of the Sony cipher (c = b^3 mod 249, bytes 249..=255 unchanged).
static DECIPHER: LazyLock<[u8; 256]> = LazyLock::new(|| {
    let mut t = [0u8; 256];
    for (i, slot) in t.iter_mut().enumerate() {
        *slot = i as u8;
    }
    for b in 0u32..249 {
        let c = (b * b * b) % 249;
        t[c as usize] = b as u8;
    }
    t
});

pub fn decipher(data: &[u8]) -> Vec<u8> {
    data.iter().map(|&c| DECIPHER[c as usize]).collect()
}

const TOTAL_LABEL: &str = "Tổng số lần chụp";

pub fn decode(mn: &MakerNote<'_>, cam: &CameraCtx<'_>) -> Findings {
    let mut f = Findings::default();
    let hdr = mn.header(12);
    let ifd_pos = if hdr.starts_with(b"SONY DSC ")
        || hdr.starts_with(b"SONY CAM ")
        || hdr.starts_with(b"SONY MOBILE")
        || hdr.starts_with(b"\0\0SONY PIC\0")
        || hdr.starts_with(b"VHAB     \0")
    {
        mn.start + 12
    } else if hdr.starts_with(b"SONY PI\0")
        || hdr.starts_with(b"PREMI\0")
        || hdr.starts_with(b"SONY PIC\0")
    {
        f.missing_reason =
            Some("Máy compact Sony đời cũ không ghi số lần chụp vào file ảnh.".into());
        return f;
    } else {
        mn.start
    };
    let endian = guess_endian(mn.data, ifd_pos, mn.parent.endian);
    let tiff = Tiff::new(mn.data, mn.parent.base, endian);
    let Some(ifd) = tiff.ifd_at(ifd_pos) else {
        f.missing_reason = Some("MakerNote của Sony bị hỏng hoặc không đọc được.".into());
        return f;
    };
    let model = cam.model;

    if let Some(raw) = tiff.tag_bytes(&ifd, 0x9050) {
        tag_9050(&mut f, raw, model, cam.software);
    }

    if f.counters.is_empty()
        && let Some(e) = ifd.get(0x0020)
        && let Some(raw) = tiff.bytes(e)
    {
        tag_0020(&mut f, raw, e.count, endian, model);
    }

    if f.counters.iter().any(|c| c.kind == CounterKind::Total) {
        f.notes.push(
            "Với Sony, bộ đếm này có thể không tăng khi chụp bằng màn trập điện tử \
             (Silent Shooting) trên một số model."
                .into(),
        );
    }
    if f.counters.is_empty() {
        f.missing_reason = Some(format!(
            "Sony {model} không có bộ đếm shutter đã được giải mã trong file ảnh (dòng \
             compact DSC/ZV hoặc model mới chưa được công bố cấu trúc dữ liệu)."
        ));
    }
    f
}

fn tag_9050(f: &mut Findings, raw: &[u8], model: &str, software: &str) {
    let d = decipher(raw);
    let u24 = |off: usize| {
        Endian::Little
            .u32(&d, off)
            .map(|v| (v & 0x00ff_ffff) as u64)
    };
    let u32 = |off: usize| Endian::Little.u32(&d, off).map(u64::from);
    let byte = |off: usize| d.get(off).copied().unwrap_or(0);

    if !re(
        r"^(DSC-|Stellar|ILCE-(1|6100|6300|6400|6500|6600|6700|7C|7M3|7M4|7M5|7RM2|7RM3A?|7RM4A?|7RM5|7RM6|7SM2|7SM3|9|9M2)|ILCA-99M2|ILME-(FX2|FX3)|ZV-)",
        model,
    ) {
        // ---- Tag9050a: SLT, ILCA, NEX and early ILCE --------------------
        if re(r"^(SLT-|HV|ILCA-)", model) {
            f.internal_id = internal_id(&d, 0x00f0, 5);
        } else if !re(r"^(Lunar|NEX-(5N|7|VG20E))", model) {
            f.internal_id = internal_id(&d, 0x007c, 4);
        }
        let flash_fired = byte(0x0031) & 0x01 == 1;
        if let Some(v) = u24(0x0032).filter(|&v| v > 0) {
            f.push(
                CounterKind::Total,
                TOTAL_LABEL,
                v,
                "Sony 0x9050a @0x0032 (ShutterCount)".into(),
                Confidence::High,
            );
            f.notes.push(
                "Ở một số model đời đầu (vd. A7R), bộ đếm này quay vòng sau 65.536 lần chụp."
                    .into(),
            );
        }
        if re(r"^(ILCE-(7(R|S|M2)?|[56]000|5100|QX1))\b", model) && !flash_fired {
            secondary(f, u24(0x004c), "Sony 0x9050a @0x004C (ShutterCount2)");
        }
        let sc3 = if re(r"^(ILCE-(5100|QX1)|ILCA-(68|77M2))", model) {
            Some(0x01a0)
        } else if re(
            r"^(SLT-A(58|99V?)|HV|NEX-(3N|5R|5T|6|VG900|VG30E)|ILCE-([35]000|3500))\b",
            model,
        ) {
            Some(0x01aa)
        } else if re(r"^(SLT-A(37|57|65|77)V?|Lunar|NEX-(F3|5N|7|VG20E))", model) {
            Some(0x01bd)
        } else {
            None
        };
        if let Some(off) = sc3 {
            secondary(
                f,
                u32(off),
                &format!("Sony 0x9050a @0x{off:04X} (ShutterCount3)"),
            );
        }
    } else if re(
        r"^(ILCE-(6100A?|6300|6400A?|6500|6600|7C|7M3|7RM2|7RM3A?|7RM4A?|7SM2|9|9M2)|ILCA-99M2|ZV-E10)\b",
        model,
    ) {
        // ---- Tag9050b: from mid-2015 ------------------------------------
        f.internal_id = internal_id(&d, 0x0088, 6);
        let flash_ok = byte(0x0039) & 0x01 != 1;
        if let Some(v) = u24(0x003a).filter(|&v| v > 0) {
            f.push(
                CounterKind::Total,
                TOTAL_LABEL,
                v,
                "Sony 0x9050b @0x003A (ShutterCount)".into(),
                Confidence::High,
            );
        }
        let a9_new_fw = re(r"^ILCE-9 (v5.0|v6.0)", software);
        if flash_ok {
            if re(r"^(ILCE-(6100|6400|6600|7C|7RM4A?|9M2)|ZV-E10)", model) || a9_new_fw {
                secondary(f, u24(0x0050), "Sony 0x9050b @0x0050 (ShutterCount2)");
            }
            if re(r"^(ILCE-(7M3|7RM3A?))", model) {
                secondary(f, u24(0x0052), "Sony 0x9050b @0x0052 (ShutterCount2)");
            }
            if !re(
                r"^(ILCA-99M2|ILCE-(6100|6400|6600|7C|7M3|7RM3A?|7RM4A?|9M2)|ZV-E10)",
                model,
            ) && !a9_new_fw
            {
                secondary(f, u24(0x0058), "Sony 0x9050b @0x0058 (ShutterCount2)");
            }
        }
        let sc3 = if re(
            r"^(ILCE-(6100A?|6400A?|6600|7C|7M3|7RM3A?|7RM4A?|9|9M2)|ZV-E10)\b",
            model,
        ) {
            Some(0x019f)
        } else if re(r"^(ILCE-(7RM2|7SM2))", model) {
            Some(0x01cb)
        } else if re(r"^(ILCE-(6300|6500)|ILCA-99M2)", model) {
            Some(0x01cd)
        } else {
            None
        };
        if let Some(off) = sc3 {
            secondary(
                f,
                u32(off),
                &format!("Sony 0x9050b @0x{off:04X} (ShutterCount3)"),
            );
        }
    } else if re(r"^(ILCE-(1\b|7M4|7RM5|7SM3)|ILME-FX3)", model) {
        // ---- Tag9050c: from mid-2020 ------------------------------------
        if re(r"^(ILCE-(7M4|7RM5|7SM3)|ILME-FX3)", model) {
            f.internal_id = internal_id(&d, 0x0088, 6);
        } else if re(r"^(ILCE-1)", model) {
            f.internal_id = internal_id(&d, 0x008a, 6);
        }
        let flash_ok = byte(0x0039) & 0x01 != 1;
        if let Some(v) = u24(0x003a).filter(|&v| v > 0) {
            f.push(
                CounterKind::Total,
                TOTAL_LABEL,
                v,
                "Sony 0x9050c @0x003A (ShutterCount)".into(),
                Confidence::High,
            );
        }
        if flash_ok {
            secondary(f, u24(0x0050), "Sony 0x9050c @0x0050 (ShutterCount2)");
        }
    } else if re(r"^(ILCE-(6700|7CM2|7CR)|ILME-FX2|ZV-(E1|E10M2))\b", model)
        || (re(r"^(ILCE-(1M2|7M5|7RM6))", model) && raw.starts_with(&[0, 0, 0, 0, 0]))
    {
        // ---- Tag9050d: 2023+ models ------------------------------------
        if !re(r"^(ZV-E10M2)", model) {
            f.internal_id = internal_id(&d, 0x0038, 6);
        }
        if re(r"^(ILCE-(1M2|6700|7CM2|7CR|7M5|7RM6)|ILME-FX2)", model)
            && let Some(v) = u24(0x000a).filter(|&v| v > 0)
        {
            f.push(
                CounterKind::Mechanical,
                "Số lần chụp màn trập cơ",
                v,
                "Sony 0x9050d @0x000A (ShutterCount)".into(),
                Confidence::High,
            );
            f.notes.push(
                "Model này chỉ ghi số lần nhả màn trập cơ; chụp điện tử (Silent) không \
                     được đếm."
                    .into(),
            );
        }
    }
}

fn internal_id(d: &[u8], off: usize, len: usize) -> Option<String> {
    let b = d.get(off..off + len)?;
    if b.iter().all(|&x| x == 0) {
        return None;
    }
    Some(b.iter().map(|x| format!("{x:02x}")).collect())
}

fn secondary(f: &mut Findings, v: Option<u64>, src: &str) {
    if let Some(v) = v.filter(|&v| v > 0) {
        let n = f
            .counters
            .iter()
            .filter(|c| c.kind == CounterKind::Secondary)
            .count()
            + 2;
        f.push(
            CounterKind::Secondary,
            &format!("Bộ đếm phụ #{n}"),
            v,
            src.to_string(),
            Confidence::Medium,
        );
    }
}

/// Tag 0x0020: FocusInfo (A230..A900) or MoreInfo (A450/A500/A550 and others).
fn tag_0020(f: &mut Findings, raw: &[u8], count: u32, endian: Endian, model: &str) {
    if count == 19154 || count == 19148 {
        if re(r"^DSLR-A(230|290|330|380|390|850|900)$", model)
            && let Some(v) = endian.u32(raw, 0x0846).map(|v| (v & 0x00ff_ffff) as u64)
            && v > 0
        {
            f.push(
                CounterKind::Total,
                TOTAL_LABEL,
                v,
                "Sony FocusInfo 0x0846 (ShutterCount)".into(),
                Confidence::High,
            );
        }
        return;
    }
    // MoreInfo index: u16 count, u16 total length, then (u16 tag, u16 offset) pairs.
    let Some(num) = endian.u16(raw, 0) else {
        return;
    };
    let Some(len) = endian.u16(raw, 2) else {
        return;
    };
    let num = num as usize;
    if num > 50 || raw.len() < 4 + num * 4 {
        return;
    }
    let len = (len as usize).min(raw.len());
    let mut offsets = Vec::with_capacity(num);
    let mut block_0201 = None;
    for i in 0..num {
        let tag = endian.u16(raw, 4 + i * 4).unwrap_or(0);
        let off = endian.u16(raw, 6 + i * 4).unwrap_or(0) as usize;
        offsets.push(off);
        if tag == 0x0201 {
            block_0201 = Some(off);
        }
    }
    let Some(start) = block_0201 else { return };
    let end = offsets
        .iter()
        .copied()
        .filter(|&o| o > start)
        .min()
        .unwrap_or(len)
        .min(len);
    let Some(block) = raw.get(start..end) else {
        return;
    };
    let rd = |off: usize| endian.u32(block, off).map(|v| (v & 0x00ff_ffff) as u64);
    let small = re(r"^DSLR-A(450|500|550)$", model);
    let (sc_off, src) = if small {
        (0x014a, "Sony MoreInfo0201 0x014A (ShutterCount)")
    } else {
        (0x0125, "Sony MoreInfo0201 0x0125 (ShutterCount)")
    };
    if let Some(v) = rd(sc_off).filter(|&v| v > 0) {
        f.push(
            CounterKind::Total,
            TOTAL_LABEL,
            v,
            src.into(),
            Confidence::High,
        );
    }
    if !small && let Some(v) = rd(0x011b).filter(|&v| v > 0) {
        f.push(
            CounterKind::ImageCount,
            "Số ảnh đã chụp (ImageCount)",
            v,
            "Sony MoreInfo0201 0x011B (ImageCount)".into(),
            Confidence::Medium,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cipher_roundtrip() {
        // Encipher table from ExifTool (first entries): 2->0x08, 3->0x1b, 4->0x40, 7->0x5e
        assert_eq!(DECIPHER[0x08], 2);
        assert_eq!(DECIPHER[0x1b], 3);
        assert_eq!(DECIPHER[0x40], 4);
        assert_eq!(DECIPHER[0x5e], 7);
        // bijection on 0..249
        let mut seen = [false; 256];
        for i in 0..256 {
            assert!(!seen[DECIPHER[i] as usize]);
            seen[DECIPHER[i] as usize] = true;
        }
        for b in 249..=255u8 {
            assert_eq!(DECIPHER[b as usize], b);
        }
    }

    #[test]
    fn table_selection_patterns() {
        let a = r"^(DSC-|Stellar|ILCE-(1|6100|6300|6400|6500|6600|6700|7C|7M3|7M4|7M5|7RM2|7RM3A?|7RM4A?|7RM5|7RM6|7SM2|7SM3|9|9M2)|ILCA-99M2|ILME-(FX2|FX3)|ZV-)";
        // `a` is the exclusion list: a match means "not table 9050a".
        assert!(re(a, "ILCE-7M3"));
        assert!(!re(a, "ILCE-7"));
        assert!(!re(a, "ILCE-7R"));
        assert!(!re(a, "ILCE-6000"));
        assert!(re(a, "ILCE-9M3"));
        assert!(re(a, "DSC-RX100M7"));
        assert!(re(r"^(ILCE-(1\b|7M4|7RM5|7SM3)|ILME-FX3)", "ILCE-1"));
        assert!(!re(r"^(ILCE-(1\b|7M4|7RM5|7SM3)|ILME-FX3)", "ILCE-1M2"));
    }
}
