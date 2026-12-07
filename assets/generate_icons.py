"""Rasterize the Zap Frame logo (logo 1) into the Windows icon assets.

The vector master lives in logo1_zap_frame.svg. Pillow/ImageDraw is used so the
icon can be regenerated without an external SVG renderer:

    python assets/generate_icons.py

Outputs (next to this script):
  app.ico        16, 24, 32, 48, 64, 128, 256 px, classic 32-bit DIB frames
  logo1_64.png   in-app header / window icon source
  logo1_128.png  window icon source
  logo1_256.png  large preview / marketplace icon
"""

from __future__ import annotations

import os

import numpy as np
from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
SIZES = (16, 24, 32, 48, 64, 128, 256)
SUPERSAMPLE = 8

# Palette from logo1_zap_frame.svg
BG_TOP = np.array([37, 99, 235], dtype=np.float32)     # #2563EB
BG_BOTTOM = np.array([15, 23, 42], dtype=np.float32)   # #0F172A
BOLT_TOP = np.array([254, 240, 138], dtype=np.float32)  # #FEF08A
BOLT_BOTTOM = np.array([245, 158, 11], dtype=np.float32)  # #F59E0B
WHITE = (255, 255, 255)
NAVY = (15, 23, 42)
SUN = (147, 197, 253)  # #93C5FD


def rounded_rect_mask(x, y, x0, y0, x1, y1, r):
    cx = np.clip(x, x0 + r, x1 - r)
    cy = np.clip(y, y0 + r, y1 - r)
    return (x - cx) ** 2 + (y - cy) ** 2 <= r * r


def gradient(t, start, end):
    t = np.clip(t, 0.0, 1.0)[..., None]
    return start + (end - start) * t


def composite(base: Image.Image, layer: Image.Image) -> Image.Image:
    return Image.alpha_composite(base, layer)


def new_layer(size: int) -> tuple[Image.Image, ImageDraw.ImageDraw]:
    layer = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    return layer, ImageDraw.Draw(layer)


def render(size: int) -> Image.Image:
    n = size * SUPERSAMPLE
    scale = n / 256.0

    # --- squircle background with diagonal blue -> navy gradient ---------------
    yy, xx = np.mgrid[0:n, 0:n].astype(np.float32)
    # Pixel centres expressed in the 256-unit design grid.
    x = (xx + 0.5) / scale
    y = (yy + 0.5) / scale
    inside = rounded_rect_mask(x, y, 12, 12, 244, 244, 54)
    t = ((x - 12) + (y - 12)) / (2 * 232.0)
    rgb = gradient(t, BG_TOP, BG_BOTTOM)
    rgba = np.empty((n, n, 4), dtype=np.uint8)
    rgba[..., :3] = rgb.astype(np.uint8)
    rgba[..., 3] = np.where(inside, 255, 0).astype(np.uint8)
    base = Image.fromarray(rgba, "RGBA")

    def draw_layer(render_fn) -> None:
        nonlocal base
        layer, draw = new_layer(n)
        render_fn(draw, scale)
        base = composite(base, layer)

    def rect(x0, y0, x1, y1, radius, **kwargs):
        return lambda d, s: d.rounded_rectangle(
            [x0 * s, y0 * s, x1 * s, y1 * s], radius=radius * s, **kwargs
        )

    # --- picture frame: 12% white fill, 16px white stroke ----------------------
    draw_layer(rect(46, 54, 210, 202, 26, fill=(255, 255, 255, 31)))
    # The outline is drawn inside its bbox, so expand the path by half the
    # stroke width to reproduce SVG's centred stroke.
    draw_layer(rect(38, 46, 218, 210, 34, outline=(255, 255, 255, 255), width=int(round(16 * scale))))

    # --- sun ------------------------------------------------------------------
    def sun(d, s):
        d.ellipse(
            [(88 - 14) * s, (96 - 14) * s, (88 + 14) * s, (96 + 14) * s],
            fill=SUN,
        )

    draw_layer(sun)

    # --- mountains ------------------------------------------------------------
    def mountains(d, s):
        pts = [(56, 184), (104, 128), (138, 164), (162, 140), (200, 184)]
        d.polygon([(px * s, py * s) for px, py in pts], fill=(255, 255, 255, 230))

    draw_layer(mountains)

    # --- lightning bolt: gradient fill ---------------------------------------
    bolt = [(158, 34), (106, 130), (148, 130), (128, 222), (202, 114), (158, 114)]
    mask_layer, mask_draw = new_layer(n)
    mask_draw.polygon([(px * scale, py * scale) for px, py in bolt], fill=(255, 255, 255, 255))
    mask = np.asarray(mask_layer)[..., 3] > 0

    bx0, bx1 = 106.0, 202.0
    by0, by1 = 34.0, 222.0
    # linearGradient x1=20% y1=0% x2=80% y2=100% in objectBoundingBox units.
    px0, py0 = bx0 + 0.2 * (bx1 - bx0), by0
    px1, py1 = bx0 + 0.8 * (bx1 - bx0), by1
    dx, dy = px1 - px0, py1 - py0
    bt = ((x - px0) * dx + (y - py0) * dy) / (dx * dx + dy * dy)
    bolt_rgb = gradient(bt, BOLT_TOP, BOLT_BOTTOM)

    fill = np.zeros((n, n, 4), dtype=np.uint8)
    fill[..., :3] = bolt_rgb.astype(np.uint8)
    fill[..., 3] = np.where(mask, 255, 0).astype(np.uint8)
    base = composite(base, Image.fromarray(fill, "RGBA"))

    # --- lightning bolt: 12px navy stroke with round joins --------------------
    def bolt_stroke(d, s):
        pts = [(px * s, py * s) for px, py in bolt] + [(bolt[0][0] * s, bolt[0][1] * s)]
        width = 12 * s
        d.line(pts, fill=NAVY, width=int(round(width)), joint="curve")
        r = width / 2.0
        for px, py in bolt:
            d.ellipse([px * s - r, py * s - r, px * s + r, py * s + r], fill=NAVY)

    draw_layer(bolt_stroke)

    return downsample(base, size)


def downsample(img: Image.Image, size: int) -> Image.Image:
    """Premultiplied alpha box filter: exact area average of SUPERSAMPLE x SUPERSAMPLE."""
    data = np.asarray(img, dtype=np.float64) / 255.0
    alpha = data[..., 3:4]
    premultiplied = np.concatenate([data[..., :3] * alpha, alpha], axis=2)

    n = img.width
    if n % size != 0:
        raise ValueError(f"canvas {n} is not divisible by {size}")
    step = n // size
    reduced = premultiplied.reshape(size, step, size, step, 4).mean(axis=(1, 3))

    a = reduced[..., 3:4]
    rgb = np.divide(reduced[..., :3], np.maximum(a, 1e-6))
    out = np.concatenate([np.clip(rgb, 0.0, 1.0), np.clip(a, 0.0, 1.0)], axis=2)
    return Image.fromarray((out * 255.0 + 0.5).astype(np.uint8), "RGBA")


def main() -> None:
    renders = {size: render(size) for size in SIZES}

    renders[64].save(os.path.join(HERE, "logo1_64.png"))
    renders[128].save(os.path.join(HERE, "logo1_128.png"))
    renders[256].save(os.path.join(HERE, "logo1_256.png"))

    ico_path = os.path.join(HERE, "app.ico")
    renders[256].save(
        ico_path,
        format="ICO",
        sizes=[(s, s) for s in SIZES],
        append_images=[renders[s] for s in SIZES[:-1]],
        bitmap_format="bmp",
    )

    print(f"wrote {ico_path}")
    for size in SIZES:
        print(f"  {size:>3}px  {os.path.getsize(ico_path):>7,} bytes total")


if __name__ == "__main__":
    main()
