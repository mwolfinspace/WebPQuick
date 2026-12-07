use crate::config::{AppConfig, PngCompressionLevel, ThemeMode, WebpPresetModel};
use crate::converter::{self, BatchSummary};
use crate::registry::{self, RegistryStatus};
use crate::theme::{self, Palette};
use eframe::egui;
use egui::{
    Align, Color32, FontFamily, FontId, Label, Layout, Margin, RichText, Rounding, Sense, Stroke,
    Vec2,
};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

const ESTIMATE_DEBOUNCE: Duration = Duration::from_millis(250);
const CONTENT_MAX_WIDTH: f32 = 720.0;

fn lock_unpoisoned<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn bold_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(theme::BOLD.into()))
}

fn bold_text(text: impl Into<String>, size: f32) -> RichText {
    RichText::new(text)
        .size(size)
        .family(FontFamily::Name(theme::BOLD.into()))
}

fn status_is_error(msg: &str) -> bool {
    msg.starts_with("Error") || msg.starts_with("Save failed")
}

#[cfg(windows)]
fn window_hwnd(frame: &eframe::Frame) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match frame.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

/// Centered, width-limited content column (avoids ultra-wide cards on maximized windows).
fn content_column(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let width = ui.available_width().min(CONTENT_MAX_WIDTH);
    let pad = ((ui.available_width() - width) * 0.5).max(0.0);
    ui.horizontal(|ui| {
        ui.add_space(pad);
        ui.vertical(|ui| {
            ui.set_width(width);
            add(ui);
        });
    });
}

fn card<R>(ui: &mut egui::Ui, p: &Palette, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::none()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .rounding(Rounding::same(12.0))
        .shadow(p.card_shadow())
        .inner_margin(Margin::same(16.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

fn section_title(ui: &mut egui::Ui, p: &Palette, text: &str) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(4.0, 15.0), Sense::hover());
        ui.painter()
            .rect_filled(rect, Rounding::same(2.0), p.accent);
        ui.add_space(1.0);
        ui.label(bold_text(text, 15.0).color(p.text));
    });
}

fn row_label(ui: &mut egui::Ui, p: &Palette, text: &str) {
    ui.label(RichText::new(text).size(12.5).color(p.muted));
}

/// Small status chip. Painted manually so the shape is always a compact pill,
/// independent of the surrounding row height or layout direction.
fn pill(ui: &mut egui::Ui, text: &str, fg: Color32, bg: Color32) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), bold_font(11.0), fg);
    let size = Vec2::new(galley.size().x + 18.0, galley.size().y + 6.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter()
        .rect_filled(rect, Rounding::same(size.y * 0.5), bg);
    ui.painter()
        .galley(rect.center() - galley.size() * 0.5, galley, fg);
}

fn primary_button_sized(
    ui: &mut egui::Ui,
    p: &Palette,
    text: &str,
    width: f32,
) -> egui::Response {
    ui.add(
        egui::Button::new(bold_text(text, 13.0).color(p.on_accent))
            .fill(p.accent)
            .stroke(Stroke::NONE)
            .rounding(Rounding::same(8.0))
            .min_size(Vec2::new(width, 36.0)),
    )
}

fn primary_button(ui: &mut egui::Ui, p: &Palette, text: &str) -> egui::Response {
    primary_button_sized(ui, p, text, 0.0)
}

fn wide_primary_button(ui: &mut egui::Ui, p: &Palette, text: &str) -> egui::Response {
    let width = ui.available_width();
    primary_button_sized(ui, p, text, width)
}

fn secondary_button_sized(
    ui: &mut egui::Ui,
    p: &Palette,
    text: &str,
    width: f32,
) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).size(12.5).color(p.text))
            .fill(p.card_alt)
            .stroke(Stroke::new(1.0_f32, p.border))
            .rounding(Rounding::same(8.0))
            .min_size(Vec2::new(width, 36.0)),
    )
}

fn secondary_button(ui: &mut egui::Ui, p: &Palette, text: &str) -> egui::Response {
    secondary_button_sized(ui, p, text, 0.0)
}

fn wide_secondary_button(ui: &mut egui::Ui, p: &Palette, text: &str) -> egui::Response {
    let width = ui.available_width();
    secondary_button_sized(ui, p, text, width)
}

fn ghost_button(ui: &mut egui::Ui, p: &Palette, text: &str) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(text).size(12.5).color(p.muted))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .rounding(Rounding::same(7.0))
            .min_size(Vec2::new(0.0, 30.0)),
    )
}

/// Checkbox with a proper rounded square (egui's shared widget rounding would
/// otherwise turn the box into a circle with our compact control styling).
fn checkbox(
    ui: &mut egui::Ui,
    p: &Palette,
    checked: &mut bool,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    let is_checked = *checked;
    ui.scope(|ui| {
        let v = &mut ui.visuals_mut().widgets;
        let (idle_fill, hover_fill) = if is_checked {
            (p.accent, p.accent)
        } else {
            (p.card, p.accent_soft)
        };
        v.inactive.bg_fill = idle_fill;
        v.inactive.bg_stroke = Stroke::new(
            1.0_f32,
            if is_checked { p.accent } else { p.muted },
        );
        v.inactive.fg_stroke = Stroke::new(
            2.0_f32,
            if is_checked { p.on_accent } else { p.text },
        );
        v.hovered.bg_fill = hover_fill;
        v.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
        v.hovered.fg_stroke = Stroke::new(
            2.0_f32,
            if is_checked { p.on_accent } else { p.text },
        );
        v.active.bg_fill = p.accent;
        v.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
        v.active.fg_stroke = Stroke::new(2.0_f32, p.on_accent);
        v.inactive.rounding = Rounding::same(3.0);
        v.hovered.rounding = Rounding::same(3.0);
        v.active.rounding = Rounding::same(3.0);
        ui.checkbox(checked, text)
    })
    .inner
}

fn status_banner(ui: &mut egui::Ui, p: &Palette, text: &str, error: bool) {
    let (fg, bg) = if error {
        (p.danger, p.danger_bg)
    } else {
        (p.success, p.success_bg)
    };
    egui::Frame::none()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, fg.gamma_multiply(0.35)))
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(10.0, 7.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).size(12.0).color(fg));
        });
}

fn stat(ui: &mut egui::Ui, p: &Palette, caption: &str, value: String, color: Color32) {
    ui.label(RichText::new(caption.to_uppercase()).size(10.0).color(p.muted));
    ui.label(bold_text(value, 19.0).color(color));
}

fn logo(ui: &mut egui::Ui, texture: &egui::TextureHandle) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(40.0), Sense::hover());
    ui.painter().image(
        texture.id(),
        rect,
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn file_row(ui: &mut egui::Ui, p: &Palette, name: &str, to_png: bool) {
    let (label, fg, bg) = if to_png {
        ("PNG", p.success, p.success_bg)
    } else {
        ("WebP", p.accent, p.accent_soft)
    };
    let pill_width = ui
        .painter()
        .layout_no_wrap(label.to_owned(), bold_font(11.0), fg)
        .size()
        .x
        + 18.0;

    egui::Frame::none()
        .fill(p.card_alt)
        .rounding(Rounding::same(8.0))
        .inner_margin(Margin::symmetric(10.0, 5.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Fixed-height row; a bare `with_layout` here would stretch every
            // row to the whole scroll viewport.
            ui.allocate_ui_with_layout(
                Vec2::new(ui.available_width(), 24.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    let (dot, _) = ui.allocate_exact_size(Vec2::splat(6.0), Sense::hover());
                    ui.painter().circle_filled(
                        dot.center(),
                        3.0,
                        if to_png { p.success } else { p.accent },
                    );
                    ui.add_space(4.0);

                    let max_name_width = (ui.available_width() - pill_width - 16.0).max(30.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(max_name_width, 18.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_width(max_name_width);
                            ui.add(
                                Label::new(
                                    RichText::new(name.to_owned()).size(12.5).color(p.text),
                                )
                                .truncate(),
                            );
                        },
                    );

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        pill(ui, label, fg, bg);
                    });
                },
            );
        });
}

#[derive(Clone)]
enum JobState {
    Idle,
    Running { started_at: Instant },
    Done { summary: BatchSummary, elapsed: Duration },
}

pub struct WebPQuickApp {
    config: AppConfig,
    target_files: Vec<PathBuf>,
    registry_status: RegistryStatus,
    status_msg: String,
    system_dark: bool,
    titlebar_dark: Option<bool>,
    logo_tex: Option<egui::TextureHandle>,

    total_original_size: u64,
    estimated_size: Arc<Mutex<Option<u64>>>,
    estimating: Arc<Mutex<bool>>,
    estimate_gen: Arc<AtomicU64>,
    pending_estimate_at: Option<Instant>,

    completed_count: Arc<AtomicUsize>,
    job_state: Arc<Mutex<JobState>>,
}

impl WebPQuickApp {
    pub fn new(target_files: Vec<PathBuf>) -> Self {
        let config = AppConfig::load();
        let total_original_size = Self::sum_file_sizes(&target_files);

        let mut app = Self {
            config,
            target_files,
            registry_status: registry::get_status(),
            status_msg: String::new(),
            system_dark: theme::system_prefers_dark(),
            titlebar_dark: None,
            logo_tex: None,
            total_original_size,
            estimated_size: Arc::new(Mutex::new(None)),
            estimating: Arc::new(Mutex::new(false)),
            estimate_gen: Arc::new(AtomicU64::new(0)),
            pending_estimate_at: None,
            completed_count: Arc::new(AtomicUsize::new(0)),
            job_state: Arc::new(Mutex::new(JobState::Idle)),
        };

        if !app.target_files.is_empty() {
            app.run_estimate_now();
        }
        app
    }

    fn is_dark(&self) -> bool {
        match self.config.theme {
            ThemeMode::System => self.system_dark,
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
        }
    }

    fn sum_file_sizes(files: &[PathBuf]) -> u64 {
        files
            .iter()
            .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0))
            .sum()
    }

    fn clear_queue(&mut self) {
        self.target_files.clear();
        self.total_original_size = 0;
        self.estimate_gen.fetch_add(1, Ordering::SeqCst);
        *lock_unpoisoned(&self.estimating) = false;
        *lock_unpoisoned(&self.estimated_size) = None;
        self.pending_estimate_at = None;
        *lock_unpoisoned(&self.job_state) = JobState::Idle;
    }

    fn add_paths(&mut self, raw_paths: Vec<PathBuf>) {
        let expanded = converter::expand_inputs(&raw_paths, self.config.recursive_folders);
        let mut added = false;
        for p in expanded {
            if !self.target_files.contains(&p) {
                self.target_files.push(p);
                added = true;
            }
        }
        if added {
            self.total_original_size = Self::sum_file_sizes(&self.target_files);
            *lock_unpoisoned(&self.job_state) = JobState::Idle;
            self.schedule_estimate();
        }
    }

    fn schedule_estimate(&mut self) {
        self.pending_estimate_at = Some(Instant::now() + ESTIMATE_DEBOUNCE);
    }

    fn run_estimate_now(&mut self) {
        self.pending_estimate_at = None;
        if self.target_files.is_empty() {
            return;
        }
        let gen = self.estimate_gen.fetch_add(1, Ordering::SeqCst) + 1;
        let files = self.target_files.clone();
        let cfg = self.config.clone();
        let est_arc = Arc::clone(&self.estimated_size);
        let flag_arc = Arc::clone(&self.estimating);
        let gen_arc = Arc::clone(&self.estimate_gen);

        *lock_unpoisoned(&flag_arc) = true;
        thread::spawn(move || {
            let res = converter::estimate_batch_size(&files, &cfg);
            // Discard stale result if user changed settings while encoding
            if gen_arc.load(Ordering::SeqCst) == gen {
                *lock_unpoisoned(&est_arc) = res;
                *lock_unpoisoned(&flag_arc) = false;
            }
        });
    }

    fn start_conversion(&self) {
        let files = self.target_files.clone();
        let cfg = self.config.clone();
        let state_arc = Arc::clone(&self.job_state);
        let counter = Arc::clone(&self.completed_count);
        let started_at = Instant::now();

        counter.store(0, Ordering::Relaxed);
        *lock_unpoisoned(&state_arc) = JobState::Running { started_at };

        thread::spawn(move || {
            let summary = converter::convert_batch_parallel(&files, &cfg, counter);
            let elapsed = started_at.elapsed();
            *lock_unpoisoned(&state_arc) = JobState::Done { summary, elapsed };
        });
    }

    fn draw_header(&mut self, ui: &mut egui::Ui, p: &Palette, subtitle: &str) {
        ui.horizontal(|ui| {
            if self.logo_tex.is_none() {
                self.logo_tex = Some(theme::logo_texture(ui.ctx()));
            }
            if let Some(texture) = &self.logo_tex {
                logo(ui, texture);
            }
            ui.add_space(10.0);
            ui.vertical(|ui| {
                ui.label(bold_text("WebPQuick", 20.0).color(p.text));
                ui.label(RichText::new(subtitle).size(11.5).color(p.muted));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let dark = self.is_dark();
                let toggle = egui::Button::new(
                    RichText::new(if dark { "Light theme" } else { "Dark theme" })
                        .size(11.5)
                        .color(p.muted),
                )
                .fill(Color32::TRANSPARENT)
                .stroke(Stroke::new(1.0_f32, p.border))
                .rounding(Rounding::same(20.0))
                .min_size(Vec2::new(0.0, 28.0));

                if ui
                    .add(toggle)
                    .on_hover_text("Switch light / dark appearance")
                    .clicked()
                {
                    self.config.theme = if dark {
                        ThemeMode::Light
                    } else {
                        ThemeMode::Dark
                    };
                    ui.ctx().request_repaint();
                }
                ui.add_space(6.0);
                pill(ui, "v2.1", p.accent, p.chip);
            });
        });
    }

    fn draw_settings(&mut self, ui: &mut egui::Ui, p: &Palette) {
        self.draw_header(ui, p, "Native WebP & PNG conversion");
        ui.add_space(16.0);

        let mut pick_files = false;
        let mut pick_folder = false;

        card(ui, p, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(6.0);
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(52.0), Sense::hover());
                ui.painter()
                    .circle_filled(rect.center(), 26.0, p.accent_soft);
                ui.painter().text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "+",
                    bold_font(28.0),
                    p.accent,
                );
                ui.add_space(10.0);
                ui.label(bold_text("Drop images or folders here", 17.0).color(p.text));
                ui.add_space(2.0);
                ui.label(
                    RichText::new("PNG · JPG · BMP · GIF · TIFF · ICO · TGA · QOI · WebP")
                        .size(11.0)
                        .color(p.muted),
                );
                ui.add_space(14.0);
                ui.columns(2, |cols| {
                    if wide_primary_button(&mut cols[0], p, "Choose files…").clicked() {
                        pick_files = true;
                    }
                    if wide_secondary_button(&mut cols[1], p, "Choose folder…").clicked() {
                        pick_folder = true;
                    }
                });
                ui.add_space(4.0);
            });
        });

        if pick_files {
            if let Some(files) = rfd::FileDialog::new()
                .add_filter("Images", converter::SUPPORTED_EXTENSIONS)
                .pick_files()
            {
                self.add_paths(files);
            }
        }
        if pick_folder {
            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                self.add_paths(vec![folder]);
            }
        }

        ui.add_space(12.0);
        card(ui, p, |ui| {
            section_title(ui, p, "WebP defaults");
            ui.add_space(6.0);
            checkbox(
                ui,
                p,
                &mut self.config.lossless,
                bold_text("Lossless mode", 13.5).color(p.text),
            );
            ui.label(
                RichText::new("Pixel-perfect output. Turn off for much smaller lossy files.")
                    .size(11.0)
                    .color(p.muted),
            );
            ui.add_space(10.0);
            self.draw_webp_controls(ui, p);
        });

        ui.add_space(12.0);
        card(ui, p, |ui| {
            section_title(ui, p, "PNG output & file handling");
            ui.add_space(6.0);
            self.draw_png_controls(ui, p);
            ui.add_space(10.0);
            self.draw_naming_controls(ui, p);
            ui.add_space(8.0);
            checkbox(
                ui,
                p,
                &mut self.config.silent_mode,
                RichText::new("Silent convert on right-click").size(12.5).color(p.text),
            );
            checkbox(
                ui,
                p,
                &mut self.config.recursive_folders,
                RichText::new("Include subfolders").size(12.5).color(p.text),
            );
            ui.label(
                RichText::new("Silent mode converts immediately with these defaults, without a popup.")
                    .size(11.0)
                    .color(p.muted),
            );
        });

        ui.add_space(12.0);
        card(ui, p, |ui| {
            section_title(ui, p, "Appearance");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                row_label(ui, p, "Theme");
                ui.add_space(6.0);
                egui::ComboBox::from_id_salt("theme_combo")
                    .width(190.0)
                    .selected_text(self.config.theme.label())
                    .show_ui(ui, |ui| {
                        for mode in ThemeMode::all() {
                            if ui
                                .selectable_value(&mut self.config.theme, *mode, mode.label())
                                .changed()
                            {
                                ui.ctx().request_repaint();
                            }
                        }
                    });
            });
            ui.label(
                RichText::new("Follow Windows picks up your system light / dark preference.")
                    .size(11.0)
                    .color(p.muted),
            );
        });

        ui.add_space(12.0);
        self.draw_registry_section(ui, p);

        let mut save = false;
        ui.add_space(16.0);
        ui.horizontal(|ui| {
            if primary_button(ui, p, "Save settings").clicked() {
                save = true;
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new("Stored in %APPDATA%\\WebPQuick")
                    .size(11.0)
                    .color(p.muted),
            );
        });
        if save {
            match self.config.save() {
                Ok(_) => self.status_msg = "Settings saved.".into(),
                Err(e) => self.status_msg = format!("Save failed: {}", e),
            }
        }
        if !self.status_msg.is_empty() {
            ui.add_space(10.0);
            status_banner(ui, p, &self.status_msg, status_is_error(&self.status_msg));
        }

        ui.add_space(16.0);
        ui.vertical_centered(|ui| {
            ui.label(
                RichText::new("WebPQuick 2.1  ·  libwebp  ·  Rayon parallel engine")
                    .size(10.5)
                    .color(p.muted),
            );
        });
        ui.add_space(4.0);
    }

    fn draw_registry_section(&mut self, ui: &mut egui::Ui, p: &Palette) {
        card(ui, p, |ui| {
            section_title(ui, p, "Windows right-click menu");
            ui.add_space(6.0);

            let (dot, label, desc) = match self.registry_status {
                RegistryStatus::Installed => (
                    p.success,
                    "Installed",
                    "Right-click any image or folder in Explorer to convert it.",
                ),
                RegistryStatus::PathChanged => (
                    p.warning,
                    "Executable moved",
                    "This copy lives somewhere else. Update the menu path to match.",
                ),
                RegistryStatus::NotInstalled => (
                    p.muted,
                    "Not installed",
                    "Add a native right-click entry for images and folders. No admin rights needed.",
                ),
            };

            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                ui.painter().circle_filled(rect.center(), 5.0, dot);
                ui.add_space(2.0);
                ui.label(bold_text(label, 13.5).color(p.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    match self.registry_status {
                        RegistryStatus::Installed => {
                            if secondary_button(ui, p, "Remove from menu").clicked() {
                                match registry::unregister_context_menu() {
                                    Ok(_) => {
                                        self.registry_status = RegistryStatus::NotInstalled;
                                        self.status_msg =
                                            "Removed from Windows right-click menu.".into();
                                    }
                                    Err(e) => self.status_msg = format!("Error: {}", e),
                                }
                            }
                        }
                        RegistryStatus::PathChanged => {
                            if secondary_button(ui, p, "Remove").clicked() {
                                let _ = registry::unregister_context_menu();
                                self.registry_status = RegistryStatus::NotInstalled;
                                self.status_msg =
                                    "Removed from Windows right-click menu.".into();
                            }
                            if primary_button(ui, p, "Update path").clicked() {
                                match registry::register_context_menu() {
                                    Ok(_) => {
                                        self.registry_status = RegistryStatus::Installed;
                                        self.status_msg =
                                            "Updated right-click menu path.".into();
                                    }
                                    Err(e) => self.status_msg = format!("Error: {}", e),
                                }
                            }
                        }
                        RegistryStatus::NotInstalled => {
                            if primary_button(ui, p, "Add to right-click menu").clicked() {
                                match registry::register_context_menu() {
                                    Ok(_) => {
                                        self.registry_status = RegistryStatus::Installed;
                                        self.status_msg = "Added to Windows right-click menu (images & folders).".into();
                                    }
                                    Err(e) => self.status_msg = format!("Error: {}", e),
                                }
                            }
                        }
                    }
                });
            });
            ui.add_space(2.0);
            ui.label(RichText::new(desc).size(11.0).color(p.muted));
        });
    }

    fn draw_convert(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let count = self.target_files.len();
        let webp_count = self
            .target_files
            .iter()
            .filter(|path| converter::is_webp(path))
            .count();
        let other_count = count - webp_count;

        self.draw_header(ui, p, "Parallel WebP & PNG conversion");
        ui.add_space(16.0);

        let mut clear = false;
        let mut add_files = false;
        let mut add_folder = false;

        card(ui, p, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, p, "Files");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ghost_button(ui, p, "Clear").clicked() {
                        clear = true;
                    }
                    if secondary_button(ui, p, "Add files…").clicked() {
                        add_files = true;
                    }
                    if ghost_button(ui, p, "Add folder…").clicked() {
                        add_folder = true;
                    }
                });
            });
            ui.add_space(4.0);

            ui.horizontal(|ui| {
                if other_count > 0 {
                    pill(
                        ui,
                        &format!("{} → WebP", other_count),
                        p.accent,
                        p.accent_soft,
                    );
                }
                if webp_count > 0 {
                    pill(
                        ui,
                        &format!("{} → PNG", webp_count),
                        p.success,
                        p.success_bg,
                    );
                }
            });
            ui.add_space(8.0);

            // The page itself scrolls, so list the files inline (no nested
            // scroll area) and cap extremely large selections.
            const MAX_ROWS: usize = 200;
            for path in self.target_files.iter().take(MAX_ROWS) {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                file_row(ui, p, &name, converter::is_webp(path));
                ui.add_space(4.0);
            }
            if self.target_files.len() > MAX_ROWS {
                ui.label(
                    RichText::new(format!(
                        "… and {} more files (all will be converted)",
                        self.target_files.len() - MAX_ROWS
                    ))
                    .size(11.0)
                    .color(p.muted),
                );
            }
        });

        if clear {
            self.clear_queue();
        }
        if add_files {
            if let Some(files) = rfd::FileDialog::new()
                .add_filter("Images", converter::SUPPORTED_EXTENSIONS)
                .pick_files()
            {
                self.add_paths(files);
            }
        }
        if add_folder {
            if let Some(folder) = rfd::FileDialog::new().pick_folder() {
                self.add_paths(vec![folder]);
            }
        }

        let failures = match &*lock_unpoisoned(&self.job_state) {
            JobState::Done { summary, .. } if !summary.failed.is_empty() => summary.failed.clone(),
            _ => Vec::new(),
        };
        if !failures.is_empty() {
            ui.add_space(12.0);
            card(ui, p, |ui| {
                section_title(ui, p, "Issues");
                ui.add_space(6.0);
                egui::ScrollArea::vertical()
                    .max_height(70.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (path, err) in &failures {
                            egui::Frame::none()
                                .fill(p.danger_bg)
                                .rounding(Rounding::same(6.0))
                                .inner_margin(Margin::symmetric(8.0, 5.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new(format!(
                                            "{}: {}",
                                            path.file_name()
                                                .unwrap_or_default()
                                                .to_string_lossy(),
                                            err
                                        ))
                                        .size(11.0)
                                        .color(p.danger),
                                    );
                                });
                            ui.add_space(3.0);
                        }
                    });
            });
        }

        ui.add_space(12.0);
        let mut changed = false;
        card(ui, p, |ui| {
            section_title(ui, p, "Conversion settings");
            ui.add_space(8.0);
            changed = self.draw_conversion_options(ui, p, other_count > 0, webp_count > 0);
        });
        if changed {
            self.schedule_estimate();
        }

        let is_est = *lock_unpoisoned(&self.estimating) || self.pending_estimate_at.is_some();
        let est = *lock_unpoisoned(&self.estimated_size);

        ui.add_space(12.0);
        card(ui, p, |ui| {
            ui.horizontal(|ui| {
                section_title(ui, p, "Estimated result");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if is_est {
                        pill(ui, "Calculating…", p.warning, p.warning_bg);
                    } else if count > 3 {
                        pill(ui, "Sampled", p.muted, p.chip);
                    }
                });
            });
            ui.add_space(8.0);
            ui.columns(3, |cols| {
                stat(
                    &mut cols[0],
                    p,
                    "Original",
                    converter::format_bytes(self.total_original_size),
                    p.text,
                );
                match est {
                    Some(bytes) => {
                        stat(
                            &mut cols[1],
                            p,
                            "Estimated",
                            converter::format_bytes(bytes),
                            p.accent,
                        );
                        let diff = (bytes as f64 - self.total_original_size as f64)
                            / self.total_original_size.max(1) as f64
                            * 100.0;
                        stat(
                            &mut cols[2],
                            p,
                            "Change",
                            format!("{:+.1}%", diff),
                            if diff <= 0.0 { p.success } else { p.warning },
                        );
                    }
                    None => {
                        stat(
                            &mut cols[1],
                            p,
                            "Estimated",
                            if is_est { "…" } else { "—" }.to_string(),
                            p.muted,
                        );
                        stat(&mut cols[2], p, "Change", "—".to_string(), p.muted);
                    }
                }
            });
            if count > 3 {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Large batches are sampled from the first three files.")
                        .size(11.0)
                        .color(p.muted),
                );
            }
        });

        if !self.status_msg.is_empty() {
            ui.add_space(12.0);
            status_banner(ui, p, &self.status_msg, status_is_error(&self.status_msg));
        }
        ui.add_space(8.0);
    }

    /// Sticky footer with the primary action, progress and result summary.
    fn draw_action_bar(&mut self, ui: &mut egui::Ui, p: &Palette) {
        let count = self.target_files.len();
        let state = lock_unpoisoned(&self.job_state).clone();
        let done_count = self.completed_count.load(Ordering::Relaxed);
        let mut start = false;
        let mut save = false;
        let mut close = false;
        let mut more = false;

        match &state {
            JobState::Idle => {
                let est = *lock_unpoisoned(&self.estimated_size);
                let calculating =
                    *lock_unpoisoned(&self.estimating) || self.pending_estimate_at.is_some();
                ui.horizontal(|ui| {
                    let left_w = (ui.available_width() - 320.0).max(140.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, 44.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.label(
                                bold_text(
                                    format!(
                                        "{} file{} ready",
                                        count,
                                        if count == 1 { "" } else { "s" }
                                    ),
                                    14.0,
                                )
                                .color(p.text),
                            );
                            let line = match est {
                                Some(bytes) => format!(
                                    "{}  →  {} estimated",
                                    converter::format_bytes(self.total_original_size),
                                    converter::format_bytes(bytes)
                                ),
                                None if calculating => "Calculating estimate…".to_owned(),
                                None => converter::format_bytes(self.total_original_size),
                            };
                            ui.label(RichText::new(line).size(11.0).color(p.muted));
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary_button(
                            ui,
                            p,
                            &format!(
                                "Convert {} file{}",
                                count,
                                if count == 1 { "" } else { "s" }
                            ),
                        )
                        .clicked()
                        {
                            start = true;
                        }
                        if secondary_button(ui, p, "Save as default").clicked() {
                            save = true;
                        }
                    });
                });
            }
            JobState::Running { started_at } => {
                ui.horizontal(|ui| {
                    ui.label(
                        bold_text(
                            format!("Converting {} of {}…", done_count.min(count), count),
                            14.0,
                        )
                        .color(p.text),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{:.1}s", started_at.elapsed().as_secs_f32()))
                                .size(11.5)
                                .color(p.muted),
                        );
                    });
                });
                ui.add_space(6.0);
                let progress = (done_count as f32 / count.max(1) as f32).clamp(0.0, 1.0);
                ui.add(
                    egui::ProgressBar::new(progress)
                        .fill(p.accent)
                        .rounding(Rounding::same(6.0))
                        .desired_width(ui.available_width())
                        .animate(true),
                );
            }
            JobState::Done { summary, elapsed } => {
                let pct = (summary.total_output_bytes as f64
                    - summary.total_original_bytes as f64)
                    / summary.total_original_bytes.max(1) as f64
                    * 100.0;

                ui.horizontal(|ui| {
                    let left_w = (ui.available_width() - 240.0).max(160.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(left_w, 44.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    bold_text(
                                        format!("Finished in {:.2}s", elapsed.as_secs_f32()),
                                        14.0,
                                    )
                                    .color(p.text),
                                );
                                pill(
                                    ui,
                                    &format!("{} / {} converted", summary.succeeded, count),
                                    if summary.failed.is_empty() {
                                        p.success
                                    } else {
                                        p.warning
                                    },
                                    if summary.failed.is_empty() {
                                        p.success_bg
                                    } else {
                                        p.warning_bg
                                    },
                                );
                                if !summary.failed.is_empty() {
                                    pill(
                                        ui,
                                        &format!("{} failed", summary.failed.len()),
                                        p.danger,
                                        p.danger_bg,
                                    );
                                }
                            });
                            ui.label(
                                RichText::new(format!(
                                    "{}  →  {}  ({:+.1}%)",
                                    converter::format_bytes(summary.total_original_bytes),
                                    converter::format_bytes(summary.total_output_bytes),
                                    pct
                                ))
                                .size(11.0)
                                .color(p.muted),
                            );
                        },
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if primary_button(ui, p, "Close").clicked() {
                            close = true;
                        }
                        if secondary_button(ui, p, "Convert more…").clicked() {
                            more = true;
                        }
                    });
                });
            }
        }

        if start {
            self.status_msg.clear();
            self.start_conversion();
        }
        if save {
            match self.config.save() {
                Ok(_) => self.status_msg = "Saved as default settings.".into(),
                Err(e) => self.status_msg = format!("Save failed: {}", e),
            }
        }
        if close {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if more {
            self.clear_queue();
        }
    }

    fn draw_conversion_options(
        &mut self,
        ui: &mut egui::Ui,
        p: &Palette,
        show_webp_opts: bool,
        show_png_opts: bool,
    ) -> bool {
        let mut changed = false;

        if show_webp_opts {
            changed |= self.draw_webp_controls(ui, p);
        }

        if show_png_opts {
            if show_webp_opts {
                ui.add_space(10.0);
                ui.separator();
                ui.add_space(10.0);
            }
            changed |= self.draw_png_controls(ui, p);
        }

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(10.0);
        changed |= self.draw_naming_controls(ui, p);

        changed
    }

    fn draw_webp_controls(&mut self, ui: &mut egui::Ui, p: &Palette) -> bool {
        let mut changed = false;

        ui.label(bold_text("WebP quality", 13.0).color(p.text));
        ui.add_space(4.0);

        if self.config.lossless {
            egui::Grid::new("webp_lossless_grid")
                .num_columns(2)
                .spacing(Vec2::new(16.0, 10.0))
                .show(ui, |ui| {
                    row_label(ui, p, "Near-lossless");
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.config.near_lossless, 60..=100)
                                .suffix(" %"),
                        )
                        .changed();
                    ui.end_row();

                    row_label(ui, p, "Effort");
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.config.quality, 0.0..=100.0)
                                .fixed_decimals(0),
                        )
                        .changed();
                    ui.end_row();
                });
            ui.label(
                RichText::new("100 keeps every pixel; 60–99 trades a little fidelity for size.")
                    .size(11.0)
                    .color(p.muted),
            );
        } else {
            egui::Grid::new("webp_lossy_grid")
                .num_columns(2)
                .spacing(Vec2::new(16.0, 10.0))
                .show(ui, |ui| {
                    row_label(ui, p, "Quality");
                    changed |= ui
                        .add(
                            egui::Slider::new(&mut self.config.quality, 1.0..=100.0)
                                .fixed_decimals(0),
                        )
                        .changed();
                    ui.end_row();

                    row_label(ui, p, "Entropy passes");
                    changed |= ui
                        .add(egui::Slider::new(&mut self.config.pass, 1..=10))
                        .changed();
                    ui.end_row();
                });
            changed |= checkbox(
                ui,
                p,
                &mut self.config.sharp_yuv,
                RichText::new("Sharp YUV — crisper red and high-contrast edges")
                    .size(12.5)
                    .color(p.text),
            )
            .changed();
        }

        ui.add_space(8.0);
        egui::Grid::new("webp_core_grid")
            .num_columns(2)
            .spacing(Vec2::new(16.0, 10.0))
            .show(ui, |ui| {
                row_label(ui, p, "Preset model");
                egui::ComboBox::from_id_salt("preset_combo")
                    .width(260.0)
                    .selected_text(self.config.preset.label())
                    .show_ui(ui, |ui| {
                        for preset in WebpPresetModel::all() {
                            if ui
                                .selectable_value(&mut self.config.preset, *preset, preset.label())
                                .changed()
                            {
                                changed = true;
                            }
                        }
                    });
                ui.end_row();

                row_label(ui, p, "Method");
                changed |= ui
                    .add(egui::Slider::new(&mut self.config.method, 0..=6))
                    .changed();
                ui.end_row();
            });

        changed |= checkbox(
            ui,
            p,
            &mut self.config.exact_alpha,
            RichText::new("Exact alpha — preserve RGB under transparent pixels")
                .size(12.5)
                .color(p.text),
        )
        .changed();

        changed
    }

    fn draw_png_controls(&mut self, ui: &mut egui::Ui, p: &Palette) -> bool {
        let mut changed = false;

        ui.label(bold_text("PNG output", 13.0).color(p.text));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            row_label(ui, p, "Compression");
            ui.add_space(6.0);
            egui::ComboBox::from_id_salt("png_comp_combo")
                .width(230.0)
                .selected_text(self.config.png_compression.label())
                .show_ui(ui, |ui| {
                    for level in PngCompressionLevel::all() {
                        if ui
                            .selectable_value(
                                &mut self.config.png_compression,
                                *level,
                                level.label(),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
        });

        changed
    }

    fn draw_naming_controls(&mut self, ui: &mut egui::Ui, p: &Palette) -> bool {
        let mut changed = false;

        ui.horizontal(|ui| {
            row_label(ui, p, "Filename pattern");
            ui.add_space(6.0);
            changed |= ui
                .add(
                    egui::TextEdit::singleline(&mut self.config.filename_pattern)
                        .hint_text("{name}")
                        .desired_width(200.0),
                )
                .changed();
            pill(ui, "{name} = original", p.muted, p.chip);
        });
        changed |= checkbox(
            ui,
            p,
            &mut self.config.delete_original,
            RichText::new("Delete originals after a verified write")
                .size(12.5)
                .color(p.text),
        )
        .changed();

        changed
    }
}

impl eframe::App for WebPQuickApp {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let dark = self.is_dark();
        let p = theme::apply(ctx, dark);

        #[cfg(windows)]
        if self.titlebar_dark != Some(dark) {
            if let Some(hwnd) = window_hwnd(frame) {
                theme::set_dark_titlebar(hwnd, dark);
                self.titlebar_dark = Some(dark);
            }
        }

        // Handle debounced estimation trigger
        if let Some(due) = self.pending_estimate_at {
            if Instant::now() >= due {
                self.run_estimate_now();
            } else {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
        }

        // Handle drag-and-drop onto window
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .filter_map(|f| f.path.clone())
                .collect()
        });
        if !dropped.is_empty() {
            self.add_paths(dropped);
        }

        if !self.target_files.is_empty() {
            egui::TopBottomPanel::bottom("wq_action_bar")
                .frame(
                    egui::Frame::none()
                        .fill(p.card)
                        .stroke(Stroke::new(1.0_f32, p.border))
                        .shadow(egui::epaint::Shadow {
                            offset: Vec2::new(0.0, -3.0),
                            blur: 10.0,
                            spread: 0.0,
                            color: Color32::from_black_alpha(if p.dark { 110 } else { 20 }),
                        })
                        .inner_margin(Margin::symmetric(20.0, 12.0)),
                )
                .show(ctx, |ui| {
                    content_column(ui, |ui| self.draw_action_bar(ui, &p));
                });
        }

        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(p.bg)
                    .inner_margin(Margin {
                        left: 20.0,
                        right: 4.0,
                        top: 16.0,
                        bottom: 16.0,
                    }),
            )
            .show(ctx, |ui| {
                // Scoped visuals give the scroll bar a legible handle color without
                // changing the widgets inside the scrolled content.
                let base_widgets = ui.style().visuals.widgets.clone();
                ui.scope(|ui| {
                    {
                        let v = &mut ui.visuals_mut().widgets;
                        v.inactive.bg_fill = p.muted;
                        v.hovered.bg_fill = p.accent;
                        v.active.bg_fill = p.accent;
                    }
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.visuals_mut().widgets = base_widgets;
                            content_column(ui, |ui| {
                                if self.target_files.is_empty() {
                                    self.draw_settings(ui, &p);
                                } else {
                                    self.draw_convert(ui, &p);
                                }
                            });
                        });
                });
            });
    }
}
