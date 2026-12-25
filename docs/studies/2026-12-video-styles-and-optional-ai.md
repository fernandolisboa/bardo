# Study: more video styles, optional AI and cheaper production

- Status: Accepted. The tickets are filed under the tracking issue #468.
- Date: 2026-12-09
- Kind: a study. It reads a planning brief against the code on `main` and says what to take, what to leave and why. Accepted parts become a spec and an ADR of their own before any code.

## The question

A planning brief proposed a next phase for Bardo with five goals:

1. Many video styles (3D, technical explainer, cartoon, hand painted, cinematic, motion graphics, and documentary built from excerpts of other videos).
2. AI that is optional at each step: by hand, procedural (code, free), a local model, or a paid API.
3. Lower spending, by doing more inside Bardo: procedural renderers, open media, local models.
4. A guided flow with checkpoints instead of one click.
5. Videos that stay monetizable: real human work in each video and variation between videos.

It also proposed an architecture (one scene representation every renderer and model reads and writes, provider traits with four implementations each and fallback chains, a content-hash cache, an asset ledger, a vision critic loop, a shot recipe catalog, a real-time procedural engine with Blender and ComfyUI beside ffmpeg) and a long list of open source projects to learn from.

This study answers: what of that does Bardo already do, what is worth adding, and what is not.

## Short answer

Most of the brief describes Bardo as it is. Stages with checkpoints, adapters behind domain ports, estimates before every paid step, budgets, provenance, open media with licences, attribution, learned styles, localized versions and the reuse notice are on `main`. Rebuilding them around a new central representation would cost months and buy nothing a user could see.

Four ideas in the brief are new to Bardo and worth their cost. All four are free to run and none needs a new provider:

| # | Idea | Why it earns its place |
| --- | --- | --- |
| A | **Composed scenes**: numbers, dates, lists, quotes and titles drawn by Bardo from a small description, animated on the narration's words | The only new *style* that costs nothing per video, cannot drift between scenes, and makes each video visibly different. It extends what ads already do (ADR-0040, ADR-0044) to every video. |
| B | **Pacing check**: a local quality gate for long stretches with no change of picture | Cheap, measured from the cut; the reference numbers already exist in a learned style's *measures*. |
| C | **Variety notice**: how alike a channel's recent videos are | YouTube's monetization page refuses channels whose videos "feel interchangeable"; Bardo holds every input needed to measure that and measures none of it today. |
| D | **Footage map**: long footage read as text (transcript and shot changes) so stretches are found and cut by reading | Bardo imports footage but gives no help finding the 20 seconds that matter in 40 minutes. Needed for the user's own recordings and declared imports today, and it is the base excerpts for commentary are built on. |

One more is worth a spike before a decision: **depth motion on stills** (a 2.5D parallax from the depth model Bardo already ships).

A fifth was decided on 2026-12-09 (see *Decisions*): **excerpts for commentary**, a sixth basis for declared imports, built on the footage map so the option is ready when a video needs it.

Four more were added on review, each behind a spike or a spec of its own: **posed characters**, **3D scenes through Blender**, **free scenes written as HTML** and **run ahead**.

Everything else is declined or deferred, with reasons, in *What is not worth it*.

The work already queued (the dossier's remaining slices #443 to #446 and the interface styles, #393) stays first. Only the two spikes can run beside it, because they draw nothing.

## What Bardo does today

Paths are on `main` at the date above.

### Shape

A Rust workspace (ADR-0001): `crates/domain` (types, rules and ports), `crates/ai` and `crates/banks` and `crates/publish` (adapters), `crates/media` (ffmpeg sidecar, composition), `crates/vision` (local ONNX models), `crates/storage` (SQLite), `crates/app` (state and jobs), `crates/ui` (GPUI, the only crate that imports it).

### The flow already has stages and checkpoints

`crates/app/src/stages.rs` defines the stages of a video: Dossier (or Brief for an ad), Script, Narration, Capture, Scenes, Clips, Edit, Render, Publish. Before them, Research and Themes rank ideas with the decision engine. The Overview shows each video's **next step** with its paid estimate. Every text a model writes waits for review; every paid step shows its estimate first and is sent once (ADR-0030). This is the brief's nine-step flow, with different names.

### Providers are already ports with adapters

| Port (`crates/domain/src/`) | Adapters |
| --- | --- |
| `TextGenerator` (`text.rs`, takes images too) | Claude (`ai/src/claude.rs`) |
| `WebResearcher` (`web_research.rs`) | Claude web search (`ai/src/claude_research.rs`) |
| `DecisionEngine` (`decision.rs`) | JEV (`ai/src/jev.rs`) |
| `ImageGenerator` (`image.rs`) | Gemini image (`ai/src/gemini.rs`) |
| `ClipGenerator` (`clip.rs`) | Higgsfield API, Higgsfield plan, Kling, Google (`ai/src/higgsfield.rs`, `higgsfield_plan.rs`, `kling.rs`, `google_clips.rs`) |
| `TakeGenerator` (`take_model.rs`) | Higgsfield, Kling, BytePlus |
| `SpeechSynthesizer`, `SpeechAligner`, `SpeechTranscriber`, `VoiceChanger`, `VoiceIsolator` (`speech.rs`) | ElevenLabs (`ai/src/elevenlabs.rs`) |
| `MusicGenerator` (`music_track.rs`) | ElevenLabs |
| `VideoAnalyst` (`video_analyst.rs`) | Gemini (`ai/src/gemini_video.rs`) |
| `MediaBank` (`media_bank.rs`) | Commons, Openverse, NASA, Pexels, Pixabay (`crates/banks/src/`) |
| `VisionModels` (`take_analysis.rs`) | local ONNX: face mesh, depth, person mask (`crates/vision/src/`) |
| `ShotComposer` (`product_shot.rs`) | local, tiny-skia and ffmpeg (`media/src/product_shot.rs`, `media/src/ffmpeg/card.rs`) |
| `VideoUploader`, `InsightsReader` and the sign-in ports | YouTube, TikTok, Instagram, X (`crates/publish/src/`) |

### "By hand", "procedural" and "local" already exist where they pay

- **By hand**: the script is editable and can be typed; a narration can be imported and aligned (`app/src/narration_import.rs`); footage, music and pictures can be imported (`app/src/media_import.rs`); a dossier can be filled by hand; every cut is manual.
- **Procedural, free**: motion on stills (ADR-0019), transitions (ADR-0016), captions with the spoken word highlighted (ADR-0020), composed product shots and end cards (ADR-0040, ADR-0044), the attribution card, the finish (#445, specified), quality gates in the render review.
- **Local models**: face mesh, depth and person mask (ADR-0024), local takes (ADR-0026), product cut-out (#300, spiked).
- **Open media**: the dossier's media pool with a licence catalog, licence records, declared imports with a basis, a media review, re-checks before publishing and attribution in every post (`docs/spec/dossier.md`, ADR-0056).

### Cost control

Production modes price the whole video before anything is made (`domain/src/production.rs`); budgets, project keys and spend caps exist (`domain/src/budget.rs`, `cost.rs`); the Costs screen records what was really paid.

### Style

A catalog of 26 visual styles applied by Bardo to every prompt (ADR-0032), shot looks, caption styles, a storyboard plan with reference shots, cast and recurring objects (ADR-0029), and **learned styles** that write down how reference videos are made, with measured pace (ADR-0052).

### What Bardo does *not* do, despite the brief's guess

Bardo does not cut news or other people's videos into new videos. It never downloads from a network (ADR-0052); a reference video is read once and only text about its technique is kept. Footage on the timeline is the user's own import, found media under a known licence, or a declared import. Fair use is excluded by the dossier spec (§ Not in this feature) and the guide says so.

## Gap analysis

| Area | Exists | Change | Idea reused from |
| --- | --- | --- | --- |
| Styles: drawn looks (cartoon, painted, cinematic, 3D look) | 26 visual styles, learned styles, cast and continuity | None. "3D", "watercolor", "clay" are already looks the image and clip models draw. | — |
| Styles: motion graphics, explainer, data | Product shots, end cards and the attribution card are composed locally | **Add composed scenes for every video (A)** | Code2Video and HyperFrames: have the model write a description a deterministic renderer plays, not pixels. Bardo's version is a typed description, not code. |
| Styles: documentary from excerpts | Found media, declared imports, reuse share and notice | **Footage map (D)**, then **excerpts for commentary (E)** | video-use: give the model, and the user, the video as text |
| One scene representation | The scene plan (`domain/src/scene.rs`) and the timeline (`domain/src/timeline.rs`) are that contract, versioned by migrations | None. A composed scene carries its own small description and renders to a clip the timeline already understands. | — |
| Providers per step | Ports and adapters, table above | None now. See local models in *What is not worth it*. | — |
| Cost before generating | Whole-video estimate per production mode, per-step estimates, budgets | None | — |
| Cache by content hash | Paid answers are kept and never paid twice (ADR-0030); bank searches are cached | None. Asking a paid model the same thing again is, by intent, a request for a different answer. | — |
| Asset ledger and provenance | `Generation`, licence records, declared imports, attribution block and card, `render.credited_files` | None | — |
| Open archives | Five built-in banks; custom banks from a YAML or JSON file are specified (#443) | Ship example descriptions for the archives the brief lists with #443, where their API fits the format. No new mechanism. | OpenMontage's "no key" path |
| Vision critic | The media review describes and ranks candidates; product checks are by eye | Deferred: see *Picture check* | ViMax, Code2Video |
| Shot recipes and channel identity | Learned styles, visual styles, channel motion pattern, caption styles, templates | None. A second catalog beside learned styles would be two places for one thing. | — |
| Rhythm rules | Cut suggestions, word timings, cut snapping, a learned style's measures | **Pacing check (B)** | the brief's "never long without something new" rule |
| Repetitive content risk | Reuse share and notice | **Variety notice (C)** | — |
| Voice timed to words | Word timings from the provider or by alignment | None; composed scenes use them for cues | — |
| Localized versions, thumbnails, metadata, publishing | ADR-0023, ADR-0021, uploads to four networks, export for five | None | — |

## Proposal

### A. Composed scenes

**What the user gets.** Any scene of any video can be *composed* instead of drawn: Bardo draws it on the computer from a short description, for free, and it moves on the narrator's words. First designs, a fixed catalog in `domain` like the visual styles and ad frameworks:

| Design | Shows | Typical source |
| --- | --- | --- |
| `title` | A title and an optional line under it | chapter openings |
| `key_number` | One number, its unit and a caption, counting up | a fact entry holding a number |
| `comparison` | Two to six labelled bars or sizes | fact entries |
| `ranked_list` | Up to seven lines revealed one by one | the script's own list |
| `timeline` | Up to eight dated events on a line | the dossier's *event* entries, which already carry a *when* |
| `quote` | A quotation and who said it | a sourced entry |

Maps and charts over time are left out of the first catalog; the description's format is versioned so designs are added without touching old videos.

**How it fits what exists.**

- `SceneKind` (`domain/src/scene_kind.rs`) today belongs to ads. It gains `Composed`, allowed in every video. Everything ADR-0040 says of a composed picture holds: never sent to a model, never a reference, counted as free in the whole-video estimate, the scene keeps the drawing and clip it had so going back costs nothing.
- A composed scene renders to a **clip file** through the media sidecar, as end cards do. The timeline, proxies, transitions, finish and render need no change, and no real-time engine is needed for preview.
- Its **look** (colors, typeface, corner and line weights) comes from the channel, so two channels never share a face; a learned style's Visual section may suggest it.
- Its **cues** tie an element to a word of the scene's sentence. Word timings turn a cue into a time, so a new narration moves the elements with it.
- The scene planner may **propose** composed scenes where the script states numbers, dates or lists, as the ad planner proposes product shots; the user turns any scene to composed or back.
- A number or date shown on screen is a statement. With a dossier, each value names the confirmed entry it came from, and the dossier check flags one that no entry backs, as it does for a sentence.

**The description (initial, version 1).** Stored with the scene as JSON, read into typed structs in `domain`; unknown keys and unknown designs are refused, as in the bank description format.

```json
{
  "format": 1,
  "design": "comparison",
  "title": "How far the probes travelled",
  "items": [
    { "label": "Probe A", "value": 24.9, "unit": "billion km", "entry": 41, "cue": 6 },
    { "label": "Probe B", "value": 20.8, "unit": "billion km", "entry": 42, "cue": 11 }
  ],
  "footnote": "As of 2026"
}
```

`entry` is the dossier entry a value came from (absent when the video has no dossier); `cue` is the index of the word of the scene's sentence at which the item enters (absent: all at once). A design fixes which fields it reads and their limits.

**What must be learned first (spike).** How to draw animated frames with good text. Product shots use tiny-skia for the picture and libass through ffmpeg for text. Candidates: (1) tiny-skia frames with a Rust text shaper, piped to ffmpeg; (2) still layers composed once and animated by ffmpeg filter expressions and ASS animation tags, with no new dependency; (3) `vello_cpu` (Apache-2.0 or MIT; 0.5.0 when the spike ran). The spike renders the `comparison` and `timeline` designs each way at 1080 × 1920 and 1920 × 1080 on the CI runners and reports frames per second, text quality in Latin scripts with accents, binary size and Windows build risk. GPU rendering and a live preview are out of the spike: a composed clip of a few seconds may take a few seconds to make.

**Result (#469, [`docs/spikes/composed-scenes.md`](../spikes/composed-scenes.md)).** Way 1: tiny-skia frames, text shaped by harfrust and filled as outlines, frames drawn on up to four threads and piped to the sidecar. It draws 74 to 125 frames a second on one thread, depending on the runner, and makes a 4-second clip in about 0.9 to 1.3 s on four; its letters match vello_cpu's; it adds about 1.6 MB on Windows; and its frames are the same, byte for byte, on Linux and Windows. Way 2 is declined: it is fast, but with tags alone it cannot ease a position, count a number or grow a round bar, so it falls back to one event per frame, and it lays text out without a shaper. `vello_cpu` draws five times faster but adds 3.4 MB and a pre-1.0 dependency; it stays the way to go if a design needs blur or other filters in motion. A design becomes a pure function from description, word timings and time to a display list, so the renderer can change without touching the designs.

**Specified (#471).** [`docs/spec/composed-scenes.md`](../spec/composed-scenes.md) and ADR-0057 turn this section into a spec; where they differ, the spec wins. The description is called a *composition* there, and a channel's look its *graphics*, since *description* and *look* already mean other things in Bardo.

### B. Pacing check

A quality gate (`domain/src/render.rs` holds the others) measured from the cut: the longest stretches where the picture does not change (no cut, no element entering, no motion), listed with their times in the Edit stage and the render review. The limit comes from the video's format (a default per Short and Long) or, with a learned style in use, from that style's measured median shot. A warning, never a block. A composed scene's cues count as changes.

As built (#475), what the slice settled:

- **The limits.** 5 seconds in a Short and 10 in a long video, each from 2 to 30 in Settings › Dossier. No network publishes a number: both are Bardo's rule of thumb, stated as such.
- **A learned style's limit** is the middle one of the median shots measured in its reference files, kept between 2 and 30 seconds. A link is never measured, so a style of links alone leaves the format's limit, and so does a style whose *Pacing* the user switched off for the video. A style with nothing written on pacing has no such switch, and its numbers still apply.
- **What stands still.** A still with no motion, a clip past its end, a held frame, a composed clip between its elements' entrances and after the last one, and the black left when the sound outlasts the pictures. A playing clip counts as a change all along: Bardo does not look inside it.
- **One stretch or two.** Two pieces of the same picture side by side are one stretch, unless the framing or the finish changes between them.
- **Left out.** Scenes with no media, which another gate names, and end cards, which stand still to be read.
- **Where.** A line above the editor's timeline says how many and the longest; the list is in the inspector while nothing is selected. The render review lists them under its warning, and each opens the editor there. Lengths compare as they are shown, to the tenth of a second. The warning is kept with the rendered file, as the others are, and a run ahead does not halt on it.

### C. Variety notice

A local comparison of a video with the channel's last videos on what Bardo already stores: template and its version, script length and scene count, visual style, opening words of the script and of the title, thumbnail look, share of composed, drawn, found and animated scenes, music prompt. Where most of them repeat across the channel's recent videos, the Overview and the upload review say which, beside the reuse notice. Bardo's own rule of thumb, stated as such, as the reuse threshold is. No model, no cost, never a block.

As built (#476), what the slice settled:

- **Compared with what.** The channel's other *made* videos, newest first: rendered and not archived, or posted. Drafts are left out, since one with only a script says little. The look-back (5 videos, 3 to 10) counts videos other than the one looked at, and a channel with fewer shows nothing. Ads, highlights and loose videos are neither compared nor counted.
- **When two videos are the same in something.** The same template version; script length and scene count within 10% (or one scene); the look most scenes were drawn in, read from the prompts that drew them, so a channel's change of style does not rewrite its past; the first three words of the script and of the title, whatever the case, the punctuation or the number; the thumbnail's look and where its text stands; the shares of scene kinds within 10%; at least half of the longer words of the music prompt.
- **When it repeats.** More than half of the last videos are the same as this one in it. What this video lacks is not compared, and under four things compared there is no notice.
- **The threshold** is the share of what was compared that repeats: 75%, from 50% to 90%. A format kept on purpose (template, length, scenes, look, thumbnail and scene kinds: six of nine, or of eight with no music) stays under it while the words are new.
- **Where.** The Overview shows it for the newest video in progress of each channel, the upload and export reviews for their own video. Each thing named links to where it is changed; what is changed on the stage itself says so instead, and so does what waits for the render (title and thumbnail). The template's link says that it reaches the next scripts.

A record of the user's own work on a video (edits, rewrites, approvals), exportable as evidence for a monetization review, is **not** proposed now: nothing asks for it yet, and the data it would summarize is already kept.

### D. Footage map

For a footage file in a video (imported, a capture, or a declared import): one job transcribes it (the existing `SpeechTranscriber`, paid, with its estimate) and reads its shot changes (the sidecar's `scene` score, already used for learned styles, free). The result is a list of **moments**, each with its time, its words and a thumbnail, searchable by text. Picking a stretch adds it to the cut with its in and out points. A footage with no speech gets shots only, for free.

By itself it changes nothing in what may enter a video: it reads the user's own material and declared imports.

As built (#477), what the slice settled:

- **Which files.** A video file the user imported into the video and a declared import. A capture whose sound became the narration is listed in the media as the user's recording and becomes footage when they bring it in. Found media and generated clips have no map.
- **One reading, by the file.** The map uses the reading that Highlights built (#706): kept by the file's fingerprint, in parts, each paid once. The same file in two videos, or as a source video, is read once. The reading stays while any of them uses the file, and a video's package carries it.
- **A replaced file.** The file is fingerprinted each time its map opens, so another file in its place starts unread. Footage from before the map is looked at once, when Bardo starts.
- **A moment** starts at a change of shot, and at a new passage of speech (a pause, a sentence's end or another speaker), so a talking head in one take is still a list. Sounds such as laughter show between the words.
- **Paid or free.** Two buttons: speech and shots, with its price, or the shots alone, which send nothing. A file with no sound offers only the second.
- **Marking.** By moments, by words, or by two points in the player with nothing read. The last is the way in for excerpts (section E).
- **On the cut.** A stretch enters the video track at the join nearest to the playhead, as one edit. Over the picture is left to section E.
- **Where.** In the editor, in place of the preview and the inspector, opened under each file in the media.

### E. Excerpts for commentary

Specified on 2026-12-22 in `docs/spec/dossier.md`, section *Excerpts for commentary*, with ADR-0068; where they differ from what follows, they win.

Decided on 2026-12-09: Bardo offers excerpts of other works for commentary and criticism as an option the user turns to when a video needs it. It amends the dossier spec (§ Not in this feature) and ADR-0056, in a spec amendment and an ADR of its own, before code.

- **A sixth basis** for a declared import: *commentary or criticism*. Like every basis it is the user's declaration, confirmed and timed; Bardo still assumes nothing, and the guide keeps saying so. The file is one the user has: Bardo downloads nothing from a network (ADR-0052 stands).
- **An excerpt, not a file, reaches the cut.** With this basis a footage enters the timeline only as stretches picked on its footage map, each with its in and out points.
- **Each excerpt names what it is for**: the sentence or sentences of the script that comment on it, and a purpose (the object of the criticism, an illustration of the argument, a historical sequence), in the user's words. An excerpt with no sentence shows a warning.
- **Measures shown, never enforced**: each excerpt's length and its share of its source, the share of the cut's time where the narration speaks over or right around excerpts, and the number of distinct sources. They sit beside the reuse share, which already counts these imports, with limits that are Bardo's own rules of thumb and settings.
- **A record per video**: every excerpt with its source, credit line, times, purpose and the sentences tied to it, exportable as a file with the video's package. The attribution block and card credit each source as they do every declared import.
- **Never to a model that draws.** As found media, an excerpt's frames are never a reference, a portrait or the start of a clip.

### F. Posed characters

A recurring character that never changes face, at no cost per video. Not a rig with bones and keyframes: a **pose sheet**. The image generator draws the character once in a fixed set of poses and expressions with mouth shapes, in the channel's visual style; the user reviews and keeps it (as a persona look or a World character is kept today); Bardo cuts each pose out on the computer (#300) and, in a composed scene, shows the pose the scene asks for over a backdrop and moves the mouth with the narration's word timings. It is one more design of composed scenes (`character`), so it shares their description, cues and renderer. Its spike measures whether a sheet comes out consistent enough across poses to pass for one character, and how the mouth reads at the narration's pace. **Outcome (2026-12-22):** passed. A sheet is drawn pose by pose with the first pose as reference, on the picture model that answers with a transparent ground (no cut-out; other models draw on a plain ground and go through #300's); mouth shapes are edits of each speaking pose, of which Bardo keeps only the mouth as a patch; word timings drive the mouth, tempered by loudness. A starting sheet of four poses with two mouths on three of them costs about US$ 0.43 ([report](../spikes/pose-sheets.md)).

### Spike: 3D scenes through Blender

Blender installed by the user, its path set in Settings (found on the path when it is there), run by Bardo with no window and a script that builds a scene and renders a clip; never bundled. Assets are files the user imports, bought or free, each with its declared basis as any import. The model proposes the script from the scene's description; the user sees the render and corrects it through the scene chat, as with any scene. The spike builds ten scenes of three kinds (an object turning, a set with a camera move, a relief map) and reports how many are usable on the first or second try, the render time per clip on the reference machine, and what a script may be allowed to do (no network, no files outside the scene's folder). Those numbers size the feature or drop it.

**Outcome (2026-12-22, #483): build it, in four slices.** Three scenes of ten were usable as first written, eight after one correction and nine after two; the tenth, a face, never was. Places from real elevation data, machines, diagrams, architecture and imported models come out well; faces and anything sculpted do not. An operating system sandbox holds the script on Windows and Linux while Blender still draws. A clip takes hours without a graphics card and an estimated 2 to 7 minutes with the reference machine's, which a check on it confirms before #735. As a motion guide renderer it is far slower than Bardo's own and stays out. Order: spec and ADR (#733), Blender on this computer (#734), relief maps and imported models from typed data (#735), scenes the text model writes (#736). Report: [`docs/spikes/blender-scenes.md`](../spikes/blender-scenes.md). Spec: [`docs/spec/3d-scenes.md`](../spec/3d-scenes.md), ADR-0067.

### Spike: free scenes written as HTML

When no design fits, the model writes the scene as one HTML page with CSS animation, and Bardo renders it frame by frame in a Chromium-based browser installed on the computer, run without a window. Which browser is a choice in Settings: Edge is on every Windows machine, so the option works with nothing installed, and Chrome or another Chromium-based browser can be picked instead. A second call looks at sampled frames and corrects layout faults before the user sees it; the user reviews as with any scene. The page runs with no network and no access to files. The spike checks which browsers can capture frames deterministically, on the CI runner and the reference machine, measures time per clip, and counts how many of twenty scenes need zero, one or more corrections. Writing Python animation code (Manim) instead was weighed and left out: it brings a Python install and its native libraries for the same result. **Outcome (2026-12-22):** passed, to be built as a spec and three slices after the planner proposes composed scenes (#474). Nineteen of twenty scenes were usable after at most two corrections and only six without one, so the second look is part of the feature; a five-second clip takes about five seconds to film; frames are the same to the eye between browsers and systems, not byte for byte; and a browser is offered only after it has filmed a test page, which Edge, Chrome, Brave and Helium pass and Vivaldi and Opera do not ([report](../spikes/html-scenes.md)). Specified as *custom scenes* in [the spec](../spec/custom-scenes.md) and ADR-0066.

### Run ahead

An option per video, off unless turned on: Bardo carries the video through its stages by itself up to the stage the user marks, the last one included. How far it goes is the user's choice and the user's responsibility. Turning it on states plainly what may happen (money spent on steps nobody looked at; with Publish marked, a post nobody watched) and takes a ticked *I accept these risks*, kept with its time; marking Publish takes a tick of its own.

What stays is information and the user's own limits, not supervision: a run stops when the next step would pass the budget the user set for the video; what a model writes still passes the checks that exist (the dossier check, the claims check, quality gates), and a failed check stops the run where the same failure would stop the user; and everything accepted on the user's behalf is marked *not reviewed* and listed, so it can be reviewed afterwards. This changes the principle "AI-assisted, never automatic" stated in the specs to "automatic only where the user asked for it", so it comes with a spec and an ADR of its own. **Outcome (2026-12-11):** specified in `docs/spec/run-ahead.md` and ADR-0058, in seven slices.

### Spike: depth motion on stills

Economy mode shows stills with zooms and pans. The depth model already shipped for takes (`crates/vision/src/depth.rs`) can give a still a slight parallax. The spike measures, on twenty drawn scenes of different visual styles, whether a displacement by depth (ffmpeg's `displace`, or a small mesh warp in tiny-skia) looks better than the current motion without tearing at edges, and how long it takes. If it passes, it becomes one more `Motion` (ADR-0019); if not, the idea is dropped. **Outcome (2026-12-10):** passed with `displace` and a filtered depth map, as an option on the existing zooms and pans rather than a seventh motion, offered for 18 of the 26 styles; the mesh is dropped ([report](../spikes/depth-motion.md)).

## What is not worth it

| Proposal in the brief | Verdict | Reason |
| --- | --- | --- |
| One scene representation every renderer and model reads and writes | Declined | The scene plan and the timeline are that contract already, with 107 migrations of history. A new one means rewriting the planner, the editor, storage and packages for no visible gain. Composed scenes need only their own small description. |
| Four implementations of every provider with fallback chains per scene | Declined | The ports exist. A chain that silently moves from free to paid breaks "nothing paid without an estimate"; the user choosing per scene (drawn, found, composed) is the same control, visible. |
| Cost estimate per scene, budget per video and channel | Exists | Production modes, budgets, project keys, Costs. |
| Content-hash cache of generations | Declined | Paid answers are already never paid twice. A repeated request for a picture is a request for another picture. |
| Asset ledger, credits from the ledger | Exists | Licence records, attribution block and card. |
| Shot recipe catalog per channel | Declined | Learned styles, visual styles, caption styles and the channel's motion pattern already hold a channel's identity. |
| Real-time procedural engine on Vello; a timeline in the manner of a non-linear editor | Declined as an engine | The renderer Bardo has draws composed scenes to clips; the editor exists and is being redesigned (#393). The composed scenes spike (#469) kept the present renderer: tiny-skia is fast enough and draws text as well; `vello_cpu` stays the way to go only if a design needs blur or other filters in motion. |
| Local video models through ComfyUI (Wan 2.2, LTX-2, Hunyuan) | Declined now | The reference machine has 12 GB of video memory. Wan 2.2's own page asks 24 GB for its smallest model and reports up to nine minutes for five seconds at 720p on such a card. A Long video with every scene animated has around a hundred clips: days of rendering. Where local video is feasible (the three clips of an animated hook) the API costs cents. ComfyUI is also a second install the user must keep working. Revisit when hardware or models change by an order of magnitude. |
| Cloud GPUs on demand (RunPod, Modal) | Declined | A paid provider with more to operate than the ones Bardo has. |
| Local narration (Kokoro, Chatterbox, Qwen3-TTS) | Deferred, see *Decisions* | Kokoro's weights are Apache-2.0, but its phonemes come from espeak-ng (GPL-3.0) or a large dependency set; it does not clone a voice, so narrators' voices would not carry over; and word timings would still need an aligner, which today is the paid one. Worth a spike only if narration is a cost that matters. |
| Local Whisper, CLIP search, upscaling | Declined | Transcription is cheap and rare; the media review already ranks candidates; no feature waits on upscaling. |
| Downloading videos from networks to cut them (yt-dlp pipelines) | Declined | ADR-0052: the platforms' rules are product requirements. |
| Open archives as new built-in banks | Folded into #443 | Openverse already indexes the Met, the Rijksmuseum, Europeana and part of the Smithsonian. The Internet Archive, the Library of Congress and others fit, or do not fit, the custom bank format; #443 ships example files for those that do. |

### Picture check (deferred, not declined)

A vision call that compares a drawn picture with its scene (who appears, the recurring objects, stray text) before its clip is paid for. The port takes images already. It is deferred because nobody has measured how often it would catch what the user rejects by eye; it becomes a ticket once a sample of rejected pictures says it would.

## Reference projects, in one line each

Licences were read on each project's page on 2026-12-09 unless marked.

| Project | Licence | What Bardo takes |
| --- | --- | --- |
| OpenMontage | AGPL-3.0 | Nothing new: its no-key path and cost estimates are Bardo's media pool and estimates. Ideas only. |
| ViMax | MIT | Carrying character references and key frames across shots: Bardo's cast, reference shots and follow-on clips (#446). |
| Code2Video | MIT (paper at ICML 2026; the page gives no improvement figure) | A deterministic renderer fed by a model's description: composed scenes. Its write, look and correct loop: the free scenes spike. |
| TheoremExplainAgent | paper | As above. |
| NarratoAI | MIT | Narration over existing footage: the footage map. |
| video-use | MIT | Video as text (words with times, composite stills on request): the footage map. |
| HyperFrames | Apache-2.0; Node and headless Chrome | A model writes HTML, a browser engine renders it frame by frame: the free scenes spike, with a browser the user has in place of its runtime. |
| ShortGPT, MoneyPrinterTurbo, claude-code-video-toolkit, Toonflow and similar | not re-checked | Nothing Bardo lacks. |
| openshorts, clipsai, MXClip, VideoHighlighter, ai-video-editor, Youtube-clipper-skill | not re-checked | Transcript plus shot changes as the index: the footage map. Their ingest from networks is declined. |
| Remotion, Manim, Motion Canvas | not re-checked | None. |
| vello, vello_cpu | Apache-2.0 or MIT | Measured in the composed scenes spike (#469); not taken. |
| harfrust | MIT | Text shaping for composed scenes (#469); the maintained successor of rustybuzz. |
| rustmotion | MIT | Evidence that scenes from JSON without a browser work in Rust; read its scenario format during the spec. |
| motion-canvas-rs, tellur, wavyte, FilmCraft | not found or not re-checked | None relied on. |
| Wan 2.2 | Apache-2.0 | Declined now (hardware). |
| LTX-2 | its own community licence, free under a revenue limit | Declined now. |
| ComfyUI | GPL-3.0 (would run as a separate program) | Declined now. |
| Kokoro-82M | Apache-2.0 weights; espeak-ng is GPL-3.0 | Deferred. |

**Policy facts checked.** YouTube's channel monetization policies page (read 2026-12-09) has sections named *Generic or Repetitive Content*, *Reused content*, *Unsatisfying or Off-putting Content* and *AI Personas Related to Sensitive Topics*; says the reused content policy "applies to your channel as a whole"; and says channels whose content "feels interchangeable from video to video" may not monetize. Its dated note of 15 July 2025 renames "repetitious" to "inauthentic" content. A wave of demonetization in November 2026 is reported by blogs only and was not confirmed.

## Target architecture

Nothing moves. Three small pieces are added where their kind already lives.

```mermaid
flowchart LR
  subgraph domain
    SP[Scene plan] --> SK[Scene kind: drawn, found, composed]
    SK --> CD[Composed description v1 + design catalog]
    TL[Timeline]
    QG[Quality gates: + pacing]
    VN[Variety of a channel]
    FM[Footage map: moments]
  end
  subgraph media[media sidecar]
    CC[Composed clip renderer] --> FF[ffmpeg]
    SC[Shot changes] --> FF
  end
  subgraph ai
    TG[TextGenerator: planner proposes composed scenes]
    ST[SpeechTranscriber]
  end
  CD --> CC --> TL
  WT[Word timings] --> CC
  DE[Dossier entries] --> CD
  TG --> SP
  ST --> FM
  SC --> FM --> TL
  TL --> QG
  SP --> VN
```

## Order of work

1. **Now, beside the queued work** (no UI, no migration): the composed scenes spike and the depth motion spike.
2. **After the dossier's last slice (#446)**: composed scenes spec and ADR, then its slices. The slices that draw screens wait for the redesign's Scenes slice (#401), and follow the redesign's rules for UI work.
3. **Then**: pacing check, variety notice, footage map, in that order; depth motion if its spike passed.
4. **After the footage map**: the amendment for excerpts for commentary, then its slice.
5. **Built on composed scenes, in this order**: posed characters, the Blender spike, the free scenes spike.
6. **Independent, when wanted**: run ahead.
7. **Only on a decision**: local narration, the picture check.

## Tickets

Filed on 2026-12-10 as sub-issues of #468: tickets 1 to 17 are #469 to #485, in this order. Each is one issue and one thread. "Reviewers" are the lenses of the adversarial review.

| # | Ticket | Goal and acceptance | Tests | Reviewers | Model, effort |
| --- | --- | --- | --- | --- | --- |
| 1 | Spike: drawing composed scenes | A standalone crate under `spikes/` renders `comparison` and `timeline` three ways on the CI runners; a report in `docs/spikes/` names the way to use, with numbers. No app code. | The spike's own workflow | architecture, correctness | Opus 5.5, medium |
| 2 | Spike: depth motion on stills | Twenty stills, both methods, side by side with the current motion; a report with a pass or drop. No app code. | The spike's own workflow | correctness | Opus 5.5, medium |
| 3 | Spec and ADR: composed scenes | `docs/spec/composed-scenes.md` and an ADR: the description format, the design catalog and each design's limits, looks per channel, cues, what the planner is told, the dossier tie, terms for `docs/CONTEXT.md`, the slices. | — | architecture, spec against ADR-0040 and the dossier spec | Fable 5.2, medium |
| 4 | Composed scenes: description, designs and the clip | `domain` reads and validates version 1; the sidecar renders each design to a clip in both frame shapes; a composed scene is free in every estimate and never reaches a model. | Unit tests in `domain` (limits, refusals, cue to time); golden frames in `media` | correctness, architecture, security (untrusted text into the renderer) | Opus 5.5, medium |
| 5 | Composed scenes by hand | In Scenes, any scene turns composed or back; a form per design; the look comes from the channel; guide page and tour updated; every interface style and theme. | State tests in `app`; the look walk | correctness, design | Opus 5.5, medium; design review on Fable 5.2, medium |
| 6 | Composed scenes proposed by the planner | The planner proposes composed scenes with cues; values name dossier entries; the dossier check flags an unbacked value; an unknown design is read as a drawn scene. | Recorded fixtures for the planner; unit tests for the fallback rules | correctness, security (model output as data) | Opus 5.5, medium |
| 7 | Pacing check | The quality gate, its two defaults, the learned style's limit, shown in Edit and the render review. | Unit tests in `domain` on built cuts | correctness | Opus 5.5, medium |
| 8 | Variety notice | The measure, its threshold as a setting, the notice on the Overview and the upload review. | Unit tests in `domain` on built channels | correctness, spec | Opus 5.5, medium |
| 9 | Footage map | The job, moments, search, add a stretch to the cut; estimate first; free without speech. | Fixtures for the transcriber; sidecar test on a sample file | correctness, architecture | Opus 5.5, medium; design review on Fable 5.2, medium |
| 10 | Spec amendment and ADR: excerpts for commentary | `docs/spec/dossier.md` and a new ADR amending ADR-0056: the sixth basis, excerpts, purposes, the measures and their defaults, the record's layout, guide wording. | — | spec against ADR-0052 and ADR-0056, architecture | Fable 5.2, medium |
| 11 | Excerpts for commentary | The basis in declared imports; excerpts from the footage map to the cut; purposes and tied sentences; the measures at Edit, the render review and the upload review; the record's export; guide and tour. | Unit tests in `domain` (measures, warnings); state tests in `app` | correctness, spec, design | Opus 5.5, medium; design review on Fable 5.2, medium |
| 12 | Depth motion (only if ticket 2 passes; it passed) | Depth as an option on the motions stills have, in the editor and the channel's pattern, as the spike's report describes. | Unit tests; golden frames | correctness | Opus 5.5, medium |

Further tickets, each sized after its spike or spec:

| # | Ticket | Goal and acceptance | Model, effort |
| --- | --- | --- | --- |
| 13 | Spike: pose sheets | Five characters in three visual styles; a report on consistency across poses, the cut-out and the mouth. | Fable 5.2, medium |
| 14 | Posed characters | The `character` design, the sheet's review and storage, the mouth on word timings. Slices named in the composed scenes spec's amendment. | Opus 5.5, medium; design review on Fable 5.2, medium |
| 15 | Spike: 3D scenes through Blender | As described above; a report with the three numbers. No app code. | Opus 5.5, medium |
| 16 | Spike: free scenes written as HTML | As described above; a report. No app code. | Opus 5.5, medium |
| 17 | Spec and ADR: run ahead | The option, how far it may be marked (Publish included), the warning and the accepted risks, the budget stop, the *not reviewed* mark and list, what each stage accepts by itself. | Fable 5.2, medium |

A note for #443, not a ticket: ship example bank descriptions for the open archives whose API fits the format, and say in the guide which do not.

## Decisions

Each is a choice only the product's owner can make. The recommendation is this study's.

1. **Excerpts of other people's videos for commentary.** The dossier spec excluded fair use; the brief asks for a documentary style built on it. **Decided 2026-12-09: add it**, as an option kept ready and not as the usual way to make a video: a sixth basis, *commentary or criticism*, with its tools (section E, tickets 10 and 11), after the footage map. YouTube's reused content policy is judged on the whole channel and is separate from copyright, so the reuse share and the variety notice keep applying to these videos.
2. **Composed scenes.** Go ahead with tickets 1 and 3 to 6? **Recommended: yes**, spike now, the rest after #446. Accepted 2026-12-09.
3. **Local narration.** Is the narration bill worth a spike on a local voice that cannot use the narrators' cloned voices? **Recommended: no**, unless narration is a noticeable share of the Costs screen. Decided 2026-12-09: no.
4. **Variety notice and pacing check.** **Recommended: yes**, both small. Accepted 2026-12-09.
5. **Order.** Keep the dossier and the interface styles first, with only the spikes beside them? **Recommended: yes.** Accepted 2026-12-09.
6. **The additions made on review.** Posed characters, the Blender spike and free scenes written as HTML were taken on 2026-12-09, and animation code in Python (Manim) was left out. Run ahead was decided the same day as written in its section: the user marks how far it goes, Publish included, on accepted risks. Their order among themselves (posed characters, then the Blender spike, then free scenes) was confirmed on 2026-12-10, with the browser for free scenes as a choice in Settings.
