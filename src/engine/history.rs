//! Reading history per camera body, persisted as a CSV file, plus a simple
//! usage forecast (linear trend of the shutter count over the capture dates).

use super::report::{CounterKind, Report, Status};
use std::path::Path;

#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    /// Identifies one camera body: brand|model|serial.
    pub camera_key: String,
    pub brand: String,
    pub model: String,
    pub serial: String,
    /// Main shutter counter.
    pub count: u64,
    pub mechanical: Option<u64>,
    /// Capture date "YYYY-MM-DD HH:MM:SS" (empty if unknown).
    pub captured: String,
    pub file: String,
    /// When the reading was taken (unix seconds).
    pub checked_unix: u64,
}

impl Reading {
    /// The value compared with the rated (mechanical) shutter life.
    pub fn wear_value(&self) -> u64 {
        self.mechanical.unwrap_or(self.count)
    }

    pub fn captured_days(&self) -> Option<f64> {
        parse_datetime_days(&self.captured)
    }
}

#[derive(Clone, Debug)]
pub struct CameraSummary {
    pub key: String,
    pub brand: String,
    pub model: String,
    pub serial: String,
    pub readings: usize,
    pub latest: Reading,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Forecast {
    /// Average shots per day over the observed period.
    pub per_day: f64,
    /// Days until the rated life is reached (from the latest reading).
    pub days_left: Option<f64>,
    /// Estimated date ("MM/YYYY") when the rated life is reached.
    pub eta: Option<String>,
    /// Observed period in days.
    pub span_days: f64,
}

#[derive(Clone, Debug, Default)]
pub struct History {
    pub readings: Vec<Reading>,
}

pub fn camera_key(brand: &str, model: &str, serial: &str) -> String {
    format!("{}|{}|{}", brand.trim(), model.trim(), serial.trim())
}

impl History {
    pub fn load(path: &Path) -> History {
        let Ok(text) = std::fs::read_to_string(path) else {
            return History::default();
        };
        let mut readings = Vec::new();
        for (i, line) in text.lines().enumerate() {
            if i == 0 || line.trim().is_empty() {
                continue; // header
            }
            let f = parse_csv_line(line);
            if f.len() < 9 {
                continue;
            }
            let Ok(count) = f[4].parse::<u64>() else {
                continue;
            };
            readings.push(Reading {
                camera_key: f[0].clone(),
                brand: f[1].clone(),
                model: f[2].clone(),
                serial: f[3].clone(),
                count,
                mechanical: f[5].parse::<u64>().ok(),
                captured: f[6].clone(),
                file: f[7].clone(),
                checked_unix: f[8].parse::<u64>().unwrap_or(0),
            });
        }
        History { readings }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Write atomically so a crash never leaves a half-written file.
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, self.to_storage_csv())?;
        std::fs::rename(&tmp, path)
    }

    fn to_storage_csv(&self) -> String {
        let mut s = String::from(
            "camera_key,brand,model,serial,count,mechanical,captured,file,checked_unix\n",
        );
        for r in &self.readings {
            let row = [
                q(&r.camera_key),
                q(&r.brand),
                q(&r.model),
                q(&r.serial),
                r.count.to_string(),
                r.mechanical.map(|v| v.to_string()).unwrap_or_default(),
                q(&r.captured),
                q(&r.file),
                r.checked_unix.to_string(),
            ];
            s += &row.join(",");
            s.push('\n');
        }
        s
    }

    /// Human-friendly CSV export (Vietnamese headers).
    pub fn export_csv(&self, key: Option<&str>) -> String {
        let mut s = String::from(
            "Hãng,Model,Số serial,Số lần chụp,Màn trập cơ,Ngày chụp,Tên file,Thời điểm kiểm tra (UTC)\n",
        );
        let mut rows: Vec<&Reading> = self
            .readings
            .iter()
            .filter(|r| key.is_none_or(|k| r.camera_key == k))
            .collect();
        rows.sort_by(|a, b| {
            (&a.camera_key, &a.captured, a.count).cmp(&(&b.camera_key, &b.captured, b.count))
        });
        for r in rows {
            let row = [
                q(&r.brand),
                q(&r.model),
                q(&r.serial),
                r.count.to_string(),
                r.mechanical.map(|v| v.to_string()).unwrap_or_default(),
                q(&r.captured),
                q(&r.file),
                q(&format_unix(r.checked_unix)),
            ];
            s += &row.join(",");
            s.push('\n');
        }
        s
    }

    /// Add a successful reading. Returns `true` if it was new.
    pub fn record(&mut self, rep: &Report, now_unix: u64) -> bool {
        let Some(reading) = reading_from_report(rep, now_unix) else {
            return false;
        };
        let dup = self.readings.iter().any(|r| {
            r.camera_key == reading.camera_key
                && r.count == reading.count
                && r.captured == reading.captured
        });
        if dup {
            return false;
        }
        self.readings.push(reading);
        true
    }

    pub fn remove_camera(&mut self, key: &str) {
        self.readings.retain(|r| r.camera_key != key);
    }

    /// Readings of one camera, oldest first.
    pub fn series(&self, key: &str) -> Vec<&Reading> {
        let mut v: Vec<&Reading> = self
            .readings
            .iter()
            .filter(|r| r.camera_key == key)
            .collect();
        v.sort_by(|a, b| (&a.captured, a.count).cmp(&(&b.captured, b.count)));
        v
    }

    /// One entry per camera, most recently photographed first.
    pub fn cameras(&self) -> Vec<CameraSummary> {
        let mut keys: Vec<&str> = self
            .readings
            .iter()
            .map(|r| r.camera_key.as_str())
            .collect();
        keys.sort();
        keys.dedup();
        let mut out: Vec<CameraSummary> = keys
            .into_iter()
            .filter_map(|k| {
                let s = self.series(k);
                let latest = (*s.iter().max_by_key(|r| r.count)?).clone();
                Some(CameraSummary {
                    key: k.to_string(),
                    brand: latest.brand.clone(),
                    model: latest.model.clone(),
                    serial: latest.serial.clone(),
                    readings: s.len(),
                    latest,
                })
            })
            .collect();
        out.sort_by(|a, b| b.latest.captured.cmp(&a.latest.captured));
        out
    }
}

pub fn reading_from_report(rep: &Report, now_unix: u64) -> Option<Reading> {
    if rep.status != Status::Found {
        return None;
    }
    let primary = rep.primary.as_ref()?;
    let brand = rep.brand.clone().unwrap_or_default();
    let model = rep.model.clone().unwrap_or_default();
    // Bodies without a serial number (e.g. Sony) are told apart by the
    // maker-internal identifier.
    let serial = rep
        .serial
        .clone()
        .or_else(|| rep.internal_id.as_ref().map(|id| format!("#{id}")))
        .unwrap_or_default();
    let mechanical = rep
        .counters
        .iter()
        .find(|c| c.kind == CounterKind::Mechanical)
        .map(|c| c.value);
    Some(Reading {
        camera_key: camera_key(&brand, &model, &serial),
        brand,
        model,
        serial,
        count: primary.value,
        mechanical,
        captured: rep.captured_iso.clone().unwrap_or_default(),
        file: rep.file_name.clone(),
        checked_unix: now_unix,
    })
}

/// Linear trend of the wear counter over capture dates (least squares).
pub fn forecast(series: &[&Reading], rated: Option<u64>) -> Option<Forecast> {
    let pts: Vec<(f64, f64)> = series
        .iter()
        .filter_map(|r| Some((r.captured_days()?, r.wear_value() as f64)))
        .collect();
    if pts.len() < 2 {
        return None;
    }
    let (min_x, max_x) = pts.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| {
        (lo.min(p.0), hi.max(p.0))
    });
    let span = max_x - min_x;
    if span < 1.0 {
        return None; // need at least one day between readings
    }
    let n = pts.len() as f64;
    let mx = pts.iter().map(|p| p.0).sum::<f64>() / n;
    let my = pts.iter().map(|p| p.1).sum::<f64>() / n;
    let sxx: f64 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
    let sxy: f64 = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    if sxx <= 0.0 {
        return None;
    }
    let slope = sxy / sxx;
    if slope <= 0.0 {
        return Some(Forecast {
            per_day: 0.0,
            days_left: None,
            eta: None,
            span_days: span,
        });
    }
    let last = pts
        .iter()
        .cloned()
        .fold((f64::MIN, 0.0), |a, p| if p.0 > a.0 { p } else { a });
    let (days_left, eta) = match rated {
        Some(rated) if (rated as f64) > last.1 => {
            let d = (rated as f64 - last.1) / slope;
            let eta_day = last.0 + d;
            let eta = if eta_day < 200_000.0 {
                let (y, m, _) = civil_from_days(eta_day.floor() as i64);
                Some(format!("{m:02}/{y}"))
            } else {
                None
            };
            (Some(d), eta)
        }
        Some(_) => (Some(0.0), None),
        None => (None, None),
    };
    Some(Forecast {
        per_day: slope,
        days_left,
        eta,
        span_days: span,
    })
}

// ---------------------------------------------------------------------------
// Date helpers (no external crates)
// ---------------------------------------------------------------------------

/// Days since 1970-01-01 for a civil date (Howard Hinnant's algorithm).
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// "YYYY-MM-DD HH:MM:SS" or "YYYY:MM:DD HH:MM:SS" -> fractional days since epoch.
pub fn parse_datetime_days(s: &str) -> Option<f64> {
    let b = s.as_bytes();
    if b.len() < 10 {
        return None;
    }
    let num = |a: usize, l: usize| -> Option<i64> { s.get(a..a + l)?.parse::<i64>().ok() };
    let (y, mo, d) = (num(0, 4)?, num(5, 2)?, num(8, 2)?);
    if !(1990..=2200).contains(&y) || !(1..=12).contains(&mo) || !(1..=31).contains(&d) {
        return None;
    }
    let mut days = days_from_civil(y, mo as u32, d as u32) as f64;
    if b.len() >= 19
        && let (Some(h), Some(mi), Some(se)) = (num(11, 2), num(14, 2), num(17, 2))
    {
        days += (h * 3600 + mi * 60 + se) as f64 / 86_400.0;
    }
    Some(days)
}

/// EXIF "YYYY:MM:DD HH:MM:SS" -> "YYYY-MM-DD HH:MM:SS".
pub fn exif_to_iso(s: &str) -> Option<String> {
    parse_datetime_days(s)?;
    let mut out: Vec<char> = s.chars().take(19).collect();
    if out.len() >= 10 {
        out[4] = '-';
        out[7] = '-';
    }
    Some(out.into_iter().collect())
}

pub fn format_unix(t: u64) -> String {
    let days = (t / 86_400) as i64;
    let rem = t % 86_400;
    let (y, m, d) = civil_from_days(days);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02}",
        rem / 3600,
        (rem % 3600) / 60
    )
}

fn q(s: &str) -> String {
    format!("\"{}\"", s.replace('"', "\"\""))
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut in_q = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, in_q) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            ('"', _) => in_q = !in_q,
            (',', false) => out.push(std::mem::take(&mut cur)),
            (c, _) => cur.push(c),
        }
    }
    out.push(cur);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rd(captured: &str, count: u64) -> Reading {
        Reading {
            camera_key: "Nikon|Z 6|1".into(),
            brand: "Nikon".into(),
            model: "Z 6".into(),
            serial: "1".into(),
            count,
            mechanical: None,
            captured: captured.into(),
            file: "a.nef".into(),
            checked_unix: 0,
        }
    }

    #[test]
    fn civil_roundtrip() {
        for z in [-1000i64, 0, 1, 365, 19_000, 20_500, 50_000] {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m, d), z);
        }
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(civil_from_days(19_723), (2024, 1, 1));
    }

    #[test]
    fn forecast_linear() {
        let a = rd("2024-01-01 00:00:00", 1000);
        let b = rd("2024-01-11 00:00:00", 2000); // 100 shots/day
        let f = forecast(&[&a, &b], Some(12_000)).unwrap();
        assert!((f.per_day - 100.0).abs() < 1e-6);
        assert!((f.days_left.unwrap() - 100.0).abs() < 1e-6);
        assert_eq!(f.eta.as_deref(), Some("04/2024"));
    }

    #[test]
    fn csv_roundtrip() {
        let mut h = History::default();
        let mut r = rd("2024-01-01 10:00:00", 5);
        r.file = "x,\"y\".nef".into();
        h.readings.push(r.clone());
        let dir = std::env::temp_dir().join(format!("checkshot-test-{}", std::process::id()));
        let p = dir.join("history.csv");
        h.save(&p).unwrap();
        let back = History::load(&p);
        assert_eq!(back.readings, vec![r]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn exif_dates() {
        assert_eq!(
            exif_to_iso("2024:05:20 14:30:45").as_deref(),
            Some("2024-05-20 14:30:45")
        );
        assert_eq!(exif_to_iso("0000:00:00 00:00:00"), None);
    }
}
