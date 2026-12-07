<p align="center">
  <img src="assets/logo1_256.png" width="104" alt="WebPQuick logo">
</p>

<h1 align="center">WebPQuick</h1>

<p align="center">
  A fast, native Windows app for converting images to WebP — and WebP back to PNG.<br>
  Fluent-inspired UI · Rust + libwebp · portable single executable
</p>

<p align="center">
  <img alt="Windows 10/11" src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D4">
  <img alt="Version 2.1.0" src="https://img.shields.io/badge/version-2.1.0-2563EB">
  <img alt="Built with Rust" src="https://img.shields.io/badge/built%20with-Rust-CE422B">
</p>

<table>
  <tr>
    <td><img src="assets/screenshot-settings.png" width="380" alt="WebPQuick settings"></td>
    <td><img src="assets/screenshot-convert.png" width="380" alt="WebPQuick conversion queue"></td>
  </tr>
</table>

## Download

Grab the latest portable build:

- **GitHub:** [github.com/mwolfinspace/WebPQuick/releases/latest](https://github.com/mwolfinspace/WebPQuick/releases/latest)
- **Gitea:** [gitea.xedryk.top/xedryk/WebPQuick/releases](https://gitea.xedryk.top/xedryk/WebPQuick/releases)

`WebPQuick.exe` is self-contained: no installer, no runtime, no dependencies.
Settings live in `%APPDATA%\WebPQuick`.

> The build is unsigned, so Windows SmartScreen may warn on first launch.
> Choose **More info → Run anyway**.

## Features

- **WebP ↔ PNG** — any common image to WebP, or WebP back to PNG.
- **Lossless or lossy** — pixel-exact output, or tuned quality/effort presets for much smaller files.
- **Batch conversion** — drag and drop files or folders; images are processed in parallel across all CPU cores.
- **Explorer integration** — optional right-click menu for images and folders, with multi-selection merged into one batch.
- **Silent mode** — right-click conversions use saved defaults without opening a window.
- **Live size estimate** — see the expected output size before converting.
- **Fluent UI** — Segoe UI, rounded cards, light/dark theme that can follow Windows.
- **Portable** — one executable; no installer or background service.

## Quick start

1. Download and run `WebPQuick.exe`.
2. Drag images or folders onto the window — or click **Choose files…**.
3. Pick lossless/lossy settings and click **Convert**.
4. To add the Explorer menu, open **Windows right-click menu** and click **Add to context menu**.

After that, right-click one or more images in Explorer and choose
**Convert with WebPQuick**. Multiple files are collected into a single batch.

## Supported formats

**Input:** PNG, JPG/JPEG, BMP, GIF, TIFF, ICO, TGA, QOI, PNM/PPM/PGM/PBM, WebP

**Output:** WebP (from any input) or PNG (from WebP)

## Build from source

Requirements: Rust stable on Windows 10/11 with the MSVC toolchain
(`rc.exe` is used to embed the icon).

```powershell
git clone https://github.com/mwolfinspace/WebPQuick.git
cd WebPQuick
cargo build --release
```

The binary is written to `target\release\webp_quick.exe`.

The app icon is compiled in from `assets/app.ico`. To regenerate the icon from
the vector master:

```powershell
python assets/generate_icons.py   # needs Pillow + numpy
cargo build --release
```

## Project layout

```
src/main.rs        entry point, CLI/IPC, window setup
src/ui.rs          Fluent UI, queue, settings, action bar
src/converter.rs   decode/encode pipeline, parallel batches, estimates
src/theme.rs       palettes, fonts, scrollbars, window icon
src/config.rs      persisted settings
src/registry.rs    Explorer right-click integration
src/ipc.rs         single-instance batching
assets/            logo, icon source, generated .ico/.png, screenshots
build.rs           embeds the Windows icon and version metadata
```

## Notes

- Tested on Windows 10/11 x64.
- Lossless mode is on by default. For photos, turn it off and use quality 80–90
  with method 4–6 for a good size/quality balance.
- Built with [eframe/egui](https://github.com/emilk/egui), [libwebp](https://chromium.googlesource.com/webm/libwebp)
  (via the [`webp`](https://crates.io/crates/webp) crate) and [Rayon](https://github.com/rayon-rs/rayon).
- Icon artwork: `assets/logo1_zap_frame.svg` (“Zap Frame”).
