#!/usr/bin/env python3
"""Build a macOS .icns container from the app's generated PNG icon sizes."""

from __future__ import annotations

import struct
import sys
from pathlib import Path


if len(sys.argv) != 3:
    raise SystemExit("usage: build-icns.py ICON_ASSET_DIR OUTPUT.icns")

asset_dir = Path(sys.argv[1])
output = Path(sys.argv[2])
app_id = "ai.storyteller.scrupulous-studio"
icons = [
    ("icp4", f"hicolor/16x16/apps/{app_id}.png", 16),
    ("icp5", f"hicolor/32x32/apps/{app_id}.png", 32),
    ("icp6", f"hicolor/48x48/apps/{app_id}.png", 48),
    ("ic07", f"hicolor/128x128/apps/{app_id}.png", 128),
    ("ic08", f"hicolor/256x256/apps/{app_id}.png", 256),
    ("ic09", f"hicolor/512x512/apps/{app_id}.png", 512),
    ("ic10", "scrupulous-1024.png", 1024),
    ("ic11", f"hicolor/32x32/apps/{app_id}.png", 32),
    ("ic12", f"hicolor/64x64/apps/{app_id}.png", 64),
    ("ic13", f"hicolor/256x256/apps/{app_id}.png", 256),
    ("ic14", f"hicolor/512x512/apps/{app_id}.png", 512),
]

chunks = []
for chunk_type, relative_path, expected_side in icons:
    png = (asset_dir / relative_path).read_bytes()
    if len(png) < 24 or not png.startswith(b"\x89PNG\r\n\x1a\n"):
        raise SystemExit(f"not a PNG: {relative_path}")
    width, height = struct.unpack(">II", png[16:24])
    if (width, height) != (expected_side, expected_side):
        raise SystemExit(
            f"{relative_path}: expected {expected_side}x{expected_side}, got {width}x{height}"
        )
    chunks.append(chunk_type.encode("ascii") + struct.pack(">I", len(png) + 8) + png)

body = b"".join(chunks)
output.parent.mkdir(parents=True, exist_ok=True)
temporary = output.with_suffix(output.suffix + ".tmp")
temporary.write_bytes(b"icns" + struct.pack(">I", len(body) + 8) + body)
temporary.replace(output)
