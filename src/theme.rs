//! Fluent-inspired visual theme for WebPQuick (Windows 10/11 look).
//!
//! Uses the system Segoe UI font when available, rounded cards, a Windows-blue
//! accent, and matching light/dark palettes.

use eframe::egui;
use egui::{Color32, FontFamily, FontId, Rounding, Shadow, Stroke, TextStyle, Vec2};
use std::sync::atomic::{AtomicBool, Ordering};

/// Name of the optional semibold font family registered from `segoeuib.ttf`.
pub const BOLD: &str = "bold";

static FONTS_INSTALLED: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub card: Color32,
    pub card_alt: Color32,
    pub border: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub success: Color32,
    pub danger: Color32,
    pub warning: Color32,
    pub chip: Color32,
    pub accent_soft: Color32,
    pub success_bg: Color32,
    pub danger_bg: Color32,
    pub warning_bg: Color32,
}

impl Palette {
    pub fn new(dark: bool) -> Self {
        if dark {
            Self {
                dark,
                bg: Color32::from_rgb(23, 25, 29),
                card: Color32::from_rgb(32, 35, 40),
                card_alt: Color32::from_rgb(41, 45, 51),
                border: Color32::from_rgb(58, 63, 71),
                text: Color32::from_rgb(240, 243, 248),
                muted: Color32::from_rgb(158, 167, 179),
                accent: Color32::from_rgb(96, 165, 250),
                on_accent: Color32::from_rgb(10, 18, 30),
                success: Color32::from_rgb(74, 222, 128),
                danger: Color32::from_rgb(248, 113, 113),
                warning: Color32::from_rgb(251, 191, 36),
                chip: Color32::from_rgb(49, 57, 70),
                accent_soft: Color32::from_rgb(32, 48, 70),
                success_bg: Color32::from_rgb(29, 52, 39),
                danger_bg: Color32::from_rgb(58, 33, 33),
                warning_bg: Color32::from_rgb(56, 45, 24),
            }
        } else {
            Self {
                dark,
                bg: Color32::from_rgb(243, 244, 247),
                card: Color32::from_rgb(255, 255, 255),
                card_alt: Color32::from_rgb(247, 248, 251),
                border: Color32::from_rgb(223, 227, 234),
                text: Color32::from_rgb(25, 30, 38),
                muted: Color32::from_rgb(105, 114, 129),
                accent: Color32::from_rgb(0, 103, 192),
                on_accent: Color32::WHITE,
                success: Color32::from_rgb(16, 124, 56),
                danger: Color32::from_rgb(196, 43, 28),
                warning: Color32::from_rgb(157, 93, 0),
                chip: Color32::from_rgb(233, 240, 250),
                accent_soft: Color32::from_rgb(230, 241, 252),
                success_bg: Color32::from_rgb(232, 246, 236),
                danger_bg: Color32::from_rgb(252, 235, 232),
                warning_bg: Color32::from_rgb(255, 246, 226),
            }
        }
    }

    pub fn card_shadow(&self) -> Shadow {
        Shadow {
            offset: Vec2::new(0.0, 2.0),
            blur: if self.dark { 10.0 } else { 16.0 },
            spread: 0.0,
            color: if self.dark {
                Color32::from_black_alpha(90)
            } else {
                Color32::from_black_alpha(16)
            },
        }
    }
}

fn bold_family() -> FontFamily {
    FontFamily::Name(BOLD.into())
}

/// Applies fonts and the fluent style for the requested appearance.
pub fn apply(ctx: &egui::Context, dark: bool) -> Palette {
    install_fonts(ctx);
    let p = Palette::new(dark);

    let mut style = (*ctx.style()).clone();

    let mut v = if dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };

    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.extreme_bg_color = p.card_alt;
    v.faint_bg_color = p.card_alt;
    v.code_bg_color = p.card_alt;
    v.hyperlink_color = p.accent;
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.window_rounding = Rounding::same(12.0);
    v.menu_rounding = Rounding::same(10.0);
    v.window_shadow = p.card_shadow();
    v.selection.bg_fill = p.accent;
    v.selection.stroke = Stroke::new(1.0_f32, p.on_accent);

    // Non-interactive surfaces (labels, separators, panels)
    v.widgets.noninteractive.bg_fill = p.card;
    v.widgets.noninteractive.weak_bg_fill = p.card;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.noninteractive.rounding = Rounding::same(8.0);

    // Idle controls
    v.widgets.inactive.bg_fill = p.border;
    v.widgets.inactive.weak_bg_fill = p.card_alt;
    v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.inactive.rounding = Rounding::same(7.0);

    // Hovered controls
    v.widgets.hovered.bg_fill = p.accent_soft;
    v.widgets.hovered.weak_bg_fill = p.card_alt;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.hovered.rounding = Rounding::same(7.0);

    // Pressed controls
    v.widgets.active.bg_fill = p.accent;
    v.widgets.active.weak_bg_fill = p.accent_soft;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.on_accent);
    v.widgets.active.rounding = Rounding::same(7.0);

    // Open menus / combo popups
    v.widgets.open.bg_fill = p.card_alt;
    v.widgets.open.weak_bg_fill = p.card_alt;
    v.widgets.open.bg_stroke = Stroke::new(1.0_f32, p.accent);
    v.widgets.open.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.open.rounding = Rounding::same(7.0);

    style.visuals = v;
    style.animation_time = 0.12;
    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.interact_size.y = 28.0;
    style.spacing.slider_width = 190.0;
    style.spacing.combo_width = 230.0;
    style.spacing.menu_margin = egui::Margin::same(6.0);

    // Reserve a slim lane for the scroll bar so it never touches or covers the
    // cards at the right edge. The bar itself stays thin until hovered.
    let mut scroll = egui::style::ScrollStyle::floating();
    scroll.bar_width = 8.0;
    scroll.floating_width = 4.0;
    scroll.floating_allocated_width = 16.0;
    scroll.bar_outer_margin = 4.0;
    scroll.handle_min_length = 28.0;
    scroll.dormant_handle_opacity = 0.5;
    scroll.interact_handle_opacity = 0.9;
    scroll.active_handle_opacity = 0.95;
    scroll.dormant_background_opacity = 0.0;
    scroll.active_background_opacity = 0.0;
    scroll.interact_background_opacity = 0.0;
    style.spacing.scroll = scroll;
    style.text_styles = [
        (TextStyle::Heading, FontId::new(23.0, bold_family())),
        (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(13.5, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(11.5, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(12.5, FontFamily::Monospace)),
    ]
    .into();

    ctx.set_style(style);
    p
}

/// Reads the Windows "app theme" preference (light/dark).
#[cfg(windows)]
pub fn system_prefers_dark() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|k| k.get_value::<u32, _>("AppsUseLightTheme"))
        .map(|light| light == 0)
        .unwrap_or(false)
}

#[cfg(not(windows))]
pub fn system_prefers_dark() -> bool {
    false
}

#[cfg(windows)]
#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const i32, size: u32) -> i32;
}

/// Switches the native title bar between light and dark (Windows 10 1903+,
/// with a fallback to the pre-1903 attribute).
#[cfg(windows)]
pub fn set_dark_titlebar(hwnd: isize, dark: bool) {
    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_USE_IMMERSIVE_DARK_MODE_OLD: u32 = 19;

    let value: i32 = if dark { 1 } else { 0 };
    unsafe {
        let hr = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &value, 4);
        if hr != 0 {
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE_OLD, &value, 4);
        }
    }
}

#[cfg(not(windows))]
pub fn set_dark_titlebar(_hwnd: isize, _dark: bool) {}

/// Loads Segoe UI (regular + semibold) once. Call before the first frame so the
/// custom `bold` family exists when styles start referencing it.
pub fn install_fonts(ctx: &egui::Context) {
    if FONTS_INSTALLED.swap(true, Ordering::SeqCst) {
        return;
    }

    let mut fonts = egui::FontDefinitions::default();

    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") {
        fonts
            .font_data
            .insert("segoe".to_owned(), egui::FontData::from_owned(bytes));
        if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
            list.insert(0, "segoe".to_owned());
        }
        if let Some(list) = fonts.families.get_mut(&FontFamily::Monospace) {
            list.push("segoe".to_owned());
        }
    }

    let proportional = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();

    let bold_list = match std::fs::read(r"C:\Windows\Fonts\segoeuib.ttf") {
        Ok(bytes) => {
            fonts
                .font_data
                .insert("segoe_bold".to_owned(), egui::FontData::from_owned(bytes));
            let mut list = vec!["segoe_bold".to_owned()];
            list.extend(proportional.iter().cloned());
            list
        }
        Err(_) => proportional,
    };

    fonts
        .families
        .insert(FontFamily::Name(BOLD.into()), bold_list);

    ctx.set_fonts(fonts);
}

// Rasterized "Zap Frame" artwork (see assets/generate_icons.py). The same
// image is embedded in the .exe as a multi-size Windows icon by build.rs.
const LOGO_ICON_PNG: &[u8] = include_bytes!("../assets/logo1_128.png");
const LOGO_HEADER_PNG: &[u8] = include_bytes!("../assets/logo1_64.png");

fn decode_png(bytes: &[u8]) -> egui::ColorImage {
    let image = image::load_from_memory(bytes)
        .expect("embedded WebPQuick logo is a valid PNG")
        .to_rgba8();
    egui::ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    )
}

/// Native window / taskbar icon.
pub fn app_icon() -> egui::IconData {
    let image = image::load_from_memory(LOGO_ICON_PNG)
        .expect("embedded WebPQuick logo is a valid PNG")
        .to_rgba8();
    let (width, height) = image.dimensions();
    egui::IconData {
        rgba: image.into_raw(),
        width,
        height,
    }
}

/// Texture for the logo shown in the app header.
pub fn logo_texture(ctx: &egui::Context) -> egui::TextureHandle {
    ctx.load_texture(
        "wq_logo",
        decode_png(LOGO_HEADER_PNG),
        egui::TextureOptions::LINEAR,
    )
}
