# Embedded fonts

Every family the interface draws in is embedded as static files, one per
weight (regular and semibold), each under the SIL Open Font License, whose
text sits beside the files (`OFL-*.txt`). Four of them also set custom
scenes, so they are in `crates/media/fonts` with their licenses: Barlow
Regular and SemiBold, JetBrains Mono Regular and Bold. `crates/ui/src/appearance.rs`
lists them (`EMBEDDED_FONTS`).

| Files | Family name | From | Used by |
| --- | --- | --- | --- |
| `Geist-*.ttf` | Geist | The Geist project | Bancada |
| `GeistTabular-*.ttf` | Geist Tabular | The same two files, changed as below | Bancada's figures |
| `JetBrainsMono-*.ttf` | JetBrains Mono | The JetBrains Mono project | The terminal themes |
| `Barlow-*.ttf` | Barlow | `ofl/barlow` in the google/fonts repository, commit `659809eda7ec80537c26fcc286990c183a71dab0` | Palco |
| `BarlowTitling-*.ttf` | Barlow Titling | `ofl/barlowcondensed` in the same repository and commit | Palco's heading, title and display |
| `InstrumentSans-*.ttf` | Instrument Sans | `fonts/ttf` in the Instrument/instrument-sans repository, commit `7fa22308a3d0c94ee2b3cd537a1196b65db34a3e` | Caderno |
| `InstrumentSansTabular-*.ttf` | Instrument Sans Tabular | The same two files, changed as below | Caderno's figures |

## Barlow Titling

The text system of Windows does not find "Barlow Condensed" by that name:
it files a condensed face under its base family, as a width of "Barlow"
(docs/spec/interface-styles.md, *Type*). The two files are Barlow
Condensed Regular and SemiBold with their name tables rewritten (ids 1, 3,
4, 6 and 16) to the family "Barlow Titling", so every platform
finds them by one name. The outlines, the metrics and the width class are
untouched. The license allows a modified version under a name that is not
the reserved one; Barlow reserves none, and the new name keeps the two
apart all the same.

To make them again from the upstream files, with fontTools:

```python
from fontTools.ttLib import TTFont

for weight in ("Regular", "SemiBold"):
    font = TTFont(f"BarlowCondensed-{weight}.ttf")
    for record in font["name"].names:
        if record.nameID in (1, 3, 4, 6, 16):
            text = record.toUnicode()
            text = text.replace("Barlow Condensed", "Barlow Titling")
            text = text.replace("BarlowCondensed", "BarlowTitling")
            record.string = text
    font.save(f"BarlowTitling-{weight}.ttf")
```

The unique id (3) of each also says which upstream face it is.

## Instrument Sans Tabular

Instrument Sans draws proportional figures unless the `tnum` feature is
asked for, and a screen names only a family for its figures. The two
files are Instrument Sans Regular and SemiBold with the characters that
feature replaces (the ten figures, and the plus, minus, multiply, divide,
equal, greater, less, percent and per-thousand signs) mapped straight to
their tabular glyphs, and with their name tables rewritten (ids 1, 3, 4, 6
and 16) to the family "Instrument Sans Tabular". Nothing else changes. The
license allows a modified version under another name; Instrument Sans
reserves none.

To make them again from the upstream files, with fontTools:

```python
from fontTools.ttLib import TTFont

for weight in ("Regular", "SemiBold"):
    font = TTFont(f"InstrumentSans-{weight}.ttf")
    gsub = font["GSUB"].table
    lookups = [
        index
        for record in gsub.FeatureList.FeatureRecord
        if record.FeatureTag == "tnum"
        for index in record.Feature.LookupListIndex
    ]
    tabular = {}
    for index in lookups:
        for subtable in gsub.LookupList.Lookup[index].SubTable:
            tabular.update(subtable.mapping)
    for table in font["cmap"].tables:
        for code, glyph in list(table.cmap.items()):
            if glyph in tabular:
                table.cmap[code] = tabular[glyph]
    for record in font["name"].names:
        if record.nameID in (1, 3, 4, 6, 16):
            text = record.toUnicode()
            text = text.replace("Instrument Sans", "Instrument Sans Tabular")
            text = text.replace("InstrumentSans", "InstrumentSansTabular")
            record.string = text
    font.save(f"InstrumentSansTabular-{weight}.ttf")
```

## Geist Tabular

Bancada's figures stand in columns, in the text's own face (#644): a
monospace family inside proportional text leaves a gap each side of an
amount's mark and changes face mid-line. Geist draws proportional figures
unless the `tnum` feature is asked for, so the two files are Geist
Regular and SemiBold with the ten figures mapped straight to their tabular
glyphs (`zero.tf` to `nine.tf`, all that Geist's `tnum` replaces), and
with their name tables rewritten (ids 1, 3, 4, 6 and 16) to the family
"Geist Tabular". Nothing else changes. The license allows a modified
version under another name; Geist reserves none.

To make them again from the two files beside this one, with fontTools:

```python
from fontTools.ttLib import TTFont

for weight in ("Regular", "SemiBold"):
    font = TTFont(f"Geist-{weight}.ttf")
    gsub = font["GSUB"].table
    lookups = [
        index
        for record in gsub.FeatureList.FeatureRecord
        if record.FeatureTag == "tnum"
        for index in record.Feature.LookupListIndex
    ]
    tabular = {}
    for index in lookups:
        for subtable in gsub.LookupList.Lookup[index].SubTable:
            tabular.update(subtable.mapping)
    for table in font["cmap"].tables:
        for code, glyph in list(table.cmap.items()):
            if glyph in tabular:
                table.cmap[code] = tabular[glyph]
    for record in font["name"].names:
        if record.nameID in (1, 4, 16):
            record.string = record.toUnicode().replace("Geist", "Geist Tabular", 1)
        elif record.nameID in (3, 6):
            record.string = record.toUnicode().replace("Geist-", "GeistTabular-")
    font.save(f"GeistTabular-{weight}.ttf")
```
