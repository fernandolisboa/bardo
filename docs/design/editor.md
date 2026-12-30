# Editor screen: design handoff

- Status: Approved by the owner, 2026-10-01 (#19)
- Design canvas: https://claude.ai/artifact/5S2wfsNpN3Mx2MihVAoKep (six artboards, 1440×900)
- Input for: #20 rough cut, #21 cut editing, #22 audio mix, #23 captions, #24 framing, #25 imported media, #30 AI cut suggestions

The canvas is the visual reference. This file is the contract the editing slices implement: layout, components, states, interactions and shortcuts. Where the two disagree, update both.

## Artboards

| Artboard | Shows |
| --- | --- |
| Editor · 16:9 · en-US | Populated project, V1 clip selected (clip inspector), one AI cut suggestion focused with its popover |
| Editor · 9:16 · pt-BR | Same project in Portuguese, 9:16 preview with crop window over the dimmed 16:9 source, caption selected (caption inspector), music ducking readout |
| Empty: no narration yet | No clips; empty state in the timeline, inspector placeholder, render disabled |
| Loading: proxies building | Timeline editable while proxies build; preview shows progress; clips without proxy are hatched |
| Error: missing media and failed proxy | Banner above the timeline, missing and failed clips marked, preview shows "Media offline" |
| AI cut suggestions: review | Suggestions mode: pins on the timeline, inspector replaced by the suggestions list |

## Layout

Top to bottom, filling the window:

1. **Top bar** (44 px), under the window's title bar (which carries the app name, in the editor's palette): back to projects, breadcrumb `Channel › Video title`, save state and duration (`Saved · 01:04 · 30 fps`), jobs indicator (opens the jobs panel, #8), undo/redo, primary button **Review & render** (opens the review screen, #27; disabled when the timeline is empty).
2. **Middle row**: three columns `260 px | 1fr | 320 px`, separated by 1 px hairlines.
   - **Bin** (left): tabs Scenes · Media; scene rows (thumbnail, `Scene N`, duration, prompt summary). A scene with no picture shows a film icon in the thumbnail's place, with *To compose* or *No clip* when that is what it waits for. Dragging a scene or media item onto a track inserts it.
   - **Preview** (center): header with aspect switch `16:9 | 9:16`, fit menu and a `Light copy` quality badge; the frame; transport row (previous frame, play/pause, next frame, loop, volume, full screen) with timecode `HH:MM:SS:FF / duration`.
   - **Inspector** (right): properties of the current selection, or, with nothing selected, *The cut*: length, excerpts and checks, finish, and the captions' style.
3. **Timeline** (bottom, about 40% of the height, and at least what its tracks need). Dragging its top edge changes the height until Bardo closes, always leaving the middle row its least; a double-click brings the usual height back; with the keyboard on the edge, ↑, ↓ and Enter do the same. Where notices leave no room to give either way, the edge offers no drag. Above it, notices about the cut:
   - Toolbar: playhead timecode (in the 200 px header column), Select (V) and Split (S) tools, toggles **Snap to words**, **AI cut suggestions** (with pending count) and **Duck music under narration**, zoom out and in at the end. One line at every width: the tools that do not fit go, last first, into a **⋯** menu before the zoom. Zooming keeps the playhead where it is on the screen (the pointer with Ctrl and the wheel, or the middle, when the playhead is out of view).
   - Ruler with timecodes and AI suggestion pins.
   - Tracks, each with a 200 px header (type chip, name, gain readout, **M**/**S**). On audio tracks, M and S toggle mute and solo; a track that will not play (muted, or not soloed while another is) dims its name and, on A1, its pieces. Clicking an audio header picks the track for the inspector (raised fill, 2 px accent bar on its left edge); picking a track and selecting an item exclude each other.

     The tracks share the height the timeline has (`fit_lanes` in `crates/app/src/fit.rs`): each has a least, an ease it reaches first and a most it grows to. At 1000 × 700 all five are in view without scrolling.

     | Chip | Track | Least / ease / most | Content |
     | --- | --- | --- | --- |
     | CC | Captions | 24 / 30 / 30 px | caption chips with text |
     | V1 | Video | 36 / 64 / 140 px | clips with thumbnail strip and `N · scene name` |
     | A1 | Narration | 37 / 82 / 160 px | waveform plus word markers (labels on two alternating rows, on the piece's own color and inside it at every height; hidden when zoomed out) |
     | A2 | Music | 40 / 54 / 130 px | waveform plus ducking envelope dipping under narration; header shows the level and, below it while ducking is on, `Duck −12.0 dB` |
     | A3 | SFX | 28 / 34 / 80 px | short clips |

   - Playhead: one accent line across ruler and all tracks.

## Visual tokens

These are the Graphite values. The editor follows the interface theme (#59): light and base dark themes keep Graphite; a dark terminal theme brings its own ground, text and accent; high contrast uses its own pairs and stronger track colors. The tokens live in `crates/app/src/appearance.rs` (`EditorPalette`), and a test checks text contrast and that tracks stay distinguishable under every theme.

| Token | Value | Use |
| --- | --- | --- |
| app | `#0F1113` | window ground |
| panel | `#16191C` | panels, track headers |
| raised | `#1E2226` / `#262B30` | inputs, buttons, popovers |
| border | `#2A2F35` / `#3A4048` | hairlines / control outlines |
| text | `#E7E9EC` / `#A3AAB3` / `#8A929C` | primary / secondary / tertiary |
| accent | `#F2A33A` (ink `#1A1206`) | playhead, selection, focused suggestion, primary button. Nothing else. |
| warning | `#F2C14E` | what deserves a look and stops nothing: a serious note of the clip check |
| error | `#E5534B` on `#2A1416` | error banner, broken clips |
| video | fill `#2B3D54`, edge `#4F6E94` | V1 clips |
| narration | `#2FA295`, fill `#14302D` | A1 |
| music | `#BBAEF7`, fill `#231F36` | A2 |
| sfx | fill `#7A4230`, edge `#C8664A` | A3 |
| captions | `#D2D6DC`, ink `#121417` | CC chips |

Track colors differ in lightness as well as hue, so they stay distinguishable for color-blind users. Fonts: IBM Plex Sans (UI, 12–13 px), IBM Plex Mono (timecodes, gains, scores). Icons are stroke icons. Toolbar targets are 32 px.

## Inspector contents

- **Clip (V1)**: name; source provenance (e.g. "Nano Banana image · Animated with Higgsfield · Kling 2.5", file, resolution, fps); In / Out / Duration; Framing `Fit | Fill | Custom` with the horizontal position (− / + in 5% steps; Custom shows once the window is moved off center; a 9:16 window over a 16:9 picture only moves across). Applies in 9:16; in 16:9 the clip fits the frame; Speed; **Replace asset**, **Regenerate** (#15, #16).
- **Caption (CC)**: text; In / Out / Duration with "snapped to words" hint; channel caption styles as swatches (three per channel); vertical position (Top / Center / Bottom plus offset); "Apply style to all captions".
- **Audio region (A1–A3)**: In / Out / Duration, **Fades** (fade in, fade out; − / + in 0.1 s steps, never longer than the region together; a split inside a fade ends it at the split), file, **Remove from the cut**. Fades draw as ramps over the region.
- **Track (A1–A3, picked by its header)**: **Level** (− / + in 0.5 dB steps, −30 to +12 dB), **Mute**, **Solo**; on A2, **Duck under the narration** and **Duck by** (1 to 30 dB in 1 dB steps; − ducks deeper) with a hint on what ducking follows. Every change is one undoable edit (#22).
- **Missing media**: alert at the top of the clip inspector with **Relink…**; crop and speed hidden.

## States

| State | Timeline | Preview | Other |
| --- | --- | --- | --- |
| Empty | "Nothing to cut yet. The rough cut is built from your scenes and narration. Generate narration to start." with **Go to narration** and **Import media** | neutral empty frame, timecode `00:00:00:00` | render disabled, inspector shows *The cut* |
| Proxies building | fully editable; clips without proxy hatched with a spinner | "Making light copies for the preview…", progress bar, "You can keep editing while this runs" | jobs indicator `Light copies 7/18`, the only count |
| Error | banner: "2 clips need attention" naming each file and cause, with **Relink…**, **Make the copy again**, **Show details**; missing clip: solid red outline, darker fill, "Media missing"; failed proxy: dashed red outline, hatched, "Proxy failed" | "Media offline" with path and **Relink…** / **Regenerate** | jobs indicator "1 job failed" |

Editing never waits on proxies or jobs (story 69).

## AI cut suggestions (#30)

- Each candidate is a diamond pin on the ruler with its score, plus a dashed guide down the tracks.
- The focused pin is accent-colored and opens a popover: "Cut here?", timecode, score, typed reasons (e.g. "Sentence end + 420 ms pause", "Scene change", "Topic shift"; the decision engine judges the topic shift, the others come from the script and word timings), **Accept (A)**, **Reject (R)**, **Next (N)**.
- Accepting splits the clip at that point (drawn as a solid cut with a check). Rejecting removes the pin.
- Suggestions mode replaces the inspector with a list: timecode, score bar, reasons, accept/reject per row; accepted rows show a check, rejected rows are struck through with **Undo**; **Accept all above 0.80** at the top (above the floor instead when the floor is higher; a point an earlier cut left under a second from it is skipped).
- The toolbar toggle hides pins without discarding them; its badge counts pending suggestions.
- Above the list: **Suggest cuts** with what it scores and what it costs (**Suggest again** once there is a set, which replaces it), the scoring job's progress with **Stop** (and **Resume** after a stop or failure), **Show from** (the profile's floor, 0.50 unless changed, in 0.10 steps) and a line counting the pending suggestions under it with **Show** / **Hide**.
- While suggestions show, **A**, **R** and **N** accept, reject and move to the next pending pin; accepting or rejecting the focused pin moves on to the next one.

## Interactions

- Snapping (on by default) snaps cuts, trims and caption edges to narration word boundaries within 8 px at the current zoom; Alt while dragging disables it. While dragging, a ghost outline shows where the item lands and a thin line marks the word it snapped to.
- Split, trim, reorder and delete on V1 and audio tracks; every edit is undoable (#21). V1 is magnetic: trimming, removing or reordering a clip moves the clips after it, and trimming a clip's start cuts into it while it stays in place. Audio pieces move freely and stop at their neighbours; removing one leaves silence. Footage added before other clips moves the video track only, and a notice above the timeline says so.
- Mouse: drag an item's end (6 px grab zone, resize cursor) to trim it; drag a clip to drop it between two others (an accent bar marks the slot); drag a narration piece to move it. Clicking an item selects it and moves the playhead there.
- The Split button splits at the playhead (the selected item if the playhead is inside it, else the clip under it). The inspector of a selected item has **Remove from the cut** and lists the editing shortcuts.
- The aspect switch is the project's frame shape (an undoable edit) and changes the preview. In 9:16, the selected clip's crop window shows over its dimmed 16:9 picture while the playhead is on it; dragging the window moves the crop, made as one edit when the drag ends.
- Selecting a caption chip, a clip or an audio region drives the inspector; clicking empty timeline clears the selection.

## Keyboard shortcuts

Shortcuts are scoped to the focused panel (timeline or preview), never global, so text fields keep normal typing.

| Key | Action |
| --- | --- |
| Space | Play / pause |
| S | Split at playhead |
| V | Select tool |
| Delete / Backspace | Remove selection |
| [ / ] | Trim the selection's start / end to the playhead |
| Alt+← / Alt+→ | Move the selected clip one place earlier / later, or the selected narration piece one frame |
| Esc | Clear the selection |
| Ctrl+Z / Ctrl+Y (or Ctrl+Shift+Z) | Undo / redo |
| J / K / L | Shuttle back / stop / forward |
| ← / → | Step one frame |
| Alt+drag | Disable snapping while dragging |
| A / R | Accept / reject the focused AI suggestion |
| N | Next suggestion |
| Ctrl+← / Ctrl+→ | Select the item before / after on the track |
| ↑ / ↓ | Select the item at the playhead on the track above / below |
| Tab / Shift+Tab | Next / previous stop: a group of buttons, a field, the tracks |
| Enter / Space | Press the button with the ring |

As built (#1016): every button is a `kit::Press`, and buttons that stand together are one Tab stop (`kit::grouped`) with ← →, ↑ ↓ or all four inside, by how they are laid out. Tab enters a group at what is chosen in it, else at its first. The keys above are the tracks' unless a control wears the ring: then Space, Enter and the arrows of its group are the control's, and Esc gives them back to the tracks. After a click there is no ring, so Space plays again. Where what had the ring goes away (a clip removed, a panel closed), the nearest stop of its group takes it, else the tracks. Tab was the key of the next suggestion before this; it is N now, since Tab has to leave the panel.

## Strings

The pt-BR artboard checks that labels fit at Portuguese length (e.g. "Sugestões de corte da IA", "Encaixar nas palavras", "Abafar música sob a narração", "Revisar e renderizar"). All of them go to `crates/app/locales/*.toml`, never inline.
