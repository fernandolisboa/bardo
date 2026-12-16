# Spike: motion guide renderers, C++ engine against a Rust port (issue #606)

Date: 2026-12-15. Part of #603 (motion guides, drafts and references for scene clips). Builds on: [ADR-0057](../adr/0057-a-composed-scene-is-drawn-by-bardo-from-a-typed-composition-and-enters-on-the-narrations-words.md) (Bardo draws from typed data a model writes, never from code a model writes), [ADR-0030](../adr/0030-paid-calls-are-sent-once.md) (a paid request is sent once), [ADR-0061](../adr/0061-each-kind-of-ai-work-has-a-provider-the-user-chooses.md) (a provider per kind of work).

A motion guide is a silent greybox clip (simple shapes, the camera, the lens, the cut timing) sent to a video model as a reference video. #603 settled that the text model writes the guide as typed data and Bardo draws it with a fixed renderer, and that two renderers are offered, each switchable in Settings: the C++ engine of the reference repository (MIT) and a port of it to Rust. This spike builds both against one JSON scene format and compares them.

## Answers

| Question (#606) | Answer |
| --- | --- |
| Do both renderers draw the same five scenes from JSON? | **Yes.** The C++ engine draws them through one fixed `film.cpp` that reads the JSON; the Rust port reads it directly. Both are fed the same triangles in the same order |
| Do the frames match? | **Yes, to the byte, renderer for renderer.** On the Windows runner the Rust wgpu port (Direct3D 12) gives the same bytes as the C++ engine's Direct3D 11 on every frame of all five scenes in all five passes, and the Rust CPU path the same bytes as the C++ CPU engine (MSVC with `/fp:fast` on Windows, g++ on Linux). Between the CPU and GPU paths of either renderer: mean difference under 0.005 of 255, at most 0.03 % of a frame's pixels off by more than 8, all on triangle edges. On Linux's llvmpipe the wire pass differs more from the CPU (its screen derivatives are coarser), which matters only there |
| Which is faster? | Without a graphics card on Windows, the C++ engine on Direct3D 11 (2 to 4 s for 4 to 8 s of guide); the Rust port's CPU path is close behind (2 to 6 s), its wgpu path about twice as slow on WARP. On Linux's software Vulkan the Rust wgpu path is fastest. On a real card: not measured here (Windows check S12.957). See *Times* |
| What does each need on the user's computer? | See *Requirements*. The C++ engine needs a separate executable and library per renderer, the Microsoft C++ runtime, and `preview.hlsl` beside them (compiled on every run); it draws **only 1920 × 1080 as it is**. The Rust port is part of Bardo's own binary, draws any size, and needs nothing beyond what Bardo already needs |
| What does each add to CI? | C++: about 14 s of MSVC on the Windows runner (10.5 s for the Direct3D library and its film, 3.2 s for the CPU library and its film), plus the Visual Studio setup it shares with nothing else today. Rust: the probe with `wgpu` builds from nothing in 93 s on the Windows runner (42 s on Linux); in Bardo it rides on the existing cached build |
| Does a text model write a valid scene? | **5 of 5 valid on the first try** (Claude Opus 5.5, this format's prompt, five shot lists). But **3 of 5 had a mistake only a picture shows** (legs that stop moving, a subject out of frame, half a chessboard). GPT-6.3 Astra not run here (needs a real key) |
| Recommendation | **Offer both, default the Rust port.** Details in *Recommendation for #608* |

## What was built

Since #623 the C++ engine and `film_json.cpp` live in `native/motion-guide/` (the paths `cpp/...` below are where the spike had them).

No app code. `spikes/motion-guide-probe/` is a standalone crate with its own workspace and lock file; it forbids `unsafe`.

| Piece | What it does |
| --- | --- |
| `src/scene.rs` | The JSON format below, its checks (each error names the field, so a model can fix it), and the frame sampler: the reference's `scene.hpp` shapes and `film.hpp` camera maths, in `f64`, stored as `f32` |
| `src/gpu.rs`, `src/guide.wgsl` | The Direct3D 11 path (`renderer.cpp` + `preview.hlsl`) ported to wgpu and WGSL: one instance per triangle, reversed depth, the sky as a full-screen triangle, the shadow drawn first, the same five passes. wgpu picks Direct3D 12 on Windows (WARP without a graphics card), Vulkan on Linux, Metal on a Mac |
| `src/cpu.rs` | `cpu.cpp` ported line for line; the picture size is a parameter |
| `cpp/engine/` | The reference engine, unchanged (MIT; upstream commit in its README) |
| `cpp/film_json.cpp` | The one fixed film: reads the scene named by `MOTION_GUIDE_SCENE` and draws it with the engine's own `box`, `ball` and `tube`, mirroring `scene.rs` step for step |
| `scenes/`, `tools/scenes.py` | The five test scenes, written by the script |
| `tools/bench.py` | Export to MP4 (renderer piped into ffmpeg, median of three), the frame comparison, sample frames |
| `model-trials/` | The prompt given to the text model and its five first-try scenes |
| `.github/workflows/motion-guide-spike.yml` | Builds the C++ engine with MSVC on the Windows runner (and the CPU engine with g++ on Linux), the probe on both, and runs the bench |

Both renderers write raw RGB frames to standard output, so the same ffmpeg command encodes either, as the reference's `guide.py` does.

## The JSON format (`bardo.motion-guide/1`)

Ready for the feature's spec. The prompt given to the model is `spikes/motion-guide-probe/model-trials/prompt.md`.

```json
{
  "format": "bardo.motion-guide/1",
  "fps": 24,
  "world": { "sky_low": [232,225,206], "sky_high": [117,133,150], "sun": [0.65,0.83,0.42], "fog": 90 },
  "shots": [
    { "name": "Wide", "frames": 48, "shadows": true, "fog": 40,
      "camera": [ { "at": 0, "position": [-2.8,1.2,7], "target": [-2.25,1,0], "lens": 34, "roll": 0, "ease": "smooth" },
                  { "at": 47, "position": [-0.8,1.2,7], "target": [-2.25,1,0], "lens": 34 } ] }
  ],
  "shapes": [
    { "name": "posts", "kind": "box", "group": "set", "color": "#557282",
      "keys": [ { "at": 0, "position": [-12,1.5,-3], "size": [0.35,3,0.3] } ],
      "repeat": { "count": 25, "offset": [1,0,0] } },
    { "name": "hips", "kind": "box", "group": "lead", "color": "#ffcb6c",
      "keys": [ { "at": 0, "position": [-5,0.95,2], "rotation": [0,138,0], "size": [0.38,0.2,0.22], "ease": "smooth" },
                { "at": 130, "position": [-0.3,0.95,-3.2] } ] },
    { "name": "head", "kind": "ball", "group": "lead", "color": "#ffcb6c", "parent": "hips", "detail": 12,
      "keys": [ { "at": 0, "position": [0,0.88,0], "size": [0.12,0.15,0.13] } ] }
  ]
}
```

| Field | Meaning |
| --- | --- |
| `fps` | 1 to 120; a scene is at most 14,400 frames |
| `world` | Sky colours at the horizon and overhead (0-255; values past the range bend the gradient, as the engine allows), the direction towards the sun, `fog` in metres (haze at half strength) |
| `shots[]` | In order: `name`, `frames`, `camera` keys, optional `shadows` (default on) and `fog` (overrides the world's for that shot) |
| camera key | `at` counts frames **from the shot's start**; `position`, `target`, `lens` (mm on a 36 mm wide gate, 8 to 300), `roll` (degrees), `ease` to the next key: `linear` (default), `smooth`, `hold`. Never within 1 degree of straight up or down |
| `shapes[]` | `kind` box, ball or tube; `group` ground, set, prop, lead, second, crowd, fx, backdrop (the engine's groups, which pick the ids colours and what the clean pass keeps); `color` `#rrggbb`; `unlit` for a flat colour |
| shape key | `at` counts frames **from the scene's start**, so action carries across cuts; `position`, `rotation` (degrees about x, y, z, applied z, x, then y), `size` (box: width, height, depth; ball: three radii; tube: bottom radius, length, top radius), kept from the key before when left out; `ease` |
| optional | `parent` (an earlier shape: position and turn are then in its space), `repeat {count, offset}`, `from`/`until` (frames the shape exists), `detail` (4 to 32 segments), `taper [x, z]` (a box's top scaled: `[0, 0]` is a pyramid) |
| passes | `guide` (shaded, sun shadows, haze), `clean` (the same without prop, lead, second, crowd and fx: the empty set), `wire`, `depth`, `ids` (flat colour per group) |

Unknown fields are refused. The checks name the field (`shots[1] (Track).camera[0]: the camera must not look within 1 degree of straight up or down`), so a second try can be asked with the error.

### What the format cannot say

The reference's starter film is expressed exactly (its ball follows a formula, so the JSON has a key on every frame for it). Its alpine film is not: the hand-made fuselage hulls, the folded ridges and the noisy forest became stretched balls, pyramids and repeated boxes (`alpine.json` is a fair likeness, not a copy). For greybox guides that is the point: a model writing boxes, balls and tubes is less likely to go wrong than one writing geometry. Two things a model would have used and missed: a **cycle** (a walk or a spinning propeller is a few keys repeated; today they are written out key by key, and the runner trial below forgot to) and **look-at** for a shape (turn to face a point).

## Sample frames

The five scenes, Rust GPU, 1920 × 1080: the starter's tracking shot, alpine, the walk to the door (wide and at the door), the product turning, the reveal through fog.

![Five scenes](motion-guides/scenes.jpg)

The five passes of one frame (walk to the door): guide, clean, wire, depth, ids.

![Passes](motion-guides/passes.jpg)

1080 × 1920 from the Rust port (the C++ engine cannot draw it as it is):

![Portrait](motion-guides/portrait.jpg)

C++ CPU (left) and Rust GPU (right), the same crop of the starter's frame 72: the differences are single pixels on edges.

![C++ against Rust](motion-guides/cpp-cpu-against-rust-gpu.jpg)

## Times

Export time from launch to a finished MP4, renderer piped into ffmpeg, median of three runs. On machines without a graphics card the "GPU" path runs on a software device (WARP on Windows, llvmpipe on Linux).

Windows runner (`windows-latest`: Windows Server 2025, 4 cores of an AMD EPYC 9V74, no graphics card: both GPU paths ran on the *Microsoft Basic Render Driver*, WARP; `libopenh264` from the pinned ffmpeg sidecar), seconds:

| Scene (frames) | C++ Direct3D 11 | C++ CPU | Rust wgpu (Direct3D 12) | Rust CPU | Rust wgpu 1080 × 1920 | Rust CPU 1080 × 1920 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| starter (96) | 1.9 | 2.1 | 4.1 | 2.0 | 3.8 | 1.8 |
| alpine (120) | 3.2 | 5.5 | 7.5 | 6.0 | 6.5 | 5.2 |
| walk to a door (168) | 3.7 | 4.9 | 9.1 | 4.8 | 7.4 | 3.6 |
| product turning (144) | 3.8 | 5.3 | 9.5 | 5.4 | 8.2 | 4.4 |
| reveal through fog (192) | 4.2 | 4.8 | 7.5 | 3.6 | 7.6 | 3.9 |

Linux runner (`ubuntu-latest`, 4 cores of an Intel Xeon 6975P-C, no graphics card, llvmpipe):

| Scene (frames) | C++ CPU | Rust wgpu (Vulkan) | Rust CPU | Rust wgpu 1080 × 1920 | Rust CPU 1080 × 1920 |
| --- | ---: | ---: | ---: | ---: | ---: |
| starter (96) | 1.5 | 1.4 | 1.7 | 1.3 | 1.4 |
| alpine (120) | 4.3 | 2.8 | 5.5 | 2.5 | 4.8 |
| walk to a door (168) | 3.6 | 2.8 | 4.2 | 2.3 | 3.1 |
| product turning (144) | 3.8 | 2.8 | 4.7 | 2.4 | 3.8 |
| reveal through fog (192) | 2.7 | 2.7 | 3.0 | 2.4 | 3.0 |

On Windows without a graphics card the Rust port's wgpu path is the slow one: Direct3D 12 on WARP takes about twice as long as the C++ engine's Direct3D 11 on WARP (both keep four frames in flight), while the Rust CPU path is about as fast as the C++ engine on WARP. On Linux, wgpu on llvmpipe is the fastest of all. So the Rust renderer should pick its CPU path by itself when wgpu's only adapter is a software one (`DeviceType::Cpu`): that is a choice inside one renderer, not one renderer taking over from another. Numbers on a real graphics card are the open question, taken on the reference machine as Windows check *S12.957* on #239.

The development container (4 cores, 2.1 GHz Xeon, llvmpipe, `libx264`; the Rust GPU path here was still one frame at a time, before the four-frame ring), seconds, for the record:

| Scene (frames) | Rust GPU | Rust CPU | C++ CPU | Rust GPU 1080 × 1920 | Rust CPU 1080 × 1920 |
| --- | ---: | ---: | ---: | ---: | ---: |
| starter (96) | 3.2 | 3.1 | 3.1 | 2.7 | 2.5 |
| alpine (120) | 5.1 | 6.8 | 6.6 | 4.1 | 6.3 |
| walk to a door (168) | 5.1 | 5.5 | 4.9 | 4.6 | 4.5 |
| product turning (144) | 4.6 | 5.1 | 5.4 | 4.5 | 4.6 |
| reveal through fog (192) | 8.5 | 5.9 | 5.4 | 5.1 | 4.8 |

Drawing alone (no encoding) in the container, walk to a door: Rust GPU 2.7 s, Rust CPU 2.8 s, C++ CPU 2.2 s, about 60 to 75 frames a second. The reference measured 14.8 s for a 600-frame guide on an RTX 5090 including encoding.

## Requirements

Imports, read with `dumpbin /dependents` on the Windows runner: `Guide.dll` (Direct3D) needs `d3d11.dll`, `D3DCOMPILER_47.dll`, `MSVCP140.dll`, `VCRUNTIME140.dll`, `VCRUNTIME140_1.dll` and the universal C runtime; `film.exe` the same runtime and `Guide.dll`. The probe needs `VCRUNTIME140.dll` and the universal C runtime, as every Rust program built for Windows does, Bardo included, plus system libraries; wgpu opens `d3d12.dll` at run time.

| | C++ engine | Rust port |
| --- | --- | --- |
| What ships | `film.exe` (159 KB) + `Guide.dll` (31 KB Direct3D, 39 KB CPU: one build each, chosen by folder) + `preview.hlsl` | Nothing apart: it is code in Bardo's binary (the probe is 7.6 MB on Windows, 6.5 MB stripped on Linux, most of it wgpu with all its backends) |
| Runs as | A separate process per export, fed the scene by file, frames read from its output (like the ffmpeg sidecar) | A job in Bardo's queue, with progress and cancel per frame |
| Graphics | Direct3D 11, feature level 11.0; `D3DCompileFromFile` compiles `preview.hlsl` on every start (`d3dcompiler_47.dll`, part of Windows 10 and 11) | Direct3D 12 through wgpu (Windows 10 and 11; WARP when there is no usable card), its shaders compiled by wgpu 31's default (`Dx12Compiler::Auto`: a statically linked DXC if built with `static-dxc`, else `dxcompiler.dll` on the path, else the system's FXC, `d3dcompiler_47.dll`) |
| Runtime libraries | The Microsoft C++ runtime (`/MD`): `MSVCP140.dll` and `VCRUNTIME140_1.dll` beyond what Bardo already needs, to install or ship beside it | Nothing beyond what Bardo already needs (`VCRUNTIME140.dll`, the universal C runtime) |
| Picture size | **1920 × 1080 only as it is** (`W`, `H` and the 1920 in the focal length are constants in `renderer.cpp`, `cpu.cpp` and `film.hpp`). Tall guides need the engine patched: about ten lines, but then it is no longer "as it is" | Any size; 1080 × 1920 tested |
| Other systems | Windows only (the Mac path in the repository is Objective-C++ and Metal, not built here) | Windows, Linux, Mac |
| Build | MSVC on the Windows runner, never on the user's computer | `cargo` with the rest of Bardo |
| `unsafe` | C++ | None (`unsafe_code = "forbid"`) |

## The text model

Five shot lists (`model-trials/shot-lists.md`: a kitchen, a runner, a drone over a city, a car arriving, a chess move), each answered once by Claude Opus 5.5 from the prompt in `model-trials/prompt.md`, with no example scene and no second try. Every answer passed the checks on the first try. Looking at the frames:

![Model trials](motion-guides/model-trials.jpg)

(Left to right, top to bottom: kitchen wide, kitchen hands, runner low angle, runner pan, drone, car at the porch, car arriving, chess board, chess close-up.)

- **Right:** the drone flight, the car arriving, the kitchen wide, the runner's pan, the chess close-up.
- **Wrong, valid JSON:** the runner's legs are keyed for 12 frames and then freeze; in the low-angle shot she is at the frame's edge; the chessboard has four dark squares instead of 32. The kitchen close-up frames the torso more than the hands.

So validity is not the problem; composition is. This is weak evidence: one model, five scenes, written in the same session that designed the format and its checks, and the second-try rate #606 asks about could not be measured because no first try failed. The real-key check below runs both models fresh, from the prompt alone. GPT-6.3 Astra was not tried (it needs the user's key or plan): it goes on #233 as real-key check *S7.391* with the same prompt and shot lists.

## The paid check

The optional comparison of five scenes on Happy Wan at 480p, with and without a guide (at most US$ 10 of plan credits), was not run: it needs the user's Higgsfield plan. It goes on #233 as *S7.392*, using `scenes/*.json` exported by the probe; the question is whether the clip follows the camera and the cut timing.

## Recommendation for #608

1. **Offer both renderers, as decided; make the Rust port the default.** It draws the same bytes as the C++ engine, any size (tall guides are most of Bardo's videos), needs nothing installed, runs in Bardo's job queue with progress and cancel, and has no `unsafe`. The C++ engine stays as the second choice in *Guias de movimento*, kept as it is, landscape only, with the Settings row saying so. When it is the chosen renderer and the video is tall, Bardo does not switch renderers by itself (no provider takes over from another by itself): it says the C++ engine draws only 1920 × 1080 and offers the Rust port for this guide, which the user picks.
2. **Put the format in `domain`.** `MotionGuide` (this JSON) with its checks, as `scene.rs` has them, is typed data a model writes (ADR-0057): the renderer never runs anything a model wrote. Add `cycle` for repeated motion and keep `parent`, `repeat`, `taper`.
3. **Show the guide before it costs anything.** One frame per shot (a contact sheet like the ones above) in the scene's review, and give the same frames to the text model once to check its own scene against the shot list; that catches the three mistakes above. A second try with the checker's error message for invalid JSON.
4. **Slices:**
   - A: `MotionGuide` in `domain` (format, checks, sampler) and the prompt; tests from this spike's scenes.
   - B: the Rust renderer in `media` (wgpu, CPU fallback), a queued job that encodes with the ffmpeg sidecar; golden frames from this spike.
   - C: the C++ renderer as a sidecar (`cargo xtask` builds the vendored engine and `film_json.cpp` with MSVC in the Windows CI, the installer ships `film.exe`, both `Guide.dll` and `preview.hlsl`, and the C++ runtime), the same job port. It must start with its own folder as the working directory: `renderer.cpp` opens `preview.hlsl` by a relative path. `film_json.cpp` trusts that the scene passed the Rust checks first.
   - D: the Settings section *Guias de movimento* (each renderer on or off, the default), guide page and tour.
   - E: the clip job sends the guide as a reference video (the reference plumbing of #605), the contact sheet and the model's self-check.
   A and B before C to E; C and D may run beside each other. B keeps four frames in flight (as this probe does) and picks the CPU path when wgpu offers only a software adapter.

## Run it

From `spikes/motion-guide-probe`: `python tools/scenes.py scenes`, `cargo build --release`, then `target/release/motion-guide-probe render scenes/walk-door.json --renderer gpu --size 1080x1920 > frames.rgb` (or `info` to check a scene). The bench: `python tools/bench.py --probe target/release/motion-guide-probe --ffmpeg <ffmpeg> [--cpp-gpu <dir>] [--cpp-cpu <dir>] --scenes scenes --out out`. The C++ film on Linux: `g++ -O2 -std=c++17 -D'__declspec(x)=' -Icpp/engine cpp/film_json.cpp cpp/engine/cpu.cpp -o film -lpthread`, then `MOTION_GUIDE_SCENE=scenes/starter.json ./film 0 96 0 0 > frames.rgb`.
