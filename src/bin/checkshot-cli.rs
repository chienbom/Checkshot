//! Command-line version of Checkshot.
//!
//! Usage:
//!   checkshot-cli [--json | --csv] <file or folder>...

use checkshot::engine::shutter_life::{self, Rated};
use checkshot::{Report, Status, analyze_path, format_thousands, is_supported_extension};
use std::path::{Path, PathBuf};

fn main() {
    let mut mode = "text";
    let mut inputs: Vec<PathBuf> = Vec::new();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--json" => mode = "json",
            "--csv" => mode = "csv",
            "-h" | "--help" => {
                println!(
                    "Checkshot CLI {} – đọc số lần chụp (shutter count) từ file RAW/JPEG\n\n\
                     Cách dùng: checkshot-cli [--json | --csv] <file hoặc thư mục>...",
                    env!("CARGO_PKG_VERSION")
                );
                return;
            }
            _ => inputs.push(PathBuf::from(arg)),
        }
    }
    if inputs.is_empty() {
        eprintln!("Cách dùng: checkshot-cli [--json | --csv] <file hoặc thư mục>...");
        std::process::exit(2);
    }

    let mut files = Vec::new();
    for p in inputs {
        collect(&p, &mut files);
    }
    let reports: Vec<Report> = files.iter().map(|p| analyze_path(p)).collect();

    match mode {
        "json" => print_json(&reports),
        "csv" => print!("{}", checkshot::to_csv(&reports)),
        _ => {
            for r in &reports {
                print_text(r);
            }
        }
    }
}

fn collect(p: &Path, out: &mut Vec<PathBuf>) {
    if p.is_dir() {
        if let Ok(rd) = std::fs::read_dir(p) {
            let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
            entries.sort();
            for e in entries {
                if e.is_dir() {
                    collect(&e, out);
                } else if is_supported_extension(&e) {
                    out.push(e);
                }
            }
        }
    } else {
        out.push(p.to_path_buf());
    }
}

fn print_text(r: &Report) {
    println!("── {} ({})", r.file_name, r.format);
    if let Some(cam) = r.camera_name() {
        println!("   Máy ảnh     : {cam}");
    }
    if let Some(s) = &r.serial {
        println!("   Serial      : {s}");
    }
    if let Some(s) = &r.firmware {
        println!("   Firmware    : {s}");
    }
    match r.status {
        Status::Found => {
            for c in &r.counters {
                println!(
                    "   {:<12}: {}  [{}]",
                    short_label(&c.label),
                    format_thousands(c.value),
                    c.source
                );
            }
            let brand = r.brand.as_deref().unwrap_or("");
            let model = r.model.as_deref().unwrap_or("");
            match shutter_life::lookup(brand, model).map(|x| x.rated) {
                Some(Rated::Cycles(n)) => {
                    if let Some(w) = shutter_life::wear(r, n) {
                        println!(
                            "   Độ bền      : {} lần (công bố) · đã dùng {:.1}%",
                            format_thousands(n),
                            w.fraction * 100.0
                        );
                    }
                }
                Some(Rated::NoMechanicalShutter) => {
                    println!("   Độ bền      : máy không có màn trập cơ")
                }
                None => {}
            }
        }
        _ => println!("   Kết quả     : {}", r.message),
    }
    println!();
}

fn short_label(l: &str) -> String {
    l.chars().take(12).collect()
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len() + 2);
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o
}

fn opt(s: &Option<String>) -> String {
    match s {
        Some(v) => format!("\"{}\"", esc(v)),
        None => "null".into(),
    }
}

fn print_json(reports: &[Report]) {
    println!("[");
    for (i, r) in reports.iter().enumerate() {
        let counters: Vec<String> = r
            .counters
            .iter()
            .map(|c| {
                format!(
                    "{{\"kind\":\"{:?}\",\"label\":\"{}\",\"value\":{},\"source\":\"{}\",\"confidence\":\"{:?}\"}}",
                    c.kind,
                    esc(&c.label),
                    c.value,
                    esc(&c.source),
                    c.confidence
                )
            })
            .collect();
        println!(
            "  {{\"file\":\"{}\",\"format\":\"{}\",\"status\":\"{:?}\",\"make\":{},\"model\":{},\"serial\":{},\"internal_id\":{},\"firmware\":{},\"lens\":{},\"captured\":{},\"shutter_count\":{},\"counters\":[{}],\"message\":\"{}\"}}{}",
            esc(&r.path.to_string_lossy()),
            esc(&r.format),
            r.status,
            opt(&r.make),
            opt(&r.model),
            opt(&r.serial),
            opt(&r.internal_id),
            opt(&r.firmware),
            opt(&r.lens),
            opt(&r.captured),
            r.shutter_count()
                .map(|v| v.to_string())
                .unwrap_or_else(|| "null".into()),
            counters.join(","),
            esc(&r.message),
            if i + 1 < reports.len() { "," } else { "" }
        );
    }
    println!("]");
}
