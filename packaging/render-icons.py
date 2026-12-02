#!/usr/bin/env python3
"""Renders packaging/icons/hicolor/scalable/apps/dev.lmux.app.svg to PNGs (needs python3-gi + the gdk-pixbuf SVG loader)."""
import gi

gi.require_version("GdkPixbuf", "2.0")
from gi.repository import GdkPixbuf  # noqa: E402
from pathlib import Path  # noqa: E402

ROOT = Path(__file__).resolve().parent / "icons" / "hicolor"
SVG = ROOT / "scalable" / "apps" / "dev.lmux.app.svg"
SIZES = [16, 22, 24, 32, 48, 64, 128, 256, 512]

for s in SIZES:
    pix = GdkPixbuf.Pixbuf.new_from_file_at_size(str(SVG), s, s)
    out = ROOT / f"{s}x{s}" / "apps"
    out.mkdir(parents=True, exist_ok=True)
    pix.savev(str(out / "dev.lmux.app.png"), "png", [], [])
    print("wrote", out / "dev.lmux.app.png", pix.get_width(), pix.get_height())
