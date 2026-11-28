//! "Lịch sử máy ảnh" tab: readings saved per camera body, chart and forecast.

use super::app::{CheckshotApp, side_frame};
use super::check_view::{domain, forecast_text, wear_status};
use super::theme::{Palette, bold, regular, semibold};
use super::widgets::{
    card, chip, history_chart, list_row, percent, progress_bar, section_title, stat_tile,
    wear_color, wear_gauge,
};
use checkshot::engine::history;
use checkshot::engine::shutter_life::Rated;
use checkshot::format_thousands;
use eframe::egui::{self, Align, Frame, Layout, Margin, RichText};

impl CheckshotApp {
    pub(super) fn history_tab(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let ctx = ui.ctx().clone();
        let cameras = self.history.cameras();
        if cameras.is_empty() {
            egui::CentralPanel::default()
                .frame(Frame::new().fill(pal.bg))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(ui.available_height() * 0.28);
                        ui.label(
                            RichText::new("📈")
                                .font(regular(40.0))
                                .color(pal.text_faint),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            RichText::new("Chưa có lịch sử")
                                .font(semibold(20.0))
                                .color(pal.text),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Mỗi lần đọc được số shutter, kết quả được lưu theo từng thân máy \
                             (số serial).\nKiểm tra ảnh của cùng một máy ở nhiều thời điểm để xem \
                             biểu đồ và dự báo độ bền.",
                            )
                            .color(pal.text_muted),
                        );
                    });
                });
            return;
        }
        if self
            .history_selected
            .as_ref()
            .is_none_or(|k| !cameras.iter().any(|c| &c.key == k))
        {
            self.history_selected = Some(cameras[0].key.clone());
        }
        let selected = self.history_selected.clone().unwrap_or_default();

        // ---- Camera list -------------------------------------------------
        egui::Panel::left("history-list")
            .resizable(true)
            .default_size(300.0)
            .size_range(240.0..=440.0)
            .frame(side_frame(pal))
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("MÁY ẢNH ĐÃ LƯU  ·  {}", cameras.len()))
                            .font(semibold(11.5))
                            .color(pal.text_muted),
                    );
                });
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for c in &cameras {
                            let rated = self.rated_for(&c.brand, &c.model);
                            let dot = match rated.map(|r| r.rated) {
                                Some(Rated::Cycles(n)) => {
                                    wear_color(pal, c.latest.wear_value() as f64 / n as f64)
                                }
                                _ => pal.text_faint,
                            };
                            let title = camera_title(&c.brand, &c.model);
                            let sub = match serial_label(&c.serial) {
                                Some(sn) => format!("{sn} · {} lần", c.readings),
                                None => format!("{} lần kiểm tra", c.readings),
                            };
                            let value = format_thousands(c.latest.count);
                            let resp = list_row(
                                ui,
                                pal,
                                c.key == selected,
                                dot,
                                &title,
                                &sub,
                                Some((value.as_str(), pal.text)),
                                false,
                            );
                            if resp.clicked() {
                                self.history_selected = Some(c.key.clone());
                                self.confirm_delete = None;
                            }
                        }
                    });
            });

        // ---- Selected camera ---------------------------------------------
        let Some(cam) = cameras.iter().find(|c| c.key == selected).cloned() else {
            return;
        };
        let series: Vec<history::Reading> =
            self.history.series(&cam.key).into_iter().cloned().collect();
        let refs: Vec<&history::Reading> = series.iter().collect();
        let rated = self.rated_for(&cam.brand, &cam.model);
        let cycles = match rated.as_ref().map(|r| r.rated) {
            Some(Rated::Cycles(n)) => Some(n),
            _ => None,
        };
        let forecast = history::forecast(&refs, cycles);
        let latest = cam.latest.clone();
        let fraction = cycles.map(|n| latest.wear_value() as f64 / n as f64);
        let mut export = false;
        let mut delete = false;

        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(pal.bg)
                    .inner_margin(Margin::symmetric(28, 22)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_max_width((ui.available_width() - 16.0).min(880.0));
                        // Header.
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(camera_title(&cam.brand, &cam.model))
                                    .font(bold(24.0))
                                    .color(pal.text),
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let del_label = if self.confirm_delete.as_deref() == Some(&cam.key)
                                {
                                    RichText::new("Bấm lần nữa để xóa").color(pal.err)
                                } else {
                                    RichText::new("🗑  Xóa khỏi lịch sử")
                                };
                                if ui.button(del_label).clicked() {
                                    delete = true;
                                }
                                if ui.button("⬇  Xuất CSV máy này").clicked() {
                                    export = true;
                                }
                            });
                        });
                        let mut sub = Vec::new();
                        if let Some(sn) = serial_label(&cam.serial) {
                            sub.push(sn);
                        }
                        sub.push(format!("{} lần kiểm tra", cam.readings));
                        if !latest.captured.is_empty() {
                            sub.push(format!("Ảnh mới nhất: {}", pretty(&latest.captured)));
                        }
                        ui.label(RichText::new(sub.join("  ·  ")).color(pal.text_muted));
                        ui.add_space(14.0);

                        // Hero: gauge + wear summary.
                        card(pal).inner_margin(Margin::same(22)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.horizontal_top(|ui| {
                                wear_gauge(
                                    ui,
                                    pal,
                                    180.0,
                                    fraction,
                                    &format_thousands(latest.count),
                                    "lần chụp",
                                );
                                ui.add_space(22.0);
                                ui.vertical(|ui| {
                                ui.label(
                                    RichText::new("ĐỘ BỀN MÀN TRẬP")
                                        .font(semibold(12.0))
                                        .color(pal.text_muted),
                                );
                                ui.add_space(4.0);
                                match (cycles, fraction) {
                                    (Some(n), Some(f)) => {
                                        let color = wear_color(pal, f);
                                        ui.label(
                                            RichText::new(format!("Đã dùng {}", percent(f)))
                                                .font(bold(26.0))
                                                .color(color),
                                        );
                                        progress_bar(ui, pal, f, color);
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(format!(
                                                "{} / {} lần{}",
                                                format_thousands(latest.wear_value()),
                                                format_thousands(n),
                                                if latest.mechanical.is_some() {
                                                    " (màn trập cơ)"
                                                } else {
                                                    ""
                                                }
                                            ))
                                            .color(pal.text),
                                        );
                                        ui.add_space(6.0);
                                        let (s, fg, bg) = wear_status(pal, f);
                                        chip(ui, s, fg, bg);
                                        if let Some(r) = &rated {
                                            ui.add_space(4.0);
                                            let src = if r.user {
                                                "Độ bền do bạn nhập".to_string()
                                            } else {
                                                format!("Nguồn: {}", domain(&r.source))
                                            };
                                            ui.label(
                                                RichText::new(src).size(12.0).color(pal.text_faint),
                                            );
                                        }
                                    }
                                    _ => {
                                        let msg = if matches!(
                                            rated.as_ref().map(|r| r.rated),
                                            Some(Rated::NoMechanicalShutter)
                                        ) {
                                            "Model này không có màn trập cơ."
                                        } else {
                                            "Chưa có độ bền công bố cho model này. Nhập độ bền ở \
                                             tab Kiểm tra để xem phần trăm hao mòn."
                                        };
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(msg).color(pal.text_muted),
                                            )
                                            .wrap(),
                                        );
                                    }
                                }
                            });
                            });
                        });
                        ui.add_space(12.0);

                        // Tiles.
                        let mut tiles: Vec<(String, String, String)> = Vec::new();
                        match &forecast {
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
                        if let Some(first) = series.first() {
                            let shot = latest.count.saturating_sub(first.count);
                            tiles.push((
                                "Đã chụp từ lần đầu".into(),
                                format_thousands(shot),
                                if first.captured.is_empty() {
                                    String::new()
                                } else {
                                    format!("Từ {}", pretty_date(&first.captured))
                                },
                            ));
                        }
                        if let Some(n) = cycles {
                            tiles.push((
                                "Còn lại (ước tính)".into(),
                                format_thousands(n.saturating_sub(latest.wear_value())),
                                "So với độ bền công bố".into(),
                            ));
                        }
                        let gap = 10.0;
                        let k = tiles.len() as f32;
                        let w = ((ui.available_width() - gap * (k - 1.0)) / k).floor() - 1.0;
                        ui.horizontal_top(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for (l, v, s) in &tiles {
                                stat_tile(ui, pal, w, l, v, s);
                            }
                        });
                        ui.add_space(12.0);

                        // Chart.
                        section_title(ui, pal, "BIỂU ĐỒ SỐ LẦN CHỤP THEO THỜI GIAN");
                        card(pal).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            if refs.len() >= 2 {
                                history_chart(ui, pal, &refs, forecast.as_ref());
                                ui.label(
                                RichText::new(
                                    "Trục ngang: ngày chụp của ảnh · đường nét đứt: xu hướng dự \
                                     kiến theo mức sử dụng trước đây",
                                )
                                .size(11.5)
                                .color(pal.text_faint),
                            );
                            } else {
                                ui.add_space(8.0);
                                ui.label(
                                RichText::new(
                                    "Cần ít nhất 2 lần kiểm tra để vẽ biểu đồ. Hãy kiểm tra thêm \
                                     ảnh của máy này ở thời điểm khác.",
                                )
                                .color(pal.text_muted),
                            );
                                ui.add_space(8.0);
                            }
                        });
                        ui.add_space(12.0);

                        // Readings table (newest first).
                        section_title(ui, pal, "CÁC LẦN KIỂM TRA");
                        card(pal).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            egui::Grid::new("history-grid")
                                .num_columns(4)
                                .spacing([24.0, 8.0])
                                .striped(false)
                                .show(ui, |ui| {
                                    for h in ["Ngày chụp", "Số lần chụp", "Màn trập cơ", "File"]
                                    {
                                        ui.label(
                                            RichText::new(h)
                                                .font(semibold(12.5))
                                                .color(pal.text_muted),
                                        );
                                    }
                                    ui.end_row();
                                    for r in series.iter().rev() {
                                        ui.label(
                                            RichText::new(if r.captured.is_empty() {
                                                "—".to_string()
                                            } else {
                                                pretty(&r.captured)
                                            })
                                            .color(pal.text),
                                        );
                                        ui.label(
                                            RichText::new(format_thousands(r.count))
                                                .font(semibold(14.0))
                                                .color(pal.text),
                                        );
                                        ui.label(
                                            RichText::new(
                                                r.mechanical
                                                    .map(format_thousands)
                                                    .unwrap_or("—".into()),
                                            )
                                            .color(pal.text),
                                        );
                                        ui.label(RichText::new(&r.file).color(pal.text_muted));
                                        ui.end_row();
                                    }
                                });
                        });
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new(format!(
                                "Lịch sử được lưu tại: {}",
                                self.history_location()
                            ))
                            .size(11.5)
                            .color(pal.text_faint),
                        );
                        ui.add_space(16.0);
                    });
            });

        if export {
            let csv = self.history.export_csv(Some(&cam.key));
            let name = format!(
                "checkshot-{}.csv",
                sanitize(&camera_title(&cam.brand, &cam.model))
            );
            self.save_csv(&ctx, &name, csv);
        }
        if delete {
            if self.confirm_delete.as_deref() == Some(&cam.key) {
                self.history.remove_camera(&cam.key);
                self.save_history();
                self.confirm_delete = None;
                self.history_selected = None;
                self.show_toast(&ctx, "Đã xóa máy ảnh khỏi lịch sử");
            } else {
                self.confirm_delete = Some(cam.key.clone());
            }
        }
    }
}

/// "Serial 123" or "Mã nội bộ abcd" (for bodies identified by an internal id).
fn serial_label(serial: &str) -> Option<String> {
    if serial.is_empty() {
        None
    } else if let Some(id) = serial.strip_prefix('#') {
        Some(format!("Mã nội bộ {id}"))
    } else {
        Some(format!("Serial {serial}"))
    }
}

fn camera_title(brand: &str, model: &str) -> String {
    if brand.is_empty() || model.to_lowercase().starts_with(&brand.to_lowercase()) {
        model.to_string()
    } else {
        format!("{brand} {model}")
    }
}

/// "2024-05-20 14:30:45" -> "20/05/2024 14:30"
fn pretty(s: &str) -> String {
    if s.len() >= 16 {
        format!("{}/{}/{} {}", &s[8..10], &s[5..7], &s[0..4], &s[11..16])
    } else {
        s.to_string()
    }
}

fn pretty_date(s: &str) -> String {
    if s.len() >= 10 {
        format!("{}/{}/{}", &s[8..10], &s[5..7], &s[0..4])
    } else {
        s.to_string()
    }
}

fn sanitize(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}
