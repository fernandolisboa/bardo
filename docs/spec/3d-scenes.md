# 3D scenes spec

- Status: Proposed. Defaults chosen on 2026-12-22; each slice may revisit its own details before it starts, and writes what it settles back here.
- Date: 2026-12-22
- Parent issue: #468 (linked from the PRD, #4); this spec is #733
- Spike: #483, `docs/spikes/blender-scenes.md`, with its *Second look at the wall*; every number here that names no other source comes from it
- Study: `docs/studies/2026-12-video-styles-and-optional-ai.md`, section *Spike: 3D scenes through Blender*
- Builds on: custom scenes (ADR-0066, `docs/spec/custom-scenes.md`), composed scenes (ADR-0057, `docs/spec/composed-scenes.md`), declared imports and the attribution block (ADR-0056, #442), word timings (ADR-0020), paid calls sent once (ADR-0030), localized versions (ADR-0023), project packages (ADR-0048), the dossier (ADR-0055)
- Decision record: ADR-0067 (`docs/adr/0067-a-3d-scene-is-drawn-by-the-users-blender-and-a-models-script-never-runs-where-the-screen-can-be-seen.md`)

## Goal

Some things are only clear in three dimensions: where a canyon lies and how deep it is, how two gears hold each other, what a camera from 1890 looks like from behind. A drawing model invents them, a video model bends them, and neither draws the same thing twice.

A **3D scene** is drawn by the Blender the user installed, on their own computer, and costs nothing to draw. It has three makes:

1. **Relief map**: real ground from public elevation data, with names, a route or rising water. Drawn by Bardo's own script from typed data.
2. **3D model**: a file the user brings (GLB or USDZ), turning or approached by the camera. Also Bardo's own script.
3. **Written scene**: a script the text model writes for this scene alone, corrected from its own frames as a custom scene is.

The first two run no code a model wrote and are worth having without the third.

## Principles

- **Optional, and silent without Blender.** With no Blender that passed its test, one line in Settings says what it adds. No other screen offers a new 3D scene.
- **Bardo's own scripts first.** What typed data can say is never left to a model's script.
- **A model's script never runs where the screen can be seen,** nor with a network, a file of the user's or another program within reach. The run that draws has no script but Bardo's, and refuses what would still be code.
- **The wall is tried on each computer, not assumed.**
- **Minutes are said before they are spent.** Nothing that takes minutes starts by itself.
- **Designed once.** The writing, its record, the frame check, the change note and the stored code are those of custom scenes.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands. *Model* alone means an AI model across Bardo, so the imported object is always *3D model*. *Place* belongs to a world and to a scene plan, so a map has a *centre*. *Draft* is a paid cheap clip, so the fast drawing is a *quick version*.

| Term | Meaning |
| --- | --- |
| **3D scene** | A scene of kind *3D*, whose clip the user's Blender draws. In every video but an ad. Never drawn or animated by an image or video model, never a reference, a set, a bridge or follow-on frame, or a thumbnail background. On screen: *3D scene* / *Cena 3D*. |
| **Make** (of a 3D scene) | *Relief map* / *Mapa em relevo*, *3D model* / *Modelo 3D* or *Written scene* / *Cena escrita*. |
| **Ground** | The heights a relief map is drawn from, fetched once for its area and kept with the scene, with the sources they came from. |
| **Centre** (of a map) | The point a map is drawn around: a name from the list Bardo ships, or coordinates. |
| **Scene script** | The scene code (ADR-0066) of a written scene: one Python script that only builds. |
| **Build** and **draw** | The two runs of Blender behind every 3D scene. The build runs the script, Bardo's or the model's, reads the user's file if there is one, and saves the scene; the draw opens what was saved, with scripts off, and makes the frames. |
| **The wall** | What Windows holds a run of Blender in. |
| **Quick version** | The clip at half the width and height and a quarter of the samples, to judge motion. On screen: *Quick version* / *Versão rápida*. |
| **Plate** | The drawn frames of a map without its names. Bardo writes the names over it. |

## Where it lives

- **Scenes stage.** A scene's inspector offers *3D* among its kinds, then its make and the make's form. Then the preview, the time and *Draw*, *Quick version*. The stage's header counts *To write* with those of custom scenes and *To draw in 3D* apart, with *Draw 3D scenes (n), about 14 min*.
- **Settings › 3D scenes**: the Blender found, its version, the device, *Test*, *Use another…*, *Copy the report*. With none: *Blender draws relief maps and 3D models on this computer, for free. It is a separate program, about 400 MB*, and a link to its download page.
- **Channels screen** and a loose video's settings: *Propose relief maps*.
- **Clips stage.** A 3D scene counts as done once its clip is up to date, and says *Drawn on this computer, never animated*.
- **Edit.** The clip plays as a composed clip does; the inspector says *3D* and offers *Open in Scenes*.
- **Costs**: purpose *3D scenes* (written scenes only). **Jobs**: *3D scenes* (writing) and *Drawing in 3D*.

## The scene kind

`SceneKind::ThreeD` (code `3d`) joins the others, with its make inside. One kind and not three, because what the rest of Bardo asks of a scene is the same for all three: where its clip came from, that no model may touch it, that it takes minutes.

It follows every rule of *The scene kind* in the custom scenes spec (undrawn, keeps what it had, plays its clip in the cut, no footage, counts in variety), with these differences:

- **Free or paid by its make.** The predicate #741 gives the estimates answers *free* for maps and 3D models and *paid* for written scenes.
- **Not in an ad.** A product's 3D model turning would suit one, but an ad has rules of its own for how its product is shown (ADR-0040) and no slice here takes them on.
- **The synthetic-content disclosure.** A relief map never turns it on: it is a graphic of measured ground. A 3D model or a written scene turns it on, with the reason, in a video that uses *Real facts*, since Cycles can draw what passes for a photograph (ADR-0056, point 11). The user may turn it off, as there.

### Its states

| State | When | What the user can do |
| --- | --- | --- |
| *To set up* | a map with no ground, a 3D model with no file | fill it in, or another kind |
| *To write*, *Writing*, *Stopped*, *Review*, *Words changed*, *Made by a newer Bardo* | as a custom scene (written scenes; *Made by a newer Bardo* for every make) | as there |
| *To draw* | it has all it needs, and no clip or one made from something else | *Draw*, *Quick version*, *Keep this clip*, or another kind |
| *Drawing* | its job runs: *Building*, *Frame 41 of 150, about 3 min left* | cancel |
| *Ready* | its clip is up to date; a quick version says so | |

*To draw* holds the Scenes stage and the render, as *To compose* does. A quick version holds nothing, and the render review lists it as it does a clip draft.

**Changing a scene that has a clip.** A map's or a 3D model's form is edited in place: the scene is *To draw*, its old clip stays to be looked at, and *Keep this clip* or setting the form back takes it up again. A later version of a written scene waits in *Review* with its three frames, since it has no clip yet, while the one in use goes on playing and holds nothing. *Use new* puts the new script in place and the scene is *To draw*; the former script and its clip are kept until the new clip is drawn, with *Go back* to return to them. *Keep current* drops the new one.

## Relief map

A map is typed data (JSON of format 1, closed: an unknown key or a value outside its limit refuses the whole, as a composition), read as that on every way in, a stored grid of heights too. Its form:

| Field | Limits |
| --- | --- |
| **Centre** | a name from the shipped list, or latitude and longitude, within 80° of the equator |
| **Width** | 5 to 1,500 km |
| **Height drawn** | 1 to 10 times the real one; the start value follows the width, and any above 1 is said on the scene |
| **Colours** | *Natural* (rock, green, snow, sea) or *Channel* (a ramp of the channel's graphics, #504) |
| **Names** | up to 6: text of at most 40 characters, a point, and the word it enters on |
| **Route** | none, or 2 to 12 points in order, drawn from one word to another |
| **Water** | none, or a rise in metres above today's sea, from one word to another |
| **Camera** | *Fly in*, *Orbit*, *Follow the route*, *Look down then across*; each keeps the map's edge out of the frame by itself |

- **The list of names** is Natural Earth's populated places and physical features (public domain), with their Portuguese and English names, shipped with Bardo. No search service sees what the user types.
- **The ground** comes from [Terrain Tiles](https://registry.opendata.aws/terrain-tiles/), with no key, when the user presses *Fetch the ground*: 1 to 2 MB, through Bardo's one fetcher (ADR-0056 point 3) with that host alone. Each tile is a picture of 256 × 256 whose bytes Bardo decodes itself, refuses at any other size, and writes again as a plain grid of heights. The grid stays with the scene, so it is fetched once, draws again with no network and gives the same map next year. There is no other cache.
- **Its credit.** Each tile answers with the names of the surveys it was made from. Bardo keeps those and adds one credit line per survey to the attribution block, once a video, from a table of the texts their owners ask for. An unknown name, or an answer without names, adds every line of the table.
- **Preview**: a flat shaded map with the names, route and water, drawn by Bardo at once, with no Blender. It is where points are placed.
- **Names are Bardo's**, written over the plate with the channel's typefaces in the end card's room, joined to their point by a line, never over each other. The spike's names, built inside the scene, ran over their pins and out of the frame. Bardo computes where each point falls from the same camera data it gives Blender. So changing a name, its word or the typeface redraws nothing: the plate is kept and the names are written again in seconds, by themselves.
- **Numbers**: a digit in a name, and the metres of a rise when shown, are values under the value check of composed scenes.
- **What it is not.** Borders are not drawn. *Water* fills all ground below the level, connected to the sea or not, with no walls or tides: the form and the guide say it is a picture of height, not a forecast of flooding.

### Proposed by the planner

*Propose relief maps* is **off for every channel**: a map is free but takes minutes of the user's card. With it on, and with a Blender that passed its test, the plan's rules and schema gain an optional `map: { centre, width_km, subject }`, for a scene whose narration names where something is. Bardo looks the centre up in the shipped list, near the country the model names with it; one it cannot find, or finds twice, makes a drawn scene. **A model never gives coordinates.** At most one scene in five, never two in a row. A proposed map arrives *To set up*, with nothing fetched. Otherwise the plan's request is byte for byte what it is today.

## 3D model

- **The file** is a declared import (ADR-0056): basis, credit line, notice, *I declare I may use this file*. GLB and USDZ, at most 200 MB. OBJ, FBX, STL and PLY are refused with the reason (pictures or materials lost), and `.blend` because it can carry programs.
- **Read by Bardo first**: the container, its sizes, its JSON and that every address points inside the file. Then Blender opens it in the build, behind the wall, away from the card. Bardo shows its triangles and its real size, and asks for the size when it is under 1 cm or over 100 m, which mostly means another unit. Over 5 million triangles it warns; what fits is the card's business.
- **The form**: *Turn around* or *Approach*; the angle it starts at; one of four lights (*Studio*, *Side*, *Dark*, *Daylight*); a ground in the channel's colours or none; up to 4 names, as a map's, each on a point the user marks on the preview.
- **Preview**: one frame from Blender, at 640 pixels, in seconds.
- As every declared import that is not the user's own, it never goes to a model that draws, and its share of the cut counts as reused material.

## Written scene

By hand only: the user writes *What it shows* and presses *Write it*. The planner does not propose one. In the spike three of ten were usable as first written, eight after one correction, nine after two; without the user's own imports, the case here, two, four and five of six. #736 measures the rate again before it ships.

The writing is that of custom scenes, taken whole; *Shared with custom scenes* lists what this maker sets. What is its own:

- **The contract** starts from `spikes/blender-probe/prompt.md`. Version 1 adds: **no text** in the scene, since Bardo cannot read a script's text to hold its numbers to the narration (the user is told; a composed or a custom scene shows text); **no files**, so `ASSETS` is gone and no picture of the user's reaches the text provider; **no handlers, drivers, timers or simulations**, which a saved scene would lose; **no keys on the scene's own settings**, which the clean scene leaves behind (a cut between cameras, by markers, is kept); the build refuses each of these with its reason, so that a correction can mend it; the channel's colours as names; and **cues**: the answer lists up to 8 of the narration's words it waits for, and the script reads the frame of each from `CUES`. Faces, people, animals, anything sculpted, logos and maps are answered with *cannot*.
- **What *read* means**: 12,000 characters, valid Python, no import beyond the contract's six, no `open`, `exec`, `eval`, `__import__` and no name with two underscores. The runner does it with Python's own parser before the script runs, in the build. It turns back a careless script and a simple hostile one, at the price of a correction. It is not the wall: Python has other ways to the same place, and nothing here counts on it.
- **Three frames**, at 10%, 50% and 90%, 1,024 pixels on the longest side, 16 samples: 4 to 16 s each on a processor, so a writing does not need a card.
- **The first question** of the frame check: is what is drawn what the subject says, whole in the frame, and lit?
- **Free checks**, given with the frames: a frame that is nearly one colour; three frames that are the same; over 2 million triangles; a build of over 60 s. A text object is refused, not hinted at. They come from a process that ran the script, so they are hints, and data to the model.
- **The code cannot be drawn** when the script raises an error, leaves no camera or one that is not a plain perspective or orthographic one, uses a shader with code of its own (OSL), makes text, passes a limit of the build (time, memory, disk), or saves nothing a clean Blender opens. The last lines of the error, at most 2,000 characters go to the model as data. Bardo adds no path and no name to them and cuts those of the run's folder; what a script itself read and wrote into its error it cannot tell apart.
- **The clip waits for the user.** An accepted script leaves the scene *To draw*. The three frames are its preview.

### What it costs

First guesses, at US$ 4 in and US$ 20 out per million tokens as in the custom scenes spec, to be replaced by the real-key check of #736: writing US$ 0.13, a frame check that accepts 0.06, one that corrects 0.15. **Right at once 0.19, usual about 0.34, at most about 0.49**; a change note adds its three frames, about 0.02. With a checker of its own (*AI checks*), a frame check costs 0.06 whatever it finds and a correction by the writer 0.15: **usual about 0.40, at most about 0.61**, each call priced with its own model. Maps and 3D models cost nothing.

## Blender on this computer

- **Found** where its installer puts it (`Program Files\Blender Foundation`), newest first, or picked by its path. Never bundled, updated or changed.
- **4.5 LTS, and 5.2 LTS or newer.** Others are refused with the reason. A version Bardo does not know yet is offered once it passes the test.
- **Its folder must already be readable to the wall**, as anything under Program Files is. Bardo changes no permission of a folder it did not make: a Blender unpacked elsewhere, or from the Microsoft Store, is refused with *Install Blender with its installer*.
- **The device**: *Automatic* takes the first that passes of OptiX, CUDA, HIP, oneAPI, then the processor. Asked for a card and finding none, a run fails and says so; it never falls back to the processor in silence, which would turn minutes into hours.
- **Cycles** draws everything. EEVEE crashes with no card, crashed in the wall with one too, and darkens interiors: it is not used.
- **The test**, on *Test*, on the first use, and again when the version of Blender, Windows or the driver is not the one that passed:
  1. the version, read inside the wall;
  2. the **hostile script** in the wall (*The wall*): it must say it made every try, each must fail but those the probe lists as harmless (`KNOWN`, the clipboard of the station the run is in among them), the user's own clipboard must not have changed (its changes are counted, it is never read), nothing may have knocked on Bardo's listener, and its frame must be drawn at the size asked. A script that dies half-way is a failure, not a pass. Someone who copies something meanwhile changes the clipboard too: the step runs once more, and a second change says *Something was copied during the test. Try again*. Where nothing was ever copied the changes cannot be counted: it asks them to copy any text and try again. Neither says that Blender failed;
  3. a small map on each device, its pixels compared with a stored picture within a tolerance, and timed.

  It says which step failed. A Blender that fails step 2 is not used, for any make.

## The wall

A Blender script is a program. Blender's own switches stop none of it. The wall is Windows', and this is what each part is for. All but the last three rows were tried with the spike's hostile script on a Windows runner (`docs/spikes/blender-scenes.md`, *Second look at the wall*, lists each try):

| Part | What it stops |
| --- | --- |
| **An AppContainer of the least privileged kind**, new for each run and deleted after, whose one capability is reading the registry | the user's files, their saved passwords, writing anywhere but its own folder, the network, this computer's own servers, shares, the clipboard, the task scheduler, WMI; and two ways to the network an ordinary container has, the user's browser and the print service; and leaving something for the next run |
| **One process, no more** (Job Object) | starting anything. An AppContainer alone does not hold the network: some of Windows' own programs pass its firewall by their path, and one started inside carries the script out ([Project Zero](https://projectzero.google/2021/08/understanding-network-access-windows-app.html), not to be fixed) |
| **A window station apart from the user's**, with a desktop for this run alone. Before the script, the runner checks which station it is in and that it can open neither the user's, nor their desktop, nor the one in front; one yes ends the run. Asking for the station alone proves nothing: a container is refused it even while it sits there and can photograph it | seeing the screen, listing windows, input, the clipboard. **An AppContainer alone lets a script photograph the user's screen**, which could then reach a frame, and with it the text provider. A desktop of its own is not enough: from there the user's opens by its name |
| **The draw runs no script**: a second Blender, in a new container, opens the saved scene with scripts off, refuses OSL shaders and cameras, which are code too, and moves the objects, the cameras with the cuts between them, the world and the look of the colours into a clean scene of Bardo's | the script next to the card's driver; and what it set about the render (borders, stamps, views, compositing), which would change the size of a frame or write files |
| **A folder for each run**, new and never shared. Bardo copies the saved scene from one to the other | code left where the second Blender loads its start-up scripts from; a link left where Bardo gives permissions |
| **What comes out is hostile**, and the run may still be alive while Bardo reads it. Bardo opens the result once, without following links in any part of the path under its own folder, checks on that open file that it is plain and of a sane size, decodes the picture from it (exact size, 8-bit RGB) and writes its own copy elsewhere. It never moves or reopens the original. Rust's own library guards only the last part of a path: a crate that opens files only under a folder does the rest (`cap-std` is one) | a link to a file of the user's; a file swapped between the check and the reading; a file made to break a decoder. ffmpeg only ever gets raw frames from Bardo |
| **Limits**: a clock for the build and for each frame, half the computer's memory (at most 16 GB), 4 GB on disk in its folder and in the one Windows gives its container, looked at every second, 1 MB of log | a script that never ends or fills the disk |
| An empty environment, no window, no inherited handle but its log | names and secrets in variables |

- **A card that is not reached from that window station** is used from the user's desktop, by the draw alone, still in its container. That run has no script to look at the screen with; what is left is a saved scene made to break the Blender that reads it. The test finds out on each computer, and the report says which.
- **Every make takes the same two runs.** A map has nothing hostile in it, but one way in and out is easier to hold than two.
- **In one place, with no `unsafe` of Bardo's.** No published crate gives the least privileged container, a job it is born in and a window station together: `win-custody` has neither the first nor the last, `rappct` puts the process in its job after it started, and Microsoft's `mxc-sdk` needs a recent Windows 11 and sends usage data that cannot be turned off. So the wall is one script of about two hundred lines, run by the Python that comes with Blender, outside the wall and with nothing of a model's in it (`spikes/blender-probe/wall.py`). It calls Windows by hand, which no compiler checks: it is reviewed as `unsafe` code would be, its every part is looked for by the hostile script, and #734 looks again for a crate first. Bardo starts it with no console window, inside a Job Object as plan runs are (that code is in `bardo-ai`, and moves to where both reach it), so it ends with Bardo and Blender ends with it.
- **The station is shared, the desktop is not.** Windows names a station after the user's session and gives every program that asks the same one; Chromium browsers keep their sandbox in it. So it is made open to every container, or a second run could not enter (when Bardo is the one who makes it, with few rights: not its clipboard, nor changing it, nor ending the session; one a browser made keeps the browser's), and each run has a desktop in it that opens to its container alone. Two runs side by side, and a browser opened before or after one, were tried on Windows. If another program made the station and lets no container in, Blender does not start: Bardo says that, and does not blame Blender.
- **What does not hide the screen**, measured on a Windows runner: a desktop of its own; the limits a job puts on windows (they hide the windows' names, not the picture); a container of the least privileged kind. Taking `win32k` from the process does, but Blender then does not start.
- **On Linux** (development and tests, never shipped) bubblewrap does the same.
- **The split does not replace the wall.** The first idea, to build inside and draw outside with scripts off, was tried: a saved scene with no script in it wrote a file into the user's folder and brought a picture of theirs into the frame. Both runs stay inside, on every computer: there is no way to draw without the wall.

**What is left**, and said in the privacy policy where it is about the user:

- A script can read what every program on the computer can: Windows and the names of installed programs. The user's own part of the registry too: recent files, account names, likely the user's own, and any key a program was told to keep in an environment variable. Every container on Windows may, and Blender does not start without it. Bardo's own keys are in Credential Manager, which it cannot read. The ways out are a frame or an error text, to the text provider the user chose; and the clip itself, which is published: small or faint writing in it could be read by whoever planted the instruction. Only for a written scene, whose clip the user looks at before it goes anywhere.
- A flaw in Windows' kernel, in the card's driver or in how Blender reads its own files, used by a script written for it. A text model that writes one is not what this wall is built against; an updated Windows and driver are.

## Drawing a clip

- **The size of the render** (1920 × 1080, 1080 × 1920), 30 frames a second, 32 samples with the noise filter, for the scene's length and half a second more.
- **One at a time**, at low priority, in the queue. *Draw 3D scenes* takes them in the scenes' order.
- **Time, said before.** Bardo times a frame when it makes the preview, and corrects its guess by what this computer took before and by the first frames drawn. *About 4 min*; on a processor, *About 3 h*, in the same words. A 5-second clip took 1.4 to 9.4 hours on a four-processor runner; 4.4 to 7.8 minutes on the reference machine's card (*The check on a graphics card*).
- **Resumed by frame.** Each frame Bardo accepted is kept. After a cancel, a crash or a restart, the last one kept is drawn again: if it is the same within a tolerance, the rest follows; if not, the clip starts over. A frame is given up after ten times what the slowest one took, the first after ten minutes on a card and two hours on a processor, and tried once more.
- **When it fails**, Bardo draws the test map: if that comes, the scene is at fault, else Blender is, and the scene says which.
- Frames go raw to the sidecar and are encoded as a composed clip is. A map's plate is kept at 40 Mb/s; other frames are deleted once the clip is made.
- **Quick version**: half the size, 8 samples; about a sixteenth of the work.

### When a clip is out of date

The **fingerprint** is of what the scene is (its typed data or its script), the ground or the file, the colours, the shape, the length and the times of its words. Names are not in it.

- **It never draws by itself.** What differs makes the scene *To draw*, with *Keep this clip*.
- **Small moves do not count.** A new narration that moves the words by at most 0.2 s and still fits the drawn length keeps the clip *Ready*: no one would wait minutes for that. *Draw* is still there.
- **Changed words**: *Words changed*, as a custom scene.
- **Another shape**: maps and 3D models are laid out by Bardo, so the scene is *To draw* in the new one. A written scene keeps its clip with bars, and *Write from scratch* makes one in the new shape.
- **A new Blender, driver or device** never outdates a clip. The scene remembers which made it.

## What is kept

The make and its data; for a map its ground, surveys and plate; for a 3D model the declared import; for a written scene all that a custom scene keeps, with its cues; the clip, its fingerprint, Blender's version, the device, the samples and the seconds a frame took. The same again for a version waiting for review. A saved scene (`.blend`) is never kept: it is made from the script each time and deleted after.

## What travels

As *What travels* of the custom scenes spec, with the clip in every case, and:

- **A project package** carries the ground and the 3D model, as it does declared imports. A script that came in one, or in a backup, is as hostile as any other. Behind the same wall, it runs for the first time only when the user presses *Draw* on that scene; until then *Draw 3D scenes* and a run ahead pass over it.
- **A version in another language** copies the scene. A map's names are copied and marked *Text in the source language*; they are typed, so changing them redraws nothing.
- **The settings file** carries *Propose relief maps*. Blender's path and device belong to the computer and do not travel.
- **On a computer with no Blender** every clip plays, and *Keep this clip* clears what it cannot draw.

## In a run ahead

- *Write custom scenes* covers written scenes that are *To write*, by the same rules.
- ***Draw 3D scenes*** is a new next step after it. A run ahead starts it, for free, when the device is a card; on the processor it halts as *Yours to do*, since a night may not be enough. A clip it drew is **unseen**. One that fails halts it as *Job failed*.
- *To set up*, *Words changed* and a script that came in a package and was never drawn here halt as *Yours to do*. It never fetches ground, since that is the user's choice of a place.

Whichever of #507 and #735 lands second adds the row to the run ahead's table.

## Shared with custom scenes

`docs/spec/custom-scenes.md`, *Shared with 3D scenes*, is taken as it is. What this maker sets:

| Piece | Set here |
| --- | --- |
| The writing | the clip of an accepted script waits for the user; contract as above; *read* measures, and the runner checks imports and names |
| The frame check | three frames; its first question; `cues` beside the script where a page has `numbers` |
| Who writes and who checks | nothing: *Scene writing* writes and corrects, *AI checks* judges the three frames when it names another model |
| The writing record | nothing |
| The stored scene code | Blender's version, device, samples; no assets |
| The fingerprint | with a tolerance for word times; waits for the user |
| The change note | nothing |
| *Scene writing* | the same choice; purpose *3D scenes*; sizes as above |
| *Keep this clip* | also when drawing again is not worth the minutes |

#736 adds the second maker to the port of #741. If the port needs a word about Blender, the port is wrong.

## Jobs, costs and limits

| Step | Paid | Model | Limit |
| --- | --- | --- | --- |
| Writing, checking, correcting | yes, purpose *3D scenes* | *Scene writing*; the frame checks, *AI checks* | four answered calls a writing, six with a checker of its own |
| Fetching ground | no | none | 40 tiles, 8 MB |
| Building a script | no | none | 120 s |
| Preview and check frames | no | none | 5 min a frame |
| Drawing a clip | no | none | ten times its slowest frame, for each frame; the first, ten minutes on a card, two hours on a processor |

## Privacy

- **Amazon** (Terrain Tiles) sees this computer's address and which area of the world a map is of, when the user fetches the ground. New line in the policy, with #735.
- **The text provider** gets a written scene's subject, narration, script, error text and three frames. New line, with #736, which also says what a script could read (*What is left*).
- Blender runs with no network and sends nothing.

## The check on a graphics card

**Run on 2026-12-22: the card and the times pass**, on an RTX 3080 Ti with Blender 5.3.1. The card is reached with OptiX in the wall, from the station apart from the user's. A five-second clip at 1920 × 1080, worked out from five of its frames, takes 5.0 minutes for the canyon, 4.4 for the camera, 7.0 for the corridor and 7.8 for the city; the canyon takes 4.7 with no wall, so the wall costs next to nothing. EEVEE crashed there. Of the hostile script one try got through, which the runners refuse: it emptied the clipboard of the station the run was in, not the user's (`docs/spikes/blender-scenes.md`, *Check on a graphics card*). The wall and the test were changed for it. **#735 and #736 are built as written here once the hostile script passes on that computer**, by the kit run again or by #734's test in Settings. What follows is kept for that, and for another card, Blender or Windows.

What no runner can answer: whether the card is reached from inside the wall, and how long a clip takes. It needs a person with an NVIDIA card for about ten minutes, most of them waiting, and nobody else on their computer:

1. Install Blender [5.2 LTS](https://www.blender.org/download/lts/) or [newer](https://www.blender.org/download/) with its installer (`.msi`, or WinGet's `BlenderFoundation.Blender`; not the Store or Scoop, whose folders the wall cannot read).
2. From the newest green run of the [Blender spike workflow](https://github.com/fernandolisboa/bardo/actions/workflows/blender-spike.yml) download **blender-probe-windows-kit** and extract it.
3. Double-click `check.cmd` in it (**More info › Run anyway** if Windows asks). When it says *Finished*, attach `blender-check.txt`, now on the Desktop, to #735 (the same report is `results.txt` in the kit's folder).

The kit finds Blender, runs the hostile script in the wall, draws five frames of four scenes with OptiX in the wall, one of them again from the user's desktop, without the wall and with EEVEE, and works out a clip's minutes from each. The workflow runs the same file on the processor, so a kit that starts is what is downloaded.

The report holds versions, times and what was refused. The kit takes the user's name and their folder's out of it, and writes how many windows or letters were seen, never which.

| The report says | Then |
| --- | --- |
| The hostile script got through | nothing is built on the wall until it does not |
| The card is reached in the wall, from its own window station or only from the user's desktop | as written here |
| The card is reached only without the wall, or not at all | #735 and #736 wait, and this spec is taken up again with the report: nothing is drawn outside the wall, and hours on a processor are not a feature |
| The canyon takes over ten minutes a clip | #735 and #736 are not built |
| The canyon passes, the camera does not | #735 ships maps alone, and #736 is not built |
| Both pass, the corridor or the city does not | #736 is not built until a clip of it does |

This decides what is built. On each user's computer it is the test in Settings that decides, by the same wall, and the time said before each drawing.

## Testing

- **Domain**: the map's and the 3D model's data (limits, closed format, newer ones untouched); the fingerprint and its tolerance; the time estimate; where a point falls in the frame, against stored values; the credit lines of each survey, an unknown one and none; the writing over the fake maker with a clip that waits.
- **Media**: tiles that are hostile (size, format, bytes); results that are links, junctions, folders, too large, of another size or not a picture; frames kept and taken up.
- **On Windows CI, with a real Blender on the processor**: the hostile script in both runs, with a listener for each way out, each try written so that it succeeds without the wall; a build started on the user's desktop never runs its script; an OSL shader is refused; nothing of a run left after its end, a cancel or Bardo's own; a map, a 3D model and three of the spike's scripts compared with stored pictures. Blender comes from a cache, pinned by its hash. EEVEE cannot run there.
- **Text model**: recorded fixtures of each answer on each provider.
- **Checks that come with a slice** (`docs/spec/ai-qa.md`): `e2e/qa/checks.toml`, lines `Q734`, `Q735`, `Q736`; the time on a card joins `M03`.
- **Real key** (#736): twelve subjects not written for the test, on each provider's model, judged by a reviewer that did not write them. A row of its own, off unless approved by name, about US$ 6 a provider. Under six of twelve usable after two corrections, #736 says so on its panel or is not shipped.

## Not in this feature

- 3D scenes in an ad or as a thumbnail; sound.
- Motion guides through Blender (ADR-0062 stands: 1.4 minutes and up against 2 to 6 seconds).
- `.blend` files, a script the user brings or edits, add-ons, a user's own Blender settings.
- Faces, people, animals and anything sculpted; a local AI model that makes 3D models.
- Written scenes with text, or with the user's 3D model in them; written scenes proposed by the planner.
- Borders, streets, buildings and satellite pictures on a map; a globe.
- Simulations; drawing on several computers.

## Acceptance

- With no Blender that passed, and with *Propose relief maps* off, the plan's request is byte for byte as today and no screen but Settings mentions 3D, unless a scene already is one.
- On Windows, every try of the hostile script but the harmless ones fails in the build, the user's clipboard is as it was, nothing it leaves runs in the draw, and no try succeeds because the test could not have.
- No file a run left is opened through a link or given to ffmpeg.
- No frame of a 3D scene reaches an image or video model; a 3D model's file or picture reaches no provider.
- Every video with a map carries the credit of each survey its ground came from.
- Nothing that takes minutes starts without the user, or a run ahead they started.
- A drawing cancelled or cut short goes on from its last good frame.
- No path of a writing has more than four answered calls (six with a checker of its own) or a third correction.
- Every clip plays on a computer with no Blender, and nothing there holds the render that the user cannot clear.
- Guide pages and tours in the same PR as each screen change; every interface style, all ten themes and the narrow shell (640 × 600); pt-BR and en-US; new terms in `docs/CONTEXT.md`; both changelogs.

## As built (#734)

What the first slice settled, or does otherwise than the sections above:

- **Still no crate.** Looked for again: none gives the least privileged container, a job the process is born in, a window station apart and the ban on child processes together. `wall.py` stays, in `crates/media/src/blender/`, run by the Python that comes with Blender, with nothing of a script's on its command line. The spike keeps its own copy.
- **Media offers no job kind yet.** `Blenders` tests, builds and draws under a `Monitor`, which is what a job hands to the code it runs: progress by frame, cancel, and the frames kept in the folder it is given. The queue's kind comes with the first scene that has a clip (#735).
- **The tab was behind a constant** until #735 gave it something to draw. An installed Bardo shows it now, with its guide page, tour and palette entry, and so does the guide's site.
- **The guide has a page for the tab**, since every tab has one. *Only Settings mentions 3D* is about the screens where work is done.
- **Nothing starts the test but *Test*.** On the first use, or after a change of Blender, Windows or the driver, what would draw says that the test is needed (`BlenderRoom::draws_with`), and the tab asks for it.
- **On screen the wall is called *isolated*** (*isolado*). The words of the wall are in the report, in English.
- **What a run writes** is counted from the files themselves, not from their folder's list, which on Windows still shows the old size of a file being written. A folder the run closed to the user counts as too much. The run also ends when the disk has less than 1 GB free, or when it holds over 20,000 files; a full disk is told apart from a scene that wrote too much.
- **A station another program made** may let a container change it or end the session's programs in it. The report notes it and the test does not fail: the user's desktop is out of reach all the same, and Bardo cannot take back a right it did not give.
- **A card that did not pass is named** under *Card or processor*, with what to do, even when another passed. While a test runs, nothing else can be picked, and the tab looks for Blender again when the user comes back to the window.
- **The report** names versions, each try with the kind of refusal, each device with its time and what reaches it, and the drivers. The user's name, and that of the folder Windows gives them, are taken out of it.
- **An artifact of main**, `bardo-to-try` of the *Windows end to end* workflow, is the whole program in a folder, to run this test before a release. Its notices are in a folder of their own, since Bardo takes a copy with them beside it for an installed one.
- **A build that fails is the scene's fault**, with no test map after it: the build uses no card, and the test in Settings built the same map with this Blender. The map decides for frames alone.
- **Clocks count the time Bardo was awake.** A computer that slept in the middle of a frame does not end it.
- **What the test of another drive says.** The hostile script also lists other drives, writes to the user's registry and opens the program that holds the wall. CI has a drive in exFAT, which keeps no permissions.
- **Only a refusal counts as one.** A try that runs out of time says `no answer`, and the test is not passed; nor is it when the whole script does. WMI is asked through COM: Python's own way to it gives up after a tenth of a second, before Windows has refused anything.
- **An update asks for the test again** when it changed the wall, the runner or the hostile script: they are in what the test was made with.

## As built (#735)

What the second slice settled, or does otherwise than the sections above:

- **The form edits in place.** Picking *3D* turns the scene at once, as *Composed* does, and its form is saved by *Save*. *Draw*, *Quick version* and *Fetch the ground* save it first. A scene may be edited while it is drawn: the drawing stops by itself when what it draws changed, and a clip that ended first is kept to look at, with *Keep this clip*.
- **Nothing starts by itself but seconds.** A model just brought in is looked at by itself, and names are written by themselves; ground is never fetched and no clip drawn. A restored backup resumes neither. A name that cannot be written stops with *Write the names again*, and does not go round.
- **A 3D model is *To set up* until Blender looked at it once.** The look is one frame in the scene's own shape, with a grid of what each part of it shows, which is how a name is marked with a click and follows its place.
- **Bardo frames a model by its own bounds.** So its real size is only said, and said to be odd under 1 cm or over 100 m; nothing asks for another. The model stands still: its own animation, lights and cameras are dropped. Another file drops its names.
- **The tolerance, whole.** A clip stays *Ready* when each word moved by at most 0.2 s, and the scene is at most half a second longer than what was drawn and at most a second shorter. The channel's colours count only where they are drawn: a map in *Channel* colours, or a model on a ground.
- **Place names are shown in the video's language**, and found by any name the list has, by the country beside them (*Springfield, United States*), and by the usual short names of countries.
- **The credit of an unknown survey** is every line of the table, as the spec says, and so is that of an answer that names none.
- ***Draw 3D scenes*** tries again those that were not drawn. It shows only where a scene waits; with no Blender that can draw, it is off and says so.
- **A quick version is a warning** in the render review, with *See scene*.
- **Proposed maps are offered where they can be drawn.** *Propose relief maps* shows on a channel or a loose video once a Blender passed on this computer, or where it is on already, since the settings file may bring it. The plan's request changes only when it is on **and** a Blender passed.
- **No tour step of its own.** Only Settings mentions 3D where no Blender passed, so the step about composed scenes gains a sentence about it where one did. The guide and Ask Bardo point at each control.
- **A name never hides what it names.** It keeps one place for the whole clip, the one that covers the least over every frame: outside the model's outline, and clear of the other names and of what they point at.
- **A place out of the picture when it is due is said in the form**, under its name or its point of the route, since the preview shows the whole square and the clip does not. A name is due when it enters, a point when the line gets to it, and each counts as seen with half a second in the frame.
- **The test's fingerprint changed once**: what the report says of the computer no longer carries a letter of its language, which Windows gave broken. Every user tests again.

## As built (#736)

What the slice settled, beyond what is written above.

- **The port took the second maker with no word about Blender.** A kind of written code is a *page* or a *script* (`CodeKind`); what differs is its words on screen and its maker. The writing, its record, the calls and the limits are the same code for both.
- **The model's script runs inside Bardo's own** (`written.py`), which parses it first, gives it `CUES`, `FRAMES`, `FPS` and the channel's colours by name, and then looks at what it built: text objects, handlers, drivers, simulations, linked files, pictures, OSL and keys on the scene's own settings are each refused with a reason the model can mend. None of this is the wall, which did not change, nor did the test's fingerprint.
- **An error that is not the script's is never charged to it.** Only what the build or the frames say of the scene costs a correction. A Blender that cannot start, was not tested or ran out of the computer's room stops the writing, with what was paid for kept and *Go on* for what is left; that may be nothing.
- **No writing while a clip is drawn, and no clip while a scene is written.** Both need the computer, and a writing would time out behind a clip of hours. *Write it* says so, and a run ahead waits for the drawing.
- **Three frames stand for the script until it has a clip**, in the panel, in the list and beside a version in *Review*. They are Bardo's own JPEGs, encoded again from what came out of the wall.
- ***Go back*.** A new version that is used has no clip yet. The one before stays with its clip until the new clip is drawn; *Go back* puts it in again, and the new one returns to *Review*. It is not offered while a third version waits there, which would have to go. Nothing is paid either way.
- **Marked when it arrives, not when it is read.** Bardo marks every script of a package or a backup as from outside as it is stored, whatever the file says of itself, and also in a record that only a newer Bardo can read. A run that was paid for and not ended elsewhere is dropped: it would run the script. Drawing that scene by its own button is what clears the mark. Until then no change can be asked of it, since a change draws what it starts from.
- **After *Use new* the scene shows the new version's three frames**, in its panel and wherever it is listed, and no longer plays the former clip, which is only kept for *Go back*.
- **A scene that shows something else keeps its writing**, with *Use new*, *Go on* and *Discard* in a section of its own, as a custom scene does.
- **Changed words keep the script.** *Use these words* binds each cue to the word now in its place, for free, and the scene is *To draw*.
- **The hints**: fewer than one place in two hundred is another than the picture's middle colour; three frames that differ by no more than the drawing's grain; over 2 million triangles; over 60 s of build.
- **Synthetic content.** In a video with *Real facts* a written scene turns the disclosure on, as a 3D model does: both can pass for a photograph.
- **Counted with custom scenes where the work is one.** The stage's note and the next step say how many scenes are to write, of both kinds; the bar has one button for each.
- **Nothing was measured with a real key.** Q736.10 (twelve subjects, three providers) is off until approved by name, and the figures under *What it costs* stay first guesses until then.

## Slices

In order, one fresh thread each, each a sub-issue of #468.

1. **#734 Blender on this computer** (after #712 and #742; needs no card): finding, versions, devices; the wall with its two runs, tried in Settings and on CI; the test and its report; the run as a job with its frames, cancel, resume and clock; reading results; Settings › 3D scenes, switched off by a constant in released builds until #735 gives it something to draw. No kind of scene.
2. **#735 Relief maps and 3D models** (after #734, #504 and the hostile script passing on the reference machine): the kind, its states, fingerprint, quick version and travel; the list of names, the ground and its credits; previews, names over the plate, value check; declared 3D models; *Propose relief maps*; *Draw 3D scenes*; the privacy policy.
3. **#736 Written scenes** (after #735 and #741, and only if the check allows it): the second maker; contract, cues, free checks; costs; the privacy policy; the real-key check.
