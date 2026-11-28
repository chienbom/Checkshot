//! Colours, fonts and egui style.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Theme, Visuals,
};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: Color32,
    pub surface: Color32,
    pub surface_alt: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub text_faint: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub on_accent: Color32,
    pub ok: Color32,
    pub ok_soft: Color32,
    pub warn: Color32,
    pub warn_soft: Color32,
    pub err: Color32,
    pub err_soft: Color32,
    pub orange: Color32,
    pub track: Color32,
    pub grid: Color32,
}

impl Palette {
    pub fn light() -> Self {
        Palette {
            bg: Color32::from_rgb(0xF4, 0xF5, 0xF7),
            surface: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            surface_alt: Color32::from_rgb(0xF8, 0xF9, 0xFB),
            border: Color32::from_rgb(0xE3, 0xE6, 0xEB),
            text: Color32::from_rgb(0x14, 0x18, 0x22),
            text_muted: Color32::from_rgb(0x5B, 0x64, 0x75),
            text_faint: Color32::from_rgb(0x8E, 0x96, 0xA4),
            accent: Color32::from_rgb(0x2F, 0x5B, 0xEA),
            accent_soft: Color32::from_rgb(0xE8, 0xEE, 0xFD),
            on_accent: Color32::WHITE,
            ok: Color32::from_rgb(0x12, 0x8A, 0x4E),
            ok_soft: Color32::from_rgb(0xE5, 0xF6, 0xEC),
            warn: Color32::from_rgb(0xB4, 0x5F, 0x06),
            warn_soft: Color32::from_rgb(0xFE, 0xF3, 0xE2),
            err: Color32::from_rgb(0xC8, 0x2A, 0x2A),
            err_soft: Color32::from_rgb(0xFD, 0xEB, 0xEB),
            orange: Color32::from_rgb(0xE0, 0x5A, 0x0F),
            track: Color32::from_rgb(0xE9, 0xEC, 0xF1),
            grid: Color32::from_rgb(0xEE, 0xF0, 0xF3),
        }
    }

    pub fn dark() -> Self {
        Palette {
            bg: Color32::from_rgb(0x0F, 0x11, 0x16),
            surface: Color32::from_rgb(0x18, 0x1B, 0x22),
            surface_alt: Color32::from_rgb(0x1E, 0x22, 0x2A),
            border: Color32::from_rgb(0x2A, 0x2F, 0x3A),
            text: Color32::from_rgb(0xE8, 0xEA, 0xEE),
            text_muted: Color32::from_rgb(0xA1, 0xA9, 0xB7),
            text_faint: Color32::from_rgb(0x6D, 0x76, 0x86),
            accent: Color32::from_rgb(0x6F, 0x8F, 0xFF),
            accent_soft: Color32::from_rgb(0x22, 0x2B, 0x47),
            on_accent: Color32::from_rgb(0x0B, 0x0E, 0x1A),
            ok: Color32::from_rgb(0x4A, 0xD1, 0x8B),
            ok_soft: Color32::from_rgb(0x15, 0x2E, 0x22),
            warn: Color32::from_rgb(0xF3, 0xB1, 0x4B),
            warn_soft: Color32::from_rgb(0x33, 0x27, 0x13),
            err: Color32::from_rgb(0xFF, 0x7A, 0x7A),
            err_soft: Color32::from_rgb(0x38, 0x1A, 0x1C),
            orange: Color32::from_rgb(0xFF, 0x8F, 0x4D),
            track: Color32::from_rgb(0x26, 0x2B, 0x35),
            grid: Color32::from_rgb(0x22, 0x26, 0x2E),
        }
    }

    pub fn of(ctx: &egui::Context) -> Self {
        if ctx.global_style().visuals.dark_mode {
            Palette::dark()
        } else {
            Palette::light()
        }
    }
}

pub const SEMIBOLD: &str = "semibold";
pub const BOLD: &str = "bold";

pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

pub fn regular(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

/// Be Vietnam Pro: designed for Vietnamese, so every diacritic renders correctly.
pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    };
    add(
        &mut fonts,
        "bvp-regular",
        include_bytes!("../../assets/fonts/BeVietnamPro-Regular.ttf"),
    );
    add(
        &mut fonts,
        "bvp-semibold",
        include_bytes!("../../assets/fonts/BeVietnamPro-SemiBold.ttf"),
    );
    add(
        &mut fonts,
        "bvp-bold",
        include_bytes!("../../assets/fonts/BeVietnamPro-Bold.ttf"),
    );

    let fallback: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if let Some(p) = fonts.families.get_mut(&FontFamily::Proportional) {
        p.insert(0, "bvp-regular".to_owned());
    }
    let mut semi = vec!["bvp-semibold".to_owned()];
    semi.extend(fallback.iter().cloned());
    fonts
        .families
        .insert(FontFamily::Name(SEMIBOLD.into()), semi);
    let mut b = vec!["bvp-bold".to_owned()];
    b.extend(fallback);
    fonts.families.insert(FontFamily::Name(BOLD.into()), b);
    ctx.set_fonts(fonts);
}

pub fn apply_style(ctx: &egui::Context) {
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, regular(12.0)),
            (TextStyle::Body, regular(14.0)),
            (TextStyle::Button, regular(14.0)),
            (TextStyle::Heading, semibold(20.0)),
            (TextStyle::Monospace, FontId::monospace(13.0)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 6.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.interact_size.y = 30.0;
    });
    ctx.set_visuals_of(Theme::Light, visuals(Palette::light(), false));
    ctx.set_visuals_of(Theme::Dark, visuals(Palette::dark(), true));
}

fn visuals(p: Palette, dark: bool) -> Visuals {
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.panel_fill = p.bg;
    v.window_fill = p.surface;
    v.extreme_bg_color = p.surface_alt;
    v.faint_bg_color = p.surface_alt;
    v.window_stroke = Stroke::new(1.0, p.border);
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0, p.accent);
    v.hyperlink_color = p.accent;
    v.override_text_color = Some(p.text);
    let r = CornerRadius::same(8);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
    v.widgets.noninteractive.corner_radius = r;
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = r;
        w.fg_stroke = Stroke::new(1.0, p.text);
    }
    v.widgets.inactive.bg_fill = p.surface;
    v.widgets.inactive.weak_bg_fill = p.surface;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
    v.widgets.hovered.bg_fill = p.surface_alt;
    v.widgets.hovered.weak_bg_fill = p.surface_alt;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, p.text_faint);
    v.widgets.active.bg_fill = p.accent_soft;
    v.widgets.active.weak_bg_fill = p.accent_soft;
    v.widgets.active.bg_stroke = Stroke::new(1.0, p.accent);
    v
}
