"""Reads the pixels around each card of the shadows steps.

    python tools/shadows.py <out-folder> [<other-out-folder>]

With one folder it prints, for each shadow, the colors on a line down from
the card's lower edge, up from its upper edge and out from its right edge.
With two (one walk's output on each system) it compares every pixel in a
band around each card and prints the largest difference of a channel, out
of 255, and how many pixels differ by more than one level.
"""

import json
import sys
from pathlib import Path

from PIL import Image

STEPS = ("shadows-light", "shadows-dark")
# Wider than the widest blur and offset the probe draws.
BAND = 40


def cards(folder, step):
    measures = json.loads((folder / f"{step}.json").read_text())["measures"]
    scale = measures["window"]["scale"]
    return {
        key.removeprefix("shadow."): [round(box[side] * scale) for side in "xywh"]
        for key, box in measures.items()
        if key.startswith("shadow.")
    }


def lines(folder):
    for step in STEPS:
        image = Image.open(folder / f"{step}.png").convert("RGB")
        print(step)
        for name, (x, y, w, h) in cards(folder, step).items():
            middle = x + w // 2
            show = lambda points: " ".join("%02x%02x%02x" % image.getpixel(point) for point in points)
            print(f"  {name}")
            print("    below +1 +4 +7 +10 +16 +24 +36:", show((middle, y + h + d) for d in (1, 4, 7, 10, 16, 24, 36)))
            print("    above -2 -6 -12:               ", show((middle, y - d) for d in (2, 6, 12)))
            print("    right +2 +6 +10:               ", show((x + w + d, y + h // 2) for d in (2, 6, 10)))


def compare(first, second):
    for step in STEPS:
        one = Image.open(first / f"{step}.png").convert("RGB")
        other = Image.open(second / f"{step}.png").convert("RGB")
        print(step)
        for name, (x, y, w, h) in cards(first, step).items():
            largest, over_one = 0, 0
            for px in range(max(x - BAND, 0), min(x + w + BAND, one.width)):
                for py in range(max(y - BAND, 0), min(y + h + BAND, one.height)):
                    # The card's own face is not shadow.
                    if x <= px < x + w and y <= py < y + h:
                        continue
                    apart = max(abs(a - b) for a, b in zip(one.getpixel((px, py)), other.getpixel((px, py))))
                    largest = max(largest, apart)
                    over_one += apart > 1
            print(f"  {name}: largest difference {largest}, {over_one} pixels over one level")


if __name__ == "__main__":
    folders = [Path(argument) for argument in sys.argv[1:]]
    if len(folders) == 1:
        lines(folders[0])
    elif len(folders) == 2:
        compare(*folders)
    else:
        sys.exit(__doc__)
