//! "Kiểm tra" tab: result of the selected file.

use super::app::{CheckshotApp, RatedInfo, Tab, human_size};
use super::theme::{Palette, bold, semibold};
use super::widgets::{
    card, chip, percent, progress_bar, section_title, stat_tile, status_chip, status_colors,
    wear_color, wear_gauge,
};
use checkshot::engine::history::{self, Forecast};
use checkshot::engine::shutter_life::{self, Rated, Wear};
use checkshot::{Confidence, CounterKind, Report, Status, format_thousands};
use eframe::egui::{
    self, Align, Align2, CornerRadius, Frame, Layout, Margin, RichText, Sense, vec2,
};

/// Wear-related information for one report.
pub(super) struct WearInfo {
    pub rated: Option<RatedInfo>,
    pub wear: Option<Wear>,
    pub forecast: Option<Forecast>,
    pub history_count: usize,
    pub camera_key: Option<String>,
}

impl CheckshotApp {
    pub(super) fn wear_info(&self, r: &Report) -> WearInfo {
        let brand = r.brand.as_deref().unwrap_or("");
        let model = r.model.as_deref().unwrap_or("");
        let rated = self.rated_for(brand, model);
        let wear = match rated.as_ref().map(|x| x.rated) {
            Some(Rated::Cycles(n)) => shutter_life::wear(r, n),
            _ => None,
        };
        let camera_key = history::reading_from_report(r, 0).map(|x| x.camera_key);
        let (forecast, history_count) = match &camera_key {
            Some(k) => {
                let s = self.history.series(k);
                let cycles = match rated.as_ref().map(|x| x.rated) {
                    Some(Rated::Cycles(n)) => Some(n),
                    _ => None,
                };
                (history::forecast(&s, cycles), s.len())
            }
            None => (None, 0),
        };
        WearInfo {
            rated,
            wear,
            forecast,
            history_count,
            camera_key,
        }
    }

    pub(super) fn check_view(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let ctx = ui.ctx().clone();
        let Some(item) = self
            .selected
            .and_then(|id| self.items.iter().find(|i| i.id == id))
        else {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new("Chọn một file trong danh sách").color(pal.text_muted));
            });
            return;
        };
        let id = item.id;
        let Some(r) = item.report.clone() else {
            let name = item.name.clone();
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.35);
                ui.add(egui::Spinner::new().size(28.0));
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Đang đọc {name}…")).color(pal.text_muted));
            });
            return;
        };
        let info = self.wear_info(&r);
        let mut action_copy = false;
        let mut action_recheck = false;
        let mut action_history = false;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Keep clear of the scroll bar and limit line length on wide windows.
                ui.set_max_width((ui.available_width() - 16.0).min(880.0));

                // ---- Header ------------------------------------------------
                ui.horizontal(|ui| {
                    let title = r.camera_name().unwrap_or_else(|| r.file_name.clone());
                    ui.label(RichText::new(title).font(bold(24.0)).color(pal.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        status_chip(ui, pal, &r);
                    });
                });
                let mut sub = vec![r.file_name.clone(), r.format.clone()];
                if r.file_size > 0 {
                    sub.push(human_size(r.file_size));
                }
                if let Some(s) = &r.serial {
                    sub.push(format!("Serial {s}"));
                }
                ui.label(RichText::new(sub.join("  ·  ")).color(pal.text_muted));
                ui.add_space(14.0);

                // ---- Hero --------------------------------------------------
                card(pal).inner_margin(Margin::same(22)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    match &r.primary {
                        Some(p) => {
                            ui.horizontal_top(|ui| {
                                let caption = match p.kind {
                                    CounterKind::Mechanical => "lần chụp (cơ)",
                                    CounterKind::ImageCount => "ảnh đã chụp",
                                    _ => "lần chụp",
                                };
                                let fraction = info.wear.map(|w| w.fraction);
                                wear_gauge(
                                    ui,
                                    pal,
                                    200.0,
                                    fraction,
                                    &format_thousands(p.value),
                                    caption,
                                );
                                ui.add_space(22.0);
                                ui.vertical(|ui| self.wear_panel(ui, pal, &r, &info));
                            });
                        }
                        None => hero_missing(ui, pal, &r),
                    }
                });
                ui.add_space(12.0);

                // ---- Stat tiles --------------------------------------------
                if let Some(p) = &r.primary {
                    let tiles = stat_tiles(&r, p, &info);
                    if !tiles.is_empty() {
                        let gap = 10.0;
                        let n = tiles.len() as f32;
                        let w = ((ui.available_width() - gap * (n - 1.0)) / n).floor() - 1.0;
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for (label, value, sub) in &tiles {
                                stat_tile(ui, pal, w, label, value, sub);
                            }
                        });
                        ui.add_space(12.0);
                    }
                }

                // ---- Counters ----------------------------------------------
                if r.counters.len() > 1 {
                    section_title(ui, pal, "CÁC BỘ ĐẾM TÌM THẤY TRONG FILE");
                    card(pal).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for (i, c) in r.counters.iter().enumerate() {
                            if i > 0 {
                                ui.separator();
                            }
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    ui.label(
                                        RichText::new(&c.label)
                                            .font(semibold(14.0))
                                            .color(pal.text),
                                    );
                                    ui.label(
                                        RichText::new(&c.source).size(12.0).color(pal.text_faint),
                                    );
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format_thousands(c.value))
                                            .font(semibold(18.0))
                                            .color(pal.text),
                                    );
                                });
                            });
                        }
                    });
                    ui.add_space(12.0);
                }

                // ---- Camera info -------------------------------------------
                section_title(ui, pal, "THÔNG TIN MÁY ẢNH & FILE");
                card(pal).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::Grid::new("info-grid")
                        .num_columns(2)
                        .spacing([24.0, 9.0])
                        .min_col_width(130.0)
                        .show(ui, |ui| {
                            let mut row = |k: &str, v: Option<String>| {
                                if let Some(v) = v.filter(|v| !v.is_empty()) {
                                    ui.label(RichText::new(k).color(pal.text_muted));
                                    ui.add(
                                        egui::Label::new(RichText::new(v).color(pal.text)).wrap(),
                                    );
                                    ui.end_row();
                                }
                            };
                            row("Hãng", r.brand.clone());
                            row("Model", r.model.clone());
                            row("Số serial thân máy", r.serial.clone());
                            row("Mã thân máy (nội bộ)", r.internal_id.clone());
                            row("Firmware", r.firmware.clone());
                            row("Ống kính", r.lens.clone());
                            row("Ngày chụp", r.captured.clone());
                            row("Chế độ màn trập", r.shutter_mode.clone());
                            row("Định dạng file", Some(r.format.clone()));
                            row("Đường dẫn", Some(r.path.to_string_lossy().into_owned()));
                            row(
                                "Nguồn dữ liệu",
                                r.primary.as_ref().map(|p| p.source.clone()),
                            );
                            row("Thời gian đọc", Some(format!("{:.1} ms", r.elapsed_ms)));
                        });
                });
                ui.add_space(12.0);

                // ---- Notes -------------------------------------------------
                let notes = all_notes(&r, &info);
                if !notes.is_empty() {
                    section_title(ui, pal, "LƯU Ý");
                    Frame::new()
                        .fill(pal.warn_soft)
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(16, 12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            for n in &notes {
                                ui.horizontal_top(|ui| {
                                    ui.label(RichText::new("•").color(pal.warn));
                                    ui.add(
                                        egui::Label::new(RichText::new(n).color(pal.text)).wrap(),
                                    );
                                });
                            }
                        });
                    ui.add_space(12.0);
                }

                // ---- Actions -----------------------------------------------
                ui.horizontal(|ui| {
                    if ui.button("🗐  Sao chép báo cáo").clicked() {
                        action_copy = true;
                    }
                    if ui.button("⟳  Kiểm tra lại").clicked() {
                        action_recheck = true;
                    }
                    if info.history_count > 0 && ui.button("📈  Xem lịch sử máy này").clicked()
                    {
                        action_history = true;
                    }
                });
                ui.add_space(16.0);
            });

        if action_copy {
            ctx.copy_text(report_text(&r, &info));
            self.show_toast(&ctx, "Đã sao chép báo cáo vào clipboard");
        }
        if action_recheck {
            self.recheck(&ctx, id);
        }
        if action_history {
            self.history_selected = info.camera_key.clone();
            self.tab = Tab::History;
        }
    }

    /// Right-hand side of the hero card: wear percentage, rated life, editor.
    pub(super) fn wear_panel(
        &mut self,
        ui: &mut egui::Ui,
        pal: Palette,
        r: &Report,
        info: &WearInfo,
    ) {
        let brand = r.brand.clone().unwrap_or_default();
        let model = r.model.clone().unwrap_or_default();
        ui.label(
            RichText::new("ĐỘ BỀN MÀN TRẬP")
                .font(semibold(12.0))
                .color(pal.text_muted),
        );
        ui.add_space(4.0);
        match (&info.rated, &info.wear) {
            (Some(rated), Some(w)) => {
                let color = wear_color(pal, w.fraction);
                ui.label(
                    RichText::new(format!("Đã dùng {}", percent(w.fraction)))
                        .font(bold(26.0))
                        .color(color),
                );
                ui.add_space(2.0);
                progress_bar(ui, pal, w.fraction, color);
                ui.add_space(4.0);
                let basis = if w.mechanical_basis {
                    " (màn trập cơ)"
                } else {
                    ""
                };
                ui.label(
                    RichText::new(format!(
                        "{} / {} lần{basis}",
                        format_thousands(w.value),
                        format_thousands(w.rated)
                    ))
                    .color(pal.text),
                );
                ui.add_space(6.0);
                let (status, fg, bg) = wear_status(pal, w.fraction);
                chip(ui, status, fg, bg);
                ui.add_space(6.0);
                rated_source_line(ui, pal, rated, w.rated);
            }
            (
                Some(RatedInfo {
                    rated: Rated::NoMechanicalShutter,
                    ..
                }),
                _,
            ) => {
                ui.label(
                    RichText::new("Không có màn trập cơ")
                        .font(semibold(20.0))
                        .color(pal.text),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Model này chỉ chụp bằng màn trập điện tử, nên không có hao mòn \
                             màn trập cơ để tính phần trăm.",
                        )
                        .color(pal.text_muted),
                    )
                    .wrap(),
                );
            }
            _ => {
                ui.label(
                    RichText::new("Chưa có độ bền công bố")
                        .font(semibold(20.0))
                        .color(pal.text),
                );
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Hãng chưa công bố hoặc phần mềm chưa có dữ liệu cho model này. \
                             Bạn có thể tự nhập độ bền (số lần) để xem phần trăm hao mòn.",
                        )
                        .color(pal.text_muted),
                    )
                    .wrap(),
                );
            }
        }
        ui.add_space(6.0);
        self.rated_editor(ui, pal, &brand, &model, info.rated.as_ref());
    }

    fn rated_editor(
        &mut self,
        ui: &mut egui::Ui,
        pal: Palette,
        brand: &str,
        model: &str,
        rated: Option<&RatedInfo>,
    ) {
        if matches!(rated.map(|x| x.rated), Some(Rated::NoMechanicalShutter)) {
            return;
        }
        let key = Self::rated_key(brand, model);
        let editing = self.rated_edit.as_ref().is_some_and(|(k, _)| *k == key);
        if editing {
            let mut save = None;
            let mut cancel = false;
            ui.horizontal(|ui| {
                if let Some((_, text)) = self.rated_edit.as_mut() {
                    let resp = ui.add(
                        egui::TextEdit::singleline(text)
                            .hint_text("vd. 200000")
                            .desired_width(120.0),
                    );
                    let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    if ui.button("Lưu").clicked() || enter {
                        let digits: String = text.chars().filter(|c| c.is_ascii_digit()).collect();
                        save = Some(digits.parse::<u64>().ok());
                    }
                }
                if ui.button("Hủy").clicked() {
                    cancel = true;
                }
            });
            if let Some(v) = save {
                self.set_override(key.clone(), v);
                self.rated_edit = None;
            } else if cancel {
                self.rated_edit = None;
            }
        } else {
            ui.horizontal(|ui| {
                let label = if rated.is_some() {
                    "✏ Sửa độ bền"
                } else {
                    "✏ Nhập độ bền…"
                };
                if ui
                    .add(egui::Button::new(RichText::new(label).size(12.5)).frame(false))
                    .clicked()
                {
                    let current = rated
                        .and_then(|x| match x.rated {
                            Rated::Cycles(n) => Some(n.to_string()),
                            _ => None,
                        })
                        .unwrap_or_default();
                    self.rated_edit = Some((key.clone(), current));
                }
                if rated.is_some_and(|x| x.user)
                    && ui
                        .add(
                            egui::Button::new(RichText::new("↺ Về mặc định").size(12.5))
                                .frame(false),
                        )
                        .clicked()
                {
                    self.set_override(key.clone(), None);
                }
            });
        }
        let _ = pal;
    }
}

fn rated_source_line(ui: &mut egui::Ui, pal: Palette, rated: &RatedInfo, cycles: u64) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(
            RichText::new(format!("Độ bền công bố: {} lần", format_thousands(cycles)))
                .size(12.5)
                .color(pal.text_muted),
        );
        if rated.user {
            ui.label(
                RichText::new("· do bạn nhập")
                    .size(12.5)
                    .color(pal.text_faint),
            );
        } else if !rated.source.is_empty() {
            ui.label(RichText::new("· nguồn:").size(12.5).color(pal.text_faint));
            ui.hyperlink_to(
                RichText::new(domain(&rated.source)).size(12.5),
                &rated.source,
            );
        }
    });
}

pub(super) fn wear_status(pal: Palette, f: f64) -> (&'static str, egui::Color32, egui::Color32) {
    if f < 0.5 {
        ("Tình trạng tốt", pal.ok, pal.ok_soft)
    } else if f < 0.8 {
        ("Đã qua nửa độ bền công bố", pal.warn, pal.warn_soft)
    } else if f < 1.0 {
        ("Gần đạt độ bền công bố", pal.orange, pal.warn_soft)
    } else {
        ("Đã vượt độ bền công bố", pal.err, pal.err_soft)
    }
}

pub(super) fn domain(url: &str) -> String {
    let s = url.split("://").nth(1).unwrap_or(url);
    let host = s.split('/').next().unwrap_or(s);
    host.trim_start_matches("www.").to_string()
}

pub(super) fn forecast_text(f: &Forecast) -> (String, String) {
    if f.per_day <= 0.0 {
        return ("—".into(), "Chưa thấy tăng giữa các lần kiểm tra".into());
    }
    let rate = if f.per_day >= 10.0 {
        format!("~{} lần/ngày", format_thousands(f.per_day.round() as u64))
    } else {
        format!("~{:.1} lần/ngày", f.per_day).replace('.', ",")
    };
    let sub = match (f.days_left, &f.eta) {
        (Some(d), _) if d <= 0.0 => "Đã đạt độ bền công bố".to_string(),
        (Some(d), Some(eta)) => {
            let years = d / 365.25;
            if years > 50.0 {
                "Còn rất lâu mới đạt độ bền công bố (> 50 năm)".to_string()
            } else if years >= 1.0 {
                format!("Đạt độ bền công bố khoảng {eta} (~{:.1} năm)", years).replace('.', ",")
            } else {
                format!(
                    "Đạt độ bền công bố khoảng {eta} (~{} ngày)",
                    d.round() as u64
                )
            }
        }
        (Some(_), None) => "Còn rất lâu mới đạt độ bền công bố".to_string(),
        _ => format!("Tính trên {} ngày dữ liệu", f.span_days.round() as u64),
    };
    (rate, sub)
}

fn stat_tiles(
    r: &Report,
    p: &checkshot::Counter,
    info: &WearInfo,
) -> Vec<(String, String, String)> {
    let mut tiles = Vec::new();
    if let Some(m) = r
        .counters
        .iter()
        .find(|c| c.kind == CounterKind::Mechanical && c.source != p.source)
    {
        tiles.push((
            "Màn trập cơ".into(),
            format_thousands(m.value),
            "Chỉ tính màn trập cơ".into(),
        ));
    }
    if let Some(w) = info.wear {
        tiles.push((
            "Còn lại (ước tính)".into(),
            format_thousands(w.remaining()),
            "So với độ bền công bố".into(),
        ));
    }
    match &info.forecast {
        Some(f) => {
            let (v, s) = forecast_text(f);
            tiles.push(("Mức sử dụng".into(), v, s));
        }
        None => tiles.push((
            "Dự báo".into(),
            "—".into(),
            "Cần ≥ 2 lần kiểm tra ở các ngày khác nhau".into(),
        )),
    }
    tiles.push((
        "Lịch sử".into(),
        format!("{} lần", info.history_count),
        "Đã lưu cho máy này".into(),
    ));
    let conf = match p.confidence {
        Confidence::High => "Cao",
        Confidence::Medium => "Trung bình",
        Confidence::Low => "Thấp",
    };
    tiles.push((
        "Độ tin cậy".into(),
        conf.into(),
        "Của giá trị đọc được".into(),
    ));
    tiles.truncate(4);
    tiles
}

fn all_notes(r: &Report, info: &WearInfo) -> Vec<String> {
    let mut notes = r.notes.clone();
    if let Some(w) = info.wear {
        if !w.mechanical_basis
            && r.counters.iter().any(|c| c.kind == CounterKind::Total)
            && r.shutter_mode.is_some()
        {
            notes.push(
                "Phần trăm hao mòn được tính trên tổng số lần chụp (có thể gồm cả chụp điện tử), \
                 nên mức hao mòn thực của màn trập cơ có thể thấp hơn."
                    .into(),
            );
        }
        notes.push(
            "Độ bền công bố là con số thử nghiệm trung bình của hãng, không phải giới hạn chắc \
             chắn: màn trập có thể hỏng sớm hơn hoặc bền hơn nhiều."
                .into(),
        );
    }
    notes
}

pub(super) fn report_text(r: &Report, info: &WearInfo) -> String {
    let mut s = r.summary_text();
    if let (Some(rated), Some(w)) = (&info.rated, &info.wear) {
        s += &format!(
            "Độ bền màn trập công bố: {} lần{}\n",
            format_thousands(w.rated),
            if rated.user {
                " (do người dùng nhập)".to_string()
            } else {
                format!(" ({})", rated.source)
            }
        );
        s += &format!(
            "Đã dùng: {} ({} / {}{})\n",
            percent(w.fraction),
            format_thousands(w.value),
            format_thousands(w.rated),
            if w.mechanical_basis {
                ", màn trập cơ"
            } else {
                ""
            }
        );
    }
    if let Some(f) = &info.forecast {
        let (rate, sub) = forecast_text(f);
        s += &format!("Mức sử dụng: {rate}. {sub}\n");
    }
    s
}

fn hero_missing(ui: &mut egui::Ui, pal: Palette, r: &Report) {
    let (fg, bg) = status_colors(pal, Some(r));
    let title = match r.status {
        Status::NotAvailable => "Không có số lần chụp trong file này",
        Status::Unsupported => "Định dạng file không được hỗ trợ",
        _ => "Không đọc được file",
    };
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
        ui.painter().circle_filled(rect.center(), 20.0, bg);
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            if r.status == Status::NotAvailable {
                "ℹ"
            } else {
                "!"
            },
            bold(20.0),
            fg,
        );
        ui.add_space(6.0);
        ui.vertical(|ui| {
            ui.label(RichText::new(title).font(semibold(17.0)).color(pal.text));
            ui.add_space(2.0);
            ui.add(egui::Label::new(RichText::new(&r.message).color(pal.text_muted)).wrap());
        });
    });
}
