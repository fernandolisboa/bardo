"""Fetches the families the probe draws, and makes variants of them.

    python tools/fonts.py <fonts-folder>

The families come from google/fonts at a fixed commit, each file checked
by SHA-256; JetBrains Mono is the app's own copy. The variants answer two
questions about how a text system finds a face:

- "Barlow Titling": Barlow Condensed under a family name of its own, to
  see whether DirectWrite then finds it as a family.
- "Barlow Titling W5": the same, with the width class set to normal too.
- "Geist Static": Regular and SemiBold cut from the variable Geist, to see
  whether a static file's weight is found where a variable file's is not.
  (The cut keeps the variable file's style table, which a foundry's
  static file would not have.)
"""

import hashlib
import shutil
import sys
import urllib.request
from pathlib import Path

from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

SOURCE = "https://raw.githubusercontent.com/google/fonts/659809eda7ec80537c26fcc286990c183a71dab0/ofl"
FILES = {
    "Geist-Variable.ttf": (
        "geist/Geist%5Bwght%5D.ttf",
        "73894e0448cae90a92b6c2f8732b7bb9acb7b94c418bff559dad4a18e1de9659",
    ),
    "GeistMono-Variable.ttf": (
        "geistmono/GeistMono%5Bwght%5D.ttf",
        "d00e590b8eb3a59acc329b2d044fd143ae935090b7da33199ebee27cc7de8196",
    ),
    "Barlow-Regular.ttf": (
        "barlow/Barlow-Regular.ttf",
        "95aa02c7c43096e0dd44d787ba6216864a67157e402adab59b35572e0c1577ea",
    ),
    "Barlow-SemiBold.ttf": (
        "barlow/Barlow-SemiBold.ttf",
        "86577cb32f8abe3673db53ca0f4221e6856751a4f6730c867e00f720f8bb1fc5",
    ),
    "BarlowCondensed-Regular.ttf": (
        "barlowcondensed/BarlowCondensed-Regular.ttf",
        "583cec5da3b84bc4dc7c9c72e2a565c94d34e431518b19d7e250b7830ad5f996",
    ),
    "BarlowCondensed-SemiBold.ttf": (
        "barlowcondensed/BarlowCondensed-SemiBold.ttf",
        "7b619d14bc2327509a9ef32b0890f709626f7ecc9ff61191c2a4314c5499d2d9",
    ),
    "InstrumentSans-Variable.ttf": (
        "instrumentsans/InstrumentSans%5Bwdth%2Cwght%5D.ttf",
        "b24f1812584816958afcf22e22d08e44318c5e51651e25d2438efdde389b33b1",
    ),
}
CRATES = Path(__file__).resolve().parents[3] / "crates"
# The faces the filmer uses too are kept in `media`.
APP_FONTS = {"Regular": CRATES / "media" / "fonts", "SemiBold": CRATES / "ui" / "fonts"}


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def fetch(folder):
    for name, (path, sha256) in FILES.items():
        target = folder / name
        if not target.exists() or digest(target) != sha256:
            with urllib.request.urlopen(f"{SOURCE}/{path}", timeout=60) as response:
                target.write_bytes(response.read())
        if digest(target) != sha256:
            found = digest(target)
            target.unlink()
            sys.exit(f"{name} has SHA-256 {found}, not {sha256}")
    for style, kept in APP_FONTS.items():
        shutil.copy(kept / f"JetBrainsMono-{style}.ttf", folder)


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


def variants(folder):
    for style in ("Regular", "SemiBold"):
        for family, width in (("Barlow Titling", None), ("Barlow Titling W5", 5)):
            font = TTFont(folder / f"BarlowCondensed-{style}.ttf")
            rename(font, family, style)
            if width is not None:
                font["OS/2"].usWidthClass = width
            font.save(folder / f"{family.replace(' ', '')}-{style}.ttf")
    for style, weight in (("Regular", 400), ("SemiBold", 600)):
        font = instancer.instantiateVariableFont(
            TTFont(folder / "Geist-Variable.ttf"), {"wght": weight}
        )
        rename(font, "Geist Static", style)
        font["OS/2"].usWeightClass = weight
        font.save(folder / f"GeistStatic-{style}.ttf")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=True)
    fetch(folder)
    variants(folder)
    print("\n".join(sorted(path.name for path in folder.glob("*.ttf"))))
