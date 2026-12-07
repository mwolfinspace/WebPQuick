use crate::config::{sanitize_filename_stem, AppConfig, PngCompressionLevel, WebpPresetModel};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, ImageEncoder};
use rayon::prelude::*;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use webp::{Encoder, WebPConfig};

pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "bmp", "tif", "tiff", "gif", "ico", "tga", "qoi", "pnm", "ppm", "pgm",
    "pbm", "webp",
];

#[derive(Debug, Clone)]
pub struct ConversionResult {
    pub output_path: PathBuf,
    pub original_bytes: u64,
    pub output_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct BatchSummary {
    pub succeeded: usize,
    pub failed: Vec<(PathBuf, String)>,
    pub total_original_bytes: u64,
    pub total_output_bytes: u64,
}

pub fn is_supported_image(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| SUPPORTED_EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
            .unwrap_or(false)
}

pub fn is_webp(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.eq_ignore_ascii_case("webp"))
        .unwrap_or(false)
}

/// Expands files and directories into a deduplicated list of supported image files.
pub fn expand_inputs(inputs: &[PathBuf], recursive: bool) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    fn visit_dir(dir: &Path, recursive: bool, out: &mut Vec<PathBuf>, seen: &mut HashSet<PathBuf>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && recursive {
                visit_dir(&path, true, out, seen);
            } else if is_supported_image(&path) && seen.insert(path.clone()) {
                out.push(path);
            }
        }
    }

    for path in inputs {
        if path.is_dir() {
            visit_dir(path, recursive, &mut out, &mut seen);
        } else if is_supported_image(path) && seen.insert(path.clone()) {
            out.push(path.clone());
        }
    }

    out.sort();
    out
}

pub fn build_output_path(input: &Path, cfg: &AppConfig) -> PathBuf {
    let parent = input.parent().unwrap_or_else(|| Path::new("."));
    let orig_stem = input
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("output");

    let pattern = if cfg.filename_pattern.trim().is_empty() {
        "{name}"
    } else {
        cfg.filename_pattern.as_str()
    };

    let raw_stem = pattern.replace("{name}", orig_stem);
    let safe_stem = sanitize_filename_stem(&raw_stem, orig_stem);
    let target_ext = if is_webp(input) { "png" } else { "webp" };

    let mut out = parent.join(format!("{}.{}", safe_stem, target_ext));
    if out == input {
        out = parent.join(format!("{}_converted.{}", safe_stem, target_ext));
    }
    out
}

/// Builds a libwebp WebPConfig applying official content-preset tuning without unsafe FFI.
pub fn build_webp_config(cfg: &AppConfig, enable_internal_threads: bool) -> Result<WebPConfig, String> {
    let mut webp_cfg = WebPConfig::new().map_err(|_| "Failed to initialize WebPConfig".to_string())?;

    // Apply official libwebp preset parameters (mirrors libwebp src/enc/config_enc.c)
    match cfg.preset {
        WebpPresetModel::Default => {
            webp_cfg.sns_strength = 50;
            webp_cfg.filter_strength = 60;
            webp_cfg.filter_sharpness = 0;
        }
        WebpPresetModel::Picture => {
            webp_cfg.sns_strength = 80;
            webp_cfg.filter_sharpness = 4;
            webp_cfg.filter_strength = 35;
            webp_cfg.preprocessing &= !2;
        }
        WebpPresetModel::Photo => {
            webp_cfg.sns_strength = 80;
            webp_cfg.filter_sharpness = 3;
            webp_cfg.filter_strength = 30;
            webp_cfg.preprocessing |= 2;
        }
        WebpPresetModel::Drawing => {
            webp_cfg.sns_strength = 25;
            webp_cfg.filter_sharpness = 6;
            webp_cfg.filter_strength = 10;
        }
        WebpPresetModel::Icon => {
            webp_cfg.sns_strength = 0;
            webp_cfg.filter_strength = 0;
        }
        WebpPresetModel::Text => {
            webp_cfg.sns_strength = 0;
            webp_cfg.filter_strength = 0;
            webp_cfg.segments = 2;
        }
    }

    webp_cfg.lossless = if cfg.lossless { 1 } else { 0 };
    webp_cfg.quality = cfg.quality.clamp(0.0, 100.0);
    webp_cfg.method = cfg.method.clamp(0, 6);
    webp_cfg.exact = if cfg.exact_alpha { 1 } else { 0 };
    webp_cfg.thread_level = if enable_internal_threads { 1 } else { 0 };

    if cfg.lossless {
        webp_cfg.near_lossless = cfg.near_lossless.clamp(0, 100);
    } else {
        webp_cfg.pass = cfg.pass.clamp(1, 10);
        webp_cfg.autofilter = 1;
        webp_cfg.use_sharp_yuv = if cfg.sharp_yuv { 1 } else { 0 };
        webp_cfg.alpha_quality = cfg.quality.clamp(1.0, 100.0) as i32;
    }

    Ok(webp_cfg)
}

/// Encodes an image to memory (WebP -> PNG or Any Image -> WebP).
pub fn encode_to_memory(
    input: &Path,
    cfg: &AppConfig,
    enable_internal_threads: bool,
) -> Result<Vec<u8>, String> {
    let img = image::open(input).map_err(|e| format!("Decode failed: {}", e))?;

    if is_webp(input) {
        let compression = match cfg.png_compression {
            PngCompressionLevel::Fast => CompressionType::Fast,
            PngCompressionLevel::Default => CompressionType::Default,
            PngCompressionLevel::Best => CompressionType::Best,
        };

        let mut buf = Vec::new();
        let encoder = PngEncoder::new_with_quality(&mut buf, compression, FilterType::Adaptive);

        if img.color().has_alpha() {
            let rgba = img.to_rgba8();
            encoder
                .write_image(
                    rgba.as_raw(),
                    rgba.width(),
                    rgba.height(),
                    ExtendedColorType::Rgba8,
                )
                .map_err(|e| format!("PNG encode failed: {}", e))?;
        } else {
            let rgb = img.to_rgb8();
            encoder
                .write_image(
                    rgb.as_raw(),
                    rgb.width(),
                    rgb.height(),
                    ExtendedColorType::Rgb8,
                )
                .map_err(|e| format!("PNG encode failed: {}", e))?;
        }

        Ok(buf)
    } else {
        let webp_cfg = build_webp_config(cfg, enable_internal_threads)?;

        let memory = if img.color().has_alpha() {
            let rgba = img.to_rgba8();
            let encoder = Encoder::from_rgba(rgba.as_raw(), rgba.width(), rgba.height());
            encoder
                .encode_advanced(&webp_cfg)
                .map_err(|e| format!("WebP encode failed: {:?}", e))?
        } else {
            let rgb = img.to_rgb8();
            let encoder = Encoder::from_rgb(rgb.as_raw(), rgb.width(), rgb.height());
            encoder
                .encode_advanced(&webp_cfg)
                .map_err(|e| format!("WebP encode failed: {:?}", e))?
        };

        Ok(memory.to_vec())
    }
}

pub fn convert_file(
    input: &Path,
    cfg: &AppConfig,
    enable_internal_threads: bool,
) -> Result<ConversionResult, String> {
    let original_bytes = fs::metadata(input).map(|m| m.len()).unwrap_or(0);
    let encoded = encode_to_memory(input, cfg, enable_internal_threads)?;

    if encoded.is_empty() {
        return Err("Encoder produced empty output".to_string());
    }

    let output_bytes = encoded.len() as u64;
    let output_path = build_output_path(input, cfg);

    fs::write(&output_path, &encoded).map_err(|e| format!("Write failed: {}", e))?;

    if cfg.delete_original && output_path != input {
        if let Err(e) = fs::remove_file(input) {
            return Err(format!("Converted, but could not delete original: {}", e));
        }
    }

    Ok(ConversionResult {
        output_path,
        original_bytes,
        output_bytes,
    })
}

/// Converts a batch across all CPU cores in parallel using Rayon.
/// Adaptive threading: single files use libwebp internal threads; multi-file batches saturate cores via Rayon.
pub fn convert_batch_parallel(
    files: &[PathBuf],
    cfg: &AppConfig,
    completed_counter: Arc<AtomicUsize>,
) -> BatchSummary {
    let single_file_threads = files.len() == 1;

    let results: Vec<(PathBuf, Result<ConversionResult, String>)> = files
        .par_iter()
        .map(|path| {
            let res = convert_file(path, cfg, single_file_threads);
            completed_counter.fetch_add(1, Ordering::Relaxed);
            (path.clone(), res)
        })
        .collect();

    let mut summary = BatchSummary {
        succeeded: 0,
        failed: Vec::new(),
        total_original_bytes: 0,
        total_output_bytes: 0,
    };

    for (path, res) in results {
        match res {
            Ok(r) => {
                summary.succeeded += 1;
                summary.total_original_bytes += r.original_bytes;
                summary.total_output_bytes += r.output_bytes;
            }
            Err(e) => summary.failed.push((path, e)),
        }
    }

    summary
}

/// Estimates batch output size in parallel.
/// Samples up to 3 files for batches larger than 3 to keep UI estimation responsive.
pub fn estimate_batch_size(files: &[PathBuf], cfg: &AppConfig) -> Option<u64> {
    if files.is_empty() {
        return None;
    }

    let sample_count = files.len().min(3);
    let sample = &files[..sample_count];
    let single_thread = sample_count == 1;

    let sample_orig: u64 = sample
        .iter()
        .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .sum();

    let sample_out: u64 = sample
        .par_iter()
        .filter_map(|p| encode_to_memory(p, cfg, single_thread).ok().map(|v| v.len() as u64))
        .sum();

    if sample_out == 0 {
        return None;
    }

    if sample_count == files.len() || sample_orig == 0 {
        Some(sample_out)
    } else {
        let total_orig: u64 = files
            .iter()
            .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0))
            .sum();
        let ratio = sample_out as f64 / sample_orig as f64;
        Some((total_orig as f64 * ratio) as u64)
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Rgb};

    #[test]
    fn test_filename_sanitization_and_output_path() {
        let mut cfg = AppConfig::default();
        cfg.filename_pattern = "{name}_opt:*?".to_string();
        let out = build_output_path(Path::new("photo.png"), &cfg);
        assert_eq!(out.file_name().unwrap().to_string_lossy(), "photo_opt.webp");

        let out_png = build_output_path(Path::new("photo.webp"), &cfg);
        assert_eq!(out_png.file_name().unwrap().to_string_lossy(), "photo_opt.png");
    }

    #[test]
    fn test_lossless_webp_and_png_roundtrip() {
        let dir = std::env::temp_dir().join("webp_quick_unit_test");
        let _ = fs::create_dir_all(&dir);
        let src_png = dir.join("sample.png");

        let img = ImageBuffer::from_fn(16, 16, |x, y| Rgb([(x * 16) as u8, (y * 16) as u8, 128]));
        img.save(&src_png).expect("save sample png");

        let mut cfg = AppConfig::default();
        cfg.lossless = true;
        cfg.near_lossless = 100;
        cfg.quality = 100.0;
        cfg.method = 4;

        // PNG -> Lossless WebP
        let webp_res = convert_file(&src_png, &cfg, true).expect("convert to webp");
        assert!(webp_res.output_path.exists());
        assert!(webp_res.output_bytes > 0);

        // WebP -> PNG
        cfg.filename_pattern = "{name}_back".to_string();
        let png_res = convert_file(&webp_res.output_path, &cfg, true).expect("convert back to png");
        assert!(png_res.output_path.exists());

        // Pixel-exact verification
        let decoded = image::open(&png_res.output_path).expect("open roundtrip png").to_rgb8();
        assert_eq!(decoded.as_raw(), img.as_raw());

        let _ = fs::remove_dir_all(&dir);
    }
}
