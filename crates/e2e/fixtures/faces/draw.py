#!/usr/bin/env python3
"""Draws the people of the films in `src/seed/stage/talk.rs`: two faces, each with
its mouth closed and open. They are nobody, and like enough to a face that
Bardo's own models find and follow them.

    pip install numpy pillow && python3 crates/e2e/fixtures/faces/draw.py
"""
from pathlib import Path

import numpy as np
from PIL import Image

HERE = Path(__file__).parent
WIDTH, HEIGHT, FINER = 240, 312, 2


def face(mouth, skin, hair, shirt, beard=False):
    w, h = WIDTH * FINER, HEIGHT * FINER
    y, x = np.mgrid[0:h, 0:w].astype(float)
    x, y = (x / w - 0.5) * 2, y / h
    picture, solid = np.zeros((h, w, 3)), np.zeros((h, w))
    skin = np.array(skin, float)

    def put(mask, colour):
        nonlocal picture, solid
        mask = np.clip(mask, 0, 1)
        picture = picture * (1 - mask[..., None]) + np.asarray(colour) * mask[..., None]
        solid = np.maximum(solid, mask)

    def round_(cx, cy, rx, ry, soft=0.06):
        return (1 - np.hypot((x - cx) / rx, (y - cy) / ry)) / soft + 0.5

    put(round_(0, 1.08, 0.95, 0.28), shirt)
    put(round_(0, 0.80, 0.26, 0.20), skin * 0.78)
    put(round_(0, 0.38, 0.66, 0.36), hair)
    light = np.clip(1.05 - 0.35 * abs(x + 0.15) - 0.25 * abs(y - 0.42), 0.5, 1.1)
    put(round_(0, 0.47, 0.52, 0.33), light[..., None] * skin)
    for side in (-1, 1):
        put(round_(side * 0.54, 0.48, 0.07, 0.06), skin * 0.8)
        put(round_(side * 0.22, 0.425, 0.15, 0.045, 0.5) * 0.5, skin * 0.55)
        put(round_(side * 0.22, 0.43, 0.105, 0.024, 0.15), (240, 236, 230))
        put(round_(side * 0.22, 0.43, 0.05, 0.024, 0.15), (60, 40, 30))
        put(round_(side * 0.22, 0.43, 0.022, 0.011, 0.2), (8, 8, 8))
        put(round_(side * 0.22, 0.408, 0.12, 0.009, 0.4), (40, 25, 20))
        put(round_(side * 0.22, 0.372, 0.15, 0.013, 0.4), hair)
        put(round_(side * 0.05, 0.575, 0.03, 0.010, 0.4), skin * 0.35)
    put(round_(0.05, 0.50, 0.045, 0.085, 0.9) * 0.35, skin * 0.6)
    put(round_(0, 0.592, 0.12, 0.012, 0.9) * 0.5, skin * 0.6)
    if beard:
        put(round_(0, 0.73, 0.27, 0.06, 0.4) * 0.6, hair)
    put(round_(0, 0.665 + 0.02 * mouth, 0.19, 0.022 + 0.035 * mouth, 0.2), (165, 70, 70))
    put(round_(0, 0.665 + 0.02 * mouth, 0.15, 0.004 + 0.027 * mouth, 0.3), (50, 15, 18))
    put(round_(0, 0.72 + 0.03 * mouth, 0.14, 0.012, 0.9) * 0.4, skin * 0.65)
    picture = picture / np.maximum(solid, 0.01)[..., None]
    drawn = np.dstack([picture.clip(0, 255), solid.clip(0, 1) * 255]).astype("uint8")
    return Image.fromarray(drawn, "RGBA").resize((WIDTH, HEIGHT), Image.LANCZOS)


PEOPLE = {
    "host": dict(skin=(214, 160, 126), hair=(58, 38, 28), shirt=(60, 90, 130)),
    "guest": dict(skin=(172, 118, 84), hair=(24, 20, 22), shirt=(150, 92, 48), beard=True),
}
if __name__ == "__main__":
    for name, looks in PEOPLE.items():
        for mouth, said in ((0, "quiet"), (1, "speaking")):
            face(mouth, **looks).save(HERE / f"{name}-{said}.png", optimize=True)
