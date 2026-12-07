#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod converter;
mod ipc;
mod registry;
mod theme;
mod ui;

use config::AppConfig;
use eframe::egui;
use std::env;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::Arc;

fn parse_cli_paths() -> Vec<PathBuf> {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        return Vec::new();
    }
    if args[0] == "--convert" {
        args[1..].iter().map(PathBuf::from).collect()
    } else {
        // Also supports dragging files/folders directly onto webp_quick.exe
        args.into_iter().map(PathBuf::from).collect()
    }
}

fn main() -> eframe::Result<()> {
    let initial_paths = parse_cli_paths();

    let collected_paths = if !initial_paths.is_empty() {
        match ipc::collect_or_forward(initial_paths) {
            Some(batch) => batch,
            None => return Ok(()), // Forwarded to primary instance
        }
    } else {
        Vec::new()
    };

    let cfg = AppConfig::load();
    let target_files = if !collected_paths.is_empty() {
        converter::expand_inputs(&collected_paths, cfg.recursive_folders)
    } else {
        Vec::new()
    };

    if !target_files.is_empty() && cfg.silent_mode {
        let counter = Arc::new(AtomicUsize::new(0));
        let _ = converter::convert_batch_parallel(&target_files, &cfg, counter);
        return Ok(());
    }

    let window_size = if !target_files.is_empty() {
        [620.0, 650.0]
    } else {
        [640.0, 680.0]
    };

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(window_size)
            .with_min_inner_size([520.0, 480.0])
            .with_icon(theme::app_icon()),
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "WebPQuick",
        options,
        Box::new(move |cc| {
            // Fonts must be registered before frame 1, otherwise the custom
            // semibold family is not bound yet when the first style is applied.
            theme::install_fonts(&cc.egui_ctx);
            Ok(Box::new(ui::WebPQuickApp::new(target_files)))
        }),
    )
}
