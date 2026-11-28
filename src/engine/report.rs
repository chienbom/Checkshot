//! Result types shared by the parser, the GUI and the CLI.

use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CounterKind {
    /// Total shutter actuations (the main "shutter count").
    Total,
    /// Mechanical shutter actuations only.
    Mechanical,
    /// Additional/secondary counter stored by the camera.
    Secondary,
    /// Image counter (not strictly shutter actuations).
    ImageCount,
}

/// How much the value can be trusted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confidence {
    /// Value is reliable for this model (well documented).
    High,
    /// Value is believed correct but is less documented / has caveats.
    Medium,
    /// Value is only indicative.
    Low,
}

#[derive(Clone, Debug)]
pub struct Counter {
    pub kind: CounterKind,
    /// Human readable label (Vietnamese).
    pub label: String,
    pub value: u64,
    /// Where the number came from, e.g. `Nikon MakerNote 0x00A7 (ShutterCount)`.
    pub source: String,
    pub confidence: Confidence,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// A shutter count was found.
    Found,
    /// The camera was recognised but the file does not contain a shutter count.
    NotAvailable,
    /// The file type is not recognised / not a camera image.
    Unsupported,
    /// The file could not be read.
    Error,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub path: PathBuf,
    pub file_name: String,
    pub file_size: u64,
    /// Container type, e.g. "Canon CR3".
    pub format: String,
    /// Normalised brand name, e.g. "Nikon".
    pub brand: Option<String>,
    /// Raw `Make` tag.
    pub make: Option<String>,
    pub model: Option<String>,
    pub serial: Option<String>,
    /// Maker-internal body identifier (when no serial is available).
    pub internal_id: Option<String>,
    pub firmware: Option<String>,
    pub lens: Option<String>,
    pub captured: Option<String>,
    /// Capture date as "YYYY-MM-DD HH:MM:SS" (for sorting / history).
    pub captured_iso: Option<String>,
    pub shutter_mode: Option<String>,
    /// The main shutter counter (also present in `counters`).
    pub primary: Option<Counter>,
    /// Every counter found in the file.
    pub counters: Vec<Counter>,
    pub status: Status,
    /// Main explanation shown to the user.
    pub message: String,
    /// Extra caveats about the value.
    pub notes: Vec<String>,
    pub elapsed_ms: f64,
}

impl Report {
    pub fn new(path: PathBuf) -> Self {
        let file_name = path
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        Report {
            path,
            file_name,
            file_size: 0,
            format: String::new(),
            brand: None,
            make: None,
            model: None,
            serial: None,
            internal_id: None,
            firmware: None,
            lens: None,
            captured: None,
            captured_iso: None,
            shutter_mode: None,
            primary: None,
            counters: Vec::new(),
            status: Status::Unsupported,
            message: String::new(),
            notes: Vec::new(),
            elapsed_ms: 0.0,
        }
    }

    pub fn shutter_count(&self) -> Option<u64> {
        self.primary.as_ref().map(|c| c.value)
    }

    /// "Canon EOS R5" style camera name without repeating the brand.
    pub fn camera_name(&self) -> Option<String> {
        let model = self.model.as_deref()?;
        match self.brand.as_deref() {
            Some(b) if !model.to_lowercase().starts_with(&b.to_lowercase()) => {
                Some(format!("{b} {model}"))
            }
            _ => Some(model.to_string()),
        }
    }
}

impl Report {
    pub fn status_label(&self) -> &'static str {
        match self.status {
            Status::Found => "Đọc thành công",
            Status::NotAvailable => "Không có dữ liệu shutter",
            Status::Unsupported => "Không hỗ trợ",
            Status::Error => "Lỗi đọc file",
        }
    }

    pub fn mechanical_count(&self) -> Option<u64> {
        self.counters
            .iter()
            .find(|c| c.kind == CounterKind::Mechanical)
            .map(|c| c.value)
    }

    /// Plain-text summary (for the clipboard).
    pub fn summary_text(&self) -> String {
        let mut s = String::from("Checkshot – Kết quả kiểm tra số lần chụp\n");
        s += &format!("File: {} ({})\n", self.file_name, self.format);
        if let Some(cam) = self.camera_name() {
            s += &format!("Máy ảnh: {cam}\n");
        }
        if let Some(v) = &self.serial {
            s += &format!("Số serial: {v}\n");
        }
        if let Some(v) = &self.firmware {
            s += &format!("Firmware: {v}\n");
        }
        if let Some(v) = &self.captured {
            s += &format!("Ngày chụp: {v}\n");
        }
        match &self.primary {
            Some(p) => {
                s += &format!("Số lần chụp: {} ({})\n", format_thousands(p.value), p.label);
                for c in self.counters.iter().filter(|c| c.source != p.source) {
                    s += &format!("{}: {}\n", c.label, format_thousands(c.value));
                }
                s += &format!("Nguồn dữ liệu: {}\n", p.source);
            }
            None => s += &format!("Kết quả: {}\n", self.message),
        }
        for n in &self.notes {
            s += &format!("Lưu ý: {n}\n");
        }
        s
    }
}

/// CSV export (UTF-8; callers writing a file for Excel should prepend a BOM).
pub fn to_csv<'a>(reports: impl IntoIterator<Item = &'a Report>) -> String {
    fn q(s: &str) -> String {
        format!("\"{}\"", s.replace('"', "\"\""))
    }
    let mut out = String::from(
        "Tên file,Đường dẫn,Định dạng,Hãng,Model,Số serial,Firmware,Ống kính,Ngày chụp,\
         Số lần chụp,Màn trập cơ,Trạng thái,Nguồn dữ liệu,Ghi chú\n",
    );
    for r in reports {
        let row = [
            q(&r.file_name),
            q(&r.path.to_string_lossy()),
            q(&r.format),
            q(r.brand.as_deref().unwrap_or("")),
            q(r.model.as_deref().unwrap_or("")),
            q(r.serial.as_deref().unwrap_or("")),
            q(r.firmware.as_deref().unwrap_or("")),
            q(r.lens.as_deref().unwrap_or("")),
            q(r.captured.as_deref().unwrap_or("")),
            r.shutter_count().map(|v| v.to_string()).unwrap_or_default(),
            r.mechanical_count()
                .map(|v| v.to_string())
                .unwrap_or_default(),
            q(r.status_label()),
            q(r.primary.as_ref().map(|c| c.source.as_str()).unwrap_or("")),
            q(if r.status == Status::Found {
                ""
            } else {
                &r.message
            }),
        ];
        out += &row.join(",");
        out.push('\n');
    }
    out
}

/// Format an integer with '.' as thousands separator (Vietnamese style).
pub fn format_thousands(v: u64) -> String {
    let s = v.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands() {
        assert_eq!(format_thousands(0), "0");
        assert_eq!(format_thousands(999), "999");
        assert_eq!(format_thousands(1000), "1.000");
        assert_eq!(format_thousands(1234567), "1.234.567");
    }
}
