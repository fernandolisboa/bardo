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
| **Contact sheet** | One frame per shot of a guide, shown in the scene before approval and given once to the text model to check its own guide against the shot list. |

## Settings: *Motion guides* / *Guias de movimento*

- *Motion guide (Rust)*: on or off. On by default. Draws any size; uses the graphics card, or the processor when there is none.
- *Motion guide (C++)*: on or off. On by default. The reference engine as it is: draws 1920 × 1080 only, which the row says.
- *Default renderer*: Rust, C++ or *Ask each time* (offered only with both on). Rust by default.
- Both off: guides are not offered anywhere.

## Flow

1. A scene whose clip model takes reference videos offers *Make a motion guide*. The text model turns the scene's shot (camera and lens from #605's plan, the narration's length) into a guide, with the format's prompt; an invalid answer is retried once with the check's message.
2. Bardo draws the guide's contact sheet with the chosen renderer and gives it once to the text model to check against the shot list (one more try at most).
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

## The C++ renderer (slice C, #623)

- **Where it is.** The engine, unchanged, and Bardo's film `film_json.cpp` live in `native/motion-guide/` (moved from the spike). `cargo xtask build-motion-guide` builds them with MSVC (`native/motion-guide/build.cmd`) into `.motion-guide/`; on other systems it builds the processor engine alone with g++, for development. `cargo xtask package` ships the Windows build as `motion-guide\` beside `bardo.exe`: `d3d11\` (`film.exe`, the Direct3D 11 `Guide.dll`, `preview.hlsl`) and `cpu\` (`film.exe`, the processor's `Guide.dll`), each with `msvcp140.dll`, `vcruntime140.dll` and `vcruntime140_1.dll`, and `NOTICES.txt`. The engine's MIT licence and the runtime's note also end `THIRD-PARTY-NOTICES.html`, which Settings › About opens.
- **How it runs.** `bardo_media::cpp_guide::CppGuide` finds the folder (`BARDO_MOTION_GUIDE_DIR`, then beside the executable) and starts `film.exe` in its own folder, the checked guide sent on standard input (`MOTION_GUIDE_SCENE=-`, so no path has to survive the console's code page), frames read as RGB from its output, four ahead at most; cancel kills it. Without the folder the renderer reads as unavailable and nothing else changes.
- **Its two builds.** Direct3D 11 draws; when it cannot start (no frame came), the processor build draws instead: a choice inside this renderer, as the Rust renderer's CPU path is. A run that fails after its first frame is an error, never drawn again.
- **Size.** 1920 × 1080 only: any other size is refused with that reason before anything starts.
- **`cycle`.** `film_json.cpp` reads `cycle` as the domain's sampler does.
- **Same bytes.** `crates/media/tests/fixtures/motion-guide-golden.txt` holds frames of the spike's scenes from the Rust CPU path. Windows CI holds the C++ processor build to them byte for byte (`BARDO_REQUIRE_MOTION_GUIDE`) and the Direct3D 11 build to the processor's frames within the spike's edge differences (mean under 0.02 of 255, under 0.1 % of pixels off by more than 8); the Windows end-to-end Media job holds the installed engine to the same (S12.958). As in the spike, only the CPU paths of both renderers draw the same bytes; Direct3D 11 matches the Rust wgpu path.

## Not in this work

- Running code a model wrote, Three.js or Blender as renderers (Blender is spike #483).
- A guide for a model that does not take reference videos.
- Sound in a guide.
