"""The report's pictures, from what `pose-probe draw` drew.

    python tools/figures.py <out folder of the paid run> <cut-outs folder> <figures folder>

The cut-outs folder holds what `tools/cutout.py` made of the pictures of the
models that cannot answer with a transparent ground.
"""

import sys
from pathlib import Path

from PIL import Image

GROUND = (86, 98, 120)
POSES = ["rest", "explain", "point", "think", "surprise", "doubt"]
CHARACTERS = ["teacher", "fox", "scientist", "sailor", "detective"]


def flat(path, height=None, box=None):
    """A picture over the plain ground, cropped and scaled."""
    picture = Image.open(path).convert("RGBA")
    ground = Image.new("RGBA", picture.size, GROUND + (255,))
    ground.alpha_composite(picture)
    picture = ground.convert("RGB")
    if box:
        picture = picture.crop(box)
    if height:
        picture = picture.resize((round(height * picture.width / picture.height), height), Image.LANCZOS)
    return picture


def row(pictures):
    sheet = Image.new("RGB", (sum(p.width for p in pictures), max(p.height for p in pictures)), GROUND)
    x = 0
    for picture in pictures:
        sheet.paste(picture, (x, 0))
        x += picture.width
    return sheet


def stack(pictures):
    sheet = Image.new("RGB", (max(p.width for p in pictures), sum(p.height for p in pictures)), GROUND)
    y = 0
    for picture in pictures:
        sheet.paste(picture, (0, y))
        y += picture.height
    return sheet


def head(folder, name):
    """The head of a pose or of one of its mouth edits, by the pose's alpha."""
    alpha = Image.open(folder / "pose-rest.png").getchannel("A")
    left, top, right, _ = alpha.getbbox()
    side = round((right - left) * 0.62)
    middle = (left + right) // 2
    top = max(top - 10, 0)
    return flat(folder / name, 300, (middle - side // 2, top, middle + side // 2, top + side))


def main() -> None:
    out, cuts, figures = (Path(arg) for arg in sys.argv[1:4])
    figures.mkdir(parents=True, exist_ok=True)
    save = lambda picture, name: picture.save(figures / name, quality=84, optimize=False)
    for who in CHARACTERS:
        folder = out / "nb3" / who
        names = [f"pose-{pose}.png" for pose in POSES] + ["pose-point-redo.png"]
        save(row([flat(folder / name, 400) for name in names]), f"poses-{who}.jpg")
        save(flat(folder / "sheet.png", 720), f"sheet-{who}.jpg")
    mouths = ["pose-rest.png", "mouth-rest-small.png", "mouth-rest-wide.png", "mouth-rest-round.png"]
    heads = [row([head(out / "nb3" / who, name) for name in mouths]) for who in CHARACTERS]
    save(row([stack(heads[:3]), stack(heads[3:])]), "mouths.jpg")
    save(flat(out / "nb3" / "scientist" / "mouth-strip.png", 420), "mouth-strip-scientist.jpg")
    for who in ["teacher", "scientist"]:
        save(row([flat(cuts / f"{who}-pose-{pose}.png", 400) for pose in POSES]), f"cutout-{who}.jpg")
    picture = Image.open(cuts / "scientist-pose-surprise.png")
    w, h = picture.size
    zoom = [
        flat(cuts / "scientist-pose-surprise.png", 520, (round(w * 0.3), round(h * 0.1), round(w * 0.7), round(h * 0.36))),
        flat(cuts / "scientist-pose-surprise.png", 520, (round(w * 0.6), round(h * 0.3), round(w * 0.9), round(h * 0.5))),
    ]
    save(row(zoom), "cutout-zoom.jpg")
    others = [
        flat(out / "nb2" / "scientist" / "sheet.png", 420),
        flat(out / "pro" / "fox" / "sheet.png", 420),
        flat(out / "pro" / "sailor" / "sheet.png", 420),
    ]
    save(stack([row(others[:2]), others[2]]), "sheets-other-models.jpg")


if __name__ == "__main__":
    main()
