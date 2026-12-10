# Spike: drawing composed scenes (issue #469)

Date: 2026-12-10. Part of #468; the study is [`docs/studies/2026-12-video-styles-and-optional-ai.md`](../studies/2026-12-video-styles-and-optional-ai.md), section *A. Composed scenes*. The spec and ADR that act on this report are #471.

**Decision: way 1.** Composed scenes are drawn frame by frame with tiny-skia (the renderer `bardo-media` already uses for product shots and end cards), text shaped by **harfrust** and filled as glyph outlines, frames drawn on several threads and piped as raw RGBA to the ffmpeg sidecar, which encodes them. A design is a pure function from a description, word timings and a time to a display list; the renderer only fills that list. `vello_cpu` stays the way to go if a later design needs what tiny-skia lacks (blur, masks) or drawing becomes the slow part; the display list makes that a change of one module. Way 2 (ffmpeg and ASS animation tags) is declined.

## What was built

No app code. `spikes/composed-probe/` is a standalone crate with its own workspace and lock file, so the app's build and tests never compile it; like the app, it forbids `unsafe`. The `Composed scenes spike` workflow (`.github/workflows/composed-spike.yml`) runs it on GitHub's `ubuntu-latest` and `windows-latest` runners with the app's toolchain pin (Rust 1.99, #257) and the pinned ffmpeg sidecar (8.1.3, LGPL, OpenH264), and uploads the numbers, the sample frames and the clips.

| Piece | What it does |
| --- | --- |
| `scene.rs` | The two designs as the study describes them: a description (title, items or events, each with a cue), word timings that turn a cue into a time, a layout for each frame shape, and `frame(t)`, which returns the display list (ground, rounded rectangles, circles, text runs) for time `t`. Entries ease out (cubic) over 0.45 s; bars grow and their numbers count over 0.8 s; timeline dots overshoot and settle |
| `text.rs` | Shaping with harfrust 0.16.2 (or, behind a feature, rustybuzz 0.20.1), cached per string; widths for layout; glyph outlines for way 1 |
| `skia.rs` | Way 1: fills the display list with tiny-skia 0.11 (the app's pin); text as outline paths, anti-aliased |
| `ass.rs` | Way 2: the ground drawn once as a still, everything else written as one ASS script (shapes as `\p` drawings, entries as `\move`, `\t` with an acceleration, growing `\clip`), drawn by libass inside ffmpeg |
| `vello.rs` | Way 3: fills the same display list with vello_cpu 0.5.0; text through its glyph runs at harfrust's positions |
| `main.rs` | `composed-probe bench`: for each design, frame shape and way, draws every frame of a 4-second clip at 30 fps into memory (timed), then makes the clip (timed, one drawing thread and four), and writes sample frames in pt-BR and en-US |

Run it from the repository root after `cargo xtask fetch-ffmpeg`: `cargo run --release --manifest-path spikes/composed-probe/Cargo.toml -- bench --out out --ffmpeg .ffmpeg/bin/ffmpeg`.

The text is the fonts `bardo-media` ships: Anton Regular for titles, years and the big numbers, Poppins Bold for labels. The samples carry the accents and signs channels write: *Até, já, Júpiter, Lançamento, Espaço, Plutão, ação, coração, ênfase, à, ü, São João, Ênfase*, typographic quotes, *naïve, café*, and numbers written as each language writes them (*25,1* and *25.1*).

## Speed

Runner CPUs: Linux AMD EPYC 7763, Windows AMD EPYC 9V74, four threads each. Every figure is the mean of two full runs in the same job (they differed by under 6%); 120 frames per clip.

**Drawing alone**, frames per second, one thread (way 2: ffmpeg drawing the script over the ground to a null output, so it includes ffmpeg's start and its reading of the still):

| Design, shape | Way 1 tiny-skia, Linux / Windows | Way 2 ASS, Linux / Windows | Way 3 vello_cpu, Linux / Windows |
| --- | --- | --- | --- |
| comparison 1080 × 1920 | 70 / 76 | 98 / 122 | 363 / 441 |
| timeline 1080 × 1920 | 69 / 77 | 107 / 128 | 364 / 442 |
| comparison 1920 × 1080 | 66 / 74 | 79 / 101 | 357 / 435 |
| timeline 1920 × 1080 | 73 / 80 | 107 / 130 | 386 / 461 |

vello_cpu with three worker threads of its own draws 670 to 840 fps.

**The finished clip**, seconds for 4 seconds of video (drawing, piping and OpenH264 encoding):

| Design, shape | Way 1, one thread | Way 1, four threads | Way 2 | Way 3, one thread | Way 3, four threads |
| --- | --- | --- | --- | --- | --- |
| comparison 1080 × 1920 | 2.6 / 2.0 | 1.4 / 1.3 | 1.7 / 1.4 | 1.2 / 0.8 | 1.0 / 1.0 |
| timeline 1080 × 1920 | 2.6 / 1.9 | 1.7 / 1.3 | 1.6 / 1.3 | 1.2 / 0.8 | 1.0 / 1.0 |
| comparison 1920 × 1080 | 2.6 / 2.0 | 1.4 / 1.3 | 2.0 / 1.5 | 1.2 / 0.8 | 1.0 / 1.0 |
| timeline 1920 × 1080 | 2.5 / 1.9 | 1.4 / 1.2 | 1.6 / 1.3 | 1.2 / 0.8 | 0.9 / 1.0 |

(Linux / Windows in each cell.) For scale, ffmpeg turning the still ground alone into the same 4-second clip took 1.4 s on Linux and 1.2 s on Windows: once drawing is fast, the encoder and the pipe are the cost, which is why four threads help way 1 and do nothing for way 3.

What it means for a video: ten composed scenes of five seconds are 1,500 frames, about 20 s of drawing for way 1 on one thread and 7 to 9 s with four, against 4 s for vello_cpu. Either is a background job that ends before the user has finished reading the script it came from; none needs a GPU, and none of them is fast enough to replace the editor's preview while scrubbing (out of scope, as the issue says).

## Text quality

The three ways draw the same letters. Settled frames from way 1 and way 3 differ by more than 10% of a pixel's value in 0.05% of pixels (anti-aliasing at glyph and shape edges); way 2's libass, which shapes with HarfBuzz and rasterizes with FreeType inside the sidecar, differs from way 1 in 0.16% (glyph edges and sub-pixel placement). Accents sit where the fonts put them in all three: harfrust and rustybuzz both map precomposed letters and combining marks (`a` + U+0303) to glyphs with ink, and kern (`AV` is narrower than `A` and `V` set apart); a test in `text.rs` checks it for both fonts.

![The footnote at three times its size: way 2, way 1, way 3](composed-scenes/text-zoom.png)

Every frame came out the **same, pixel for pixel, on Linux and on Windows**, for all three ways: the drawing does not depend on the system, so a design can be tested against stored frames.

![comparison, 1920 × 1080, settled: way 2, way 1, way 3](composed-scenes/comparison-landscape-settled.png)

![timeline, 1080 × 1920, settled](composed-scenes/timeline-portrait-settled.png)

![timeline, 1920 × 1080, en-US: way 1, way 3, way 2](composed-scenes/timeline-landscape-en-us.png)

## Entering on a word

All three can start an element at any time a word timing gives. The frame ways take the time exactly and ease it with any curve. ASS takes it to the millisecond inside an event (`\t(t1,t2,…)`, `\move(…,t1,t2)`; event starts are only centiseconds), but it cannot follow the frame ways' motion:

- `\t` eases only by a power curve (`accel`), so its entries come in on another curve than the frame ways' cubic;
- `\move` has no easing at all, so a rise into place is linear;
- a bar can only grow by uncovering it with a growing `\clip`, so its end is square while it grows, not round;
- a number that counts, or a label that follows the bar's end, cannot be written as tags: the spike writes one event per frame for them (24 events per bar), and because the clip and the number follow different curves the number runs over the bar while it grows;
- layout needs widths, and way 2 has no shaper: it guesses widths from an average advance, as end cards do today.

![comparison, 1080 × 1920, as the second bar comes in: way 2 (square bar end, number over the bar), way 1, way 3](composed-scenes/comparison-portrait-entering.png)

![timeline, 1920 × 1080, as the second event comes in: way 2's line and dot are on another curve](composed-scenes/timeline-landscape-entering.png)

## Binary size and Windows build risk

Size of the spike's binary with only that way built in (stripped, no debug info), against the same binary with neither frame way (which already holds tiny-skia and png, both in the app):

| Built in | Linux | Windows | Added on Windows |
| --- | --- | --- | --- |
| neither frame way | 1.60 MB | 1.44 MB | — |
| way 1, harfrust | 3.29 MB | 3.07 MB | **+1.63 MB** |
| way 1, rustybuzz | 2.82 MB | 2.60 MB | +1.16 MB (see below) |
| way 3, harfrust | 5.21 MB | 4.88 MB | **+3.45 MB** |
| way 2 | — | — | 0 (libass is in the sidecar) |

The app already ships rustybuzz 0.20.1 and ttf-parser on Windows, through usvg (`gpui-component`, `gpui-pre`), so way 1 with rustybuzz would add almost nothing. It is not chosen: RustSec advisory [RUSTSEC-2026-0206](https://rustsec.org/advisories/RUSTSEC-2026-0206) declares rustybuzz unmaintained and points to harfrust, the HarfBuzz project's own port (rustybuzz's fork moved onto read-fonts). harfrust moves fast (0.5 to 0.16 within the year), so it is pinned `=x.y.z` as GPUI is.

Windows build risk: none seen. Both frame ways built and passed clippy and tests on `windows-latest` with Rust 1.99 at the first try, with `unsafe` forbidden in the crate. vello_cpu needs Rust 1.89 and harfrust 1.85, both below the pin. vello_cpu is the larger risk of the two: 0.5.0 was published three days before this spike, it is still below 1.0, and it brings a tree of its own (fearless_simd, glifo, peniko, kurbo).

## The way to use (for #471 and #472)

1. A design is a pure function `(description, layout of the frame shape, word timings, t) → display list`, in `bardo-media` (it measures text, so it is not `domain`), unit-tested on the list without drawing.
2. A renderer fills the list on a tiny-skia pixmap. Text: harfrust shapes once per string (cached for the clip), read-fonts gives the outlines, cached per glyph, filled as paths. The fonts are the ones `bardo-media` ships, loaded from the binary.
3. The clip job draws frames on up to four threads (one renderer each), writes them in order to the sidecar's stdin as raw RGBA, and encodes with the app's encoder choice. Cancel is closing the pipe; progress is frames written.
4. Tests can compare frames against stored images: the output is the same on Linux and Windows.
5. Cues are word indexes turned into times by word timings at draw time, so a new narration moves the elements with it without touching the description.

## What the recommended way cannot draw

- **Blur, glow and soft shadows**: tiny-skia has no blur. A soft shadow would be a box blur written over a pixmap, slow at 1080 p for every frame; designs keep to hard shadows, or blur once into a still layer that does not move. (vello_cpu has blur and masks; it is the way if a design needs them in motion.)
- **Colour glyphs** (emoji, COLR or bitmap fonts): glyphs are drawn as outlines in one colour.
- **Line breaking, hyphenation and right-to-left text**: harfrust shapes a run; breaking lines and ordering mixed directions is layout's job, which the spike does only by shrinking text to fit. The first designs need short lines in Latin scripts; long text needs a breaker before it is offered.
- **Hinting**: outlines are not hinted. At video sizes this does not show; text under about 14 px is a little softer than the editor's.
- **Live preview and GPU drawing**: a clip is made and then played, as the issue sets out; no frame is drawn while scrubbing.
- **Video inside a design** (a clip playing in a box): the renderer draws still pictures; moving footage in a design is composed by ffmpeg around the drawn frames, not inside them.
