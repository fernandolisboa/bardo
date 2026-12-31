# Spike: driving Bardo's window through UI Automation (issue #528)

Date: 2026-12-31. Part of #527; the plan is [`docs/spec/ai-qa.md`](../spec/ai-qa.md), the decision ADR-0059.

**Decision: FlaUI and real input drive Bardo on `windows-latest`. Before the journeys are written, the controls need names (#529).** Mouse, keyboard, screen size, display scale, a Brazilian keyboard and recording all work on the runner. The accessibility tree does not hold enough: of 387 controls visible on the eight busiest places, a driver finds 126 (33%) by name; 72 (19%) are there with no name and 189 (49%) are not there at all. The missing ones come from a handful of functions, so this is one slice of work in Bardo, not a reason to change the tool.

**Not done here:** the computer-use pilot (Claude and OpenAI on the same journeys and planted defects). It spends money and stays open on #528 until it is approved and funded.

![Scenes and Edit with a box on each control in the tree: green has a name, red has none, and what has no box is missing](ui-automation/boxes.jpg)

## What was built

No app code. `spikes/ui-automation-probe/` is a .NET 8 console program on FlaUI 5.0.0 (UIA3). The `UI Automation spike` workflow (`.github/workflows/ui-automation-spike.yml`) installs the last Bardo that passed the end-to-end run on `main`, seeds the showcase's data and asks each question on a runner of its own. It builds no Bardo, so a run takes minutes.

| Question | What it does |
| --- | --- |
| `tree` | Takes the look job's walk to eight places; reads the tree, draws a box on each control, then presses Tab once round and asks what has the focus |
| `input` | Clicks, edges of a control, wheel, shortcut, fast typing |
| `journey` | Thirty steps with a picture and a tree each, once alone and once recorded |
| `desktop`, `scale` | The screen's sizes and scales, with Bardo open |
| `abnt2` | The Brazilian layout, typed by the places of its keys |
| `record` | The window at 8 frames a second, two ways |

The numbers below are from workflow run 52942629874, on Bardo of commit `eef6dee`. A run is green only when every question was answered and nothing in the answers was wrong.

## The tree

Interface style Bancada, theme Paper, en-US, 1000 × 700. The controls on each picture were counted by hand, what the tree has by program, and the two agree. The window's own three buttons, notes with a tooltip and the "+10" of a video's header are left out.

| Place | Controls visible | By name | No name | Missing |
| --- | ---: | ---: | ---: | ---: |
| Overview | 30 | 9 | 5 | 16 |
| Videos | 37 | 12 | 9 | 16 |
| Scenes | 54 | 20 | 4 | 30 |
| Clips | 60 | 26 | 4 | 30 |
| Edit | 70 | 11 | 39 | 20 |
| Publish | 52 | 16 | 7 | 29 |
| Products | 36 | 17 | 2 | 17 |
| Settings, Keys and plans | 48 | 15 | 2 | 31 |
| **All** | **387** | **126** | **72** | **189** |

### What #529 has to fix

A GPUI element is in the tree only when it has an id **and** a role. Text inside it does not become its name: that needs `aria_label`.

| What | Where | Today |
| --- | --- | --- |
| Navigation rows (16 on every screen) | `nav_row`, `layout/common.rs` | Missing: no role |
| Stage tabs of a video | `strip_stage`, `kit/bars.rs` | Missing: no role |
| *Search or go to…* and the jobs line | `field`, `command_palette.rs`; `jobs_line`, `title_bar.rs` | There, no name |
| Rows of lists (Products, Publish's networks, Settings' tabs) | `row`, `kit.rs` (also under `list_row` and the tiles of `layout/common.rs`) | Missing: no role |
| Rows of the scenes, in each view | `parts/scenes.rs` | Missing: no role |
| Captions, clips and sounds on the timeline | `editor/timeline.rs` | Missing: one group stands for all of them |
| Video rows and cards, nearly all of the editor's buttons | `kit::press` with neither `named` nor `aria_label` | There, no name |
| Info marks | `info`, `guide.rs`; `info_more_inked`, `kit.rs` | There, no name |
| The palette's results | `command_palette.rs` | There, no name |
| The items of a menu | `menu_item`, `kit/stock.rs` | There, no name |
| Title and description on Publish | their fields | There, no name |

Four more things a journey will trip on:

- **No text is in the tree**: no screen title, count, state or notice, on any of the eight places. A journey cannot read "Ready" or "3 notices"; until the texts that carry a state have a role, it asserts on controls, on `bardo-e2e state` and on files, and leaves the rest to the picture.
- **Names are not unique, and a field's is its placeholder.** Videos has four *Continue*, Clips five *Edit*; the product's name is called "e.g. Refillable notebook". A row's button should say its row, as Settings' *Add key: Claude* does, and a field its label.
- **A segment does not say it is the chosen one** (`segmented`, `kit/families.rs`): *All channels* and *Space Archives* read the same whichever is on.
- **No element has an automation id of Bardo's.** The spec took GPUI's element id for it, and it is not. GPUI has `accessibility_id(..)` for elements Bardo draws; the component library's `Button` does not offer it, so there a name has to do.

Three limits come from below Bardo's screens. **With the keyboard in a text field, the tree says the window has it**: which field is focused shows in the picture, and in the field's value once something is typed. **A control that is off still reads as enabled**: *Save changes*, *Undo* and *Redo* only lose the Invoke pattern. **What is scrolled out of sight still reads as on screen**, with a box below the window: the runner must compare boxes with the window and with what is drawn over them, and roll the wheel first. The window's minimize, maximize and close come from Windows with an empty box: they are clicked by their place.

Tab confirms it from the other side: of 222 stops on the eight places, 26 read only as "the window", and 44 are a control with no name. About half of the 26 are text fields that are in the tree by name.

Reading the whole tree takes 8 to 16 ms, and it holds still within half a second of a place opening (4 s in the editor, while its light copies are made).

### What #529 changed

The counts above are from before it. Every kind in the table now has a role and a name, given in the kit where the control is made: a control a screen draws by hand goes through `kit::press` or `kit::Spoken::on_press`, which ask for the name, and Clippy refuses GPUI's own `on_click` (`clippy.toml`).

- **Names a journey can use.** A field is called by its label, an info mark "About:" and its subject, a choice under a label by both. Where the same button repeats (*Edit*, *Approve*, *Confirm*), its card is a group with the card's name: look for the button inside the group. A few still repeat without one, such as a character's pictures and the words of a narration.
- **What is chosen**: tabs, rows and timeline items by `SelectionItem`, segments and radio buttons by their toggle state.
- **The test** (`crates/ui/src/tree_tests.rs`) draws every place of the showcase in each interface style, at the opening size and the smallest one, and fails on a control with no name and on a Tab stop that is not in the tree. In every other test, a field or a select drawn with no name fails too.
- **Not in the tree still**: texts (titles, counts, states, notices), a timeline item's two trim handles and the crop frame of *Framing*, which are dragged by their place. The other limits below Bardo's screens stand: the focus in a text field reads as the window's, a control that is off reads as enabled, and what is scrolled out of sight reads as on screen.

## Input

All through `SendInput`; FlaUI's own mouse moves the cursor with `SetCursorPos`, so the probe moves it itself.

- 16 of 16 clicks on the navigation landed. The first change is on screen after 23 to 65 ms (up to 228 ms in other runs).
- A control answers on the first and last pixel of its box in the tree, and not 3 px above or below it (tried on one).
- The wheel scrolls and scrolls back; Ctrl+K opens the palette and Esc closes it.
- 280 characters with accents, sent with nothing between them, all arrive (214 ms).
- A key must carry its scan code: Ctrl+K sent by virtual key alone never opened the palette.

## A journey of thirty steps

From Ideas through a video's Scenes and Clips, the command palette and a product saved twice, to Settings. Fifteen steps found what they act on in the tree, eight by a place read off the picture (navigation, stages and rows, which the tree lacks) and seven used the keyboard. Twenty-three waited for something the tree says; seven had only the picture to tell. Every picture was looked at, and shows what its step was for.

| | Alone | Recorded |
| --- | ---: | ---: |
| Thirty steps, evidence included | 23.6 s | 21.8 s |
| A step, median (longest) | 0.7 s (1.3 s) | 0.6 s (1.2 s) |
| Bardo's start, until it answers | 2.3 s | 1.5 s |

About half of a step is waiting for the picture to hold still; a picture and a tree cost 60 ms. The recording is 2.7 MB.

Two mistakes of the first version are worth keeping in mind for the runner (#532), because both **passed**:

- *Wait for the picture to hold still* is not *wait for the result*. Bardo was opening a video, the list held still for 100 ms, and the evidence showed the wrong screen. A step now names what it waits for, and the picture is taken after that.
- *The field still has the new name* is not *it was saved*. **Save changes** had opened a question, *Places where it is used*, and nothing was saved. Only the picture gave it away.

The pictures of two runs are not the same to the byte: a tooltip, the caret and what is under the pointer differ. Evidence is for eyes, not for a comparison of files.

## Screen and scale

- The runner starts at 1024 × 768 and goes up to **1920 × 1080**; 2560 × 1440 and more are refused. Bardo fits at 1880 × 1000, so the checks that ask for 1260 or 1700 px run as journeys.
- **The scale changes without signing out**, with Bardo open, by the call Windows Settings itself uses (`DisplayConfigSetDeviceInfo`, a type Microsoft does not document): 100%, 125%, 150% and 175% at 1920 × 1080. The window follows at once, draws sharp, and clicks land at each of them, by the tree and by place, and again back at 100%. At 175% keep the window to 600 px high: one of 700 does not fit the screen, and the tree still gives the place of what lies past its edge.
- **200% is not offered** at 1920 × 1080. It stays with a person, as do two monitors of different scales.

## Keyboard

The ABNT2 layout (`00010416`) loads with `LoadKeyboardLayout` and is given to Bardo's window with `WM_INPUTLANGCHANGEREQUEST`. Typed by scan code, all ten cases came out right: `ação`, `Ç`, `é`, `à`, `ê`, `ü`, `~`, `/?` (the key only ABNT2 has), `'"` and `²£` (AltGr).

## Recording

| 10 s at 1000 × 700, 8 frames a second | Frames | File | Bardo's processor |
| --- | ---: | ---: | ---: |
| Nothing recording | | | 1.97 cores |
| The bundled ffmpeg's `gdigrab` | 80 | 996 KB | 1.95 cores |
| Frames grabbed by the probe, piped to ffmpeg | 80 | 897 KB | 1.95 cores |

**Use `gdigrab`**: it is in the build Bardo ships, needs no code and slows nothing. It shows the pointer, which the screenshots do not. Its area must lie inside the screen, or it ends at once. A GIF of three seconds at 800 px takes 0.5 s and 334 KB.

## What this changes in the plan

1. **#529 is needed**, with the table above as its list. The test that walks each place's tree and fails on a control with no name belongs to it; a second one should fail on a control that is not in the tree.
2. **The QA build's report of element bounds is a fallback, not the way in**: with the six missing kinds fixed, little is left for it but the timeline and the pictures.
3. **Journeys are cheap.** At under 1 s a step, with 2 minutes to install and seed, a shard of an hour holds about 3,000 steps. The spec's 1,250 checks at six actions each are about 7,500 steps, two hours in one theme and eight in all four: ten shards side by side, if the journeys' own waits (a render, a job) stay short.
4. **M05 shrinks** (`e2e/qa/manual.toml`, once its journeys are written) to 200%, two monitors and one look at sharpness; the rest are journeys.
