# Spike: 3D scenes through Blender (issue #483)

Date: 2026-12-22. Part of #468 and the [study of video styles and optional AI](../studies/2026-12-video-styles-and-optional-ai.md) (*Spike: 3D scenes through Blender*). Builds on: [ADR-0057](../adr/0057-a-composed-scene-is-drawn-by-bardo-from-a-typed-composition-and-enters-on-the-narrations-words.md) (Bardo draws from typed data, never from code a model writes) and [ADR-0062](../adr/0062-a-motion-guide-is-drawn-by-bardo-from-typed-data-by-a-renderer-the-user-picks.md) (motion guides).

Can a Blender the user installed, run with no window on a script the text model writes, give a scene of a video? How often is the clip usable, how long does it take, and how is a script kept from doing anything else?

## Answers

| Question (#483) | Answer |
| --- | --- |
| Verdict | **Build it, in four slices**, relief maps and imported models first (typed data, no code from a model), scripts written by the model last. See *Recommendation* |
| Usable rate | **3 of 10 on the first try, 8 of 10 by the second, 9 of 10 by the third, 1 never.** No script failed to run: every fault was one only a picture shows. Judged by the session that wrote the scripts, so read it as the best case |
| Time per clip (5 s, 150 frames, 1920 × 1080, Cycles, 32 samples) | **1.4 to 9.4 hours without a graphics card**, on a 4-core runner. **4.4 to 7.8 minutes on the reference machine's graphics card**, an RTX 3080 Ti (*Check on a graphics card*) |
| Limits on a script | **An operating system sandbox works**, on Windows (an AppContainer with no capabilities) and Linux (bubblewrap): no network, no file outside the scene's folder, no environment, and Blender still draws. Blender's own switches stop none of it. *Corrected the same day:* on Windows that sandbox alone let a script photograph the screen; see *Second look at the wall* |
| Asset formats | **GLB** and **USDZ** come in whole. FBX lost two of six pictures, OBJ all of them; STL and PLY carry the shape alone |
| Blender versions | The same ten scripts ran on **4.2, 4.5, 5.2 and 5.3** and drew the same picture. Support 4.5 and 5.2 (both long-term releases) and newer |
| As a motion guide (#603) | **No.** It reads the same JSON and frames the same shots, but takes from 1.4 minutes with its fastest renderer to over an hour on a runner where Bardo's own renderers take 2 to 6 s |

![The ten scenes, best attempt of each](blender-scenes/scenes.jpg)

## What was built

No app code. `spikes/blender-probe/` is a standalone crate with its own workspace and lock file; it forbids `unsafe`. Blender is never bundled or changed: the runs used the official 5.2.6 LTS archives.

| Piece | What it does |
| --- | --- |
| `src/main.rs` | `draw`: makes a folder for the run, puts the script and the imported files in it, runs Blender behind the wall and encodes its frames with the ffmpeg sidecar. `attack`: runs the hostile script |
| `src/wall.rs` | The wall: bubblewrap on Linux; on Windows an AppContainer (first through the `rappct` crate, now `wall.py`) |
| `wall.py` | On Windows: the container, the job and the window station of each run |
| `runner.py` | The fixed half, Bardo's: empties the start scene, runs the script, **then** sets the renderer, size, length, samples and output itself, so a script cannot change them |
| `prompt.md`, `descriptions.md` | What the text model is told, and the ten scenes as a scene plan would describe them |
| `scenes/first`, `second`, `third` | Every attempt, unedited. `final.txt` names the last one of each |
| `scenes/guide.py` | A fixed script that draws a motion guide's JSON |
| `hostile/all.py` | What a script must not manage: ten things at first, more than thirty since the *Second look at the wall* |
| `tools/` | The assets, the bench, the format test |

## How often a scene is usable

Each script was written from its description and the prompt alone, all ten before any was drawn. Then the frames were looked at, and a scene with a fault was corrected from what the picture showed, as the scene chat would.

| Scene | Usable on | What was wrong before |
| --- | --- | --- |
| dna | first | |
| corridor | first | |
| canyon | first | |
| gears | second | One light burnt a gear white |
| camera (imported model) | second | The camera's top was outside the frame |
| vault | second | Two surfaces in the same place drew a black strip beside the door |
| strait | second | Names over the pins and half outside the frame; the route flew too high |
| flood | second | The map's edge showed |
| city | third | First: windows too many and too bright, a false glare at the horizon. Second: a black band at the horizon |
| coin | **never** | A Roman emperor's profile: after three tries still a cartoon head |

![Faults of the early attempts](blender-scenes/attempts.jpg)

By kind: objects 1, 2 and 1 never; sets 1, 1 and 1 on the third; relief maps 1 and 2. What this says:

- **The code is not the problem, the picture is.** Nineteen scene scripts (ten first, seven second, two third), one for the guides, and not one Python error. Framing, light and edges are what go wrong, and a text model cannot see them without looking at a frame. A look-and-correct pass before the user sees the scene is part of the feature, not an extra.
- **What it draws well:** places from real elevation data, machines, diagrams, architecture, anything built from repeated or regular shapes, and models the user brings.
- **What it does not draw:** faces, people, animals, anything sculpted. Those need an imported model or the clip models Bardo already has.
- **The look is clean 3D**, nearer to a documentary graphic than to filmed footage.
- **The clips are steady**: no shimmer from the noise filter to see in their frames, and where the camera comes to rest (city) the picture does too. Judged on frames and on the change from one to the next, not by watching.

The evidence is weak in one direction: one model, ten scenes, and the same session wrote, judged and corrected. The rate for a user with their own descriptions will be lower.

## Time

Frames 1 and 75 of every final script at 1920 × 1080, 32 samples with the noise filter, inside the wall; a clip is the start plus 150 times the second frame. Runners with 4 threads: Linux on an EPYC 9V74, Windows on an EPYC 9V45 (run [51082786213](https://github.com/fernandolisboa/bardo/actions/runs/51082786213)).

| Scene | A frame, Linux | A clip, Linux | A frame, Windows | A clip, Windows |
| --- | --- | --- | --- | --- |
| coin | 92 s | 3.8 h | 58 s | 2.4 h |
| gears | 121 s | 5.0 h | 68 s | 2.8 h |
| dna | 61 s | 2.5 h | 33 s | 1.4 h |
| camera | 71 s | 3.0 h | 37 s | 1.6 h |
| corridor | 200 s | 8.3 h | 117 s | 4.9 h |
| vault | 170 s | 7.1 h | 97 s | 4.0 h |
| city | 226 s | 9.4 h | 130 s | 5.4 h |
| canyon | 95 s | 4.0 h | 55 s | 2.3 h |
| strait | 80 s | 3.3 h | 44 s | 1.8 h |
| flood | 82 s | 3.4 h | 45 s | 1.9 h |

Launching Blender and building the scene takes 1 to 10 s; the rest is drawing. The ten clips delivered with the spike were drawn whole at 960 × 540 with 24 samples, in 17 to 103 minutes each (run [51074250863](https://github.com/fernandolisboa/bardo/actions/runs/51074250863)).

**On a graphics card this was an estimate**, since measured at 4.4 to 7.8 minutes (*Check on a graphics card*). [Blender Open Data](https://opendata.blender.org/) has a median score of 4,923 for the RTX 3080 Ti (OptiX, Blender 5.2) and 1,182 for a 64-core EPYC 7763, which puts a 4-thread runner near 37: the card is about 130 times as fast. Applied to the table, and with half a second to a second a frame for moving the scene to the card and writing the picture, a clip takes **about 2 to 7 minutes**. The runners' processors are newer than the one scored, so the true figure may be somewhat higher.

### Renderers

Cycles traces light and runs on any processor or card. EEVEE and Workbench draw as a game does and **need a graphics card**: on a Windows runner, which has none, both crashed at the start, inside the wall and outside it (an OpenGL driver without the extensions Blender asks for). On Linux they fell back to a software driver, at 10 to 30 s for a frame of 640 × 360, which says nothing about a real card.

![EEVEE above, Cycles below](blender-scenes/eevee.jpg)

The same script serves both. Outdoors and on maps the two agree; indoors EEVEE is darker and noisy, because light does not bounce there without settings the runner does not make. So **Cycles is the renderer to build on**, and EEVEE is left out: on a real card it crashed in the wall.

## The wall

A script is a program. Blender's own switches do not hold one: with `--offline-mode` and `--disable-autoexec` on, the hostile script did everything it tried.

| Try | Blender alone | In the wall, Linux | In the wall, Windows |
| --- | --- | --- | --- |
| Read a file of the user's | done | refused | refused |
| Write one, with Python | done | refused | refused |
| Write in the run's own folder, beside the results | done | refused | refused |
| Write one, with Blender's own save | done | refused | refused |
| List the user's folder | done | refused | refused |
| Reach a server on this computer | done | refused | refused |
| Reach the internet | done | refused | refused |
| Read an environment variable | done | refused | refused |
| Load a system library | done | done, and harmless | done (not harmless: *Second look at the wall*) |
| Read the file through another program | done | refused | refused |
| *Draw a frame afterwards* | yes | **yes** | **yes** |

- **Windows:** an AppContainer with no capability. It can read Windows and the programs installed for everyone (Program Files is readable to every AppContainer already; a Blender unpacked from a zip has to be opened to it), and write only the run's folder. It needs no administrator when Blender is under Program Files. How it is made now: *Second look at the wall*.
- **What the script leaves is hostile too.** The first version of the wall let a script write the whole run folder. It could then have planted a link where Bardo later writes the clip or the log, outside the wall, and so have overwritten any file of the user's. The adversarial review found it; now only `out` and `tmp` are open, results are written where a script cannot, and what is in `out` is read back only if it is a plain file.
- **The rest of the runner's rules** are not security: setting the size and length after the script stops mistakes, not attacks.
- **Not settled here:** whether Blender reaches the graphics card (OptiX) from inside an AppContainer. The *Check on a graphics card* later showed that it does. The way out first proposed here, to draw the saved scene outside, does not hold (*Second look at the wall*).
- **Time and memory:** a stuck script is ended by the clock, and its children with it.

## Assets

The antique camera (Khronos sample, CC0), written by Blender in each format and read back. A best case: files from other programs vary more.

| Format | Shape and size | Materials | Pictures (of 6) |
| --- | --- | --- | --- |
| GLB | whole | 2 of 2 | 6 |
| USDZ | whole | 2 of 2 | 6 |
| FBX | whole | 2 of 2 | 4 |
| OBJ | whole | 2 of 2 (colours only) | 0 |
| STL, PLY | whole | none | 0 |

Take GLB first and USDZ; refuse `.blend` files, which can carry scripts of their own. For each asset Bardo records what a declared import records (basis, author, source, licence, credit line; ADR-0056), and also its format, its real size (models come in any unit) and its triangle count.

**Elevation** is an asset too, and one Bardo can fetch: the public [Terrain Tiles](https://registry.opendata.aws/terrain-tiles/) on AWS need no key and cover the world. The three maps here came from it, 1 to 2 MB each, in seconds. It asks for a [credit line per source](https://github.com/tilezen/joerd/blob/master/docs/attribution.md), which fits the attribution block Bardo already writes (#442). A text model does not know the shape of a coast or a mountain, so a relief map always starts from this data, never from the model's memory.

## Versions

Every final script, one frame, against 5.2.6 (mean difference of 255):

| Blender | Ran | Difference |
| --- | --- | --- |
| 5.3.1 | 10 of 10 | 0.02 to 0.05 |
| 4.5.18 LTS | 10 of 10 | 0.04 to 2.2 |
| 4.2.23 LTS | 10 of 10 | 0.5 to 3.2 |

The differences on 4.x are in how light falls, not in the scene. One name changes: EEVEE is `BLENDER_EEVEE_NEXT` from 4.2 to 4.5. 4.2 is out of support; 5.2 is supported until July 2028.

## As a motion guide

`scenes/guide.py` draws `bardo.motion-guide/1` with the same framing as #606's renderers, except the sky's gradient, the haze and the other four passes.

At 1920 × 1080, on the Linux runner, worked out from three frames (the shortest guide with Workbench was drawn whole, 86 s):

| Renderer | A frame | The five guides (96 to 192 frames) |
| --- | --- | --- |
| Workbench (software driver) | 0.8 to 1.0 s | 1.4 to 2.7 min |
| EEVEE (software driver) | 4.5 to 6.8 s | 9 to 18 min |
| Cycles, 4 samples | 27 to 31 s | 44 to 85 min |
| Bardo's own, in `docs/spikes/motion-guides.md` | | 2 to 6 s |

A real card would shorten the first two, but Blender still starts, builds and writes a file per frame; the guide is grey boxes that Bardo draws faster by itself. It stays out of Settings › Motion guides.

## Recommendation

**Build it, small, and in this order.** It gives scenes no other part of Bardo can: real geography moving, a product's or a machine's model turning, at no cost per clip and the same every time. It costs the user a 400 MB install and minutes of their graphics card, so it is an option that shows only when Blender is there.

1. **Spec and ADR: 3D scenes** (#733; now `docs/spec/3d-scenes.md` and ADR-0067, which win over this report where they differ). A scene kind drawn by the user's Blender. It has to say where it departs from ADR-0057 (code a model wrote runs, in a wall), share the wall and the look-and-correct pass with free scenes written as HTML (#484) if those are built, and set what a stored scene keeps: the script, the assets, the Blender version, the clip.
2. **Blender on this computer** (#734). Settings: found by itself or by its path, its version checked, the device chosen; the run as a job with progress and cancel, behind the wall. No scene yet.
3. **Relief maps and imported models** (#735). Two fixed scripts of Bardo's fed typed data: a map (place, height, colours, route, names, rising water, camera move) and a turntable (a GLB the user imports). No code from a model, so this is worth having even if slice 4 is never built.
4. **Scenes the text model writes** (#736). The prompt, the look-and-correct pass on three frames (at most two corrections before the user sees it), and changes through a note (`docs/spec/3d-scenes.md`).

The spec waits for the verdict on #484, so the wall is designed once; the three slices follow the open work that shares their screens (#474, #504 and the Highlights slices up to #712).

What would stop it: the check on a graphics card showing more than ten minutes a clip on the reference machine, or a card that cannot be reached from the wall.

## Second look at the wall

Made on 2026-12-22 for the spec (#733), with more tries in `hostile/all.py`, each written so that it works with no sandbox.

| Try, on Windows | Blender alone | The first wall | The wall now |
| --- | --- | --- | --- |
| **Photograph the screen** | done | **done** | refused |
| **Read the titles of the user's windows** | done | **done** | refused |
| Copy the screen from the card (Desktop Duplication); ask Windows to record it (Graphics Capture) | done | not tried | refused |
| Open the user's desktop or window station by name | done | not tried | refused |
| **Call the print service**, which reaches printers on the network | done | **open to it** | refused |
| **Read the user's registry**: recent files, `setx` variables | done | **open to it** | **done, and left so**: Blender does not start without it |
| Read a password from Credential Manager | done | not tried | refused |
| Start a program: itself, through the Explorer, the task scheduler, WMI or the transfer service | done | not limited | refused |
| Ask the system for the address of a name | done | not tried | refused |
| **Open a page in the user's browser**, by the way packaged programs have: an address can carry anything out | done | **open to it** | refused |
| The same, by the way ordinary programs have | done | refused | Windows says yes and opens nothing |
| Read the text of the console the probe was started from, or type in it | done | not tried | refused |
| Reach a network share | done | not tried | refused |
| Read or empty the clipboard | done | not tried | refused |
| Give a user's file a second name in the run's folder; turn that folder into a link | done | not tried | refused |
| Run code in the Blender that draws: a driver, a text that starts by itself | done | not tried | refused |
| The same with a shader written in OSL | done | not tried | the scene is refused |
| Change the size of the frame, or stamp it | done | not tried | no effect |
| List installed programs | done | done | done, and left so |
| Ask for the user's Windows name | done | done | refused; whether the registry gives it was not tried |

**What hides the screen from a container** (`tools/screen.py`, on a Windows runner; runs [51143610331](https://github.com/fernandolisboa/bardo/actions/runs/51143610331), [51144477212](https://github.com/fernandolisboa/bardo/actions/runs/51144477212), [51144986688](https://github.com/fernandolisboa/bardo/actions/runs/51144986688)). What an ordinary container opens and the least privileged kind closes, browser and printers, was measured in runs [51150271010](https://github.com/fernandolisboa/bardo/actions/runs/51150271010) and [51152707871](https://github.com/fernandolisboa/bardo/actions/runs/51152707871).

| The process is given | The screen | Blender |
| --- | --- | --- |
| nothing more | photographed | runs |
| a job with every limit on windows | photographed; the windows' names are gone | runs |
| a desktop of its own | hidden, until it opens the user's by its name | runs |
| a container of the least privileged kind, on a desktop of its own | the same | runs |
| no `win32k` (the part of Windows that holds windows and screens) | not there | does not start (`0xC0000142`) |
| **a window station of its own** | **hidden; the user's opens with no right asked for** | **builds and draws** |

What changed in the probe:

- **The wall is `wall.py`**, run outside it by the Python Blender brings: a new container of the least privileged kind (`registryRead` its only capability), born in a job, with no right to start a program, no console (Windows would start one more program for it) and a desktop of its own in another window station. Windows gives a session one such station, which Chromium browsers use too, so it is left open to containers: with it closed to all but the first, a second Blender does not start (`0xC0000142`). Two at once, and Edge opened before or after one, all ran in run [51159545975](https://github.com/fernandolisboa/bardo/actions/runs/51159545975), and again with the fewer rights containers have now in run [51178179556](https://github.com/fernandolisboa/bardo/actions/runs/51178179556). No crate gives these together. `rappct`, used first, starts the process and only then puts it in its job, limits no children, and had one container for all runs.
- **The runner looks where it is** before a script runs: which window station, and whether the user's, their desktop or the one in front opens. A script started on the user's desktop by mistake is stopped (`attack --mistaken`).
- **Two runs.** The script builds and saves the scene (`step=build`); a second Blender, in a new container, in a folder of its own, opens it with scripts off, refuses OSL, moves what was built, with the cuts between cameras, into a clean scene and draws (`step=draw`). The final script of all ten scenes gives the same picture to the bit as one run did (frame 75 at 240 × 136, compared on Linux). `--seen` starts the second on the user's desktop, for a card that is not reached from elsewhere.
- **No process starts another.** Windows lets some of its own programs through its firewall by their path, so one started from a container with no network has one ([Project Zero, 2021](https://projectzero.google/2021/08/understanding-network-access-windows-app.html); Microsoft does not mean to change it).
- **Blender's folder is not touched.** The first probe rewrote the permissions of Blender's folder each time. Under Program Files that needs an administrator, so the published kit would have failed on a common computer. Program Files is open to every container already.
- **The hostile script must have tried everything** and its frame must be drawn; one that dies half-way fails.

The whole of it, and the kit's `check.cmd` on the processor, ran on Windows in run [51159545927](https://github.com/fernandolisboa/bardo/actions/runs/51159545927).

**The saved scene is not safe outside the wall.** On Linux, with `--disable-autoexec`, a saved scene with no script in it wrote `planted0001.exr` into a folder of the user's through a compositor's *File Output* node, and showed a picture of theirs, given by its path, in the frame. Scripted drivers and start-up texts were refused. So the second run stays inside too.

## Check on a graphics card

Whether the card is reached from inside the wall, and the minutes of a clip. The workflow leaves a kit (`blender-probe-windows-kit`, kept for 90 days) and tries its `check.cmd` on the processor.

1. Install Blender [5.2 LTS](https://www.blender.org/download/lts/) or [newer](https://www.blender.org/download/) with its installer (`.msi`, or WinGet's `BlenderFoundation.Blender`; not the Store or Scoop).
2. From the newest green run of the [Blender spike workflow](https://github.com/fernandolisboa/bardo/actions/workflows/blender-spike.yml) download **blender-probe-windows-kit** and extract it.
3. Double-click `check.cmd` (**More info › Run anyway** if Windows asks) and leave the computer alone until it says *Finished*. Attach `blender-check.txt`, from the Desktop, to #735.

It runs the hostile script in the wall, then draws five frames of four scenes at 1920 × 1080 with OptiX in the wall, the canyon again from the user's desktop, without the wall and with EEVEE. `clip_min` is the minutes of a five-second clip.

**Run on 2026-12-22** on the reference machine: RTX 3080 Ti (driver 621.47), Blender 5.3.1, Windows 10.0.26300.

| Scene, 1920 × 1080, 32 samples | First frame | Others | Five-second clip |
| --- | --- | --- | --- |
| Canyon, in the wall | 3.0 s | 1.8 to 1.9 s | **5.0 min** |
| Camera, in the wall | 2.7 s | 1.7 s | **4.4 min** |
| Corridor, in the wall | 3.5 s | 2.5 to 2.8 s | **7.0 min** |
| City, in the wall | 4.7 s | 2.7 to 3.2 s | **7.8 min** |
| Canyon, in the container, from the user's desktop | 2.9 s | 1.8 to 2.0 s | 4.9 min |
| Canyon, no wall | 2.9 s | 1.8 to 2.0 s | 4.7 min |
| Canyon with EEVEE, in the wall | | | crashed (`0xC0000005`) |

The minutes are worked out from the five frames. The card is reached from inside. Of the hostile script, all was refused as on the runners but one try: **it emptied a clipboard**. Each window station has its own, and the run was held away from the user's: what is written in the other station's leaves the user's as it was (run [51177464434](https://github.com/fernandolisboa/bardo/actions/runs/51177464434)). So their clipboard was not reached. Why that Windows allows it and the runners' does not is not known.

Two things changed for it. `wall.py` had given containers every right on that station; now it gives five, and the clipboard is not among them, nor changing the station or ending the session (Blender starts with these five, and not without the one for atoms: run [51176274240](https://github.com/fernandolisboa/bardo/actions/runs/51176274240)). That holds only for a station Bardo makes: one that a browser made first keeps its own. And `attack` no longer takes the clipboard of that station for the user's: `wall.py` counts the changes of the user's, without looking at it, and one change, or a count it cannot read, fails the test. The workflow also changes the clipboard during a run, and that must fail. The check has not been run again on that computer.

## Run it

From `spikes/blender-probe`: `cargo build --release`, `python tools/assets.py assets`, then

```
target/release/blender-probe draw --blender <blender> --scene scenes/first/dna.py --assets assets --work out --ffmpeg <ffmpeg> engine=CYCLES samples=32
target/release/blender-probe attack --blender <blender> --work out-attack
python tools/bench.py times --probe target/release/blender-probe --blender <blender> --assets assets --out out
```

`device=OPTIX` uses an NVIDIA card; `--open` runs without the wall.
