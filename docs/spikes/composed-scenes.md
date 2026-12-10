# Spike: drawing composed scenes (issue #469)

Date: 2026-12-10. Part of #468; the study is [`docs/studies/2026-12-video-styles-and-optional-ai.md`](../studies/2026-12-video-styles-and-optional-ai.md), section *A. Composed scenes*. The spec and ADR that act on this report are #471.

**Decision: way 1.** Composed scenes are drawn frame by frame with tiny-skia (the renderer `bardo-media` already uses for product shots and end cards), text shaped by **harfrust** and filled as glyph outlines, frames drawn on up to four threads and piped as raw RGBA to the ffmpeg sidecar, which encodes them. A design is a pure function from a description, word timings and a time to a display list; the renderer only fills that list. `vello_cpu` stays the way to go if a later design needs what tiny-skia lacks (blur and other filters in motion) or drawing becomes the slow part; the display list makes that a change of one module. Way 2 (ffmpeg and ASS animation tags) is declined: it is fast, but it cannot follow a design's motion without turning into one event per frame, and it lays text out by guessing widths.

## What was built

No app code. `spikes/composed-probe/` is a standalone crate with its own workspace and lock file, so the app's build and tests never compile it; like the app, it forbids `unsafe`. The `Composed scenes spike` workflow (`.github/workflows/composed-spike.yml`) runs it on GitHub's `ubuntu-latest` and `windows-latest` runners with the app's toolchain pin (Rust 1.99, #257) and the pinned ffmpeg sidecar (8.1.3, LGPL, OpenH264), and uploads the numbers, the sample frames and the clips.

| Piece | What it does |
| --- | --- |
| `scene.rs` | The two designs as the study describes them: a description (title, items or events, each with a cue), word timings that turn a cue into a time, a layout for each frame shape, and `frame(t)`, which returns the display list (ground, rounded rectangles, circles, text runs) for time `t`. Entries ease out (cubic) over 0.45 s; bars grow and their numbers count over 0.8 s; timeline dots pop past their size and settle (ease-out-back) |
| `text.rs` | Shaping with harfrust 0.16.2 (or, behind a feature, rustybuzz 0.20.1), cached per string; widths for layout; glyph outlines for way 1 |
| `skia.rs` | Way 1: fills the display list with tiny-skia 0.11 (the app's pin); text as outline paths (cached per glyph), anti-aliased |
| `ass.rs` | Way 2: the ground drawn once as a still, everything else written as one ASS script (shapes as `\p` drawings, entries as `\move`, `\t` with an acceleration, growing `\clip`; numbers that count as one event per frame), drawn by libass inside ffmpeg over the ground, decoded once |
| `vello.rs` | Way 3: fills the same display list with vello_cpu 0.5.0; text through its glyph runs at harfrust's positions |
| `main.rs` | `composed-probe bench`: for each design, frame shape and way, draws every frame of a 4-second clip at 30 fps into memory, on one thread and on four (timed), then makes the clip, on one drawing thread and on four (timed), and writes sample frames in pt-BR and en-US |

Run it from the repository root after `cargo xtask fetch-ffmpeg`: `cargo run --release --manifest-path spikes/composed-probe/Cargo.toml -- bench --out out --ffmpeg .ffmpeg/bin/ffmpeg`.

The text is the fonts `bardo-media` ships: Anton Regular for titles, years and the big numbers, Poppins Bold for labels. The samples carry the accents and signs channels write: *Até, já, Júpiter, Lançamento, Espaço, Plutão, ação, coração, ênfase, à, ü, São João, Ênfase*, typographic quotes, *naïve, café*, and numbers written as each language writes them (*25,1* and *25.1*).

## Speed

The figures are from workflow run 48443523147: Linux on an AMD EPYC 9V45, Windows on an AMD EPYC 9V74, four threads each. Each is the mean of two full runs in the same job, 120 frames a clip; the two runs differed by under 5% in most cells, by up to 10% for way 1, 13% for way 2 and 17% for way 3. Runners are not all alike: an earlier run of the same code on a Linux runner with an EPYC 7763 drew way 1 at about 70 frames a second, so compare ways within a column pair, not runs.

**Drawing alone**, frames per second (Linux / Windows). Ways 1 and 3 draw into memory; way 2 is ffmpeg drawing the script over the ground to a null output, so it includes ffmpeg's start and whatever threads ffmpeg uses:

| Design, shape | Way 1 tiny-skia | Way 1, four threads | Way 2 ASS | Way 3 vello_cpu | Way 3, four threads |
| --- | --- | --- | --- | --- | --- |
| comparison 1080 × 1920 | 111 / 77 | 225 / 156 | 275 / 231 | 642 / 427 | 943 / 438 |
| timeline 1080 × 1920 | 119 / 77 | 264 / 153 | 409 / 336 | 634 / 442 | 880 / 453 |
| comparison 1920 × 1080 | 113 / 74 | 251 / 146 | 161 / 154 | 621 / 435 | 775 / 428 |
| timeline 1920 × 1080 | 125 / 81 | 269 / 152 | 378 / 335 | 635 / 448 | 958 / 459 |

vello_cpu with three worker threads of its own, on one frame at a time, draws 1,118 to 1,194 frames a second on Linux and 793 to 818 on Windows. Way 2's comparison is its slow case because each counting number is 24 events.

**The finished clip**, seconds for 4 seconds of video (drawing, piping and OpenH264 encoding; Linux / Windows):

| Design, shape | Way 1, one thread | Way 1, four threads | Way 2 | Way 3, one thread | Way 3, four threads |
| --- | --- | --- | --- | --- | --- |
| comparison 1080 × 1920 | 1.78 / 1.96 | 0.93 / 1.27 | 0.74 / 0.87 | 0.82 / 0.79 | 0.69 / 0.98 |
| timeline 1080 × 1920 | 1.66 / 1.94 | 0.88 / 1.26 | 0.56 / 0.71 | 0.83 / 0.78 | 0.66 / 0.95 |
| comparison 1920 × 1080 | 1.65 / 2.13 | 0.92 / 1.30 | 0.97 / 1.10 | 0.80 / 0.80 | 0.74 / 0.96 |
| timeline 1920 × 1080 | 1.58 / 1.86 | 0.90 / 1.24 | 0.58 / 0.71 | 0.81 / 0.84 | 0.68 / 0.98 |

For scale: piping one plain frame 120 times and encoding it, with no drawing at all, took 0.56 to 0.66 s on Linux and 0.70 to 0.78 s on Windows. Way 3 on one thread is close to that floor, so more threads gain little on Linux and lose a little on Windows, where four drawing threads compete with the encoder for four vCPUs. Way 1 is drawing-bound and gains from threads on both.

What it means for a video: ten composed scenes of five seconds are 1,500 frames, 12.5 such clips. Way 1 on four threads makes them in about 11 s on these Linux runners and 16 s on Windows; way 3 in about 9 and 10 s; way 2 in about 7 to 14 s. Any of them is a background job that ends before the user has read the script it came from. None needs a GPU, and none is fast enough to replace the editor's preview while scrubbing (out of scope, as the issue says).

## Text quality

Ways 1 and 3 rasterize glyphs alike: their frames differ by more than 10% of a pixel's value in 0.02% to 0.08% of pixels, at glyph and shape edges. Way 2's libass (HarfBuzz and FreeType inside the sidecar) draws the letters themselves as well, as the enlarged footnote shows, but its frames differ from way 1's in 0.1% to 3.3% of pixels: way 2 has no shaper, so layout guesses widths (as end cards do today) and shrinks the comparison title about 5% more than needed, and it places everything about a pixel apart vertically.

Accents sit where the fonts put them in every way. A test in `text.rs` checks, for both fonts and both shapers, that *Até onde, Júpiter, Ênfase, “naïve”, São João* shape with no missing glyph; for Poppins, that precomposed *ação* is four glyphs, that `a` + U+0303 finds its glyphs, and that `AV` kerns.

![The footnote at three times its size: way 2, way 1, way 3](composed-scenes/text-zoom.png)

Every sample frame (48 PNG) and every clip (12 MP4) came out **byte for byte the same on Linux and on Windows**, for all three ways: the drawing does not depend on the system, so a design can be tested against stored frames.

In every picture below the ways are in the order 2, 1, 3.

![comparison, 1920 × 1080, settled](composed-scenes/comparison-landscape-settled.png)

![timeline, 1080 × 1920, settled](composed-scenes/timeline-portrait-settled.png)

![timeline, 1920 × 1080, en-US, settled](composed-scenes/timeline-landscape-en-us.png)

## Entering on a word

All three can start an element at any time a word timing gives. The frame ways take the time exactly and ease it with any curve. ASS takes it to the millisecond inside an event (`\t(t1,t2,…)`, `\move(…,t1,t2)`), while event starts and ends are centiseconds, so an element drawn as one event per frame can land a frame early or late. With tags alone, way 2 cannot follow the frame ways' motion:

- `\t` eases only by a power curve (`accel`), so entries come in on another curve than the design's;
- `\move` has no easing, so a rise into place is linear;
- a bar grows by uncovering it with a growing `\clip`, so its end is square while it grows;
- a number that counts, or a label that follows the bar's end, cannot be a tag; the spike writes them as one event per frame (24 per bar), and since the clip and the number follow different curves, the number runs over the bar while it grows.

Each of these can be done by more events per frame (a round bar redrawn at each width, an eased position written frame by frame), which is the frame ways' work done again in a script that grows with every frame, by a second renderer whose output differs from the first, and without a shaper. That is why way 2 is declined, not its speed.

![comparison, 1080 × 1920, as the second bar comes in: way 2's square bar end and its number over the bar](composed-scenes/comparison-portrait-entering.png)

![timeline, 1920 × 1080, as the second event comes in: way 2's line and dot on another curve](composed-scenes/timeline-landscape-entering.png)

## Binary size and Windows build risk

Size of the spike's binary with only that way built in (stripped, no debug info), against the same binary with neither frame way (which already holds tiny-skia and png, both in the app):

| Built in | Linux | Windows | Added on Windows |
| --- | --- | --- | --- |
| neither frame way | 1.60 MB | 1.44 MB | — |
| way 1, harfrust | 3.29 MB | 3.07 MB | **+1.63 MB** |
| way 1, rustybuzz | 2.82 MB | 2.60 MB | +1.16 MB |
| way 3, harfrust | 5.21 MB | 4.89 MB | **+3.45 MB** |
| way 2 | — | — | 0 (libass is in the sidecar) |

These are additions to a probe binary that holds none of the crates involved; in the app the true addition differs:

- On Windows the app already ships rustybuzz 0.20.1 and ttf-parser, through usvg (`gpui-component`, `gpui-pre`), so way 1 with rustybuzz would add almost nothing. It is not chosen: RustSec advisory [RUSTSEC-2026-0206](https://rustsec.org/advisories/RUSTSEC-2026-0206) declares rustybuzz unmaintained and points to harfrust, the HarfBuzz project's own port (rustybuzz's fork moved onto read-fonts).
- On Linux the app already ships harfrust 0.5.2 and read-fonts 0.37 and 0.41, through cosmic-text in GPUI's Linux backend. harfrust 0.16.2 brings read-fonts 0.47, so on Linux it is a second harfrust and a third read-fonts rather than new code; on Windows, which is what Bardo ships, it is new.

harfrust moves fast (0.5 to 0.16 within the year), so it is pinned `=x.y.z`, as GPUI is.

Windows build risk: none seen. Both frame ways built and passed clippy and tests on `windows-latest` with Rust 1.99 on the first run, with `unsafe` forbidden in the crate. vello_cpu needs Rust 1.89 and harfrust 1.85, both below the pin. vello_cpu is the larger risk of the two: 0.5.0 was published three days before this spike, it is still below 1.0, and it brings a tree of its own (fearless_simd, glifo, peniko, kurbo).

## The way to use (for #471 and #472)

1. A design is a pure function `(description, layout of the frame shape, word timings, t) → display list`, in `bardo-media` (it measures text, so it is not `domain`), unit-tested on the list without drawing.
2. A renderer fills the list on a tiny-skia pixmap. Text: harfrust shapes once per string (cached for the clip), read-fonts gives the outlines, cached per glyph, filled as paths. The fonts are the ones `bardo-media` ships, loaded from the binary. The spike's renderer still looks each string up twice a frame and fills every glyph's path each frame; caching each glyph's coverage per size, as vello_cpu does inside its resources, is the first thing to try if drawing must get faster.
3. The clip job draws frames on up to four threads (one renderer each), writes them in order to the sidecar's stdin as raw RGBA, and encodes with the app's encoder choice. Cancel is closing the pipe; progress is frames written.
4. Tests can compare frames against stored images: the output is the same on Linux and Windows.
5. Cues are word indexes turned into times by word timings at draw time, so a new narration moves the elements with it without touching the description.

## What the recommended way cannot draw

- **Blur, glow and soft shadows**: tiny-skia has clip masks but no blur or other image filters. A soft shadow would be a box blur written over a pixmap, slow at 1080 p for every frame; designs keep to hard shadows, or blur once into a still layer that does not move. (vello_cpu has blur and filters; it is the way if a design needs them in motion.)
- **Colour glyphs** (emoji, COLR or bitmap fonts): glyphs are drawn as outlines in one colour.
- **Line breaking, hyphenation and right-to-left text**: harfrust shapes a run; breaking lines and ordering mixed directions is layout's job, which the spike does only by shrinking text to fit. The first designs need short lines in Latin scripts; long text needs a breaker before it is offered.
- **Hinting**: outlines are not hinted. The smallest text in the designs is about 27 px at 1080 p, where this is not expected to show; the spike did not test smaller text.
- **Live preview and GPU drawing**: a clip is made and then played, as the issue sets out; no frame is drawn while scrubbing.
- **Video inside a design** (a clip playing in a box): the renderer draws still pictures; moving footage in a design is composed by ffmpeg around the drawn frames, not inside them.
