//! Main window.

use super::theme::{self, Palette, bold, regular, semibold};
use checkshot::{
    Confidence, CounterKind, Report, SUPPORTED_EXTENSIONS, Status, analyze_path, format_thousands,
    is_supported_extension, to_csv,
};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Id, LayerId, Layout, Margin, Order,
    Pos2, Rect, RichText, Sense, Shape, Stroke, TextureHandle, ThemePreference, Vec2, pos2, vec2,
};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

const MAX_FOLDER_FILES: usize = 5000;

struct Item {
    id: u64,
    path: PathBuf,
    name: String,
    report: Option<Report>,
}

struct Toast {
    text: String,
    until: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ThemeChoice {
    System,
    Light,
    Dark,
}

impl ThemeChoice {
    fn key(self) -> &'static str {
        match self {
            ThemeChoice::System => "system",
            ThemeChoice::Light => "light",
            ThemeChoice::Dark => "dark",
        }
    }
    fn from_key(s: &str) -> Self {
        match s {
            "light" => ThemeChoice::Light,
            "dark" => ThemeChoice::Dark,
            _ => ThemeChoice::System,
        }
    }
    fn next(self) -> Self {
        match self {
            ThemeChoice::System => ThemeChoice::Light,
            ThemeChoice::Light => ThemeChoice::Dark,
            ThemeChoice::Dark => ThemeChoice::System,
        }
    }
    fn label(self) -> &'static str {
        match self {
            ThemeChoice::System => "◐  Theo hệ thống",
            ThemeChoice::Light => "☀  Sáng",
            ThemeChoice::Dark => "🌙  Tối",
        }
    }
    fn apply(self, ctx: &egui::Context) {
        ctx.set_theme(match self {
            ThemeChoice::System => ThemePreference::System,
            ThemeChoice::Light => ThemePreference::Light,
            ThemeChoice::Dark => ThemePreference::Dark,
        });
    }
}

pub struct CheckshotApp {
    items: Vec<Item>,
    selected: Option<u64>,
    next_id: u64,
    tx: Sender<(u64, Report)>,
    rx: Receiver<(u64, Report)>,
    theme: ThemeChoice,
    toast: Option<Toast>,
    icon: Option<TextureHandle>,
}

impl CheckshotApp {
    pub fn new(cc: &eframe::CreationContext<'_>, initial: Vec<PathBuf>) -> Self {
        theme::install_fonts(&cc.egui_ctx);
        theme::apply_style(&cc.egui_ctx);
        let theme = cc
            .storage
            .and_then(|s| s.get_string("theme"))
            .map(|s| ThemeChoice::from_key(&s))
            .unwrap_or(ThemeChoice::System);
        theme.apply(&cc.egui_ctx);

        let (tx, rx) = channel();
        let mut app = CheckshotApp {
            items: Vec::new(),
            selected: None,
            next_id: 1,
            tx,
            rx,
            theme,
            toast: None,
            icon: None,
        };
        if !initial.is_empty() {
            app.add_paths(&cc.egui_ctx, initial);
        }
        app
    }

    // ------------------------------------------------------------------
    // Data handling
    // ------------------------------------------------------------------

    fn add_paths(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        let mut files = Vec::new();
        for p in paths {
            if p.is_dir() {
                collect_dir(&p, &mut files);
            } else {
                files.push(p);
            }
        }
        if files.is_empty() {
            self.show_toast(ctx, "Không tìm thấy file ảnh RAW/JPEG nào.");
            return;
        }
        let mut jobs = Vec::new();
        for path in files {
            let id = if let Some(item) = self.items.iter_mut().find(|i| i.path == path) {
                item.report = None; // re-check an already listed file
                item.id
            } else {
                let id = self.next_id;
                self.next_id += 1;
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.to_string_lossy().into_owned());
                self.items.push(Item {
                    id,
                    path: path.clone(),
                    name,
                    report: None,
                });
                id
            };
            jobs.push((id, path));
        }
        self.selected = jobs.first().map(|j| j.0).or(self.selected);
        self.spawn(ctx, jobs);
    }

    fn spawn(&self, ctx: &egui::Context, jobs: Vec<(u64, PathBuf)>) {
        let tx = self.tx.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            for (id, path) in jobs {
                let report = analyze_path(&path);
                if tx.send((id, report)).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
    }

    fn poll(&mut self) {
        while let Ok((id, report)) = self.rx.try_recv() {
            if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
                item.report = Some(report);
            }
        }
    }

    fn recheck(&mut self, ctx: &egui::Context, id: u64) {
        if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
            item.report = None;
            let job = vec![(id, item.path.clone())];
            self.spawn(ctx, job);
        }
    }

    fn remove(&mut self, id: u64) {
        let idx = self.items.iter().position(|i| i.id == id);
        self.items.retain(|i| i.id != id);
        if self.selected == Some(id) {
            self.selected = idx
                .and_then(|i| self.items.get(i.min(self.items.len().saturating_sub(1))))
                .map(|i| i.id);
        }
    }

    fn open_dialog(&mut self, ctx: &egui::Context) {
        let picked = rfd::FileDialog::new()
            .set_title("Chọn file ảnh RAW / JPEG")
            .add_filter("Ảnh RAW / JPEG", SUPPORTED_EXTENSIONS)
            .add_filter("Tất cả file", &["*"])
            .pick_files();
        if let Some(files) = picked {
            self.add_paths(ctx, files);
        }
    }

    fn export_csv(&mut self, ctx: &egui::Context) {
        let reports: Vec<&Report> = self
            .items
            .iter()
            .filter_map(|i| i.report.as_ref())
            .collect();
        if reports.is_empty() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .set_title("Xuất kết quả ra CSV")
            .set_file_name("checkshot-ket-qua.csv")
            .add_filter("CSV (Excel)", &["csv"])
            .save_file()
        else {
            return;
        };
        // UTF-8 BOM so that Excel shows Vietnamese characters correctly.
        let mut data = vec![0xEF, 0xBB, 0xBF];
        data.extend_from_slice(to_csv(reports).as_bytes());
        match std::fs::write(&path, data) {
            Ok(()) => self.show_toast(ctx, &format!("Đã xuất CSV: {}", path.display())),
            Err(e) => self.show_toast(ctx, &format!("Không ghi được file CSV: {e}")),
        }
    }

    fn show_toast(&mut self, ctx: &egui::Context, text: &str) {
        let now = ctx.input(|i| i.time);
        self.toast = Some(Toast {
            text: text.to_string(),
            until: now + 3.0,
        });
        ctx.request_repaint();
    }

    fn handle_input(&mut self, ctx: &egui::Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        if !dropped.is_empty() {
            self.add_paths(ctx, dropped);
        }
        let (open, del, up, down) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::COMMAND, egui::Key::O),
                i.consume_key(egui::Modifiers::NONE, egui::Key::Delete),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
            )
        });
        if open {
            self.open_dialog(ctx);
        }
        if del && let Some(id) = self.selected {
            self.remove(id);
        }
        if (up || down)
            && let Some(pos) = self
                .selected
                .and_then(|s| self.items.iter().position(|i| i.id == s))
        {
            let new = if up {
                pos.saturating_sub(1)
            } else {
                (pos + 1).min(self.items.len() - 1)
            };
            self.selected = Some(self.items[new].id);
        }
    }

    fn icon_texture(&mut self, ctx: &egui::Context) -> TextureHandle {
        self.icon
            .get_or_insert_with(|| {
                let size = 128;
                let img = egui::ColorImage::from_rgba_unmultiplied(
                    [size, size],
                    &super::icon::rgba(size as u32),
                );
                ctx.load_texture("app-icon", img, egui::TextureOptions::LINEAR)
            })
            .clone()
    }

    // ------------------------------------------------------------------
    // Layout
    // ------------------------------------------------------------------

    fn top_bar(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let ctx = ui.ctx().clone();
        let icon = self.icon_texture(&ctx);
        egui::Panel::top("top-bar")
            .frame(
                Frame::new()
                    .fill(pal.surface)
                    .inner_margin(Margin::symmetric(16, 10))
                    .stroke(Stroke::new(1.0, pal.border)),
            )
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(egui::Image::new(&icon).fit_to_exact_size(vec2(30.0, 30.0)));
                    ui.add_space(4.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new("Checkshot").font(bold(17.0)).color(pal.text));
                        ui.label(
                            RichText::new("Kiểm tra số lần chụp (shutter count) của máy ảnh")
                                .size(12.0)
                                .color(pal.text_muted),
                        );
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(egui::Button::new(
                                RichText::new(self.theme.label()).size(13.0),
                            ))
                            .on_hover_text("Đổi giao diện sáng / tối")
                            .clicked()
                        {
                            self.theme = self.theme.next();
                            self.theme.apply(&ctx);
                        }
                        let has_results = self.items.iter().any(|i| i.report.is_some());
                        if ui
                            .add_enabled(has_results, egui::Button::new("⬇ Xuất CSV"))
                            .on_hover_text(
                                "Lưu kết quả của tất cả file ra file CSV (mở bằng Excel)",
                            )
                            .clicked()
                        {
                            self.export_csv(&ctx);
                        }
                        if primary_button(ui, pal, "🗁  Mở file…")
                            .on_hover_text("Ctrl+O")
                            .clicked()
                        {
                            self.open_dialog(&ctx);
                        }
                    });
                });
            });
    }

    fn status_bar(&self, ui: &mut egui::Ui, pal: Palette) {
        let total = self.items.len();
        let pending = self.items.iter().filter(|i| i.report.is_none()).count();
        let found = self
            .items
            .iter()
            .filter(|i| i.report.as_ref().is_some_and(|r| r.status == Status::Found))
            .count();
        egui::Panel::bottom("status-bar")
            .frame(
                Frame::new()
                    .fill(pal.surface)
                    .inner_margin(Margin::symmetric(16, 6))
                    .stroke(Stroke::new(1.0, pal.border)),
            )
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let text = if total == 0 {
                        "Sẵn sàng — kéo & thả file RAW/JPEG hoặc thư mục vào cửa sổ".to_string()
                    } else {
                        let mut t = format!("{total} file · {found} đọc được số lần chụp");
                        if pending > 0 {
                            t += &format!(" · đang đọc {pending}");
                        }
                        t
                    };
                    ui.label(RichText::new(text).size(12.0).color(pal.text_muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                                .size(12.0)
                                .color(pal.text_faint),
                        );
                    });
                });
            });
    }

    fn file_list(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let ctx = ui.ctx().clone();
        egui::Panel::left("file-list")
            .resizable(true)
            .default_size(310.0)
            .size_range(250.0..=460.0)
            .frame(
                Frame::new()
                    .fill(pal.surface)
                    .inner_margin(Margin {
                        left: 10,
                        right: 10,
                        top: 12,
                        bottom: 10,
                    })
                    .stroke(Stroke::new(1.0, pal.border)),
            )
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("DANH SÁCH FILE  ·  {}", self.items.len()))
                            .font(semibold(11.5))
                            .color(pal.text_muted),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Xóa hết").size(12.0)).frame(false),
                            )
                            .on_hover_text("Xóa toàn bộ danh sách")
                            .clicked()
                        {
                            self.items.clear();
                            self.selected = None;
                        }
                    });
                });
                ui.add_space(6.0);

                let mut clicked = None;
                let mut remove = None;
                let mut recheck = None;
                let mut copy = None;
                let bottom_h = 44.0;
                egui::ScrollArea::vertical()
                    .max_height(ui.available_height() - bottom_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for item in &self.items {
                            let resp = list_row(ui, pal, item, self.selected == Some(item.id));
                            if resp.clicked() {
                                clicked = Some(item.id);
                            }
                            resp.context_menu(|ui| {
                                if ui.button("🗐  Sao chép kết quả").clicked() {
                                    copy = item.report.as_ref().map(|r| r.summary_text());
                                    ui.close();
                                }
                                if ui.button("⟳  Kiểm tra lại").clicked() {
                                    recheck = Some(item.id);
                                    ui.close();
                                }
                                if ui.button("🗑  Xóa khỏi danh sách").clicked() {
                                    remove = Some(item.id);
                                    ui.close();
                                }
                            });
                        }
                    });
                if let Some(id) = clicked {
                    self.selected = Some(id);
                }
                if let Some(id) = remove {
                    self.remove(id);
                }
                if let Some(id) = recheck {
                    self.recheck(&ctx, id);
                }
                if let Some(text) = copy {
                    ctx.copy_text(text);
                    self.show_toast(&ctx, "Đã sao chép kết quả vào clipboard");
                }
                ui.add_space(6.0);
                let w = ui.available_width();
                if ui
                    .add(egui::Button::new("+  Thêm file").min_size(vec2(w, 32.0)))
                    .clicked()
                {
                    self.open_dialog(&ctx);
                }
            });
    }

    fn detail(&mut self, ui: &mut egui::Ui, pal: Palette) {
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
        let Some(r) = &item.report else {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.35);
                ui.add(egui::Spinner::new().size(28.0));
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Đang đọc {}…", item.name)).color(pal.text_muted));
            });
            return;
        };
        let mut action_copy = false;
        let mut action_recheck = false;

        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                // Keep clear of the scroll bar and limit line length on wide windows.
                ui.set_max_width((ui.available_width() - 16.0).min(860.0));
                // ---- Header ------------------------------------------------
                ui.horizontal(|ui| {
                    let title = r.camera_name().unwrap_or_else(|| r.file_name.clone());
                    ui.label(RichText::new(title).font(bold(24.0)).color(pal.text));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        status_chip(ui, pal, r);
                    });
                });
                let mut sub = vec![r.file_name.clone(), r.format.clone()];
                if r.file_size > 0 {
                    sub.push(human_size(r.file_size));
                }
                ui.label(RichText::new(sub.join("  ·  ")).color(pal.text_muted));
                ui.add_space(14.0);

                // ---- Hero --------------------------------------------------
                card(pal).inner_margin(Margin::same(22)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    match &r.primary {
                        Some(p) => hero_found(ui, pal, r, p),
                        None => hero_missing(ui, pal, r),
                    }
                });
                ui.add_space(12.0);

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
                if !r.notes.is_empty() {
                    section_title(ui, pal, "LƯU Ý");
                    Frame::new()
                        .fill(pal.warn_soft)
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(16, 12))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            for n in &r.notes {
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
                    if ui.button("🗐  Sao chép kết quả").clicked() {
                        action_copy = true;
                    }
                    if ui.button("⟳  Kiểm tra lại").clicked() {
                        action_recheck = true;
                    }
                });
                ui.add_space(16.0);
            });

        if action_copy {
            let text = r.summary_text();
            ctx.copy_text(text);
            self.show_toast(&ctx, "Đã sao chép kết quả vào clipboard");
        }
        if action_recheck {
            self.recheck(&ctx, id);
        }
    }

    fn empty_state(&mut self, ui: &mut egui::Ui, pal: Palette) {
        let ctx = ui.ctx().clone();
        let icon = self.icon_texture(&ctx);
        let avail = ui.available_rect_before_wrap();
        let size = vec2(
            avail.width().min(600.0) - 32.0,
            360.0f32.min(avail.height() - 32.0),
        );
        let zone = Rect::from_center_size(avail.center() - vec2(0.0, 10.0), size);
        let resp = ui.interact(zone, Id::unique("drop-zone"), Sense::click());
        let hovered = resp.hovered();
        let painter = ui.painter();
        painter.rect_filled(
            zone,
            CornerRadius::same(18),
            if hovered {
                pal.accent_soft
            } else {
                pal.surface
            },
        );
        dashed_round_rect(
            painter,
            zone,
            18.0,
            Stroke::new(1.5, if hovered { pal.accent } else { pal.text_faint }),
        );

        let mut y = zone.top() + 40.0;
        let icon_size = 76.0;
        painter.image(
            icon.id(),
            Rect::from_center_size(
                pos2(zone.center().x, y + icon_size / 2.0),
                Vec2::splat(icon_size),
            ),
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        y += icon_size + 22.0;
        painter.text(
            pos2(zone.center().x, y),
            Align2::CENTER_TOP,
            "Kéo & thả file ảnh vào đây",
            semibold(21.0),
            pal.text,
        );
        y += 34.0;
        painter.text(
            pos2(zone.center().x, y),
            Align2::CENTER_TOP,
            "File RAW hoặc JPEG gốc từ thẻ nhớ · có thể thả nhiều file hoặc cả thư mục",
            regular(13.5),
            pal.text_muted,
        );
        y += 34.0;
        // "Chọn file" pseudo-button (the whole zone is clickable).
        let btn = Rect::from_center_size(pos2(zone.center().x, y + 18.0), vec2(150.0, 36.0));
        painter.rect_filled(btn, CornerRadius::same(9), pal.accent);
        painter.text(
            btn.center(),
            Align2::CENTER_CENTER,
            "Chọn file…",
            semibold(14.0),
            pal.on_accent,
        );
        y += 60.0;
        painter.text(
            pos2(zone.center().x, y),
            Align2::CENTER_TOP,
            "CR2 · CR3 · NEF · NRW · ARW · PEF · DNG · RAF · ORF · RW2 · JPG",
            regular(12.0),
            pal.text_faint,
        );

        if resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            self.open_dialog(&ctx);
        }

        // Supported brands under the zone.
        let below = zone.bottom() + 16.0;
        if below + 40.0 < avail.bottom() {
            painter.text(
                pos2(zone.center().x, below),
                Align2::CENTER_TOP,
                "Đọc được số shutter: Nikon · Sony · Canon* · Pentax · Ricoh GR · Fujifilm",
                regular(12.5),
                pal.text_muted,
            );
            painter.text(
                pos2(zone.center().x, below + 20.0),
                Align2::CENTER_TOP,
                "* Canon chỉ ghi số shutter vào file ở một số model: R5, R6, R6 II, R7, R8, R10, R50, R100, R3, RP, 1D/1Ds…",
                regular(11.5),
                pal.text_faint,
            );
        }
    }

    fn drop_overlay(&self, ctx: &egui::Context, pal: Palette) {
        let hovering = ctx.input(|i| !i.raw.hovered_files.is_empty());
        if !hovering {
            return;
        }
        let rect = ctx.content_rect();
        let painter =
            ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("drop-overlay")));
        let bg = pal.bg;
        painter.rect_filled(
            rect,
            0.0,
            Color32::from_rgba_unmultiplied(bg.r(), bg.g(), bg.b(), 225),
        );
        let inner = rect.shrink(18.0);
        painter.rect_filled(inner, CornerRadius::same(20), pal.accent_soft);
        dashed_round_rect(&painter, inner, 20.0, Stroke::new(2.0, pal.accent));
        painter.text(
            inner.center() - vec2(0.0, 14.0),
            Align2::CENTER_CENTER,
            "Thả file để kiểm tra",
            bold(26.0),
            pal.accent,
        );
        painter.text(
            inner.center() + vec2(0.0, 22.0),
            Align2::CENTER_CENTER,
            "Hỗ trợ nhiều file và thư mục",
            regular(14.0),
            pal.text_muted,
        );
    }

    fn toast_ui(&mut self, ctx: &egui::Context, pal: Palette) {
        let now = ctx.input(|i| i.time);
        let Some(t) = &self.toast else { return };
        if now > t.until {
            self.toast = None;
            return;
        }
        let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("toast")));
        let galley = painter.layout_no_wrap(t.text.clone(), regular(13.5), pal.surface);
        let size = galley.size() + vec2(32.0, 18.0);
        let screen = ctx.content_rect();
        let rect = Rect::from_center_size(pos2(screen.center().x, screen.bottom() - 60.0), size);
        painter.rect_filled(rect, CornerRadius::same(10), pal.text);
        painter.galley(rect.center() - galley.size() / 2.0, galley, pal.surface);
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}

impl eframe::App for CheckshotApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll();
        self.handle_input(&ctx);
        let pal = Palette::of(&ctx);

        self.top_bar(ui, pal);
        self.status_bar(ui, pal);
        if self.items.is_empty() {
            egui::CentralPanel::default()
                .frame(Frame::new().fill(pal.bg))
                .show(ui, |ui| self.empty_state(ui, pal));
        } else {
            self.file_list(ui, pal);
            egui::CentralPanel::default()
                .frame(
                    Frame::new()
                        .fill(pal.bg)
                        .inner_margin(Margin::symmetric(28, 22)),
                )
                .show(ui, |ui| self.detail(ui, pal));
        }
        self.drop_overlay(&ctx, pal);
        self.toast_ui(&ctx, pal);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("theme", self.theme.key().to_string());
    }
}

// ----------------------------------------------------------------------
// Widgets
// ----------------------------------------------------------------------

fn card(pal: Palette) -> Frame {
    Frame::new()
        .fill(pal.surface)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(18, 14))
}

fn section_title(ui: &mut egui::Ui, pal: Palette, text: &str) {
    ui.label(
        RichText::new(text)
            .font(semibold(11.5))
            .color(pal.text_muted),
    );
    ui.add_space(2.0);
}

fn primary_button(ui: &mut egui::Ui, pal: Palette, text: &str) -> egui::Response {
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

fn status_colors(pal: Palette, r: Option<&Report>) -> (Color32, Color32) {
    match r.map(|r| r.status) {
        Some(Status::Found) => (pal.ok, pal.ok_soft),
        Some(Status::NotAvailable) => (pal.warn, pal.warn_soft),
        Some(Status::Unsupported | Status::Error) => (pal.err, pal.err_soft),
        None => (pal.text_muted, pal.surface_alt),
    }
}

fn chip(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    Frame::new()
        .fill(bg)
        .corner_radius(CornerRadius::same(255))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.label(RichText::new(text).font(semibold(12.0)).color(fg));
        });
}

fn status_chip(ui: &mut egui::Ui, pal: Palette, r: &Report) {
    let (fg, bg) = status_colors(pal, Some(r));
    let icon = match r.status {
        Status::Found => "✔",
        Status::NotAvailable => "ℹ",
        _ => "✖",
    };
    chip(ui, &format!("{icon}  {}", r.status_label()), fg, bg);
}

fn hero_found(ui: &mut egui::Ui, pal: Palette, r: &Report, p: &checkshot::Counter) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let caption = match p.kind {
                CounterKind::Mechanical => "SỐ LẦN CHỤP (MÀN TRẬP CƠ)",
                CounterKind::ImageCount => "SỐ ẢNH ĐÃ CHỤP",
                _ => "SỐ LẦN CHỤP",
            };
            ui.label(
                RichText::new(caption)
                    .font(semibold(12.0))
                    .color(pal.text_muted),
            );
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format_thousands(p.value))
                        .font(bold(56.0))
                        .color(pal.accent),
                );
                ui.add_space(4.0);
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("lần")
                            .font(semibold(18.0))
                            .color(pal.text_muted),
                    );
                });
            });
            ui.label(RichText::new(&p.label).color(pal.text));
            ui.add_space(6.0);
            let (text, fg, bg) = match p.confidence {
                Confidence::High => ("Độ tin cậy: Cao", pal.ok, pal.ok_soft),
                Confidence::Medium => ("Độ tin cậy: Trung bình", pal.warn, pal.warn_soft),
                Confidence::Low => ("Độ tin cậy: Thấp – chỉ tham khảo", pal.err, pal.err_soft),
            };
            chip(ui, text, fg, bg);
        });
        // Secondary stats on the right (e.g. mechanical shutter count).
        let others: Vec<_> = r
            .counters
            .iter()
            .filter(|c| c.source != p.source && c.kind != CounterKind::Secondary)
            .collect();
        if !others.is_empty() {
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.vertical(|ui| {
                    for c in others.iter().take(2) {
                        Frame::new()
                            .fill(pal.surface_alt)
                            .corner_radius(CornerRadius::same(10))
                            .inner_margin(Margin::symmetric(14, 10))
                            .show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(RichText::new(&c.label).size(12.0).color(pal.text_muted));
                                ui.label(
                                    RichText::new(format_thousands(c.value))
                                        .font(bold(24.0))
                                        .color(pal.text),
                                );
                            });
                        ui.add_space(6.0);
                    }
                });
            });
        }
    });
}

fn hero_missing(ui: &mut egui::Ui, pal: Palette, r: &Report) {
    let (fg, _) = status_colors(pal, Some(r));
    let title = match r.status {
        Status::NotAvailable => "Không có số lần chụp trong file này",
        Status::Unsupported => "Định dạng file không được hỗ trợ",
        _ => "Không đọc được file",
    };
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::hover());
        ui.painter()
            .circle_filled(rect.center(), 20.0, status_colors(pal, Some(r)).1);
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

fn list_row(ui: &mut egui::Ui, pal: Palette, item: &Item, selected: bool) -> egui::Response {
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

    // Right side: value / spinner / status.
    let right_w = 92.0;
    let value_pos = pos2(rect.right() - 12.0, rect.center().y);
    match &item.report {
        None => {
            let spin = Rect::from_center_size(
                pos2(rect.right() - 22.0, rect.center().y),
                Vec2::splat(16.0),
            );
            ui.put(spin, egui::Spinner::new().size(16.0));
        }
        Some(r) => match r.shutter_count() {
            Some(v) => {
                painter.text(
                    value_pos,
                    Align2::RIGHT_CENTER,
                    format_thousands(v),
                    semibold(16.0),
                    pal.text,
                );
            }
            None => {
                let (fg, _) = status_colors(pal, Some(r));
                let t = if r.status == Status::NotAvailable {
                    "Không có"
                } else {
                    "Lỗi"
                };
                painter.text(value_pos, Align2::RIGHT_CENTER, t, regular(12.5), fg);
            }
        },
    }

    // Left side: status dot, file name and camera.
    let (dot, _) = status_colors(pal, item.report.as_ref());
    painter.circle_filled(pos2(rect.left() + 16.0, rect.top() + 19.0), 4.0, dot);
    let text_left = rect.left() + 28.0;
    let max_w = (rect.width() - 28.0 - right_w).max(40.0);
    let name = truncated(&painter, &item.name, semibold(13.5), pal.text, max_w);
    painter.galley(pos2(text_left, rect.top() + 9.0), name, pal.text);
    let sub = match &item.report {
        None => "Đang đọc…".to_string(),
        Some(r) => r.camera_name().unwrap_or_else(|| r.format.clone()),
    };
    let sub = truncated(&painter, &sub, regular(12.0), pal.text_muted, max_w);
    painter.galley(pos2(text_left, rect.top() + 29.0), sub, pal.text_muted);
    resp.on_hover_text(item.path.to_string_lossy())
}

fn truncated(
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

fn dashed_round_rect(painter: &egui::Painter, rect: Rect, radius: f32, stroke: Stroke) {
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

fn human_size(bytes: u64) -> String {
    let b = bytes as f64;
    if b >= 1024.0 * 1024.0 * 1024.0 {
        format!("{:.2} GB", b / 1024.0 / 1024.0 / 1024.0)
    } else if b >= 1024.0 * 1024.0 {
        format!("{:.1} MB", b / 1024.0 / 1024.0)
    } else if b >= 1024.0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

fn collect_dir(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if out.len() >= MAX_FOLDER_FILES {
            return;
        }
        if p.is_dir() {
            collect_dir(&p, out);
        } else if is_supported_extension(&p) {
            out.push(p);
        }
    }
}
