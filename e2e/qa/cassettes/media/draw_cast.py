#!/usr/bin/env python3
"""Draws the cast of the journeys' plan `scenes-plan`, flat and plain: the
engineer, her blue mug and what else is on her desk, each alone, her three views, and the scenes that
show them. What comes back is drawn by the same lines everywhere, so that a
scene with the older mug or cardigan is told from one with the new.

    python3 e2e/qa/cassettes/media/draw_cast.py
"""
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).parent
SKIN, HAIR, WALL, DESK, SCREEN, LINE = (224, 180, 150), (168, 170, 176), (38, 46, 58), (92, 74, 60), (22, 60, 44), (120, 230, 160)
BEIGE, WHITE = (206, 184, 148), (240, 240, 236)
BLUE, RED = (36, 82, 176), (184, 52, 44)
GROUND = (222, 222, 218)


def mug(pen, x, y, size, ink):
    """A squat enamel mug with a white rim and a chip on its handle; `x`, `y` is its middle."""
    w, h = size, size * 0.9
    pen.ellipse([x + w * 0.3, y - h * 0.3, x + w * 0.85, y + h * 0.3], outline=ink, width=int(size * 0.11))
    pen.ellipse([x + w * 0.74, y - h * 0.1, x + w * 0.84, y + h * 0.04], fill=WHITE)
    pen.rounded_rectangle([x - w / 2, y - h / 2, x + w / 2, y + h / 2], size * 0.08, fill=ink)
    pen.rectangle([x - w / 2, y - h / 2, x + w / 2, y - h / 2 + size * 0.09], fill=WHITE)


def engineer(pen, x, y, size, cardigan, view="front"):
    """Her head and shoulders; `x`, `y` is the middle of her face."""
    s = size
    pen.ellipse([x - s * 0.22, y - s * 0.95, x + s * 0.22, y - s * 0.55], fill=HAIR)
    pen.polygon([(x - s * 1.05, y + s * 2.6), (x - s * 0.8, y + s * 0.85), (x + s * 0.8, y + s * 0.85), (x + s * 1.05, y + s * 2.6)], fill=cardigan)
    pen.rectangle([x - s * 0.18, y + s * 0.4, x + s * 0.18, y + s * 0.95], fill=SKIN)
    pen.ellipse([x - s * 0.52, y - s * 0.68, x + s * 0.52, y + s * 0.5], fill=HAIR)
    if view == "back":
        return
    pen.ellipse([x - s * 0.4, y - s * 0.48, x + s * 0.4, y + s * 0.62], fill=SKIN)
    pen.polygon([(x - s * 0.24, y + s * 0.85), (x + s * 0.24, y + s * 0.85), (x, y + s * 1.7)], fill=WHITE)
    for side in (-1, 1):
        at = x + side * s * 0.19
        pen.ellipse([at - s * 0.15, y - s * 0.12, at + s * 0.15, y + s * 0.18], outline=(40, 40, 44), width=max(2, int(s * 0.03)))
        pen.ellipse([at - s * 0.03, y, at + s * 0.03, y + s * 0.06], fill=(40, 40, 44))
    pen.line([x - s * 0.1, y + s * 0.4, x + s * 0.1, y + s * 0.4], fill=(150, 84, 76), width=max(2, int(s * 0.04)))


def sheet_of_paper(width, height, ground=GROUND):
    picture = Image.new("RGB", (width * 2, height * 2), ground)
    return picture, ImageDraw.Draw(picture)


def save(picture, name):
    half = picture.resize((picture.width // 2, picture.height // 2), Image.LANCZOS)
    half.quantize(64, dither=Image.Dither.NONE).save(HERE / name, optimize=True)


def alone(name, draw, width=600, height=900):
    picture, pen = sheet_of_paper(width, height)
    draw(pen, width, height)
    save(picture, name)


def scene(name, ink=None, cardigan=None, dawn=False, flat=True, with_compass=False):
    """An upright scene of the control room: a round screen, and who and what is in it."""
    picture, pen = sheet_of_paper(720, 1280, (196, 150, 120) if dawn else WALL)
    w, h = picture.size
    pen.ellipse([w * 0.08, h * 0.08, w * 0.62, h * 0.08 + w * 0.54], fill=SCREEN, outline=(70, 80, 84), width=24)
    middle = h * 0.08 + w * 0.27
    points = [(w * 0.13, middle), (w * 0.57, middle)] if flat else [(w * 0.13, middle), (w * 0.28, middle), (w * 0.34, middle - 150), (w * 0.4, middle + 110), (w * 0.45, middle), (w * 0.57, middle)]
    pen.line(points, fill=LINE, width=14, joint="curve")
    if cardigan:
        engineer(pen, w * 0.6, h * 0.47, w * 0.24, cardigan)
    pen.rectangle([0, h * 0.78, w, h], fill=DESK)
    if ink:
        mug(pen, w * 0.28, h * 0.74, w * 0.22, ink)
    if with_compass:
        compass(pen, w * 0.72, h * 0.86, w * 0.1)
    save(picture, name)


def headphones(pen, w, h):
    pen.arc([w * 0.5, h * 0.45, w * 1.5, h * 1.45], 180, 360, fill=(34, 34, 38), width=60)
    for x in (w * 0.44, w * 1.32):
        pen.rounded_rectangle([x, h * 0.88, x + w * 0.24, h * 1.36], 50, fill=(34, 34, 38))
    pen.line([(w * 0.56, h * 1.36), (w * 0.5, h * 1.6), (w * 0.9, h * 1.66), (w * 0.8, h * 1.8)], fill=(130, 130, 134), width=18, joint="curve")


def notebook(pen, w, h):
    pen.rectangle([w * 0.55, h * 0.4, w * 1.4, h * 1.6], fill=(52, 104, 74))
    pen.rectangle([w * 0.55, h * 0.4, w * 0.68, h * 1.6], fill=(34, 70, 50))
    pen.line([(w * 1.5, h * 0.5), (w * 1.5, h * 1.3)], fill=(214, 170, 70), width=26)
    pen.line([(w * 1.5, h * 0.5), (w * 1.4, h * 0.46)], fill=(180, 180, 176), width=8)


def radio(pen, w, h):
    pen.line([(w * 1.35, h * 0.8), (w * 1.52, h * 0.5), (w * 1.44, h * 0.3)], fill=(130, 130, 134), width=16, joint="curve")
    pen.rounded_rectangle([w * 0.45, h * 0.78, w * 1.55, h * 1.45], 50, fill=(236, 224, 190))
    pen.ellipse([w * 1.1, h * 0.9, w * 1.44, h * 1.24], fill=(120, 84, 60))
    for n in range(5):
        pen.line([(w * 0.56, h * (0.92 + n * 0.09)), (w * 1.0, h * (0.92 + n * 0.09))], fill=(120, 84, 60), width=14)


def compass(pen, x, y, r):
    """An old brass compass, `r` from its middle to its edge, with its lid open and a crack across the glass."""
    brass, dark = (186, 142, 62), (120, 86, 34)
    pen.ellipse([x - r, y - r * 2.7, x + r, y - r * 0.7], fill=dark, outline=brass, width=int(r * 0.07))
    pen.ellipse([x - r, y - r, x + r, y + r], fill=WHITE, outline=brass, width=int(r * 0.16))
    pen.polygon([(x, y - r * 0.75), (x + r * 0.14, y), (x - r * 0.14, y)], fill=RED)
    pen.polygon([(x, y + r * 0.75), (x + r * 0.14, y), (x - r * 0.14, y)], fill=(60, 64, 72))
    pen.line([(x - r * 0.7, y - r * 0.3), (x - r * 0.1, y + r * 0.1), (x + r * 0.6, y + r * 0.5)], fill=(150, 150, 150), width=max(2, int(r * 0.03)))


def bridge(pen, w, h):
    """A starship's bridge: a wide window onto the stars over curved blue consoles."""
    w, h = w * 2, h * 2
    pen.rectangle([0, 0, w, h], fill=(20, 26, 44))
    pen.rounded_rectangle([w * 0.04, h * 0.08, w * 0.96, h * 0.56], 60, fill=(6, 8, 18), outline=(74, 92, 130), width=24)
    for n in range(60):
        x, y = w * (0.08 + (n * 37 % 84) / 100), h * (0.12 + (n * 53 % 40) / 100)
        pen.ellipse([x - 6, y - 6, x + 6, y + 6], fill=WHITE)
    for at, ink in ((0.7, (38, 74, 140)), (0.82, (28, 54, 106))):
        pen.ellipse([-w * 0.2, h * at, w * 1.2, h * (at + 0.7)], fill=ink, outline=(96, 170, 230), width=14)


def captain(name, hand):
    """Captain Vega whole, on nothing, as a pose sheet asks; `hand` is where her left hand goes."""
    picture = Image.new("RGBA", (864 * 2, 1152 * 2))
    pen = ImageDraw.Draw(picture)
    navy, dark = (31, 42, 90), (43, 47, 58)
    pen.rounded_rectangle([700, 1440, 850, 2290], 40, fill=dark)
    pen.rounded_rectangle([880, 1440, 1030, 2290], 40, fill=dark)
    pen.line([(1040, 800), hand], fill=navy, width=110, joint="curve")
    pen.ellipse([hand[0] - 62, hand[1] - 62, hand[0] + 62, hand[1] + 62], fill=SKIN)
    pen.line([(690, 800), (620, 1400)], fill=navy, width=110)
    pen.ellipse([558, 1360, 682, 1484], fill=SKIN)
    pen.rounded_rectangle([640, 690, 1090, 1540], 90, fill=navy)
    pen.ellipse([940, 820, 1030, 910], fill=(206, 160, 70))
    pen.rectangle([810, 590, 920, 720], fill=SKIN)
    pen.ellipse([665, 170, 1065, 560], fill=(200, 200, 208))
    pen.ellipse([700, 250, 1030, 640], fill=SKIN)
    for at in (795, 935):
        pen.ellipse([at - 16, 420, at + 16, 456], fill=dark)
    pen.line([820, 560, 910, 560], fill=(138, 59, 59), width=14)
    picture.resize((864, 1152), Image.LANCZOS).save(HERE / name, optimize=True)


captain("cast-captain.png", (1110, 1400))
alone("cast-engineer.png", lambda pen, w, h: engineer(pen, w, h * 0.7, w * 0.62, BEIGE))
alone("cast-mug.png", lambda pen, w, h: mug(pen, w * 0.95, h, w * 0.9, BLUE), 600, 600)
alone("cast-mug-red.png", lambda pen, w, h: mug(pen, w * 0.95, h, w * 0.9, RED), 600, 600)

for name, thing in (("headphones", headphones), ("notebook", notebook), ("radio", radio)):
    alone(f"cast-{name}.png", thing, 600, 600)


def views(pen, w, h):
    engineer(pen, w * 0.34, h * 0.55, h * 0.36, BEIGE)
    engineer(pen, w, h * 0.55, h * 0.36, BEIGE, "back")
    engineer(pen, w * 1.64, h * 0.95, h * 0.86, BEIGE)


alone("cast-engineer-sheet.png", views, 1280, 720)
scene("cast-scene-room.png")
scene("cast-scene-blue.png", BLUE, BEIGE)
scene("cast-scene-red.png", RED, BEIGE)
scene("cast-scene-words.png", (64, 120, 196), BEIGE)
alone("cast-compass.png", lambda pen, w, h: compass(pen, w, h * 1.24, w * 0.52))
scene("cast-scene-compass.png", None, BEIGE, dawn=True, with_compass=True)
scene("cast-scene-both.png", BLUE, BEIGE, with_compass=True)
alone("cast-bridge.png", bridge, 1280, 1280)
