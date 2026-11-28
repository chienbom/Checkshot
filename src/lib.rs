//! Checkshot – đọc số lần chụp (shutter count) từ file RAW/JPEG của máy ảnh.
//!
//! The engine is GUI-independent so it can be reused by the command-line tool
//! and tested in isolation.

pub mod engine;

pub use engine::report::{
    Confidence, Counter, CounterKind, Report, Status, format_thousands, to_csv,
};
pub use engine::{SUPPORTED_EXTENSIONS, analyze_bytes, analyze_path, is_supported_extension};
