# Spike: pose sheets for a recurring character (issue #481)

Date: 2026-12-22. Part of #468 and the [study of video styles and optional AI](../studies/2026-12-video-styles-and-optional-ai.md) (*F. Posed characters*). Builds on: the composed scenes spec ([`docs/spec/composed-scenes.md`](../spec/composed-scenes.md), ADR-0057), the picture models Bardo offers (#568, #573), the cut-out on the computer ([spike #277](product-cutout.md), slice #300).

A posed character is drawn once as a **pose sheet**: a fixed set of poses, each with a few mouth shapes. Bardo then shows the pose a scene asks for over a backdrop and moves the mouth with the narration. This spike asks whether the image model draws a sheet consistent enough to pass for one character, what the smallest useful sheet is, how the poses are cut out, how the mouth is driven, and what a sheet costs.

Five characters were drawn in three of ADR-0032's visual styles: a history teacher and a fox (2D cartoon), a scientist and an old sailor (3D animation), a girl detective (storybook). Their descriptions, the six poses and the three mouth shapes are in [`spikes/pose-probe/plan.toml`](../../spikes/pose-probe/plan.toml). Google's image models drew 91 pictures for US$ 5.41 (see *What was spent*).

## Answers

| Question (#481) | Answer |
| --- | --- |
| Verdict | **Pass.** All five characters keep their face, proportions and clothes across the six poses, in all three styles |
| How to draw a sheet | **One request per pose, with the first pose as reference**, on Nano Banana 3 with a transparent ground. Every pose comes back at the same size and in the same place (within 3 pixels of 1,152), so poses swap in place with no alignment |
| One request for the whole sheet | Also holds the character, and costs half as much, but the model does not keep to what each pose says (mouths open, heads turned away). Nano Banana 3 kept to the grid in 5 of 5; of the three sheets the two other models drew, two have seven and eight figures where six were asked. Not used |
| Smallest set that reads as a talking character | **Four poses** (at rest, explaining, pointing, thinking) with **two open mouths** (a little open, wide open) on the three the character speaks in: 10 pictures. Six poses with three mouths on three of them is 15 |
| Mouth shapes | A mouth is an **edit of a finished pose** ("this exact picture, except for the mouth"). The edit redraws the whole picture by a little, so Bardo keeps only the mouth's rectangle as a patch and lays it over the pose: nothing else moves |
| Cutting out | **Not needed on Nano Banana 3**: it answers with a real alpha channel, clean on hair, fur and fingers. On the models that cannot, the cut-out on the computer (#300's model) cut 12 of 12 poses drawn on a plain ground cleanly, with a faint light rim on curls |
| Driving the mouth | **Word timings choose when and which shape, loudness only tempers it.** Loudness alone opens the mouth on time but keeps it open through whole phrases and cannot round the lips; it is the fallback for a narration with no word timings |
| Cost of a sheet | **About US$ 0.43** for the smallest set and **US$ 0.64** for six poses with three mouths on three (1K pictures, Nano Banana 3). Redoing one pose is **US$ 0.05**, plus US$ 0.04 for each of its mouths. Counted from the tokens Google reported at its list prices, not read from a bill |
| What was judged how | Consistency, edges and seams were judged on the pictures and on frames of the clips, by one viewer. How the mouth reads in motion is judged by eye on the sample clips: the spike's numbers describe the motion, they do not grade it |

## What was built

No app code. `spikes/pose-probe/` is a standalone crate with its own workspace and lock file, so the app's build and tests never compile it. It forbids `unsafe`.

| Piece | What it does |
| --- | --- |
| `plan.toml` | The characters, styles, poses and mouth shapes, and how every pose is framed |
| `src/draw.rs`, `src/google.rs` | The paid part: draws the plan's stages through Google's Interactions API inside a budget, and writes a ledger of every request with the usage Google reported and its cost at list prices |
| `paid-run.toml`, `.github/workflows/pose-spike.yml` | One paid run. While the spike ran, a job of the workflow drew a run when a push changed that file, once per run number and never past the run's budget. That job was removed when the spike ended (it is in the file's history): the workflow now only builds and tests the probe, and the last run in `paid-run.toml` draws nothing |
| `src/mouth.rs` | Finds the mouth in an edit (the region where it differs most from the pose) and cuts it as a patch laid over the pose with a soft edge |
| `src/sheet.rs` | Cuts a transparent whole sheet into its figures (the islands of its alpha) |
| `src/talk.rs` | Which mouth shape shows at a moment: from word timings, from loudness, or from both |
| `src/clip.rs` | A sample clip: backdrop, pose by pose, the mouth on the narration; frames piped to ffmpeg |
| `tools/narration.py`, `clips.toml` | A stand-in narration with word timings, spoken by `espeak-ng` on the computer |
| `tools/cutout.py` | The cut-out on the computer, for pictures with a plain ground |
| `tools/figures.py` | The pictures below |

Run it, from `spikes/pose-probe`, with the pictures of a paid run in `out` (they are not in the repository; the figures and clips below are what was made of them):

```
cargo run --release -- mouths --poses out/nb3/teacher --out work/mouths/teacher
python tools/narration.py clips.toml teacher work/narration
cargo run --release -- clip --poses out/nb3/teacher --mouths work/mouths/teacher \
    --narration work/narration/teacher.json --audio work/narration/teacher.wav --out teacher.mp4
```

## The models

Prices and features were read on 2026-12-22 from Google's [pricing](https://ai.google.dev/gemini-api/docs/pricing) and [image generation](https://ai.google.dev/gemini-api/docs/image-generation) pages.

| Model | In Bardo | A 1K picture | Transparent ground |
| --- | --- | --- | --- |
| Nano Banana 3 (`gemini-nano-banana-3`) | Offered (#568) | US$ 0.034 | **Yes**, `response_format.background = "transparent"` on the Interactions API |
| Nano Banana 2 (`gemini-3.1-flash-image`) | The default | US$ 0.067 | No |
| Nano Banana Pro (`gemini-3-pro-image`) | Offered | US$ 0.134 | No |

Google's pages describe the transparent ground only on the Interactions API (`POST /v1beta/interactions`), which is the request the probe sends. Bardo's adapter speaks `generateContent` (`crates/ai/src/gemini.rs`), so a sheet drawn by Bardo is a new request shape in that adapter. Nano Banana 3 thinks before it draws, billed as text output: 0.6 to 2.9 thousand tokens a request here, which puts a 1K picture at US$ 0.038 to 0.053 instead of the US$ 0.034 of the picture alone.

Google's content filter refused three harmless requests of 95 (`400`, `prohibited_content`; counted in the runs' logs, since the ledgers keep only a request's last try), each time a prompt it took on the next try. The probe sends a refused request again; a refusal is not billed.

## Does the sheet hold the character

### One request per pose, the first pose as reference

The first pose (at rest) is drawn from the style, the description and the framing. Each other pose is asked for with that picture attached: "the same character again, the same face, proportions, clothes, colors and drawing style, at the same size and from the same distance, in a new pose". Thirty pictures on Nano Banana 3, plus one pose of each character drawn a second time (the last figure in each row):

![The teacher's six poses and one redone](pose-sheets/poses-teacher.jpg)
![The fox's](pose-sheets/poses-fox.jpg)
![The scientist's](pose-sheets/poses-scientist.jpg)
![The sailor's](pose-sheets/poses-sailor.jpg)
![The detective's](pose-sheets/poses-detective.jpg)

- **Face, proportions, clothes:** held in 30 of 30 and in the 5 redone. Small things carry over: the pen in the scientist's pocket, the dots on the fox's scarf, the satchel's strap.
- **Size and place:** measured on the alpha, the top of the head sits on the same row within 3 pixels of 1,152 in every pose of a character, the legs on the same column within 5, and the head keeps its width within 10 pixels, except the teacher's where it turns to point (17 narrower). A pose replaces another with no alignment step.
- **What each pose says:** followed, down to "mouth closed" in every pose, which the mouth edits need.
- **What drifts:** the fox's tail is on the other side in the pose drawn again; the storybook character's brush texture differs a little from pose to pose, as a painted style would.

Nano Banana 2, Bardo's default, was asked the same for two characters on a plain gray ground. It also holds the character in 12 of 12 and keeps size and place within 1 pixel, but it does not keep to "mouth closed" (2 of 12 open), one of its figures points with the other arm, and its figures are smaller in the frame.

### One request for the whole sheet

One 4K picture, the six poses in a grid of three by two:

![The teacher's whole sheet](pose-sheets/sheet-teacher.jpg)
![The detective's](pose-sheets/sheet-detective.jpg)

On Nano Banana 3 the grid came out as asked in 5 of 5, every figure cut out of the sheet by its alpha alone (`pose-probe sheet`), each about 1,350 pixels tall. The character holds within a sheet. But the poses are looser: mouths are open where the pose said closed, and heads turn to a profile when pointing, which leaves no room to lay a mouth patch drawn for a face seen from the front. And every figure sits where the model put it, so poses do not swap in place without aligning them.

The two other models drew three sheets between them (a fourth was refused, see *What was spent*), too few to rank them. Top: Nano Banana 2 drew seven figures of two sizes; Nano Banana Pro drew the fox's six in the grid, but whole and pointing with the other arm. Bottom: Pro drew the sailor eight times:

![Whole sheets on the other two models](pose-sheets/sheets-other-models.jpg)

The whole sheet costs US$ 0.13 on Nano Banana 3 against US$ 0.26 for six poses one by one. That saving is not worth the looser poses: a sheet is drawn once and used in every video.

## Mouth shapes

A mouth shape is an edit of a finished pose: "this exact picture again, unchanged in every detail, except for the mouth: wide open, as on a loud 'ah'". Twenty-three edits on Nano Banana 3: three shapes on the pose at rest for all five characters, two shapes on the explaining and pointing poses for two.

![Closed, a little open, wide open and rounded, for each character](pose-sheets/mouths.jpg)

All 23 came back as the same character with the mouth asked for, in the picture's style. None came back identical elsewhere: every edit redraws the whole picture by a little (a mean difference of 0.5 to 1.3 of 255 outside the mouth), and the wide mouth usually raises the eyebrows too. Swapping whole pictures would make the character shimmer with every syllable.

So `src/mouth.rs` keeps only the mouth: it takes the difference between the edit and the pose, blurs it, starts at its strongest point and grows over what changed with it. That found the mouth in 23 of 23 (rectangles of 75 to 200 pixels a side). The patch is laid over the pose with an 8-pixel soft edge; no seam shows in the clips' frames, on a beard, on fur or on the painted style.

What this rests on: every character has its mouths on the pose at rest, and only the teacher and the scientist have them on two more poses (a little open and wide open on the explaining and pointing ones, eight edits). No mouth was tried on a head turned well away from the viewer.

One request for a strip of four heads with four mouths also works and costs US$ 0.06 instead of US$ 0.13, but the heads come at another size and place than the pose, so each mouth would have to be aligned to it. Not followed.

![A strip of four mouths in one request](pose-sheets/mouth-strip-scientist.jpg)

Two things on Google's page were not tried and may make the patch step simpler: Nano Banana 3 takes a mask that limits an edit to its white pixels, and it segments an object of a picture into a transparent PNG.

## Cutting out

Nano Banana 3's transparent pictures need no cut-out: the alpha is clean around curls, fur and fingers, and empty where the ground was (the pictures above are those, laid on a plain color).

For the models with no transparent ground, the 12 poses Nano Banana 2 drew on a plain gray ground were cut on the computer with BiRefNet lite, the model #300 builds on (here the ready-made 1024 × 1024 export, 8 s a picture on four cores of a 2.1 GHz Xeon; the app's own export is 768 × 768). All 12 are fit to use. Enlarged, a faint rim of the gray ground stays on the curls and around the fingers:

![The teacher's poses from Nano Banana 2, cut out on the computer](pose-sheets/cutout-teacher.jpg)
![Enlarged: curls and a hand](pose-sheets/cutout-zoom.jpg)

A whole sheet at 4K is too large for the cut-out's 1024 × 1024 input to keep its edges; it would have to be cut figure by figure.

## Driving the mouth

`src/talk.rs` decides the shape for every step of a twelfth of a second (a mouth that changes faster reads as flicker; drawn animation holds a mouth for two frames of 24).

- **Word timings alone.** Inside a word the mouth opens once per group of vowels, into the shape that vowel asks for (`a` wide, `o` and `u` rounded, the others a little open), and half closes on the way to the next; between words it closes.
- **Loudness alone.** Closed under 12 % of the clip's loud level, a little open under 50 %, wide above.
- **Both.** Word timings as above; a quiet stretch inside a word closes the mouth, and the wide shape is kept for the loud syllables.

On the teacher's 15.5-second narration:

| Drive | Shapes drawn | Changes a second | Closed while a word is spoken | Open in silence | Wide open, of the clip |
| --- | --- | --- | --- | --- | --- |
| Loudness alone | 3 | 4.9 | 3 % | 8 % | 47 % |
| Word timings alone | 4 | 5.2 | 18 % | 3 % | 13 % |
| Both | 4 | 5.2 | 20 % | 3 % | 11 % |
| Both | 3 | 4.7 | 20 % | 3 % | 11 % |
| Both | 2 | 3.4 | 20 % | 3 % | 0 % |

Loudness alone is not enough for the look wanted: the mouth stays open through a phrase (closed for 3 % of the spoken time, wide open for nearly half the clip) and it cannot tell an `o` from an `a`. It does follow the voice with no word timings at all, so it is the fallback for a narration that has none. With word timings the rounded shape shows for 4 to 12 % of a clip: it is the first shape to leave out. (A pose with no patch of the shape asked for shows the little-open one, and the table counts what was shown: the teacher has the rounded mouth on the pose at rest only.) With one open shape the mouth only opens and closes, 3.4 times a second.

The clips, one per character, and the four drives side by side:

- [teacher](pose-sheets/clip-teacher.mp4), [scientist](pose-sheets/clip-scientist.mp4): three speaking poses, each with its mouths
- [fox](pose-sheets/clip-fox.mp4), [sailor](pose-sheets/clip-sailor.mp4), [detective](pose-sheets/clip-detective.mp4): mouths on the pose at rest only; the other poses are silent beats
- [the teacher on four drives](pose-sheets/clip-teacher-mouth-drives.mp4)

The narration is a stand-in spoken by `espeak-ng`, so nothing was paid for it. Each phrase is spoken on its own and its words are timed in proportion to how long each takes spoken alone: close to a provider's alignment, not equal to it. The voice is robotic; the pace (165 words a minute) is a narration's.

## What a sheet costs

Counted on Nano Banana 3 at 1K (864 × 1,152 for a 3:4 pose), thinking included, from the tokens each answer reported at the list prices. These are not amounts read from a bill:

| Request | Cost | Time |
| --- | --- | --- |
| A pose (with or without the reference) | US$ 0.044 (0.041 to 0.053) | 13 s (up to 21) |
| A mouth, as an edit of a pose | US$ 0.042 (0.040 to 0.045) | 13 s (up to 25) |
| A pose drawn again | US$ 0.050 (0.046 to 0.054) | 18 s |
| The whole sheet in one request, 4K | US$ 0.130 | 33 s |

| Sheet | Pictures | Cost |
| --- | --- | --- |
| Smallest: 4 poses, 2 mouths on each of 3 | 10 | US$ 0.43 |
| 6 poses, 3 mouths on each of 3 | 15 | US$ 0.64 |
| Every pose speaks: 6 poses, 3 mouths on each | 24 | US$ 1.02 |

Redoing one pose is US$ 0.05, and its mouths must be drawn again with it (US$ 0.04 each), since a mouth is a patch of that exact picture. On Nano Banana 2 a pose is US$ 0.069 and the sheet needs the cut-out; on Nano Banana Pro a picture is US$ 0.134.

A 1K pose is 1,152 pixels tall, enough for a figure that fills a 1080p frame's height. The same request at 2K costs US$ 0.050 for the picture alone instead of US$ 0.034.

## Recommendation

Build posed characters (#482) this way:

1. **The sheet is drawn pose by pose**, the first pose from the style and the description, the others with the first as reference, each framed the same way, mouth closed. On Nano Banana 3 with a transparent ground, through the Interactions API. Any other picture model the user picks draws on a plain ground and goes through the cut-out of #300.
2. **Mouths are edits of each speaking pose**, kept as patches: the mouth's rectangle found by difference, laid over the pose with a soft edge. A pose with no mouths is a silent beat.
3. **The starting sheet** is four poses (at rest, explaining, pointing, thinking) with two mouths (a little open, wide open) on the first three; the user adds poses and the rounded mouth one by one, each at its stated price, and redoes any pose alone.
4. **The mouth follows the word timings**, tempered by loudness, in steps of a twelfth of a second; loudness alone where a narration has no word timings.
5. **The whole sheet in one request is not used** to make the sheet.

Open for #482's spec: whether the review shows the sheet before the mouths are paid for (the poses are 40 % of the smallest sheet's cost and decide whether the character is kept); what happens to a sheet when the channel's visual style changes; and whether a pose may be flipped by Bardo, which is free but mirrors anything asymmetric (the satchel's strap, the fox's tail).

## What was spent

Google's image models, counted from the usage each answer reported at the list prices of 2026-12-22 (every request, its prompt, the usage reported and its cost are in the runs' ledgers, in [`pose-sheets/ledgers/`](pose-sheets/ledgers/)):

| Run | What | Pictures | Cost |
| --- | --- | --- | --- |
| 1 | One request, refused by the content filter | 0 | US$ 0.00 |
| 3 | The same prompt built up a part at a time | 5 | US$ 0.20 |
| 4 | One pose on each of the three models | 3 | US$ 0.25 |
| 5 | Poses, whole sheets, mouths, strips, redone poses; two characters on Nano Banana 2; two whole sheets on Pro | 83 | US$ 4.96 |
| | | **91** | **US$ 5.41** |

Run 2 failed before sending anything. The last request of run 5 (a whole sheet on Nano Banana 2) was refused with `429`: the project was "temporarily rate-limited to prevent exceeding its monthly spending cap". The cap set on the project was close to the spike's allowance of US$ 10, so either Google holds requests back before the cap is reached or the project had other spending that month. The spike's own count is the table above; what Google billed is on the project's billing page. That refusal is the only sign from the billing side, and it may mean the bill is higher than this count. No further run was made, and the workflow's paid job was removed.

The probe's own limits, for whoever reuses it: a request that times out is sent again and counted once, and an answer that arrives but cannot be read is counted as free; neither happened in these runs.
