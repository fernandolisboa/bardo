#!/usr/bin/env python3
"""Fetches the spike's imported assets, standing in for files a user brings.

- antique-camera.glb: Khronos glTF sample, CC0 1.0 (UX3D GmbH).
- canyon, gibraltar, rio: 16-bit elevation pictures cut from the public
  Terrain Tiles on AWS (terrarium encoding), each with a JSON file saying
  where it is, how wide it is in metres and what black and white mean.

Usage: assets.py <folder>. Needs numpy and Pillow.
"""
import io
import json
import math
import pathlib
import sys
import urllib.request

import numpy as np
from PIL import Image

CAMERA = (
    "https://raw.githubusercontent.com/KhronosGroup/glTF-Sample-Assets/main/"
    "Models/AntiqueCamera/glTF-Binary/AntiqueCamera.glb"
)
TILES = "https://s3.amazonaws.com/elevation-tiles-prod/terrarium/{z}/{x}/{y}.png"
# name: (west, south, east, north, zoom)
PLACES = {
    "canyon": (-112.35, 35.98, -111.95, 36.30, 12),
    "gibraltar": (-6.30, 35.60, -5.10, 36.40, 10),
    "rio": (-43.32, -23.05, -43.08, -22.87, 13),
}


def get(url):
    with urllib.request.urlopen(url, timeout=60) as answer:
        return answer.read()


def pixel(lon, lat, zoom):
    size = 256 * 2**zoom
    y = math.log(math.tan(math.pi / 4 + math.radians(lat) / 2))
    return (lon + 180) / 360 * size, (1 - y / math.pi) / 2 * size


def place(folder, name, west, south, east, north, zoom):
    left, top = pixel(west, north, zoom)
    right, bottom = pixel(east, south, zoom)
    left, top, right, bottom = map(int, (left, top, right, bottom))
    x0, y0 = left // 256, top // 256
    x1, y1 = (right - 1) // 256, (bottom - 1) // 256
    sheet = np.zeros(((y1 - y0 + 1) * 256, (x1 - x0 + 1) * 256), np.float32)
    for y in range(y0, y1 + 1):
        for x in range(x0, x1 + 1):
            tile = np.asarray(
                Image.open(io.BytesIO(get(TILES.format(z=zoom, x=x, y=y)))).convert("RGB")
            ).astype(np.float32)
            metres = tile[..., 0] * 256 + tile[..., 1] + tile[..., 2] / 256 - 32768
            row, column = (y - y0) * 256, (x - x0) * 256
            sheet[row : row + 256, column : column + 256] = metres
    cut = sheet[top - y0 * 256 : bottom - y0 * 256, left - x0 * 256 : right - x0 * 256]
    low, high = float(cut.min()), float(cut.max())
    grey = np.round((cut - low) / (high - low) * 65535).astype(np.uint16)
    Image.fromarray(grey).save(folder / f"{name}.png")
    metre = 156543.034 * math.cos(math.radians((south + north) / 2)) / 2**zoom
    facts = {
        "west": west, "south": south, "east": east, "north": north,
        "width_m": round(cut.shape[1] * metre), "height_m": round(cut.shape[0] * metre),
        "black_m": round(low, 1), "white_m": round(high, 1),
        "pixels": [cut.shape[1], cut.shape[0]],
    }
    (folder / f"{name}.json").write_text(json.dumps(facts, indent=1) + "\n")
    print(name, facts)


def main():
    folder = pathlib.Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    (folder / "antique-camera.glb").write_bytes(get(CAMERA))
    for name, box in PLACES.items():
        place(folder, name, *box)


main()
