"""Generates the application icon set from the source logo image.

Usage:
    python scripts/generate-icons.py <source.png> <project-root>

Outputs:
    src-tauri/icons/32x32.png
    src-tauri/icons/128x128.png
    src-tauri/icons/128x128@2x.png
    src-tauri/icons/icon.png          (512x512 master)
    src-tauri/icons/icon.ico          (16/24/32/48/64/128/256)
    src/assets/logo.png               (256x256, used by the sidebar)
    public/favicon.png                (64x64, used by index.html)

The source logo is a wide mark on a transparent canvas. It is cropped to its
visible bounds, alpha-cleaned (removes near-transparent speckle noise), placed
on a square canvas with a small margin, then downscaled with premultiplied
alpha to avoid dark fringes.
"""

from __future__ import annotations

import sys
from pathlib import Path

import numpy as np
from PIL import Image

ICO_SIZES = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
MARGIN_RATIO = 0.06  # margin around the mark on the square canvas


def clean_alpha(image: Image.Image) -> Image.Image:
    """Removes low-alpha noise and normalizes near-opaque alpha to 255."""
    rgba = np.array(image.convert("RGBA"), dtype=np.float32)
    alpha = rgba[:, :, 3]

    low, high = 8.0, 240.0
    cleaned = np.clip((alpha - low) * (255.0 / (high - low)), 0.0, 255.0)
    rgba[:, :, 3] = cleaned
    return Image.fromarray(rgba.astype(np.uint8), mode="RGBA")


def crop_to_content(image: Image.Image) -> Image.Image:
    alpha = np.array(image.getchannel("A"))
    ys, xs = np.where(alpha > 0)
    if len(xs) == 0:
        raise SystemExit("source image has no visible pixels")
    box = (int(xs.min()), int(ys.min()), int(xs.max()) + 1, int(ys.max()) + 1)
    return image.crop(box)


def to_square(image: Image.Image, margin_ratio: float = MARGIN_RATIO) -> Image.Image:
    width, height = image.size
    side = max(width, height)
    side = int(round(side * (1.0 + 2.0 * margin_ratio)))
    canvas = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    offset = ((side - width) // 2, (side - height) // 2)
    canvas.paste(image, offset)
    return canvas


def resize_rgba(image: Image.Image, size: int) -> Image.Image:
    """Resizes RGBA with premultiplied alpha to avoid dark edge fringes."""
    rgba = np.array(image.convert("RGBA"), dtype=np.float32)
    alpha = rgba[:, :, 3:4] / 255.0
    premultiplied = np.concatenate([rgba[:, :, :3] * alpha, rgba[:, :, 3:4]], axis=2)
    channels = []
    for index in range(4):
        channel = Image.fromarray(np.clip(premultiplied[:, :, index], 0, 255).astype(np.uint8), mode="L")
        channels.append(channel.resize((size, size), Image.LANCZOS))
    resized = np.stack([np.array(channel, dtype=np.float32) for channel in channels], axis=2)
    out_alpha = resized[:, :, 3:4]
    out_rgb = np.where(out_alpha > 0, resized[:, :, :3] * 255.0 / np.maximum(out_alpha, 1.0), 0.0)
    out = np.concatenate([np.clip(out_rgb, 0, 255), out_alpha], axis=2).astype(np.uint8)
    return Image.fromarray(out, mode="RGBA")


def main() -> None:
    if len(sys.argv) != 3:
        raise SystemExit("usage: python scripts/generate-icons.py <source.png> <project-root>")

    source = Path(sys.argv[1])
    root = Path(sys.argv[2])
    icons_dir = root / "src-tauri" / "icons"
    assets_dir = root / "src" / "assets"
    public_dir = root / "public"
    for directory in (icons_dir, assets_dir, public_dir):
        directory.mkdir(parents=True, exist_ok=True)

    image = Image.open(source).convert("RGBA")
    cleaned = clean_alpha(image)
    cropped = crop_to_content(cleaned)
    square = to_square(cropped)

    master = resize_rgba(square, 1024)
    master.save(icons_dir / "icon.png")

    resize_rgba(square, 32).save(icons_dir / "32x32.png")
    resize_rgba(square, 128).save(icons_dir / "128x128.png")
    resize_rgba(square, 256).save(icons_dir / "128x128@2x.png")

    ico_frames = [resize_rgba(square, size) for size, _ in ICO_SIZES]
    ico_frames[-1].save(icons_dir / "icon.ico", format="ICO", sizes=ICO_SIZES, append_images=ico_frames[:-1])

    resize_rgba(square, 256).save(assets_dir / "logo.png")
    resize_rgba(square, 64).save(public_dir / "favicon.png")

    print(f"source crop: {cropped.size}, square canvas: {square.size}")
    for path in [
        icons_dir / "icon.png",
        icons_dir / "32x32.png",
        icons_dir / "128x128.png",
        icons_dir / "128x128@2x.png",
        icons_dir / "icon.ico",
        assets_dir / "logo.png",
        public_dir / "favicon.png",
    ]:
        print(f"wrote {path.relative_to(root)} ({path.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
