#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# SPDX-FileCopyrightText: 2026 FantasmaGlad
from pathlib import Path

from PIL import Image

ASSETS = Path("crates/bonk/assets")
LINUX_SIZES = (16, 24, 32, 48, 64, 128, 256, 512)
WINDOWS_SIZES = (16, 24, 32, 48, 64, 128, 256)
WINDOW_SIZE = 64

logo = Image.open(ASSETS / "bonk-logo.png").convert("RGBA")
assert logo.width == logo.height, "the logo must be square"


def scaled(size):
    return logo.resize((size, size), Image.Resampling.LANCZOS)


for size in LINUX_SIZES:
    folder = ASSETS / "icons" / f"{size}x{size}"
    folder.mkdir(parents=True, exist_ok=True)
    scaled(size).save(folder / "bonk.png", optimize=True)
logo.save(ASSETS / "bonk.ico", sizes=[(size, size) for size in WINDOWS_SIZES])
logo.save(ASSETS / "bonk.icns")
Path("crates/bonk-gui/assets").mkdir(exist_ok=True)
Path("crates/bonk-gui/assets/bonk-64.rgba").write_bytes(scaled(WINDOW_SIZE).tobytes())
