//! Shutter-count extraction engine (no GUI dependencies).

pub mod bytes;
pub mod container;
pub mod history;
pub mod makernotes;
pub mod report;
pub mod shutter_life;
pub mod tiff;

use container::{FileKind, Meta};
use makernotes::{Brand, CameraCtx, Findings};
use report::{CounterKind, Report, Status};
use std::path::Path;
use std::time::Instant;

/// File extensions accepted by the GUI (lower case).
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "cr2", "cr3", "crw", "nef", "nrw", "arw", "srf", "sr2", "pef", "dng", "raf", "orf", "ori",
    "rw2", "rwl", "srw", "3fr", "fff", "iiq", "erf", "x3f", "mrw", "jpg", "jpeg", "jpe", "hif",
    "heic", "heif", "tif", "tiff",
];

pub fn is_supported_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| SUPPORTED_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

/// Analyse a file on disk. Never panics; errors are reported in the result.
pub fn analyze_path(path: &Path) -> Report {
    let t0 = Instant::now();
    let mut r = Report::new(path.to_path_buf());
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    let file = match std::fs::File::open(path) {
        Ok(f) => f,
        Err(e) => {
            r.status = Status::Error;
            r.message = format!("Không mở được file: {e}");
            return r;
        }
    };
    r.file_size = file.metadata().map(|m| m.len()).unwrap_or(0);
    if r.file_size == 0 {
        r.status = Status::Error;
        r.message = "File rỗng (0 byte).".into();
        return r;
    }

    // Memory-map the file: only the pages that are actually parsed are read
    // from disk, which keeps large RAW files (and network shares) fast.
    // SAFETY: the mapping is read-only and only used for the duration of this
    // call; if another process truncates the file meanwhile we fall back to
    // the bounds-checked parser which never reads past the slice.
    let mapped = unsafe { memmap2::Mmap::map(&file) };
    match mapped {
        Ok(map) => analyze_into(&mut r, &map, &ext),
        Err(_) => match std::fs::read(path) {
            Ok(buf) => analyze_into(&mut r, &buf, &ext),
            Err(e) => {
                r.status = Status::Error;
                r.message = format!("Không đọc được file: {e}");
            }
        },
    }
    r.elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    r
}

/// Analyse an in-memory buffer (used by tests and tools).
pub fn analyze_bytes(name: &str, data: &[u8]) -> Report {
    let mut r = Report::new(name.into());
    r.file_size = data.len() as u64;
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    analyze_into(&mut r, data, &ext);
    r
}

fn analyze_into(r: &mut Report, data: &[u8], ext: &str) {
    let kind = container::sniff(data, ext);
    r.format = kind.label().to_string();

    let meta = match container::extract(data, kind) {
        Ok(m) => m,
        Err(msg) => {
            r.message = msg.to_string();
            r.status = match kind {
                FileKind::Unknown | FileKind::Heif => Status::Unsupported,
                FileKind::Crw | FileKind::X3f | FileKind::Mrw => Status::NotAvailable,
                _ => Status::Error,
            };
            r.brand = match kind {
                FileKind::Crw => Some("Canon".into()),
                FileKind::X3f => Some("Sigma".into()),
                FileKind::Mrw => Some("Minolta".into()),
                _ => None,
            };
            return;
        }
    };
    fill(r, data, &meta);
}

fn fill(r: &mut Report, _data: &[u8], meta: &Meta<'_>) {
    r.make = meta.make.clone();
    r.model = meta.model.clone();
    r.captured = meta.datetime.as_deref().map(pretty_date);
    r.captured_iso = meta.datetime.as_deref().and_then(history::exif_to_iso);

    let make = meta.make.as_deref().unwrap_or("");
    let model = meta.model.as_deref().unwrap_or("");
    let brand = Brand::from_make(make, model);
    if brand != Brand::Other || !make.is_empty() {
        r.brand = Some(if brand == Brand::Other {
            make.to_string()
        } else {
            brand.name().to_string()
        });
    }
    if meta.kind == FileKind::Dng {
        r.format = "DNG".into();
    }

    let cam = CameraCtx {
        make,
        model,
        software: meta.software.as_deref().unwrap_or(""),
        kind: meta.kind,
    };

    // Decode the EXIF maker note first, then the DNG private copy if needed.
    let mut findings = Findings::default();
    let mut had_makernote = false;
    if brand == Brand::Canon && !meta.extra_makernotes.is_empty() {
        // Canon CR3: combine the static maker notes with the timed-metadata copies.
        let mut all: Vec<_> = meta.makernote.into_iter().collect();
        all.extend(meta.extra_makernotes.iter().copied());
        findings = makernotes::canon::decode(&all, &cam);
        had_makernote = true;
    }
    for mn in [meta.makernote, meta.dng_makernote].into_iter().flatten() {
        if !findings.counters.is_empty() {
            break;
        }
        had_makernote = true;
        let fnd = makernotes::decode(brand, &mn, &cam);
        let better = !fnd.counters.is_empty() || findings.missing_reason.is_none();
        if better {
            findings = fnd;
        }
        if !findings.counters.is_empty() {
            break;
        }
    }

    // ---- descriptive fields -------------------------------------------
    r.serial = meta.body_serial.clone().or(findings.serial.clone());
    r.internal_id = findings.internal_id.clone();
    r.firmware = findings.firmware.clone().or(meta.software.clone());
    r.lens = lens_name(meta).or(findings.lens.clone());
    r.shutter_mode = findings.shutter_mode.clone();
    r.notes = findings.notes.clone();
    r.counters = findings.counters.clone();

    r.primary = [
        CounterKind::Total,
        CounterKind::Mechanical,
        CounterKind::ImageCount,
    ]
    .iter()
    .find_map(|k| r.counters.iter().find(|c| c.kind == *k).cloned());

    let brand_name = r.brand.clone().unwrap_or_else(|| "máy ảnh".into());
    if r.primary.is_some() {
        r.status = Status::Found;
        r.message = format!("Đã đọc được số lần chụp từ dữ liệu MakerNote của {brand_name}.");
    } else {
        r.status = Status::NotAvailable;
        r.message = if let Some(msg) = makernotes::brand_without_counter(brand) {
            msg.to_string()
        } else if let Some(reason) = findings.missing_reason.clone() {
            reason
        } else if meta.make.is_none() && meta.model.is_none() {
            "File không có thông tin máy ảnh (EXIF). File có thể đã bị phần mềm xuất lại hoặc \
             xóa metadata."
                .into()
        } else if !had_makernote {
            "File không còn khối MakerNote (thường do đã qua phần mềm chỉnh sửa/xuất lại). \
             Hãy dùng file RAW hoặc JPEG gốc từ thẻ nhớ."
                .into()
        } else {
            format!("{brand_name} {model}: hãng/model này không ghi số lần chụp vào file ảnh.")
        };
    }
}

fn lens_name(meta: &Meta<'_>) -> Option<String> {
    let model = meta.lens_model.as_deref()?.trim();
    if model.is_empty() || model == "----" {
        return None;
    }
    match meta.lens_make.as_deref().map(str::trim) {
        Some(mk) if !mk.is_empty() && !model.to_lowercase().contains(&mk.to_lowercase()) => {
            Some(format!("{mk} {model}"))
        }
        _ => Some(model.to_string()),
    }
}

/// "2024:05:20 14:30:45" -> "20/05/2024 14:30:45"
fn pretty_date(s: &str) -> String {
    let b = s.as_bytes();
    if b.len() >= 19 && b[4] == b':' && b[7] == b':' && b[10] == b' ' {
        format!("{}/{}/{} {}", &s[8..10], &s[5..7], &s[0..4], &s[11..19])
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date() {
        assert_eq!(pretty_date("2024:05:20 14:30:45"), "20/05/2024 14:30:45");
        assert_eq!(pretty_date("bad"), "bad");
    }

    #[test]
    fn garbage_is_unsupported() {
        let r = analyze_bytes("x.bin", b"this is not an image at all");
        assert_eq!(r.status, Status::Unsupported);
    }
}
