//! Main window: state, data handling and top-level layout.

use super::theme::{self, Palette, bold, regular, semibold};
use super::widgets::{self, dashed_round_rect, list_row, primary_button, status_colors};
use checkshot::engine::history::History;
use checkshot::engine::shutter_life::{self, Rated};
use checkshot::{
    Report, SUPPORTED_EXTENSIONS, Status, analyze_path, format_thousands, is_supported_extension,
    to_csv,
};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Id, LayerId, Layout, Margin, Order, Rect,
    RichText, Sense, Stroke, TextureHandle, ThemePreference, Vec2, pos2, vec2,
};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

const MAX_FOLDER_FILES: usize = 5000;

pub(super) struct Item {
    pub id: u64,
    pub path: PathBuf,
    pub name: String,
    pub report: Option<Report>,
}

struct Toast {
    text: String,
    until: f64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    Check,
    History,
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

/// Rated shutter life resolved for one camera model.
pub(super) struct RatedInfo {
    pub rated: Rated,
    /// Source URL (empty for user-entered values).
    pub source: String,
    pub user: bool,
}

pub struct CheckshotApp {
    pub(super) items: Vec<Item>,
    pub(super) selected: Option<u64>,
    next_id: u64,
    tx: Sender<(u64, Report)>,
    rx: Receiver<(u64, Report)>,
    theme: ThemeChoice,
    toast: Option<Toast>,
    icon: Option<TextureHandle>,
    pub(super) tab: Tab,
    pub(super) history: History,
    history_path: Option<PathBuf>,
    pub(super) history_selected: Option<String>,
    pub(super) confirm_delete: Option<String>,
    /// User-entered rated shutter life, keyed by `rated_key()`.
    pub(super) rated_overrides: BTreeMap<String, u64>,
    /// Rated-life editor: (key, text being typed).
    pub(super) rated_edit: Option<(String, String)>,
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
        let rated_overrides = cc
            .storage
            .and_then(|s| s.get_string("rated_overrides"))
            .map(|s| parse_overrides(&s))
            .unwrap_or_default();

        let history_path = eframe::storage_dir("checkshot").map(|d| d.join("history.csv"));
        let history = history_path
            .as_deref()
            .map(History::load)
            .unwrap_or_default();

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
            tab: Tab::Check,
            history,
            history_path,
            history_selected: None,
            confirm_delete: None,
            rated_overrides,
            rated_edit: None,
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
        self.tab = Tab::Check;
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
        let mut changed = false;
        while let Ok((id, report)) = self.rx.try_recv() {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            changed |= self.history.record(&report, now);
            if let Some(item) = self.items.iter_mut().find(|i| i.id == id) {
                item.report = Some(report);
            }
        }
        if changed {
            self.save_history();
        }
    }

    pub(super) fn save_history(&self) {
        if let Some(p) = &self.history_path {
            let _ = self.history.save(p);
        }
    }

    pub(super) fn history_location(&self) -> String {
        self.history_path
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(không xác định)".into())
    }

    pub(super) fn recheck(&mut self, ctx: &egui::Context, id: u64) {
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

    /// Save text as a UTF-8 CSV with BOM (so Excel shows Vietnamese correctly).
    pub(super) fn save_csv(&mut self, ctx: &egui::Context, default_name: &str, csv: String) {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Lưu file CSV")
            .set_file_name(default_name)
            .add_filter("CSV (Excel)", &["csv"])
            .save_file()
        else {
            return;
        };
        let mut data = vec![0xEF, 0xBB, 0xBF];
        data.extend_from_slice(csv.as_bytes());
        match std::fs::write(&path, data) {
            Ok(()) => self.show_toast(ctx, &format!("Đã lưu: {}", path.display())),
            Err(e) => self.show_toast(ctx, &format!("Không ghi được file: {e}")),
        }
    }

    fn export_csv(&mut self, ctx: &egui::Context) {
        match self.tab {
            Tab::Check => {
                let reports: Vec<&Report> = self
                    .items
                    .iter()
                    .filter_map(|i| i.report.as_ref())
                    .collect();
                if reports.is_empty() {
                    return;
                }
                let csv = to_csv(reports);
                self.save_csv(ctx, "checkshot-ket-qua.csv", csv);
            }
            Tab::History => {
                let csv = self.history.export_csv(None);
                self.save_csv(ctx, "checkshot-lich-su.csv", csv);
            }
        }
    }

    pub(super) fn show_toast(&mut self, ctx: &egui::Context, text: &str) {
        let now = ctx.input(|i| i.time);
        self.toast = Some(Toast {
            text: text.to_string(),
            until: now + 3.0,
        });
        ctx.request_repaint();
    }

    // ------------------------------------------------------------------
    // Rated shutter life
    // ------------------------------------------------------------------

    pub(super) fn rated_key(brand: &str, model: &str) -> String {
        format!(
            "{}|{}",
            brand.to_lowercase(),
            shutter_life::normalize_model(model)
        )
    }

    pub(super) fn rated_for(&self, brand: &str, model: &str) -> Option<RatedInfo> {
        if let Some(&v) = self.rated_overrides.get(&Self::rated_key(brand, model)) {
            return Some(RatedInfo {
                rated: Rated::Cycles(v),
                source: String::new(),
                user: true,
            });
        }
        shutter_life::lookup(brand, model).map(|r| RatedInfo {
            rated: r.rated,
            source: r.source.to_string(),
            user: false,
        })
    }

    pub(super) fn set_override(&mut self, key: String, value: Option<u64>) {
        match value {
            Some(v) if v > 0 => {
                self.rated_overrides.insert(key, v);
            }
            _ => {
                self.rated_overrides.remove(&key);
            }
        }
    }

    // ------------------------------------------------------------------
    // Input
    // ------------------------------------------------------------------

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
        // Keyboard shortcuts are ignored while typing in a text field.
        if ctx.egui_wants_keyboard_input() {
            return;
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
        if self.tab != Tab::Check {
            return;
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
        let cameras = self.history.cameras().len();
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
                            RichText::new("Số lần chụp & độ bền màn trập")
                                .size(12.0)
                                .color(pal.text_muted),
                        );
                    });
                    ui.add_space(18.0);
                    let history_label = if cameras > 0 {
                        format!("Lịch sử máy ảnh · {cameras}")
                    } else {
                        "Lịch sử máy ảnh".to_string()
                    };
                    let current = if self.tab == Tab::Check { 0 } else { 1 };
                    if let Some(i) =
                        widgets::segmented(ui, pal, &["Kiểm tra", &history_label], current)
                    {
                        self.tab = if i == 0 { Tab::Check } else { Tab::History };
                        self.confirm_delete = None;
                        if self.tab == Tab::History {
                            // Show the camera of the file currently selected.
                            let key = self
                                .selected
                                .and_then(|id| self.items.iter().find(|it| it.id == id))
                                .and_then(|it| it.report.as_ref())
                                .and_then(|r| checkshot::engine::history::reading_from_report(r, 0))
                                .map(|x| x.camera_key);
                            if key.is_some() {
                                self.history_selected = key;
                            }
                        }
                    }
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
                        let can_export = match self.tab {
                            Tab::Check => self.items.iter().any(|i| i.report.is_some()),
                            Tab::History => !self.history.readings.is_empty(),
                        };
                        if ui
                            .add_enabled(can_export, egui::Button::new("⬇ Xuất CSV"))
                            .on_hover_text("Lưu kết quả ra file CSV (mở bằng Excel)")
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
                    let text = match self.tab {
                        Tab::History => format!(
                            "{} máy ảnh · {} lần kiểm tra đã lưu",
                            self.history.cameras().len(),
                            self.history.readings.len()
                        ),
                        Tab::Check if total == 0 => {
                            "Sẵn sàng — kéo & thả file RAW/JPEG hoặc thư mục vào cửa sổ".to_string()
                        }
                        Tab::Check => {
                            let mut t = format!("{total} file · {found} đọc được số lần chụp");
                            if pending > 0 {
                                t += &format!(" · đang đọc {pending}");
                            }
                            t
                        }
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
            .default_size(300.0)
            .size_range(240.0..=440.0)
            .frame(side_frame(pal))
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("FILE ĐÃ KIỂM TRA  ·  {}", self.items.len()))
                            .font(semibold(11.5))
                            .color(pal.text_muted),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Xóa hết").size(12.0)).frame(false),
                            )
                            .on_hover_text("Xóa danh sách (không xóa lịch sử)")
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
                let bottom_h = 44.0;
                egui::ScrollArea::vertical()
                    .max_height(ui.available_height() - bottom_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for item in &self.items {
                            let (dot, _) = status_colors(pal, item.report.as_ref());
                            let sub = match &item.report {
                                None => "Đang đọc…".to_string(),
                                Some(r) => r.camera_name().unwrap_or_else(|| r.format.clone()),
                            };
                            let value_text;
                            let value = match &item.report {
                                Some(r) => match r.shutter_count() {
                                    Some(v) => {
                                        value_text = format_thousands(v);
                                        Some((value_text.as_str(), pal.text))
                                    }
                                    None if r.status == Status::NotAvailable => {
                                        Some(("Không có", status_colors(pal, Some(r)).0))
                                    }
                                    None => Some(("Lỗi", pal.err)),
                                },
                                None => None,
                            };
                            let resp = list_row(
                                ui,
                                pal,
                                self.selected == Some(item.id),
                                dot,
                                &item.name,
                                &sub,
                                value,
                                item.report.is_none(),
                            )
                            .on_hover_text(item.path.to_string_lossy());
                            if resp.clicked() {
                                clicked = Some(item.id);
                            }
                            resp.context_menu(|ui| {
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
            "Chụp 1 tấm mới rồi thả file gốc (RAW/JPEG) để biết số shutter hiện tại",
            regular(13.5),
            pal.text_muted,
        );
        y += 34.0;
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
        match self.tab {
            Tab::Check if self.items.is_empty() => {
                egui::CentralPanel::default()
                    .frame(Frame::new().fill(pal.bg))
                    .show(ui, |ui| self.empty_state(ui, pal));
            }
            Tab::Check => {
                self.file_list(ui, pal);
                egui::CentralPanel::default()
                    .frame(
                        Frame::new()
                            .fill(pal.bg)
                            .inner_margin(Margin::symmetric(28, 22)),
                    )
                    .show(ui, |ui| self.check_view(ui, pal));
            }
            Tab::History => self.history_tab(ui, pal),
        }
        self.drop_overlay(&ctx, pal);
        self.toast_ui(&ctx, pal);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string("theme", self.theme.key().to_string());
        let overrides: Vec<String> = self
            .rated_overrides
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        storage.set_string("rated_overrides", overrides.join("\n"));
    }
}

pub(super) fn side_frame(pal: Palette) -> Frame {
    Frame::new()
        .fill(pal.surface)
        .inner_margin(Margin {
            left: 10,
            right: 10,
            top: 12,
            bottom: 10,
        })
        .stroke(Stroke::new(1.0, pal.border))
}

fn parse_overrides(s: &str) -> BTreeMap<String, u64> {
    s.lines()
        .filter_map(|l| {
            let (k, v) = l.rsplit_once('=')?;
            Some((k.to_string(), v.trim().parse().ok()?))
        })
        .collect()
}

pub(super) fn human_size(bytes: u64) -> String {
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
