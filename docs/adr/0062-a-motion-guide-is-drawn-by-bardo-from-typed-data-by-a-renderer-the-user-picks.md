# ADR-0062: A motion guide is drawn by Bardo from typed data a model writes, by a renderer the user picks

- Status: Accepted
- Date: 2026-12-15
- Issue: #608 (tracking #603)
- Spec: `docs/spec/motion-guides.md`
- Spike: #606, `docs/spikes/motion-guides.md`
- Builds on: ADR-0001 (adapters behind domain interfaces), ADR-0007 (the ffmpeg sidecar), ADR-0030 (a paid request is sent once), ADR-0057 (Bardo draws from typed data a model writes, never from code a model writes), ADR-0061 (no provider takes over from another by itself)

## Context

A video model given only a picture and a prompt guesses the camera, the lens and the timing of a scene. A reference workflow (cth9191/cpp-motion-guide, MIT) sends it a **motion guide** instead: a silent greybox clip of boxes, balls and tubes that sets them, drawn by a small C++ engine from a film written in C++. Bardo cannot run a film a model wrote (ADR-0057). Spike #606 gave the engine one fixed film that reads a JSON scene, ported the engine to Rust (wgpu and a CPU path) and found the two draw the same bytes from the same JSON on Windows. The C++ engine draws only 1920 × 1080 as it is, needs the Microsoft C++ runtime and a shader compiled on every run; the Rust port draws any size and lives in Bardo's binary.

## Decision

1. **A guide is data.** The text model writes JSON of the format `bardo.motion-guide/1`; `domain` reads it into typed structs (`MotionGuide`), refuses an unknown field or a broken rule naming the field, and samples any frame into the engine's triangles and camera. No renderer reads anything the checks have not passed, and nothing a model writes is compiled or run.
2. **Two renderers, the user's choice.** *Motion guide (Rust)*, in `media`, and *Motion guide (C++)*, the reference engine unchanged with Bardo's fixed `film_json.cpp`, built with MSVC in CI and shipped beside Bardo as a sidecar. Settings, *Motion guides*: each on or off, and a fixed default or none. With one on, or a default fixed, nothing asks; with both on and no default, the scene offers the choice. The Rust port is on and the default on a new install; the C++ engine is on.
3. **No renderer takes over from another by itself.** The C++ engine draws 1920 × 1080 only: for a tall video with the C++ engine chosen, Bardo says so and offers the Rust port for that guide, which the user picks. Inside the Rust renderer, choosing its CPU path when wgpu offers only a software adapter is not a switch of renderer: both paths draw the same guide.
4. **Free, shown and approved before anything is paid.** A guide is drawn on the computer and costs nothing. The scene shows one frame per shot (a contact sheet); the user can ask the scene chat for changes and approves the guide before a clip that uses it is sent. An approved guide goes only to models that take reference videos, as the reference video of the clip request built in #605; its provenance names the guide and its renderer.
5. **Timed by the narration.** A guide is as long as its scene's narration; a shorter guide for one shot may replace part of a scene.

## Consequences

- Guides are reproducible: the same JSON draws the same frames on either renderer; tests hold the sampler to the spike's bytes.
- The installer grows by the C++ engine's files and the C++ runtime it needs; the Windows CI gains an MSVC step.
- The format is small on purpose: boxes, balls, tubes, keys, cycles. What it cannot say is left to the video model's prompt and the scene's references.
- A text model writes valid guides more easily than good ones; the contact sheet, the user's approval and a check on the sheet catch the rest: by the writer itself, or by the model *AI checks* names, which judges while the writer corrects (#788).
