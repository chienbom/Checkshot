//! Canon maker notes.
//!
//! Canon only stores a shutter counter in image files for some models. The
//! counter lives inside binary sub-blocks whose layout depends on the model
//! (and sometimes on the firmware):
//!
//! * `CameraInfo` (tag 0x000D): EOS R5/R6, R6 Mark II/R8/R50, R7/R10, R100,
//!   R3, RP, 1D Mark III and PowerShot G5 X Mark II.
//! * `FileInfo` (tag 0x0093): EOS-1D/1Ds and 1D/1Ds Mark II (N).
//!
//! The model conditions below are the exact patterns used by ExifTool.

use super::{CameraCtx, Findings, regex_match as re};
use crate::engine::bytes::Endian;
use crate::engine::container::{FileKind, MakerNote};
use crate::engine::report::{Confidence, CounterKind};
use crate::engine::tiff::{Entry, Ifd, Tiff, guess_endian};

const LABEL: &str = "Tổng số lần chụp (cơ + điện tử)";

/// Several maker-note IFDs can exist for one image (Canon CR3 stores a static
/// copy plus timed-metadata copies); a tag is taken from the first IFD that
/// contains it.
struct Sources<'a> {
    list: Vec<(Tiff<'a>, Ifd)>,
}

impl<'a> Sources<'a> {
    fn find(&self, tag: u16) -> Option<(Tiff<'a>, Entry)> {
        self.list
            .iter()
            .find_map(|(t, ifd)| ifd.get(tag).map(|e| (*t, *e)))
    }
    fn string(&self, tag: u16) -> Option<String> {
        self.list.iter().find_map(|(t, ifd)| t.tag_string(ifd, tag))
    }
    fn uint(&self, tag: u16) -> Option<u64> {
        self.list.iter().find_map(|(t, ifd)| t.tag_uint(ifd, tag))
    }
}

fn locate<'a>(mn: &MakerNote<'a>) -> Option<(Tiff<'a>, Ifd)> {
    let (tiff, ifd_pos) = match mn.preset_ifd {
        Some(p) => (mn.parent, p),
        None => {
            let endian = guess_endian(mn.data, mn.start, mn.parent.endian);
            (Tiff::new(mn.data, mn.parent.base, endian), mn.start)
        }
    };
    let ifd = tiff.ifd_at(ifd_pos)?;
    Some((tiff, ifd))
}

pub fn decode(mns: &[MakerNote<'_>], cam: &CameraCtx<'_>) -> Findings {
    let mut f = Findings::default();
    let src = Sources {
        list: mns.iter().filter_map(locate).collect(),
    };
    if src.list.is_empty() {
        f.missing_reason = Some("MakerNote của Canon bị hỏng hoặc không đọc được.".into());
        return f;
    }
    let model = cam.model;

    // Firmware ("Firmware Version 1.6.0") -> "1.6.0"
    let fw_full = src.string(0x0007);
    let fw = fw_full.as_deref().and_then(extract_version);
    f.firmware = fw.clone().or(fw_full.clone());

    if let Some(sn) = src.uint(0x000c) {
        let sn = sn as u32;
        f.serial = Some(if re(r"EOS D30\b", model) {
            format!("{:04x}{:05}", sn >> 16, sn & 0xffff)
        } else if re(r"EOS-1D", model) {
            format!("{sn:06}")
        } else {
            format!("{sn:010}")
        });
    }
    f.lens = src.string(0x0095);

    // ---- FileInfo (0x0093), entry 1 (byte offset 2) ------------------------
    if let Some((fi, endian)) = src
        .find(0x0093)
        .and_then(|(t, e)| Some((t.bytes(&e)?, t.endian)))
    {
        let is_file_number_model = re(r"\b(20D|350D|REBEL XT|Kiss Digital N)\b", model)
            || re(r"\b(30D|400D|REBEL XTi|Kiss Digital X|K236)\b", model);
        if !is_file_number_model && let Some(v) = endian.u32(fi, 2) {
            if endian == Endian::Big && re(r"\b1DS?$", model) {
                push(
                    &mut f,
                    v as u64,
                    "Canon FileInfo [1] (ShutterCount)",
                    Confidence::High,
                );
            } else if re(r"\b1Ds? Mark II\b", model) {
                let v = (v >> 16) | ((v & 0xffff) << 16);
                push(
                    &mut f,
                    v as u64,
                    "Canon FileInfo [1] (ShutterCount)",
                    Confidence::Medium,
                );
                f.notes.push(
                    "Có báo cáo cho thấy giá trị này có thể thay đổi khi nạp file cài đặt \
                         trên 1Ds Mark II."
                        .into(),
                );
            }
        }
    }

    // ---- CameraInfo (0x000D) ---------------------------------------------
    if let Some((tiff, e)) = src.find(0x000d)
        && let Some(ci) = tiff.bytes(&e)
    {
        camera_info(
            &mut f,
            ci,
            e.count,
            tiff.endian,
            model,
            fw.as_deref(),
            cam.kind,
        );
    }

    if f.counters.is_empty() {
        f.missing_reason = Some(format!(
            "Canon {} không ghi số lần chụp vào file ảnh. Với dòng máy này, số shutter chỉ \
             đọc được khi kết nối máy ảnh với máy tính qua cổng USB bằng phần mềm chuyên dụng.",
            strip_brand(model)
        ));
    }
    f
}

fn camera_info(
    f: &mut Findings,
    ci: &[u8],
    count: u32,
    endian: Endian,
    model: &str,
    fw: Option<&str>,
    kind: FileKind,
) {
    let rd = |off: usize| endian.u32(ci, off).map(u64::from);
    // Filter used by ExifTool for R3/R7/R10/R100: 0, 65535 and 0xFFFFFFFF are invalid.
    let valid = |v: u64| v != 0 && v != 65535 && v != 0xffff_ffff;
    let block_4608 = count == 4608;

    if re(r"\b1Ds? Mark III$", model) {
        if let Some(v) = rd(0x176) {
            push(
                f,
                v + 1,
                "Canon CameraInfo1DmkIII 0x0176 (ShutterCount)",
                Confidence::Low,
            );
            f.notes.push(
                "Theo tài liệu ExifTool, giá trị này có thể chỉ đúng với một số máy 1D Mark III \
                 (kể cả khi cùng firmware)."
                    .into(),
            );
        }
    } else if re(r"\bEOS R3$", model) && block_4608 && ci.starts_with(&[0xbb, 0xcc]) {
        if let Some(v) = rd(0x0fa9).filter(|&v| valid(v)) {
            push(
                f,
                v,
                "Canon CameraInfoR3 0x0FA9 (ShutterCount)",
                Confidence::Medium,
            );
            f.notes.push(
                "EOS R3: vị trí dữ liệu được xác định bằng thống kê, chưa đối chiếu chính thức \
                 với số hiển thị trên máy."
                    .into(),
            );
        }
    } else if re(r"\bEOS (R1|R5m2)$", model) {
        // No known shutter counter for these models.
    } else if re(r"\bEOS R[56]$", model) {
        if let Some(v) = rd(0x0af1) {
            push(
                f,
                v,
                "Canon CameraInfoR6 0x0AF1 (ShutterCount)",
                Confidence::High,
            );
        }
    } else if re(r"\bEOS (R6m2|R8|R50)$", model) {
        if let Some(v) = rd(0x0d29) {
            push(
                f,
                v,
                "Canon CameraInfoR6m2 0x0D29 (ShutterCount)",
                Confidence::High,
            );
            if re(r"\bEOS (R8|R50)$", model) {
                f.notes.push(
                    "R8/R50 không có màn trập cơ hoàn toàn: số này đếm chụp điện tử + EFCS.".into(),
                );
            }
        }
    } else if re(r"\bEOS R(6 Mark III|6 V|8 Mark II)$", model) {
        // No known shutter counter.
    } else if re(r"\bEOS R(7|10)$", model) && block_4608 && ci.starts_with(&[0xbb, 0xcc]) {
        if let Some(v) = rd(0x0c93).filter(|&v| valid(v)) {
            let conf = if v > 65535 {
                Confidence::Medium
            } else {
                Confidence::High
            };
            push(f, v, "Canon CameraInfoR7 0x0C93 (ShutterCount)", conf);
        }
    } else if re(r"\bEOS R50 V$", model) {
        // No known shutter counter.
    } else if re(r"\bEOS R100$", model) && block_4608 && ci.starts_with(&[0xbb, 0xbb]) {
        if let Some(v) = rd(0x0acf).filter(|&v| valid(v)) {
            push(
                f,
                v,
                "Canon CameraInfoR100 0x0ACF (ShutterCount)",
                Confidence::High,
            );
            f.notes.push(
                "R100 không có màn trập cơ hoàn toàn: số này đếm chụp điện tử + EFCS.".into(),
            );
        }
    } else if re(r"\bEOS RP$", model) {
        // Offset depends on firmware (string comparison, as in ExifTool).
        match fw {
            Some("1.0.1") => {
                if let Some(v) = rd(0x095c) {
                    push(
                        f,
                        v,
                        "Canon CameraInfoRP 0x095C (ShutterCount)",
                        Confidence::High,
                    );
                }
            }
            Some(ver) if ver >= "1.6.0" => {
                if let Some(v) = rd(0x0960) {
                    push(
                        f,
                        v,
                        "Canon CameraInfoRP 0x0960 (ShutterCount)",
                        Confidence::High,
                    );
                }
            }
            _ => {
                f.notes.push(format!(
                    "EOS RP với firmware {} chưa có vị trí shutter count đã kiểm chứng \
                     (hỗ trợ firmware 1.0.1 và từ 1.6.0 trở lên).",
                    fw.unwrap_or("không rõ")
                ));
            }
        }
    } else if re(r"\bG5 X Mark II$", model) {
        let (off, src) = match kind {
            FileKind::Jpeg => (0x0293, "Canon CameraInfoG5XII 0x0293 (ShutterCount)"),
            FileKind::Cr3 => (0x0a95, "Canon CameraInfoG5XII 0x0A95 (ShutterCount)"),
            _ => return,
        };
        if let Some(v) = rd(off) {
            push(f, v, src, Confidence::High);
        }
    }

    if f.counters
        .iter()
        .any(|c| c.source.contains("CameraInfoR") || c.source.contains("G5XII"))
    {
        f.notes
            .push("Số này gồm cả chụp bằng màn trập cơ và màn trập điện tử.".into());
    }
}

fn push(f: &mut Findings, v: u64, src: &str, conf: Confidence) {
    if v == 0 {
        return;
    }
    f.push(CounterKind::Total, LABEL, v, src.to_string(), conf);
}

fn extract_version(s: &str) -> Option<String> {
    // first "\d+\.\d+\.\d+" occurrence
    let bytes = s.as_bytes();
    for start in 0..bytes.len() {
        if !bytes[start].is_ascii_digit() || (start > 0 && bytes[start - 1].is_ascii_digit()) {
            continue;
        }
        let mut i = start;
        let mut groups = 0;
        loop {
            let g0 = i;
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i == g0 {
                break;
            }
            groups += 1;
            if groups == 3 {
                return Some(s[start..i].to_string());
            }
            if i < bytes.len() && bytes[i] == b'.' {
                i += 1;
            } else {
                break;
            }
        }
    }
    None
}

fn strip_brand(model: &str) -> &str {
    model.strip_prefix("Canon ").unwrap_or(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version() {
        assert_eq!(
            extract_version("Firmware Version 1.6.0").as_deref(),
            Some("1.6.0")
        );
        assert_eq!(
            extract_version("Firmware 1.10.2 x").as_deref(),
            Some("1.10.2")
        );
        assert_eq!(extract_version("1.0"), None);
    }

    #[test]
    fn model_patterns() {
        assert!(re(r"\bEOS R[56]$", "Canon EOS R5"));
        assert!(!re(r"\bEOS R[56]$", "Canon EOS R5m2"));
        assert!(re(r"\bEOS (R6m2|R8|R50)$", "Canon EOS R6m2"));
        assert!(!re(r"\bEOS (R6m2|R8|R50)$", "Canon EOS R50 V"));
        assert!(re(r"\b1DS?$", "Canon EOS-1DS"));
        assert!(re(r"\b1Ds? Mark II\b", "Canon EOS-1Ds Mark II N"));
        assert!(!re(r"\b1Ds? Mark II\b", "Canon EOS-1D Mark III"));
    }
}
