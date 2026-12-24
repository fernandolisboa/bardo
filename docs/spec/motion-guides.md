# Motion guides spec

- Status: Accepted. Slice A landed with this spec; later slices write what they settle back here.
- Date: 2026-12-15
- Issue: #608 (tracking #603, linked from the PRD #4)
- Spike: #606, `docs/spikes/motion-guides.md`
- Decision record: ADR-0062
- Builds on: scene references in clips (#605), drafts and finals (#604), composed scenes (ADR-0057), paid calls sent once (ADR-0030), a provider per kind of work (ADR-0061)

## Goal

Give the video model the scene's camera, lens, blocking and cut timing as a picture it can follow, not a sentence it may ignore. A **motion guide** is a silent greybox clip (boxes, balls and tubes, the sky, the sun) drawn by Bardo on the computer, for free, and sent with the scene's references as a reference video.

## Principles

- **Typed data, fixed renderers.** The text model writes JSON; Bardo checks it and draws it. Nothing a model writes is compiled or run.
- **Free and approved first.** A guide costs nothing; the user sees it and approves it before a clip that uses it is paid.
- **The user's renderer.** Two renderers, each switchable; neither takes over from the other by itself.
- **Only where it helps.** A guide goes only to clip models that take reference videos.

## Vocabulary

| Term | Meaning |
| --- | --- |
| **Motion guide** | A scene's greybox clip that sets the camera, lens, blocking and cut timing, drawn by Bardo from a **guide** in the format `bardo.motion-guide/1`. On screen: *Motion guide* / *Guia de movimento*. |
| **Guide** (data) | The JSON the text model writes: `fps`, `world`, `shots` (each with camera keys), `shapes` (each with keys at scene frames, optional `parent`, `repeat`, `cycle`, `from`/`until`, `detail`, `taper`, `unlit`). Read into `MotionGuide` in `domain`; the format is described in the spike. |
| **Pass** | One of the engine's five pictures of a frame: *guide* (sent to the model), *clean* (the empty set), *wire*, *depth*, *ids*. |
| **Guide renderer** | *Motion guide (Rust)* or *Motion guide (C++)*. On screen: *Rust* / *C++* inside the *Motion guides* section. |
| **Contact sheet** | One frame per shot of a guide, shown in the scene before approval and given once to the model that checks the guide: the text model that wrote it, or the one *AI checks* names (#788). |

## Settings: *Motion guides* / *Guias de movimento*

- *Motion guide (Rust)*: on or off. On by default. Draws any size; uses the graphics card, or the processor when there is none.
- *Motion guide (C++)*: on or off. On by default. The reference engine as it is: draws 1920 × 1080 only, which the row says.
- *Default renderer*: Rust, C++ or *Ask each time* (offered only with both on). Rust by default. A video may have its own among those on (#607, `docs/spec/openai-and-google.md`, *Models per video*).
- Both off: guides are not offered anywhere.

## Flow

1. A scene whose clip model takes reference videos offers *Make a motion guide*. The text model turns the scene's shot (camera and lens from #605's plan, the narration's length) into a guide, with the format's prompt; an invalid answer is retried once with the check's message.
2. Bardo draws the guide's contact sheet with the chosen renderer and has it checked once against the shot list, with one correction at most: by the text model in the same answer, or, when *AI checks* names another model, by that one's verdict and the text model's correction (*Settled in #788*).
3. The user sees the contact sheet and plays the guide; the scene chat can change it; *Approve guide* marks it approved. A changed guide needs approval again.
4. The clip request carries the approved guide as a reference video (one job: "camera, lens, framing and timing"); the clip's provenance names the guide's fingerprint and its renderer.
5. A guide for one shot may replace part of a scene's clip, as the reference workflow's fix of one shot.

## Slices

| Slice | What | Depends on |
| --- | --- | --- |
| A (#608) | `MotionGuide` in `domain`: format, checks, sampler, `cycle`, the prompt; golden frames from the spike | - |
| B (#622) | The Rust renderer in `media` (wgpu, CPU path on a software adapter, four frames in flight) and a queued job that encodes with the ffmpeg sidecar | A |
| C (#623) | The C++ renderer as a sidecar: `cargo xtask` builds the vendored engine and `film_json.cpp` with MSVC in Windows CI; the installer ships `film.exe`, both `Guide.dll`, `preview.hlsl` and the C++ runtime; started in its own folder | A |
| D (#624) | Settings *Motion guides*, guide page and tour | B (C may land after: its row then reads unavailable) |
| E (#625) | The scene's guide: writing it, contact sheet, self-check, approval, scene chat, the clip request's reference video and provenance | B, D |

## Settled in slice B (#622)

- **The port.** Every guide renderer is a `GuideRenderer` (`crates/media/src/motion_guide`): it draws a range of a checked guide's frames, one pass, at a size, as raw RGB (three bytes a pixel, rows top to bottom) into a sink, one call a frame, in order; it asks the job before each frame whether to stop and reports the share written; it says what drew (`Gpu(name)` or `Cpu`). Errors: cancelled, a size it does not draw, not on this computer, failed while drawing, the encoder's. The C++ renderer (#623) implements the same port.
- **The Rust renderer.** wgpu 29 (the version GPUI already brings, built once) on the graphics card, the spike's WGSL and five passes, four frames in flight. Its processor path draws when wgpu finds no adapter, only a software one (`DeviceType::Cpu`: WARP, llvmpipe), or one whose textures cannot hold the picture; a device that fails to start (it says so, or reports out of memory while its pictures are made) also falls to the processor; trouble the device reports while drawing fails the guide with that reason instead of a panic. That is a choice inside one renderer, never another renderer. The processor path draws on up to four threads, frames written in order.
- **Golden frames.** The processor path draws the spike port's bytes (FNV-1a over 78 frames of the five scenes in all five passes, 320 × 180, 180 × 320, 1920 × 1080, 1080 × 1920 and 4096 × 4096). The graphics-card path is held within a mean of 0.25 levels and 0.3 % of channels off by more than 8 of the processor's, ten frames a scene and pass so the ring comes back in order; Linux's llvmpipe skips the wire pass (coarser derivatives, as the spike found). Windows CI always has WARP, so the card path is tested there on every run.
- **Sizes.** The renderer draws 16 to 4096 pixels a side, even (the encoder halves the colour's resolution). The MP4 holds at most 9,437,184 pixels a frame, OpenH264's limit (4096 × 2304 fits, 4096 × 4096 is refused before drawing). A guide for a video is drawn at its frame shape's size (1080 on the short side).
- **The MP4.** At the guide's own frame rate, silent, software H.264 (OpenH264 where it works, as composed clips), BT.709, a keyframe a second, `+faststart`; written to a partial file renamed once every frame is in, so a stopped or failed guide leaves no file.
- **The contact sheet.** The first frame of each shot, drawn at the guide's shape with its longest side 640, four to a row, saved as a PNG.
- **The job** (`motion_guide`): names the guide, the pass, the size, the renderer and the two files' names. It checks the guide again, draws the sheet (the first 5 % of its progress), then the MP4; a stopped or failed guide leaves neither file. A renderer not on this computer fails the job with that reason; nothing stands in. A job picked up after the app closed starts over, unless both files are already there. Free: no key, budget or consent. `Bardo::draw_motion_guide` queues one; the scene's guide (slice E) records the files and what drew them.

## The C++ renderer (slice C, #623)

- **Where it is.** The engine, unchanged, and Bardo's film `film_json.cpp` live in `native/motion-guide/` (moved from the spike). `cargo xtask build-motion-guide` builds them with MSVC (`native/motion-guide/build.cmd`) into `.motion-guide/`; on other systems it builds the processor engine alone with g++, for development. `cargo xtask package` ships the Windows build as `motion-guide\` beside `bardo.exe`: `d3d11\` (`film.exe`, the Direct3D 11 `Guide.dll`, `preview.hlsl`) and `cpu\` (`film.exe`, the processor's `Guide.dll`), each with `msvcp140.dll`, `vcruntime140.dll` and `vcruntime140_1.dll`, and `NOTICES.txt`. The engine's MIT licence and the runtime's note also end `THIRD-PARTY-NOTICES.html`, which Settings › About opens.
- **How it runs.** `bardo_media::cpp_guide::CppGuide` finds the folder (`BARDO_MOTION_GUIDE_DIR`, then beside the executable) and starts `film.exe` in its own folder, the checked guide sent on standard input (`MOTION_GUIDE_SCENE=-`, so no path has to survive the console's code page), frames read as RGB from its output, four ahead at most; cancel kills it. Without the folder the renderer reads as unavailable and nothing else changes.
- **Its two builds.** Direct3D 11 draws; when it cannot start (no frame came), the processor build draws instead: a choice inside this renderer, as the Rust renderer's CPU path is. A run that fails after its first frame is an error, never drawn again.
- **Size.** 1920 × 1080 only: any other size is refused with that reason before anything starts.
- **`cycle`.** `film_json.cpp` reads `cycle` as the domain's sampler does.
- **Same bytes.** `crates/media/tests/fixtures/motion-guide-golden.txt` holds frames of the spike's scenes from the Rust CPU path. Windows CI holds the C++ processor build to them byte for byte (`BARDO_REQUIRE_MOTION_GUIDE`) and the Direct3D 11 build to the processor's frames within the spike's edge differences (mean under 0.02 of 255, under 0.1 % of pixels off by more than 8); the Windows end-to-end Media job holds the installed engine to the same (S12.958). As in the spike, only the CPU paths of both renderers draw the same bytes; Direct3D 11 matches the Rust wgpu path.

## Settled in slice D (#624)

- **Where.** A Settings tab of its own, *Motion guides* / *Guias de movimento* (`bardo:go/settings/motion-guides`), after *Media banks*: a *Renderers* group with one field per renderer (its name, *On*, *Off* or *Not on this computer*, *Offer this renderer*, what it draws), then *Default renderer* as segments *Rust*, *C++*, *Ask each time* (*Perguntar toda vez*). A choice the settings do not offer is shown greyed; with both off the default's place says that guides are offered nowhere.
- **The rule** (`GuideRendererSettings` in `domain`). A default that names a renderer names one that is on, and *Ask each time* stands only with both on. Turning off the default's renderer makes the one still on the default (a settings change the tab shows at once, not a job switching renderers). With both off the default is kept for the day one comes back on. `pick()` answers *hidden* (both off), *use* the default, or *ask*; slice E reads it through `Bardo::guide_pick`. It does not know the frame shape: C++ draws 1920 × 1080 only, so slice E checks the shape too. `Bardo::draw_motion_guide` refuses a renderer that is off (`GuideOrderError::Off`).
- **Unavailable.** A renderer that is on but not in this copy of Bardo (`Bardo::guide_renderer_available`, the same registry the job draws with) reads *Not on this computer* with a note that no guide can be drawn with it and none stands in; a default naming it gets the same notice under *Default renderer*. It stays the user's choice: the setting is not changed for it.
- **Kept.** Three columns of `user_profile` (migration 0135: `guide_rust_on`, `guide_cpp_on`, `guide_default`); a default a later Bardo wrote reads as one that is on. The settings file carries them (`guide_renderers`: `rust`, `cpp`, `default`); a file without them keeps the ones here; the import saves them at once. Backups copy the database, so they keep them too.

## Settled in slice E (#625)

- **Where it is offered.** Under a scene's camera motion on the Clips stage, in every interface style: *Make a motion guide* when the scene has its picture, its video model takes reference videos (`ClipGenerator::reference_videos`; today the Higgsfield plan's Seedance 2.0, 2.0 Mini, 2.5, 2.6 and 2.6 Flash and Happy Wan) and the scene's length fits what that model takes. With *Ask each time* one button a renderer; C++ is offered only for a landscape (16:9) video and says so otherwise (`renderer_draws`, since `pick()` knows no shape). Both renderers off: nothing is offered.
- **The job** (`scene_guide`, one a scene). Writes the guide from the scene's narration, picture, camera motion and length with the format's prompt (Prose; an invalid answer retried once with the check's message, then the job fails); draws it with the chosen renderer at the video's shape (the `motion_guide` drawing, as one step of this job); gives the contact sheet once to the text model with the shot list (JSON answer `fits`, `note`, and a revised guide when it does not fit); a revised guide is drawn once more and replaces the first drawing. Costs: up to two text calls, priced and consented as `motion_guide`; the drawing is free. Checkpointed after each step.
- **Kept on the scene** (`SceneGuide`, migration 0136 `scene.motion_guide`): the guide, its renderer and what drew it (card or processor), the MP4 and sheet files, the check's note, the shape, the length and *approved*. A new guide, or a changed camera motion, is not approved; *Remove* deletes it and its files; a replaced guide's files are removed.
- **Approval before paying.** Only an approved guide goes with a clip. The clip uploads it (`stage_reference_video`) as the first reference video, puts the guide line first in the prompt, and its provenance (the reference notes) says `motion guide <fingerprint> drawn by <renderer>`. A guide that does not go says why there (`motion guide left out: …`: not approved, the model takes no reference videos, exact frames asked of a model that cannot mix them, its length, its file unreadable). A model that cannot mix a first frame with reference media opens on the scene's picture as a reference instead; Happy Wan with a guide and a last frame is refused before anything is sent.
- **Followed up in #645.** The scene chat changing a guide (flow step 3) and a guide for one shot replacing part of a clip (step 5).

## Settled in #645

- **The chat changes a guide.** A scene with a guide opens the clip chat even without a clip. The chat sees the guide's shots, whether it is approved, and its contact sheet; it may offer `change_guide` (with no clip, only that). Applying it queues the `scene_guide` job with the current guide and the request in the task (`guide_change_task`: same total frames, keep what was not asked to change), the same check and one retry, drawn with the renderer that drew the guide. The changed guide replaces it unapproved; the chat line follows its job (`SceneGuide.job`) to *waits for approval* and *approved*. An option proposed for another guide (fingerprint) does not apply.
- **A guide for one shot.** `shot_fixes` lists a guide's shots (`guide_shot_spans`, from each shot's frames at the guide's rate) and whether each can be fixed: only with two or more shots, an approved guide, a final clip that is not slowed, a model that takes reference videos and starts on an exact frame beside them, a shot whose length the model takes, and a shot that ends within the clip. *Fix this shot* (`Bardo::fix_scene_shot`) makes a clip of the shot's length (`shot_call`) from the clip's own frame at the shot's start, with that stretch of the guide cut on the computer (`MediaEngine::join_video`) as its reference video and a prompt that keeps the clip's look. Its first seconds are joined into the clip in place of the stretch (before + new + after, at the clip's size and rate, silent) as a pending clip whose notes say `Shot fix of shot N "name" (a–b s) in <file>`. A clip or guide that changed before submission fails the scene and sends nothing.

## Settled in #788

- **Who checks.** The model in force under *AI checks* (#787), when it is not the one that writes. *Same as the writer*, and the writer's own model named there, send the two requests of slice E, byte for byte.
- **The checker judges.** It gets the task the writer was given, the shots, the guide and the contact sheet, all as data, under instructions of its own (`GUIDE_REVIEW_INSTRUCTIONS`: another model wrote the guide), and answers `fits` and `note`, no guide. A note is cut at 2,000 characters. An answer that cannot be read counts as one that found nothing, as in slice E.
- **The writer corrects, once.** When the guide does not fit, the text model gets its task, its guide, the contact sheet and the note in `<findings>`, marked as data with `<` escaped (`guide_correction_task`), and answers the whole guide. Bardo draws it in place of the first. It is not checked again. An answer that is no valid guide, or changes nothing, keeps the first guide with the note, and nothing more is paid.
- **Paid once.** The job keeps each answer before the next step: a first answer that was no valid guide (so a stop before its retry does not pay it again), the guide, the verdict, the correction. A job that goes on sends a check to who checks now, and a correction already owed to the writer, whatever *AI checks* says by then. What is left to pay is said when a stopped job is run again.
- **What it costs.** With a checker apart: usually one text call of each, at most three of the writer (the guide, its retry, the correction) and one of the checker. The button shows both figures and who checks; the budgets and the cap are held against the most.
- **The Google AI plan** takes no pictures. When a call with the contact sheet (the check, or the writer's correction) would go to it, the job follows the plan's rule for such a request before the guide is written.
- **A checker with no key, or no longer offered**, refuses the start under the button; nobody checks in its place.

## Not in this work

- Running code a model wrote, Three.js or Blender as renderers (Blender is spike #483).
- A guide for a model that does not take reference videos.
- Sound in a guide.
