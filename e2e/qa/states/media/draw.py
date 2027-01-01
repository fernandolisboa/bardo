"""Draws the product's pictures the states use: a lamp cut out, in a photo and
in a photo too small for the frame, and its app on a phone and on a computer."""
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).parent
BRASS, DARK, CREAM, NIGHT = (201, 151, 62), (28, 122, 128), (250, 240, 214), (24, 30, 42)


def font(size):
    return ImageFont.load_default(size)


def lamp(width, height):
    """The lamp on nothing, drawn at twice its size."""
    w, h = width * 2, height * 2
    picture = Image.new("RGBA", (w, h))
    pen = ImageDraw.Draw(picture)
    at = lambda x, y: (int(x * w), int(y * h))
    pen.ellipse([*at(0.24, 0.84), *at(0.76, 0.95)], fill=DARK)
    pen.ellipse([*at(0.24, 0.82), *at(0.76, 0.92)], fill=BRASS)
    pen.text(at(0.5, 0.87), "ORBIT", font=font(int(h * 0.035)), fill=DARK, anchor="mm")
    pen.line([at(0.5, 0.86), at(0.34, 0.5), at(0.56, 0.24)], fill=DARK, width=int(w * 0.035), joint="curve")
    pen.ellipse([*at(0.305, 0.475), *at(0.375, 0.525)], fill=BRASS)
    pen.ellipse([*at(0.3, 0.05), *at(0.86, 0.05 + 0.56 * w / h)], fill=DARK)
    pen.ellipse([*at(0.34, 0.05 + 0.04 * w / h), *at(0.82, 0.05 + 0.52 * w / h)], fill=CREAM)
    pen.ellipse([*at(0.44, 0.05 + 0.14 * w / h), *at(0.72, 0.05 + 0.42 * w / h)], fill=BRASS)
    return picture.resize((width, height), Image.LANCZOS)


def photo(side):
    """The lamp on a desk, with a wall behind it."""
    picture = Image.new("RGB", (side, side), (88, 104, 118))
    pen = ImageDraw.Draw(picture)
    pen.rectangle([0, int(side * 0.78), side, side], fill=(122, 86, 58))
    glow = Image.new("L", (side, side))
    ImageDraw.Draw(glow).ellipse([side * 0.2, -side * 0.1, side * 0.95, side * 0.65], fill=150)
    picture.paste((214, 190, 140), (0, 0), glow.filter(ImageFilter.GaussianBlur(side // 9)))
    one = lamp(int(side * 0.66), int(side * 0.88))
    picture.paste(one, (int(side * 0.17), int(side * 0.06)), one)
    return picture


def screen(width, height):
    """The lamp's app: what it is set to, and three colors."""
    picture = Image.new("RGB", (width, height), NIGHT)
    pen = ImageDraw.Draw(picture)
    unit = min(width, height) // 12
    pen.text((unit, unit), "Orbit", font=font(unit), fill=CREAM)
    pen.text((unit, unit * 5 // 2), "Desk lamp, on", font=font(unit // 2), fill=(160, 168, 180))
    wide = width > height
    centre = (width // 2, height // 2)
    for reach, ink in ((3.4, BRASS), (2.9, NIGHT), (2.3, CREAM)):
        pen.ellipse([centre[0] - reach * unit, centre[1] - reach * unit, centre[0] + reach * unit, centre[1] + reach * unit], fill=ink)
    pen.text(centre, "60%", font=font(unit), fill=NIGHT, anchor="mm")
    for n, (name, ink) in enumerate((("Warm", (240, 170, 90)), ("Day", CREAM), ("Cool", (170, 200, 240)))):
        x = width - unit * 4 if wide else unit + n * (width - unit * 2) // 3
        y = unit * 3 + n * unit * 2 if wide else height - unit * 4
        pen.rounded_rectangle([x, y, x + unit * 3, y + unit * 3 // 2], unit // 3, fill=ink)
        pen.text((x + unit * 3 // 2, y + unit * 3 // 4), name, font=font(unit // 2), fill=NIGHT, anchor="mm")
    return picture


cut_out = lamp(1200, 1600)
cut_out.save(HERE / "lamp-cut-out.png", optimize=True)
plain = Image.new("RGB", cut_out.size, (238, 238, 236))
plain.paste(cut_out, (0, 0), cut_out)
plain.save(HERE / "lamp-on-plain-ground.png", optimize=True)
photo(600).save(HERE / "lamp-small.jpg", quality=86)
screen(1080, 2340).save(HERE / "lamp-phone.png", optimize=True)
screen(1920, 1080).save(HERE / "lamp-computer.png", optimize=True)
