# Embedded fonts

Every family the interface draws in is embedded as static files, one per
weight (regular and semibold), each under the SIL Open Font License, whose
text sits beside the files (`OFL-*.txt`). `crates/ui/src/appearance.rs`
lists them (`EMBEDDED_FONTS`).

| Files | Family name | From | Used by |
| --- | --- | --- | --- |
| `Geist-*.ttf`, `GeistMono-*.ttf` | Geist, Geist Mono | The Geist project | Bancada, and its figures |
| `JetBrainsMono-*.ttf` | JetBrains Mono | The JetBrains Mono project | The terminal themes |
| `Barlow-*.ttf` | Barlow | `ofl/barlow` in the google/fonts repository, commit `659809eda7ec80537c26fcc286990c183a71dab0` | Palco |
| `BarlowTitling-*.ttf` | Barlow Titling | `ofl/barlowcondensed` in the same repository and commit | Palco's heading, title and display |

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
