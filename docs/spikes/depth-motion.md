# Spike: depth motion on stills (issue #470)

Date: 2026-12-10. Part of #468 and the [study of video styles and optional AI](../studies/2026-12-video-styles-and-optional-ai.md) (*Spike: depth motion on stills*). Builds on: [ADR-0019](../adr/0019-motion-on-stills.md) (motion on stills), [ADR-0024](../adr/0024-local-vision-models.md) (local vision models), [ADR-0032](../adr/0032-visual-styles-applied-by-bardo.md) (visual styles).

Bardo moves a still with a zoom or a pan (`zoompan` over the still drawn at twice the output's size). The depth model already shipped for takes, Depth Anything V2 Small, can tell what in the picture is near and what is far. Moving the far parts a little less than the near ones gives the still a slight parallax, the "2.5D" look. This spike asks whether that looks better than the motion Bardo has, without tearing at the edges of objects, at a cost worth paying, and for which visual styles.

The probe ran in a 4-core Linux container with no graphics card (a 2.1 GHz Xeon), and on GitHub's `ubuntu-latest` and `windows-latest` runners through the `depth-motion-spike` workflow, whose JSON reports back the runner numbers below. Nothing ran on a graphics card. Every clip is 5 seconds at 30 frames a second, 1920 × 1080 (1080 × 1920 for a tall still), at Medium strength, encoded with `libopenh264` as Bardo's software path encodes.

## Answers

| Question (#470) | Answer |
| --- | --- |
| Verdict | **Pass on edges and cost**, with `displace`, a filtered depth map and a small parallax, as an option on the motions Bardo has, offered for 18 of the 26 styles. The edges were judged on still frames; whether the parallax reads better than today's motion when it plays is judged by eye on the side-by-side clips before #480 turns it on anywhere by default |
| Method | **ffmpeg's `displace`**. The mesh in tiny-skia looks no better once the depth map is filtered, takes three times as long, and cannot live inside the render's single filter graph |
| What it takes to look clean | Depth dilated (radius 6 of the model's pixels) then blurred (sigma 2), and the farthest point lagging by at most 4 % of half the visible width by the end of the move. With the raw depth map and 6 %, both methods double or smear the edge of every thin object |
| Tearing and smearing | With those settings: none to see at viewing size on photographs, paintings, watercolours, woodblock prints, engravings and 3D renders. A thin background gap between two near things (the sky between branches, the field between two arms) is stretched sideways, which shows when a frame is enlarged. Pixel art loses its pixel grid; dense parallel hatching bends |
| Styles that should never get it by default | Pixel art, flat vector, cartoon, chalkboard, pencil, ink, manga, comic (see *Per style*). The user can still turn it on, with a warning |
| Time per clip, container | Today's zoom 2.6 s; with `displace` 6.8 s (of which 0.4 s writes the two maps); the mesh 21.4 s. Depth, once per still, 0.6 s with the model loaded fresh |
| Time per clip, runners | Displace 5.5 s (Linux) and 7.2 s (Windows) for a 5 s clip, 2.1 to 2.6× today's zoom; see *Time on the runners* |
| Installer size | **Nothing added.** The depth model (two 49.6 MB files) is already bundled for takes; `displace`, `xfade`, `mergeplanes` and `loop` are in the LGPL ffmpeg 8.1.3 sidecar (the workflow checks it on both runners); no new crate |

## What was built

No app code. `spikes/depth-motion-probe/` is a standalone crate with its own workspace and lock file, so the app's build and tests never compile it. It forbids `unsafe`. It runs the depth model through `bardo-vision` exactly as shipped (pinned files, hashes checked, `DepthKind::PerFrame`), and takes its motion from `bardo_domain::Motion`.

| Piece | What it does |
| --- | --- |
| `src/warp.rs` | The parallax, in the coordinates of the large picture: the nearest point follows the view as today, the farthest lags by `--parallax` of half the window's width at the end. A backward form for `displace` (where a point of the moved picture takes its colour from) and a forward form for the mesh (where a point of the picture goes). They are each other's inverse where depth is even (unit tests pin that); at a depth edge they differ, because the backward form reads the depth where a point lands and the forward form where it starts, which is the edge defect described below |
| `src/ffmpeg.rs` | Today's motion (Bardo's framing and `zoompan`, as `crates/media/src/ffmpeg/render.rs` writes them), and the same with `displace` in one filter graph (below) |
| `src/mesh.rs` | A grid over the large picture (cells of 16 of its pixels, 8 of the output's), each corner moved by its own depth, each triangle filled from the picture by its affine map, farthest first |
| `src/picture.rs` | Framing, the depth map normalized between its 1st and 99th percentiles, and the `--dilate` and `--blur` filters |
| `tools/stills.py`, `tools/stills.toml`, `stills/` | The twenty test stills, where each comes from and how it is cropped |
| `tools/figures.py` | The figures below and the side-by-side clips |

Run it: from `spikes/depth-motion-probe`, `cargo run --release -- --models <dir with the vision models> --stills stills --ffmpeg <ffmpeg> --out out --parallax 0.04 --dilate 6 --blur 2`, then `python tools/figures.py out figures <ffmpeg> --report out/report.json`.

### The `displace` graph

```
[still] framing at 2× → yuv444p → loop the one frame ┐
[x map] gray → loop ┐                                │
[neutral gray 128] → loop → xfade (0 → full over the clip) → mergeplanes (Y=U=V) ┤
[y map] (the same)                                   ┘
displace=edge=smear → zoompan (Bardo's, one frame out per frame in) → yuv420p
```

The offsets are written once per still and motion, at full strength, as two 8-bit pictures the size of the large picture (128 is no offset). Both motions grow their parallax evenly with the move, so `xfade`'s linear fade from a neutral picture to the maps gives every frame's offsets without a map per frame. `displace` applies a map's planes to the picture's planes, so each map is put into all three planes with `mergeplanes` (a plain format conversion would leave the colour planes unmoved). `eq` would have scaled the maps more simply but is GPL and not in the sidecar.

`displace` takes whole pixels of the large picture, so an offset moves in steps of half an output pixel, the step `zoompan` has today (ADR-0019). In a zoom the offset also changes across the picture, so within one frame `displace` repeats or skips a column or row of the large picture about every 25 of its pixels at 4 %, a pattern that shifts as the parallax grows. In the clips of fine texture (gravel, hatching) it does not show at viewing size; the golden frames of #480 should still look for it. The largest offset at 4 % is about 77 pixels of the large picture (a zoom's corner), inside the filter's ±127.

## Test stills

Twenty stills from the Metropolitan Museum of Art's Open Access (CC0), NASA's image library (public domain) and Kenney's game art samples (CC0, as each sample picture states on itself), committed at 1280 pixels on the longer side (Kenney's at their own 918 × 443) with their provenance in `spikes/depth-motion-probe/stills/README.md`. Each stands in for one of ADR-0032's styles: a photograph, a 1967 colour photograph (vintage film), two documentary and noir photographs, two oil paintings (one as the cinematic stand-in), two watercolours, two woodblock prints, a pen landscape, an engraving with dense hatching, a dark engraving, a storybook illustration, a paper silhouette, and five game scenes (pixel art, flat vector, low poly, isometric, a 3D render).

They are not pictures drawn by Bardo's image model, so nothing was paid for. A drawn scene is usually cleaner than a museum scan (no paper grain, no foxing) and is composed for its frame; the scans are, if anything, harder for the depth model. Clay, anime, cartoon, manga, comic, chalkboard, cyberpunk and synthwave had no public-domain or CC0 stand-in that could be fetched here, so they are judged by the styles nearest them.

The depth model's maps of the twenty stills, in file name order (3D castle, dark engraving, pea pickers, flat vector, engraved harvest; pen landscape, isometric, low poly, abandoned farm, Harvesters; interior, silhouette, Iceland, pixel art, storybook; lava cave, dory, street, shower, snow). White is near:

![Depth maps of the twenty stills](depth-motion/depth-maps.jpg)

The model reads depth sensibly in every photograph, painting, print and 3D scene. In the flat vector and pixel art scenes it invents a depth (platforms and blocks float in front of the sky) that the picture does not have; in the silhouette the figure stands in front of its paper, which is what a paper cutout is.

## Methods compared

Every figure shows the last frame of the three clips of one still (today's motion, `displace`, the mesh) and, under them, the square of that frame where depth changes most (yellow box), drawn twice as large with no smoothing. The defects are therefore four times their size on a phone's screen in these crops.

### With the raw depth map and a 6 % lag

Both methods break at the edge of every near object, each in its own way. `displace` looks the depth up where a pixel lands, not where it comes from, so a near arm or branch is drawn twice: once where it was and once where it went. The mesh stretches the triangles that span the edge into streaks, and its edges follow the grid in steps.

![Pea pickers, pan, raw depth](depth-motion/raw-pea-pickers-pan.jpg)

![Harvesters, pan, raw depth](depth-motion/raw-harvesters-pan.jpg)

![Iceland, pan, raw depth](depth-motion/raw-iceland-pan.jpg)

Blurring the depth map alone (sigma 2) cleaned the photograph and most paintings, but a near arm was still drawn twice where its gap to the background was narrow. Dilating the near depth first (each point takes the nearest depth within 6 of the model's pixels, about 46 of the large picture's) makes a near object carry its depth a little past its edge, so it is found whole and the far side around it stretches instead.

### With the depth dilated and blurred and a 4 % lag

![Iceland, pan, final settings](depth-motion/final-iceland-pan.jpg)

![Pea pickers, pan, final settings](depth-motion/final-pea-pickers-pan.jpg)

![Harvesters, pan, final settings](depth-motion/final-harvesters-pan.jpg)

The objects keep their shape in both methods. What remains is the stretch of a thin far region squeezed between near things (the foliage between the arms, the sky between the branches): a band of a few output pixels smeared sideways, visible in the enlarged crop, hard to see at viewing size while the picture moves.

Once the depth is filtered the two methods look alike. The mesh samples between pixels and so is a touch smoother on long, slow moves; `displace` is the one that fits:

| | `displace` | Mesh in tiny-skia |
| --- | --- | --- |
| Time per 5 s clip, container (median of 20) | 6.8 s | 21.4 s (20.1 s drawing, one thread) |
| Where it runs | Inside the render's one ffmpeg graph, as a moving still already is | In Bardo: each frame drawn and piped to ffmpeg, or rendered to an intermediate clip first (another file, another encode) |
| Edges with raw depth | Drawn twice | Streaks, edges in steps of the grid |
| Edges with filtered depth | Clean | Clean |
| Sampling | Whole pixels of the large picture (half an output pixel), like `zoompan` | Bilinear, between pixels |

The mesh's drawing could use every core (frames are independent), which would bring it near `displace` on four cores, but it would still sit outside the render graph that ADR-0019 put moving stills in. **The mesh is dropped.**

## Per style

Judged on the last frame of both motions (zoom in, pan right) with the final settings, at viewing size and in the enlarged crops. The other four motions (zoom out, pan left, up and down) were rendered for three stills (Iceland, the Harvesters, the oil interior) and showed nothing the two did not. A vertical pan's lag is taken from the window's height, so it is the same share of the travel as a pan across.

![3D castle, zoom in, final settings](depth-motion/final-castle-zoom.jpg)

![Watercolour street, pan, final settings](depth-motion/final-watercolor-street-pan.jpg)

![Woodblock, pan, final settings](depth-motion/final-woodblock-shower-pan.jpg)

![Engraved harvest, pan, final settings](depth-motion/final-engraving-harvest-pan.jpg)

![Pixel art, pan, final settings](depth-motion/final-pixel-art-pan.jpg)

![Silhouette, zoom in, final settings](depth-motion/final-silhouette-zoom.jpg)

| Style (ADR-0032) | Tested on | Result | Offer |
| --- | --- | --- | --- |
| photo | Iceland | Clean; the person stands off the rocks | Yes |
| cinematic | Oil interior | Clean | Yes |
| documentary | Pea pickers | Figures clean; foliage between arms stretched in the enlarged crop | Yes |
| vintage-film | 1967 lava cave | Clean | Yes |
| noir | Abandoned farm | Clean; the fence post stands out | Yes |
| oil | Harvesters | Tree and figures clean; sky between branches stretched in the enlarged crop | Yes |
| watercolor | Dory, street | Clean | Yes |
| woodblock | Shower, snow | Clean; rain lines behind a figure bend slightly | Yes |
| storybook | Caldecott dinner | Clean | Yes |
| dark-fantasy | Doré engraving | Clean | Yes |
| 3d-animation | Castle | Clean | Yes |
| low-poly | Island | Clean | Yes |
| isometric | Suburb | Clean; isometric scenes have little real depth, so the effect is slight | Yes |
| paper-cutout | Silhouette | No damage; the figure moves against its paper as a cut layer would | Yes |
| clay, cyberpunk, synthwave | Not tested | Rendered or photographed scenes with depth, like the 3D and photo stills | Yes, checked in #480 |
| anime | Not tested | Flat fills with outlines, like the woodblock prints, which held up | Yes, checked in #480 |
| pixel-art | Platformer | The pixel grid breaks: pillars bend, pieces of a block are left behind | No |
| flat-vector | Platformer | No damage, but the depth is invented: platforms slide against the sky | No |
| cartoon | Not tested | Flat design, like flat vector | No |
| pencil, ink | Engraved harvest, pen landscape | Dense parallel hatching bends visibly; a sparse sketch barely moves (the model sees little depth) | No |
| manga, comic | Not tested | Line work and hatching, like pencil and ink | No |
| chalkboard | Not tested | Flat drawing on a board | No |

"No" means not in a channel's pattern and not suggested. Following the product's stance of warnings over locks, the user can still turn depth on for such a still, with a note that the style tends to bend or tear.

The depth model's own numbers do not tell flat pictures from deep ones: the pixel art scene has as wide a depth range as the photographs (the share of its range between the 1st and 99th percentiles is 0.99). The style, which Bardo knows for every drawn picture, is the better guide.

## Time

### Container

Medians over the twenty stills, 5 s clips at 1080p, 4 cores:

| Step | Time |
| --- | --- |
| Depth, model loaded and run once | 0.63 s (0.51 to 0.72) |
| Today's zoom or pan | 2.6 s (1.8 to 2.9) |
| `displace`, both maps written | 6.8 s (6.1 to 7.6), of which 0.4 s for the maps |
| Mesh | 21.4 s (19.0 to 25.0), framing the still at 2× (0.7 s) not included |

`displace` adds about 4.2 s per 5 s still clip, and depth 0.6 s once per still: a 60 s Short of twelve stills renders about a minute longer, a Long video of a hundred stills about eight minutes longer, with every still moving with depth. The depth of a still never changes and can be kept beside it, so it is paid once.

### Time on the runners

Medians over 40 clips (20 stills × zoom in and pan right), 5 s at 30 fps, 4 threads each, from the workflow's reports. The first run uses the raw depth and 6%, the second the final settings; times match within 5%, so the table shows the final run (the zoom row comes from the first).

| Runner (4 cores) | Depth, once per still | Zoom today | Displace | Mesh |
|---|---|---|---|---|
| ubuntu-latest, AMD EPYC 9V45 | 0.31 s | 2.1 s | 5.5 s (2.6×) | 13.3 s (6.3×) |
| windows-latest, Intel Xeon Platinum 8573C | 0.77 s | 3.4 s | 7.2 s (2.1×) | 21.8 s (6.4×) |

The ranking is the same as in the container: displace costs two to three times today's zoom, the mesh six. A 1080p moving still renders in well under its own length on every machine measured.

### Memory

Not measured separately. A moving still with depth holds, while its clip plays, three more 8-bit pictures at twice the output's size beside the still it holds today (the two maps and the neutral one, 8 MB each for a 1080p output), and each frame passes through two faded maps and two three-plane maps of 25 MB each on its way to `displace`. ADR-0019 already notes that render memory grows with the number of stills; #480 measures a Long render with every still in depth.

## What #480 builds

1. **An option on the motions Bardo has, not a seventh motion.** Every zoom and pan can run with depth; the editor shows it beside the motion, and the channel's motion pattern has it on or off (off for channels that exist today, as ADR-0019 did for motion itself). Offered and suggested for the 18 styles above; for the other eight, and for stills whose style Bardo does not know (imported pictures, `FromNotes`), available with a note.
2. **`displace` in the render graph** as described above, with the settings this spike settled: depth dilated 6 and blurred 2 (in the model's pixels), lag at most 4 % of half the visible width at Medium. Subtle and Strong could scale the lag with the zoom (3 % and 5 %), to be looked at in #480.
3. **Depth once per still**, kept as a file beside the still, run as a job with the queue's progress and cancel (DirectML where it starts, the CPU otherwise). A still with no depth yet renders without it rather than waiting.
4. **The maps** written by Bardo when the render plan is built (0.4 s each at 1080p), or drawn by ffmpeg from the depth picture in the graph if that proves as fast.
5. **Golden frames** in `media` for a zoom and a pan with depth, and unit tests for the parallax's arithmetic (the probe's `warp.rs` tests carry over).

The verdict rests on the last frames and enlarged crops of eighty clips, compared by eye. How the parallax reads in motion on a phone, against today's motion, is the check #480 carries out before it is offered by default anywhere: the side-by-side clips are in the workflow's artifacts and can be made again with `tools/figures.py --videos`.
