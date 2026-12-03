"""Issue #394 (throwaway): variants of the fetched families for the probe.

    python make_fonts.py <fonts-folder>

- "Barlow Titling": Barlow Condensed under a family name with no width
  word in it, to see whether DirectWrite then finds it as a family.
- "Barlow Titling W5": the same, with the width class set to normal too.
- "Geist Static": Regular and SemiBold cut from the variable Geist, to see
  whether a static file's weight is found where a variable file's is not.
"""

import sys
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

folder = Path(sys.argv[1])


def rename(font, family, style):
    """Names `font` as the `style` (Regular, SemiBold) of `family`."""
    regular = style == "Regular"
    names = {
        1: family if regular else f"{family} {style}",
        2: "Regular",
        4: f"{family} {style}",
        6: f"{family.replace(' ', '')}-{style}",
        16: None if regular else family,
        17: None if regular else style,
    }
    table = font["name"]
    for name_id, text in names.items():
        table.removeNames(nameID=name_id)
        if text is not None:
            table.setName(text, name_id, 3, 1, 0x409)
            table.setName(text, name_id, 1, 0, 0)
    # A different font has to say so.
    table.removeNames(nameID=3)
    table.setName(f"{family} {style} (probe)", 3, 3, 1, 0x409)


for style in ("Regular", "SemiBold"):
    for family, width in (("Barlow Titling", None), ("Barlow Titling W5", 5)):
        font = TTFont(folder / f"BarlowCondensed-{style}.ttf")
        rename(font, family, style)
        if width is not None:
            font["OS/2"].usWidthClass = width
        font.save(folder / f"{family.replace(' ', '')}-{style}.ttf")

variable = next(folder.glob("Geist[-[]*.ttf"))
for style, weight in (("Regular", 400), ("SemiBold", 600)):
    font = instancer.instantiateVariableFont(TTFont(variable), {"wght": weight})
    rename(font, "Geist Static", style)
    font["OS/2"].usWeightClass = weight
    font.save(folder / f"GeistStatic-{style}.ttf")

print(sorted(path.name for path in folder.glob("*.ttf")))
