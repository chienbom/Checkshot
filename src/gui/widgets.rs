//! Reusable drawing helpers: cards, chips, wear gauge, history chart.

use super::theme::{Palette, bold, regular, semibold};
use checkshot::engine::history::{Forecast, Reading, civil_from_days};
use checkshot::{Report, Status, format_thousands};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontId, Frame, Margin, Pos2, Rect, RichText, Sense, Shape,
    Stroke, Vec2, pos2, vec2,
};
use std::f32::consts::PI;

pub fn card(pal: Palette) -> Frame {
    Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::symmetric(18, 14))
}

pub fn section_title(ui: &mut egui::Ui, pal: Palette, text: &str) {
    ui.label(
        RichText::new(text)
            .font(semibold(11.5))
            .color(pal.text_muted),
    );
    ui.add_space(2.0);
}

pub fn primary_button(ui: &mut egui::Ui, pal: Palette, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(text)
                .font(semibold(14.0))
                .color(pal.on_accent),
        )
        .fill(pal.accent)
        .stroke(Stroke::NONE),
    )
}

pub fn chip(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(semibold(12.0)).color(fg));
        });
}

pub fn status_colors(pal: Palette, r: Option<&Report>) -> (Color32, Color32) {
    match r.map(|r| r.status) {
        Some(Status::Found) => (pal.ok, pal.ok_soft),
        Some(Status::NotAvailable) => (pal.warn, pal.warn_soft),
        Some(Status::Unsupported | Status::Error) => (pal.err, pal.err_soft),
        None => (pal.text_muted, pal.surface_alt),
    }
}

pub fn status_chip(ui: &mut egui::Ui, pal: Palette, r: &Report) {
    let (fg, bg) = status_colors(pal, Some(r));
    let icon = match r.status {
        Status::Found => "✔",
        Status::NotAvailable => "ℹ",
        _ => "✖",
    };
    chip(ui, &format!("{icon}  {}", r.status_label()), fg, bg);
}

/// Colour of the wear indicator for a used fraction of the rated life.
pub fn wear_color(pal: Palette, fraction: f64) -> Color32 {
    if fraction < 0.5 {
        pal.ok
    } else if fraction < 0.8 {
        pal.warn
    } else if fraction < 1.0 {
        pal.orange
    } else {
        pal.err
    }
}

/// "0,4%" (Vietnamese decimal comma).
pub fn percent(fraction: f64) -> String {
    let p = fraction * 100.0;
    let s = if p < 10.0 {
        format!("{p:.1}")
    } else {
        format!("{p:.0}")
    };
    format!("{}%", s.replace('.', ","))
}

/// Circular 270° gauge with the shutter count in the middle.
pub fn wear_gauge(
    ui: &mut egui::Ui,
    pal: Palette,
    diameter: f32,
    fraction: Option<f64>,
    value: &str,
    caption: &str,
) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(diameter), Sense::hover());
    let p = ui.painter_at(rect.expand(4.0));
    let c = rect.center();
    let thickness = diameter * 0.075;
    let r = diameter / 2.0 - thickness / 2.0 - 2.0;
    let start = 0.75 * PI; // 135°: bottom-left
    let sweep = 1.5 * PI; // 270°
    arc(
        &p,
        c,
        r,
        start,
        start + sweep,
        Stroke::new(thickness, pal.track),
    );
    let (color, filled) = match fraction {
        Some(f) => (wear_color(pal, f), (f as f32).clamp(0.0, 1.0)),
        None => (pal.accent, 1.0),
    };
    if filled > 0.0 {
        // Small minimum so a fresh camera still shows a visible dot.
        let end = start + sweep * filled.max(0.012);
        arc(&p, c, r, start, end, Stroke::new(thickness, color));
    }
    // Tick marks every 10%.
    for i in 0..=10 {
        let a = start + sweep * i as f32 / 10.0;
        let dir = vec2(a.cos(), a.sin());
        let inner = r - thickness * 0.9;
        let len = if i % 5 == 0 { 7.0 } else { 4.0 };
        p.line_segment(
            [c + dir * inner, c + dir * (inner - len)],
            Stroke::new(1.0, pal.text_faint),
        );
    }
    // Smaller digits for long numbers so they stay inside the ring.
    let scale = if value.chars().count() > 6 {
        0.165
    } else {
        0.2
    };
    let big = (diameter * scale).clamp(20.0, 48.0);
    p.text(
        c - vec2(0.0, big * 0.18),
        Align2::CENTER_CENTER,
        value,
        bold(big),
        pal.text,
    );
    p.text(
        c + vec2(0.0, big * 0.62),
        Align2::CENTER_CENTER,
        caption,
        regular(13.0),
        pal.text_muted,
    );
    if let Some(f) = fraction {
        let pill = Rect::from_center_size(c + vec2(0.0, r * 0.78), vec2(64.0, 22.0));
        p.rect_filled(pill, CornerRadius::same(255), color.gamma_multiply(0.16));
        p.text(
            pill.center(),
            Align2::CENTER_CENTER,
            percent(f),
            semibold(12.5),
            color,
        );
    }
    resp
}

fn arc(p: &egui::Painter, c: Pos2, r: f32, a0: f32, a1: f32, stroke: Stroke) {
    let n = ((a1 - a0).abs() / (PI / 90.0)).ceil().max(2.0) as usize;
    let pts: Vec<Pos2> = (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    // Round caps.
    p.circle_filled(pts[0], stroke.width / 2.0, stroke.color);
    p.circle_filled(
        *pts.last().unwrap_or(&pts[0]),
        stroke.width / 2.0,
        stroke.color,
    );
    p.add(Shape::line(pts, stroke));
}

/// Horizontal progress bar.
pub fn progress_bar(ui: &mut egui::Ui, pal: Palette, fraction: f64, color: Color32) {
    let w = ui.available_width().min(420.0);
    let (rect, _) = ui.allocate_exact_size(vec2(w, 10.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(255), pal.track);
    let f = (fraction as f32).clamp(0.0, 1.0).max(0.015);
    let fill = Rect::from_min_size(rect.min, vec2(rect.width() * f, rect.height()));
    p.rect_filled(fill, CornerRadius::same(255), color);
}

/// Small statistic tile.
pub fn stat_tile(ui: &mut egui::Ui, pal: Palette, width: f32, label: &str, value: &str, sub: &str) {
    Frame::new()
        .fill(pal.surface_alt)
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width((width - 30.0).max(60.0));
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.label(RichText::new(label).size(12.0).color(pal.text_muted));
                ui.label(RichText::new(value).font(bold(18.0)).color(pal.text));
                if !sub.is_empty() {
                    ui.add(
                        egui::Label::new(RichText::new(sub).size(11.5).color(pal.text_faint))
                            .wrap(),
                    );
                }
            });
        });
}

/// Line chart of the shutter count over time, with an optional dashed trend.
pub fn history_chart(
    ui: &mut egui::Ui,
    pal: Palette,
    series: &[&Reading],
    forecast: Option<&Forecast>,
) {
    let w = ui.available_width();
    let h = 230.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let p = ui.painter_at(rect);
    let plot = Rect::from_min_max(rect.min + vec2(64.0, 12.0), rect.max - vec2(16.0, 30.0));

    let dated: Vec<(f64, f64)> = series
        .iter()
        .filter_map(|r| Some((r.captured_days()?, r.wear_value() as f64)))
        .collect();
    let use_dates = dated.len() == series.len() && dated.len() >= 2;
    let pts: Vec<(f64, f64)> = if use_dates {
        dated
    } else {
        series
            .iter()
            .enumerate()
            .map(|(i, r)| (i as f64, r.wear_value() as f64))
            .collect()
    };
    if pts.is_empty() {
        return;
    }
    let (mut x0, mut x1) = pts
        .iter()
        .fold((f64::MAX, f64::MIN), |a, q| (a.0.min(q.0), a.1.max(q.0)));
    let last = *pts.last().unwrap_or(&pts[0]);
    // Extend the axis to show the trend a bit into the future.
    let trend = forecast.filter(|f| use_dates && f.per_day > 0.0);
    if trend.is_some() {
        x1 += ((x1 - x0) * 0.35).max(7.0);
    }
    if (x1 - x0).abs() < 1e-9 {
        x0 -= 1.0;
        x1 += 1.0;
    }
    let mut y1 = pts.iter().map(|q| q.1).fold(0.0, f64::max);
    if let Some(f) = trend {
        y1 = y1.max(last.1 + f.per_day * (x1 - last.0));
    }
    let y1 = nice_ceiling(y1.max(10.0));
    let y0 = 0.0;
    let tx = |x: f64| plot.left() + ((x - x0) / (x1 - x0)) as f32 * plot.width();
    let ty = |y: f64| plot.bottom() - ((y - y0) / (y1 - y0)) as f32 * plot.height();

    // Grid + Y labels.
    for i in 0..=4 {
        let v = y1 * i as f64 / 4.0;
        let y = ty(v);
        p.line_segment(
            [pos2(plot.left(), y), pos2(plot.right(), y)],
            Stroke::new(1.0, pal.grid),
        );
        p.text(
            pos2(plot.left() - 8.0, y),
            Align2::RIGHT_CENTER,
            format_thousands(v.round() as u64),
            regular(11.0),
            pal.text_faint,
        );
    }
    // X labels (start / end).
    let xl = |x: f64| -> String {
        if use_dates {
            let (y, m, d) = civil_from_days(x.floor() as i64);
            format!("{d:02}/{m:02}/{}", y % 100)
        } else {
            format!("#{}", x as i64 + 1)
        }
    };
    let font = FontId::new(11.0, egui::FontFamily::Proportional);
    p.text(
        pos2(plot.left(), plot.bottom() + 8.0),
        Align2::LEFT_TOP,
        xl(x0),
        font.clone(),
        pal.text_faint,
    );
    p.text(
        pos2(plot.right(), plot.bottom() + 8.0),
        Align2::RIGHT_TOP,
        xl(x1),
        font,
        pal.text_faint,
    );

    // Trend (dashed) from the last point.
    if let Some(f) = trend {
        let a = pos2(tx(last.0), ty(last.1));
        let b = pos2(tx(x1), ty(last.1 + f.per_day * (x1 - last.0)));
        p.extend(Shape::dashed_line(
            &[a, b],
            Stroke::new(1.5, pal.text_faint),
            6.0,
            4.0,
        ));
    }
    // Area + line + points.
    let line: Vec<Pos2> = pts.iter().map(|q| pos2(tx(q.0), ty(q.1))).collect();
    if line.len() >= 2 {
        let mut area = line.clone();
        area.push(pos2(line[line.len() - 1].x, plot.bottom()));
        area.push(pos2(line[0].x, plot.bottom()));
        // Fill under the curve as vertical strips (convex-safe).
        for win in line.windows(2) {
            let quad = vec![
                win[0],
                win[1],
                pos2(win[1].x, plot.bottom()),
                pos2(win[0].x, plot.bottom()),
            ];
            p.add(Shape::convex_polygon(
                quad,
                pal.accent.gamma_multiply(0.12),
                Stroke::NONE,
            ));
        }
        p.add(Shape::line(line.clone(), Stroke::new(2.0, pal.accent)));
    }
    for q in &line {
        p.circle_filled(*q, 4.0, pal.surface);
        p.circle_stroke(*q, 4.0, Stroke::new(2.0, pal.accent));
    }
}

fn nice_ceiling(v: f64) -> f64 {
    let mag = 10f64.powf(v.log10().floor());
    for m in [1.0, 1.2, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0, 8.0, 10.0] {
        if m * mag >= v {
            return m * mag;
        }
    }
    10.0 * mag
}

/// Single-line text truncated with an ellipsis.
pub fn truncated(
    painter: &egui::Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font, color);
    job.wrap = egui::text::TextWrapping {
        max_width,
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    painter.layout_job(job)
}

pub fn dashed_round_rect(painter: &egui::Painter, rect: Rect, radius: f32, stroke: Stroke) {
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    let mut pts: Vec<Pos2> = Vec::new();
    let corners = [
        (pos2(rect.right() - r, rect.top() + r), -90.0f32),
        (pos2(rect.right() - r, rect.bottom() - r), 0.0),
        (pos2(rect.left() + r, rect.bottom() - r), 90.0),
        (pos2(rect.left() + r, rect.top() + r), 180.0),
    ];
    pts.push(pos2(rect.left() + r, rect.top()));
    for (c, start) in corners {
        for i in 0..=10 {
            let a = (start + 9.0 * i as f32).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * r);
        }
    }
    pts.push(pos2(rect.left() + r, rect.top()));
    painter.extend(Shape::dashed_line(&pts, stroke, 7.0, 5.0));
}

/// Row in a side list: title, subtitle, right-aligned value and status dot.
#[allow(clippy::too_many_arguments)]
pub fn list_row(
    ui: &mut egui::Ui,
    pal: Palette,
    selected: bool,
    dot: Color32,
    title: &str,
    subtitle: &str,
    value: Option<(&str, Color32)>,
    busy: bool,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 54.0), Sense::click());
    let painter = ui.painter_at(rect);
    let bg = if selected {
        pal.accent_soft
    } else if resp.hovered() {
        pal.surface_alt
    } else {
        Color32::TRANSPARENT
    };
    painter.rect_filled(rect, CornerRadius::same(10), bg);
    if selected {
        let bar = Rect::from_min_size(
            rect.left_top() + vec2(0.0, 12.0),
            vec2(3.0, rect.height() - 24.0),
        );
        painter.rect_filled(bar, CornerRadius::same(2), pal.accent);
    }
    let right_w = 92.0;
    let value_pos = pos2(rect.right() - 12.0, rect.center().y);
    if busy {
        let spin = Rect::from_center_size(
            pos2(rect.right() - 22.0, rect.center().y),
            Vec2::splat(16.0),
        );
        ui.put(spin, egui::Spinner::new().size(16.0));
    } else if let Some((v, color)) = value {
        let font = if v.chars().all(|c| c.is_ascii_digit() || c == '.') {
            semibold(16.0)
        } else {
            regular(12.5)
        };
        painter.text(value_pos, Align2::RIGHT_CENTER, v, font, color);
    }
    painter.circle_filled(pos2(rect.left() + 16.0, rect.top() + 19.0), 4.0, dot);
    let text_left = rect.left() + 28.0;
    let max_w = (rect.width() - 28.0 - right_w).max(40.0);
    let t = truncated(&painter, title, semibold(13.5), pal.text, max_w);
    painter.galley(pos2(text_left, rect.top() + 9.0), t, pal.text);
    let s = truncated(&painter, subtitle, regular(12.0), pal.text_muted, max_w);
    painter.galley(pos2(text_left, rect.top() + 29.0), s, pal.text_muted);
    resp
}

/// Segmented control (tabs). Returns the index clicked, if any.
pub fn segmented(
    ui: &mut egui::Ui,
    pal: Palette,
    labels: &[&str],
    current: usize,
) -> Option<usize> {
    let mut clicked = None;
    Frame::new()
        .fill(pal.surface_alt)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (i, l) in labels.iter().enumerate() {
                    let sel = i == current;
                    let text = RichText::new(*l)
                        .font(if sel { semibold(13.5) } else { regular(13.5) })
                        .color(if sel { pal.text } else { pal.text_muted });
                    let btn = egui::Button::new(text)
                        .fill(if sel {
                            pal.surface
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(if sel {
                            Stroke::new(1.0, pal.border)
                        } else {
                            Stroke::NONE
                        })
                        .corner_radius(CornerRadius::same(8))
                        .min_size(vec2(0.0, 28.0));
                    if ui.add(btn).clicked() {
                        clicked = Some(i);
                    }
                }
            });
        });
    clicked
}
