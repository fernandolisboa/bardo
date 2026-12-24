# Fonts composed and custom scenes draw in

Every family is embedded as static files, two weights at most, each under
the SIL Open Font License, whose text sits beside the files (`OFL-*.txt`).
A type pair joins the catalog (`TypePair` in `bardo-domain`) only if both
its files cover the drawable set; a test in `src/composed/design/tests.rs`
holds every pair to it.

| Files | From | Used by |
| --- | --- | --- |
| `Anton-Regular.ttf`, `Poppins-Bold.ttf` | The google/fonts repository | *Poster*, captions, cards, custom scenes |
| `Inter-ExtraBold.ttf`, `Inter-SemiBold.ttf` | Google Fonts, Inter v21 (4.001), the static files its CSS serves for weights 800 and 600 | *Clean*, custom scenes |
| `AbrilFatface-Regular.ttf` | `ofl/abrilfatface` in the google/fonts repository, unchanged (its name is reserved) | *Editorial*, titles and numbers, custom scenes |
| `Literata-SemiBold.ttf` | Google Fonts, Literata v40 (3.103), the static file its CSS serves for weight 600 | *Editorial*, labels and lines, custom scenes |
| `JetBrainsMono-Bold.ttf`, `JetBrainsMono-Regular.ttf` | The JetBrains Mono project | *Technical*, custom scenes, the interface |
| `Barlow-Regular.ttf`, `Barlow-SemiBold.ttf` | `ofl/barlow` in the google/fonts repository | Custom scenes, the interface |
