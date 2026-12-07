use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

/// Official libwebp content-aware visual optimization models.
/// Tuned to maximize perceptual quality at the smallest file size per image category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WebpPresetModel {
    Default,
    Photo,
    Picture,
    Drawing,
    Icon,
    Text,
}

impl WebpPresetModel {
    pub fn all() -> &'static [WebpPresetModel] {
        &[
            Self::Default,
            Self::Photo,
            Self::Picture,
            Self::Drawing,
            Self::Icon,
            Self::Text,
        ]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Default => "Default (Balanced all-purpose)",
            Self::Photo => "Photo (Natural scenes, outdoor, cameras)",
            Self::Picture => "Picture (Digital art, indoor portraits)",
            Self::Drawing => "Drawing (Line art, high-contrast graphics)",
            Self::Icon => "Icon (Small colorful sprites, avatars)",
            Self::Text => "Text (Sharp edges, UI screenshots, docs)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PngCompressionLevel {
    Fast,
    Default,
    Best,
}

impl PngCompressionLevel {
    pub fn all() -> &'static [PngCompressionLevel] {
        &[Self::Fast, Self::Default, Self::Best]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Fast => "Fast (Larger file, instant)",
            Self::Default => "Balanced (Recommended)",
            Self::Best => "Best (Smallest PNG, slower)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    pub fn all() -> &'static [ThemeMode] {
        &[Self::System, Self::Light, Self::Dark]
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::System => "Follow Windows",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub lossless: bool,
    pub quality: f32,                       // Lossy quality (1-100) or Lossless effort (0-100)
    pub method: i32,                        // 0 (fastest) ..= 6 (smallest size / best compression)
    pub near_lossless: i32,                 // 100 = pure lossless, 60-99 = visually identical smaller size
    pub preset: WebpPresetModel,            // Visual optimization algorithm model
    pub pass: i32,                          // 1..=10 entropy analysis passes (lossy)
    pub sharp_yuv: bool,                    // Sharp YUV conversion (prevents color bleeding on edges)
    pub exact_alpha: bool,                  // Preserve RGB values under fully transparent pixels
    pub png_compression: PngCompressionLevel,
    pub filename_pattern: String,           // Token: {name}
    pub delete_original: bool,              // Delete source only after verified write
    pub silent_mode: bool,                  // Skip popup on right-click and use saved defaults
    pub recursive_folders: bool,            // Scan subfolders when right-clicking a directory
    pub theme: ThemeMode,                   // Follow Windows, always light, or always dark
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            lossless: false,
            quality: 82.0,
            method: 6,
            near_lossless: 100,
            preset: WebpPresetModel::Default,
            pass: 6,
            sharp_yuv: true,
            exact_alpha: false,
            png_compression: PngCompressionLevel::Default,
            filename_pattern: "{name}".to_string(),
            delete_original: false,
            silent_mode: false,
            recursive_folders: false,
            theme: ThemeMode::System,
        }
    }
}

impl AppConfig {
    fn config_path() -> Option<PathBuf> {
        ProjectDirs::from("com", "WebPQuick", "WebPQuick").map(|d| {
            let dir = d.config_dir();
            let _ = fs::create_dir_all(dir);
            dir.join("config.json")
        })
    }

    pub fn load() -> Self {
        Self::config_path()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = Self::config_path().ok_or("Could not resolve %APPDATA% config directory")?;
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, json).map_err(|e| e.to_string())
    }
}

/// Strips Windows-forbidden filename characters and guarantees a non-empty stem.
pub fn sanitize_filename_stem(raw: &str, fallback: &str) -> String {
    const FORBIDDEN: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];
    let cleaned: String = raw
        .chars()
        .filter(|c| !FORBIDDEN.contains(c) && !c.is_control())
        .collect();
    let trimmed = cleaned.trim().trim_end_matches('.');
    if trimmed.is_empty() {
        fallback.to_string()
    } else {
        trimmed.to_string()
    }
}
