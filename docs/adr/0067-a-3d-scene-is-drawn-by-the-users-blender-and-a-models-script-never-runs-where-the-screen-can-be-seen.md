# ADR-0067: A 3D scene is drawn by the user's Blender, and a model's script never runs where the screen can be seen

- Status: Accepted
- Date: 2026-12-22
- Issue: #733 (tracking #468)
- Spec: `docs/spec/3d-scenes.md`
- Spike: #483 (`docs/spikes/blender-scenes.md`)
- Amends: ADR-0057 (a second kind of scene that runs code a model wrote, after ADR-0066; compositions stay typed data)
- Builds on: custom scenes (ADR-0066, point 8: one design for every scene made from code), declared imports and credits (ADR-0056), an ad's product never drawn by a model (ADR-0040), motion guides (ADR-0062)

## Context

The spike showed that an unmodified Blender, run with no window, gives real relief, machines and imported objects that no image or video model gives, for nothing but time: minutes on a graphics card, hours without one. It also showed that a script a text model writes runs every time and is wrong most times at first, as a page is, and that Blender's own switches stop a hostile script from nothing.

It put the script in an AppContainer and found every try refused. A second look, before this decision, tried what the first had not:

- a script in that AppContainer **could photograph the user's screen and read the titles of their windows**, and a photograph can be put on a surface, drawn into a frame and sent to the text provider with the frame check;
- as every container may, it could have the user's browser open an address, which carries anything out, call the print service and read the user's registry;
- it could start programs, and some of Windows' own are let through its firewall by their path, a way out of a container with no network that Microsoft has said it will not close;
- the fallback the spike proposed for a card the wall cannot reach, to build the scene inside and draw it outside with scripts off, does not hold: a saved scene with no script in it wrote a file into the user's folder and showed a picture of theirs.

Five ways to hide the screen were measured on a Windows runner. Taking `win32k` from the process stops Blender from starting. A job's limits on windows, a Less Privileged AppContainer and a desktop of its own each leave the picture within reach, the last because the user's desktop opens by its name. From **another window station** the process can open neither the user's station nor their desktop with any right, and Blender builds and draws there.

## Decision

1. **One scene kind, *3D*, with three makes**: a relief map and an imported 3D model, drawn by Bardo's own scripts from typed data and files the user declares, and a written scene, drawn from a script the text model writes. The first two run no code of a model and ship first. In every video but an ad; never to an image or video model.
2. **The user's own Blender, never bundled.** Found where its installer puts it, 4.5 LTS or 5.2 LTS and newer, used only after it passes a test on that computer. Without one, nothing but a line in Settings speaks of 3D.
3. **A 3D scene takes two runs, both inside the wall.** The *build* runs the script, saves the scene and ends. The *draw* opens the saved scene with scripts off, refuses shaders and cameras with code of their own, moves what was built into a clean scene of Bardo's, and runs only Bardo's code, with the card. The other makes go the same way. Each run is in a new AppContainer of the least privileged kind, on a desktop of its own in another window station than the user's, may start no program, has a clock and limits, and has a folder of its own. If a card is reached only from the user's desktop, the draw may start there; the build never does.
4. **Never outside.** A card that cannot be reached from inside the wall is not used.
5. **What comes out is hostile.** Bardo opens each result once, without following links, decodes the picture from that open file and writes its own copy; the sidecar gets raw frames.
6. **The wall is tried, not assumed**: a script that tries the ways out this record's spike lists runs on each computer before Blender is used, must say it tried them all, and again when Blender, Windows or the driver changes.
7. **Bardo's own code stays without `unsafe`.** No crate gives the whole wall, so it is one script run by Blender's own Python, outside the wall, reviewed as `unsafe` code would be.
8. **The writing is ADR-0066's**, taken whole: at most two corrections, four answered calls (six when *AI checks* names a model apart from the writer, #788), paid once, the code kept. This maker looks at three frames, allows no text in the scene, gives the script no file, and leaves the clip for the user to start, because it takes minutes.
9. **Names on a map are Bardo's**, written over the drawn frames, and no number or place on it comes from a model: the ground is measured data with its credits, kept with the scene, and the places come from a list Bardo ships.

## Consequences

- A video can show real ground, real objects and working machines for free, and the same way each time.
- The findings above are now tests, on CI and on each computer. A build takes a few seconds longer, since Blender starts twice; the ten scenes of the spike come out identical to the bit.
- What stays possible for a script is to read what every program can (the spec's *What is left*) and show it in a frame, which goes to the text provider and, in the end, to whoever watches the video. The privacy policy says so.
- A flaw in Windows, in the card's driver or in Blender's reading of its own files could still be used by a script written for it.
- Bardo owns about two hundred lines that call Windows with no compiler's help. The hostile script is their test, and a crate that does the same replaces them.
- Whether the card is reached from inside, and how long a clip takes there, needs a person with a card. The spec says what each answer changes, and #735 waits for it.
- Written scenes lose what a saved scene cannot carry: handlers, drivers with code, simulations.
- Bardo gains one more host to fetch from, Amazon's public elevation data.

## Alternatives considered

- **One run, script and card together**, as the spike had it: dropped, though a window station would hide the screen from it too. The second run costs seconds and keeps the script from the card's driver, from Bardo's settings and from the screen where a card asks for the user's desktop.
- **Draw outside the wall, scripts off**: dropped, tried and failed.
- **A private desktop for the process**: dropped, tried and failed, as the context says.
- **Reading the script for forbidden words**, or allowing a subset of Python, in place of the wall: dropped. Python has too many ways to the same place. A plain check of imports and names stays, as a courtesy that costs nothing.
- **A description in place of a script** (shapes, materials and keys as data): safe with no wall, and kept as the way back if the wall does not hold on users' computers. The spike's best scenes are loops and formulas such data cannot hold, and nothing says a model writes it better.
- **A virtual machine or Windows Sandbox**: dropped. It needs Windows Pro or features that are off, and does not give Blender the card.
- **Our own crate with `unsafe`**: not needed.
- **Three scene kinds**: dropped. Everything outside the panel treats them the same.
- **Bundling Blender**: dropped. 400 MB, under a licence with terms of its own, to keep up to date.
- **Names built inside the 3D scene**: dropped. In the spike they hid their pins and left the frame.
