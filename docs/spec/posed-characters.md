# Posed characters spec

- Status: Proposed. Defaults chosen on 2026-12-24; each slice may revisit its own details before it starts, and writes what it settles back here.
- Date: 2026-12-24
- Tracking issue: #482, part of #468; study: `docs/studies/2026-12-video-styles-and-optional-ai.md`, section *F. Posed characters*
- Spike: #481, `docs/spikes/pose-sheets.md`; every number here that names no other source comes from it
- Decision record: ADR-0072 (`docs/adr/0072-a-recurring-character-is-drawn-once-as-a-pose-sheet-and-shown-by-bardo-pose-by-pose.md`)
- Amends: the composed scenes spec (`docs/spec/composed-scenes.md`) and ADR-0057, with the design `character`, format 2 and pictures inside a design
- Builds on: the World and its reference pictures (ADR-0047, `docs/spec/projects.md`), no scene without its portraits (ADR-0035), word timings (ADR-0020), visual styles (ADR-0032) and learned looks (ADR-0052), paid calls sent once (ADR-0030), a provider per kind of AI work (ADR-0061), the cut-out on the computer (ADR-0070), project packages (ADR-0048), run ahead (ADR-0058)

## Goal

A channel with a face keeps its viewers, and a drawn face is the hardest thing for Bardo to keep: every scene that shows a character is a new paid picture that may drift, and its clip is a second, larger payment. A **posed character** is drawn once, as a small set of poses with a few mouth shapes. From then on Bardo shows it on the computer, pose by pose, its mouth moving with the narration, in as many scenes and videos as the user likes, for free and always with the same face.

It is one more design of composed scenes, `character`. It shares their composition, cues, graphics, clip and renderer, and everything the composed scenes spec says of a composed scene holds for it unless this spec says otherwise.

## Principles

- **Paid once, in steps the user sees.** The first pose is drawn alone and looked at before anything is drawn from it; the other poses before any mouth. Each step shows its estimate and waits for a click.
- **Free from then on.** A scene that shows a posed character needs no key, no budget and no consent.
- **What was drawn does not change by itself.** A new visual style, a new description or a newer pose never spends money and never replaces a picture the user kept.
- **The mouth is Bardo's.** It is moved from the narration on the computer. No model animates the character, and no frame of the scene reaches one.
- **An original character, always.** A character of the World is never a real person, and no photo is taken in here.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands.

| Term | Meaning |
| --- | --- |
| **Pose sheet** | A World character's poses, with their mouths, in one look: pictures with a see-through ground, kept in the World and shown by composed scenes. One per character and look. Not the *three-view sheet* of a cast person (#680), which is a reference for clip models, nor a *product sheet*. On screen: *Pose sheet* / *Folha de poses*. |
| **Pose** | One picture of the sheet: the character from the knees up, in one gesture, mouth closed. It has a **key** that a composition names: one of Bardo's (`rest`, `explain`, `point`, `think`, `surprise`, `doubt`) or `own-1`, `own-2`… for one the user described. A key is never used again for another pose of the same sheet. |
| **First pose** | The pose at rest. Every other picture of the sheet is drawn from it. |
| **Mouth** (of a pose) | The pose with its mouth in another shape: *a little open*, *wide open* or *rounded*. The closed one is the pose itself. Bardo shows only the **mouth patch**. |
| **Mouth patch** | The rectangle of a mouth picture that holds the mouth, laid over the pose with a soft edge. |
| **Speaking pose** | A pose with at least one kept mouth. Any other is a **silent beat**: it shows with its mouth closed whatever the narration says. |
| **Mouth track** | Which mouth shape shows at each twelfth of a second of a scene, worked out by Bardo from the word timings and the loudness of the narration. |
| **Posed character** | A character as the design `character` shows it. The design's name on screen: *Character* / *Personagem*. |

## The sheet

### Where it is kept

- **In the World**, as part of a character, beside its reference pictures: a project's or the global library's. It is not a persona's look. A persona's look is what performed takes read, may be a photo of the user and is one per persona; a posed character is drawn, belongs to the stories, and may or may not be the one who narrates.
- **One sheet per character and look** (a catalog style, a channel's notes, a learned look), as reference pictures are. Files sit in the owner's `World` folder.
- **Kept as it was asked for.** A picture *waits*, is *kept*, was *refused* or was *lost* (its answer never came, or held no figure), each with its job. A new one takes the place of what waits, was refused or was lost in the same place of the sheet, never of what is kept. Tables `pose_sheet`, `pose_sheet_own` and `pose_sheet_picture`, each naming its character, so a linked copy gets the kept pictures as it gets reference pictures.
- **Provenance per picture**: provider, model, prompt, when, the job, whether it is a first pose, a pose or a mouth, and the picture it was drawn from.

### How it is drawn

Three steps, each a click with its estimate, each reviewed before the next. All are one job kind, *Pose sheet*, one at a time per character, paid under the character's project (none for a global one) with the cost purpose *Pose sheet*, and held to the caps and budgets a World picture is.

| Step | Pictures | Drawn from | About, on Nano Banana 3 at 1K |
| --- | --- | --- | --- |
| 1. First pose | 1 | the look's text, the character's appearance, the framing; and the character's kept portrait in that look, when there is one, as a reference for the face | US$ 0.04 |
| 2. Poses | 3: explaining, pointing, thinking | the first pose as reference, with the pose's text | US$ 0.13 |
| 3. Mouths | 6: a little open and wide open, on the first three poses | an edit of that pose | US$ 0.25 |

The user may tick poses and mouths off before steps 2 and 3, and the estimate follows. The whole is the spike's starting sheet, about US$ 0.43 at the list prices of 2026-12-22.

- **Why the first pose alone.** Every other picture copies its face. A tenth of the cost decides whether the rest is worth drawing.
- **Kept before used.** Every picture waits for review; the user keeps it, discards it or draws it again. Step 2 needs a kept first pose, and a mouth needs its pose kept. A scene may use any kept pose at once, so a sheet of one pose already works, silently.
- **The portrait as a reference** keeps the posed character and the same character in drawn scenes alike. The spike did not try it, so the capture run of the QA pass draws one first pose with it and one without. If the portrait spoils the framing or the ground, the step goes back to the description alone; the user sees the picture before anything is drawn from it either way.
- **What a look says of the ground is left out.** Several styles, and most channels' notes, name a background. A pose's prompt takes the look's text, the description and the gesture without the words that name what is behind the figure, and the seven styles whose text is built around a ground or a page have a text of their own for a figure alone.
- **The framing** is fixed and Bardo's: alone, from the knees up, facing the viewer, centered, the head near the top, nothing held that the description does not name, no ground, no shadow, no text, 3:4 at 1K (864 × 1,152). Poses then come back in the same place, within 3 pixels of 1,152 in the spike.
- **Measured, not trusted.** Bardo compares each new pose with the first: where the head's top is, its width, and where the figure ends at the bottom. A small shift is corrected when the pose is shown; a pose past 2% of the picture's height or width is marked *Not the same size as the first pose* in the review. An edit whose changed region is not one patch in the head's part of the picture, the eyes above it aside, is marked *Look closely at the mouth*. Marks lock nothing.
- **A refusal.** The provider's filter refused 3 harmless requests in 95, and took each on the next try. An HTTP 400 that names prohibited content and counts no tokens started nothing, so Bardo sends that request once more by itself, an exception to ADR-0030 for this job alone. Refused again, the picture reads *Refused* with the reason and *Try again*, and the job goes on with the others. An answer with no picture that did count tokens is recorded as spent and never sent again by itself; so is one whose picture will not read or is empty. Those read as lost.
- **A lost answer** (ADR-0030) leaves the picture as *May have been drawn and charged*, with *Draw again* and its estimate, and the job goes on. When Bardo closed during a call, the job ends as any paid job cut short does. In both cases what was already drawn is kept, and starting the step again draws only the pictures that are not there, after saying so.
- **The queue's own Retry** asks for what its job still lacks: it leaves out what another job of the sheet drew since, asks the budget again, and is refused once the pose it would draw from is no longer the one kept. A pose that a job at work draws from can be neither replaced nor removed until the job ends.
- **A photorealistic look** is allowed, with a line before the first step: a real-looking face with a patched mouth was not tried and may look wrong.
- **Run ahead never draws one.** Nor does a scene images job: a sheet is only drawn from its own buttons.

### Adding and drawing again

- **More poses**: *surprised* and *doubtful* from Bardo's list, or the user's own, by a name (at most 40 characters) and a description of the gesture (at most 300, held to the name floor as a render line is). At most 12 poses a sheet. Always drawn from the first pose, never from another, so that nothing drifts step by step.
- **More mouths**: the rounded one on any speaking pose; all three on any other pose. Beside a pose whose head turns away (Bardo's *thinking* and *doubtful*, and every one of the user's own) the button says that a mouth was only tried on faces turned to the viewer.
- **A pose drawn again** waits beside the one kept. Keeping it drops the old pose's mouths, since a mouth is a patch of that exact picture: the confirmation says so, with what drawing them again costs. Until then the old pose and its mouths stay in use.
- **A new first pose** leaves the other poses in place, marked *Drawn from an older first pose*, with *Draw them again* and its estimate.
- **A new description** of the character drops its reference pictures, as today, but not its sheet, which cost about eight times as much: the sheet stays in use, marked *Drawn from an older description*. The confirmation says that too.
- **Removing** a pose, a mouth, a sheet, the character, or a place whose picture is a backdrop is refused while a composed scene of a video that is not archived shows it, naming the videos. Scenes that show a linked copy of it, in other projects, count. What only archived videos show may be removed: it leaves the World and its files stay for them (*When pictures change*).

### On the World screen

As built (#824), below a saved character's reference pictures. One look at a time, the looks with a sheet first in the list, each with how many pictures it holds.

- **The poses in a row**, each with its state (*To review*, *In use*, *Refused*, *No answer*, *Drawing…*, *Not drawn*); the picked one large below, with its marks and what can be done with it. A kept pose shows its mouths laid over it as a scene will, one at a time or *speaking*: two short made-up phrases at the twelfth of a second of a mouth track, with no sound. A new picture stands beside the one in use.
- **Keep all** takes the waiting pictures that carry no mark and take nothing's place. Everything else is kept one by one.
- **The steps below** open as the one before is kept: ticks for what can be drawn, one button, one price. A step stopped halfway needs no button of its own, since asking for it again draws what is missing.
- **What came of a click** shows where the click was, since the section is taller than most windows: the question, the work under way with its *Cancel*, how it went. When that is out of sight, the form scrolls to it once.
- **No mouth is kept unseen**: a pose opens on the first mouth that waits, and a mouth's name in its row shows it.
- **What a pose's mouths cost** is said twice: before a pose with mouths is drawn again, and before the new picture is kept.
- **Removing what a scene shows** is refused beside the button, with the videos named (*Removing*, above).
- An item file leaves the sheet out, and the confirmation of the save says so.

### When the visual style changes

Nothing happens to a sheet: it belongs to its look. A composed scene names the sheet it shows, so its character stays as it was, and the scene's form says *Drawn in another style*, offering the character's sheet in the video's style when there is one and the way to draw one when there is not. Changing sheets matches the poses by key; one the new sheet does not have shows the pose at rest, and the form marks it.

### Which model draws

- **A sheet has one picture model**, chosen when its first pose is drawn and used for all its later pictures: another model would draw another face. If its provider retires it, the replacement that Bardo reads for other choices does not apply here: the sheet stays in use as it is, adding or drawing again is refused with the reason, and the way on is a new first pose with a current model.
- **Only models that answer with a see-through ground are offered**: Nano Banana 3, where every sheet starts, and since #828 OpenAI's GPT Image 2.6 Sunburst and Flare at standard quality. A user whose pictures are drawn by a model that is not among them is told so, with the price, and keeps that choice for everything else. Without the key of the model in force the section says what is needed.
- **The user picks the model at the first step**, while no first pose is kept or when the sheet's model is no longer offered. The choice stands on the model that drew the picture waiting, else on Nano Banana 3. The kept first pose settles it: after that, a model picked elsewhere counts for nothing. A first pose waiting is not kept while another is being drawn on another model, and a failed job on another model than the sheet's does not run again.
- **A first pose waiting says what drew it**, and when another model is picked, that keeping it settles the sheet on the one that drew it.
- **A model nobody has compared says so where it is picked**, and beside *Drawn with* from then on (#828). The catalog holds for each model what is known of it at this (`Figures`: *compared* or *not compared*, or nothing for one that is not offered). Nano Banana 3 was compared in the spike; the two of OpenAI were not, and the comparison is part of the capture run (Q828.04). Its outcome is one value in the catalog: *compared*, or nothing, which takes the model out and leaves its sheets in use as a retired model's.
- **No cut-out.** #828 was first planned with a plain ground that the cut-out of ADR-0070 removes, for models that draw no other. OpenAI's pages (read on 2027-01-01) name both of its models for `background: transparent`, so nothing is cut and nothing downloaded. Nano Banana Pro, which has no see-through ground and costs four times as much as Nano Banana 3 on the same key, is not offered.

### The request

- Nano Banana 3 gives a see-through ground only on Google's Interactions API (`POST /v1beta/interactions`, `Api-Revision: 2026-05-20`), with `response_format` of type `image`, `background` `transparent`, `mime_type` `image/png`, the aspect ratio and size `1K`. Read again on 2026-12-24. Pictures drawn for anything else stay on `generateContent`.
- **`store` is always `false`.** The API otherwise keeps each request for 55 days on a paid project, and Bardo needs nothing it keeps.
- OpenAI's models take the same prompt on the Images API: `images/generations` for a first pose with no portrait, `images/edits` with the picture as JSON for everything else, always with `background: transparent`, `output_format: png`, `size: 864x1152` and quality `medium`. An edit carries `store: false`, since OpenAI otherwise keeps it for 30 days; a generation has no such field. A picture OpenAI's moderation refuses is not sent again: its pages say that only another request can pass.
- The first estimate of OpenAI's models counts 1,700 tokens in and 1,070 of picture, about US$ 0.05. The second is OpenAI's own figure for that size and quality; what a picture sent to it counts is not on its pages, so the first is a guess until the capture run. No estimate of a pose counts less in than that guess: a first pose with no portrait sends only words, and would make the next ones look cheaper than they are.
- The prompt names no background: Google's page says that a mention of a plain or checkered one leaves fringes. Pixels with alpha under 16 count as empty when Bardo measures. A picture that comes back with a ground all the same is kept for review as it is: the user sees it, and draws it again or not.
- The first estimate, before Bardo has seen a picture of its own, counts 1,300 tokens in, 1,100 of thinking and 1,120 of picture. It needs the tokens of a 1K picture (1,120 at the list price, against 1,680 at 2K), its thinking (0.6 to 2.9 thousand tokens in the spike) and the reference pictures.

### The mouth patch

The mouth is asked for as an edit: *this exact picture again, except for the mouth*. The edit redraws everything a little, so Bardo finds the region that changed most, keeps its rectangle and lays only that over the pose with an 8-pixel soft edge, as `spikes/pose-probe/src/mouth.rs` does. It found the mouth in 23 of 23 edits. The picture is kept whole, with the rectangle beside it, so a better way to find the mouth never needs a new payment.

As built (`crates/media/src/pose.rs`): the largest difference of any color channel, weighed by alpha, blurred over a square of 25 pixels a side. The mouth is what stays above a quarter of the peak around it, with 10 pixels of room. *Look closely at the mouth* when the peak is under 6 of 255 (nothing changed, so there is no patch), when another place reached half the peak (except the eyes, in the head above the patch: the model drew them again in 16 of the spike's 23 edits, every one with its mouth found, and the patch leaves them out), or when the patch is wider or taller than the head, off its columns or under the figure's upper half (everything changed, or something else did). The numbers follow the picture's height.

Google's page offers two things that could replace this step, and neither is used: an edit limited by a mask needs to know where the mouth is before it is drawn, which is what the difference finds out for free, and an object's segmentation adds nothing to a picture that is see-through already. The patch works with any model.

## The design `character`

### In the composition (format 2)

```json
{
  "format": 2,
  "design": "character",
  "sheet": "5a1c0c0e-7b2f-4a55-9a5e-0f6d2f0a7c11",
  "poses": [
    { "pose": "rest" },
    { "pose": "explain", "cue": { "at": 5, "word": "three" } },
    { "pose": "point", "cue": { "at": 14, "word": "first" } }
  ],
  "stand": "left",
  "title": "Why the signal fades",
  "lines": [
    { "text": "Distance", "cue": { "at": 14, "word": "first" } },
    { "text": "24.9 billion km", "entry": "0b8f6a52-3c1e-4d7a-9f20-5e6b1c2d3a41", "cue": { "at": 19, "word": "second" } }
  ]
}
```

| Field | Type | Rule |
| --- | --- | --- |
| `sheet` | string | The pose sheet's id, required. |
| `poses` | 1 to 6 items | `pose`: a pose's key; `cue`: none on the first item, which shows from the scene's start, and required on the others. |
| `speaks` | boolean, default true | False when the narrator is not this character: the mouth stays closed. |
| `stand` | `left` (default), `right` | The side the character stands on when the scene has a text. With no title, line or footnote it stands in the middle. |
| `flip` | boolean, default false | The character mirrored, in the whole scene. |
| `backdrop` | string, optional | The id of a World place's reference picture. Absent: the graphics' ground. |
| `title`, `title_cue`, `footnote` | | As every design. |
| `lines` | 0 to 3 items | `text` (at most 48), `entry`, `cue`: as a line of `ranked_list`. |

- **Format 2 is for this design alone.** Bardo writes the other six designs as format 1 still, so an older Bardo keeps reading them, and refuses `character` in format 1.
- **A composition names a sheet and a pose's key, never a file.** That the sheet or the key exists is checked when the scene is drawn, not when the composition is read, so a package or a backup never refuses one.
- **Values**: a line holding a digit, as in `ranked_list`. The value check and the entries work as there.
- **Two tracks of cues.** The title and the lines are one order, the poses another; cues never go back within a track. The first pose shown has no cue: when the first of a list is left out, the next one takes its place and loses its cue. A pose's cue that no longer holds leaves the pose before it on screen, and the form says *Pick the word again*.

### On screen

- **The figure** stands on the bottom edge of the frame, where its drawn edge at the knees is hidden, behind the captions. This is the one thing beside the backdrop that a design draws outside the composed room; the renderer still clips every text to the room.
- **Where things go**, in pixels at a short side of 1,080. In a drawn pose the mouth is between a fifth and a third of the way down:

  | Frame | Figure's height | Lowest mouth, and where the captions start | Texts |
  | --- | --- | --- | --- |
  | 9:16 (1080 × 1920) | 1,280 | 1,067; 1,190 | the room's width, from its top to the figure's head |
  | 4:5 (1080 × 1350) | 920 | 737; 783 | the same |
  | 16:9 (1920 × 1080) | 970 | 433; 670 | the half of the room the figure leaves free |
  | 1:1 (1080 × 1080) | 820 | 533; 583 | a column of 500 on the free side; an arm may pass behind it |

  In a wide frame (16:9, 1:1) the figure's middle is a quarter of the way in from its side, and a part of the picture past the edge is cut. The footnote is the last of the texts here, under the lines, since the bottom of the room is the figure's. The longest text of every field must fit at its floor in all four shapes, as in every design; in the 1:1 column a title may take three lines.

  As built (`crates/media/src/composed/figure.rs` and `design.rs`), each text at its size, its floor and its lines; the texts beside a figure shrink together, as one stack centred up and down in its area:

  | Text | 9:16, 4:5, 16:9 | 1:1 |
  | --- | --- | --- |
  | Title | 76, floor 30, 2 lines | 76, floor 24, 3 lines |
  | Line | 44, floor 16, 2 lines | the same |
  | Footnote | 26, floor 14, 2 lines | 26, floor 14, 3 lines |

  In 9:16 and 4:5 the figure is in the middle whatever `stand` says, and the texts end 24 above its head. The figure is let 2% of its height under the frame's edge, so that a pose set right by a few pixels never shows where its drawing ends.
- **Panels.** Over a backdrop picture, and always in 1:1, the texts lie on panels of the ground's colour, one behind each text, which comes in with it.
- **The backdrop** is a place's picture, covering the frame, cropped at its centre. It is free: the picture exists.
- **A pose replaces another at once**, with no dissolve, which would show two figures. Each stays at least 0.5 s: one whose word comes sooner waits, and one with less than 0.5 s left before the scene's end is not shown.
- **Flipping** is the user's, in the form, never the planner's: free, but it mirrors whatever is on one side (a strap, a parting, a letter on a shirt), and the form says so. It holds for the whole scene, so nothing jumps from side to side.
- **One size for the sheet.** A figure is scaled by its first pose's measures, and the others are set right against it. The scaling is a fixed polynomial over the pixels weighed by their alpha, so that a frame is the same on Linux and Windows.
- **What it does not do**: blink, breathe or walk. A still figure with a moving mouth is what the spike judged.

### The mouth track

- Steps of a twelfth of a second. In a word the mouth opens once per group of vowels, into the shape that vowel asks for (`a` wide, `o` and `u` rounded, the others a little open), half closing before the next; between words it closes. Loudness tempers it: a quiet stretch closes the mouth, and the wide shape is kept for the loud syllables. `spikes/pose-probe/src/talk.rs` has the thresholds and the letters of English and Portuguese. The other content languages add `ä` and `à` (wide), `ö`, `ü`, `ù`, `û` and `œ` (rounded), and `è`, `ë`, `ï`, `î`, `æ` (a little open).
- It reads the narration's word timings themselves, each word as written with its start and its end; the scene words that cues use are folded and hold only the start.
- A shape the pose lacks shows the nearest it has: rounded and wide become a little open, and a little open becomes closed.
- **Loudness alone** when the narration has no word timings.
- The loudness is read from the narration's file, on the computer, against the loud end (the 95th percentile) of the whole file: a quiet scene measured by itself would read as a loud one.
- The mouth moves whenever the scene's words are spoken, whatever voice speaks them. Bardo does not tell voices apart: `speaks` is the user's.

### In the cut and the render

- **The fingerprint** of the clip gains, for this design only, the pictures shown (poses, mouths, backdrop) and, when a mouth moves, the narration's file and its word times in the scene. Fingerprints of the other designs do not change, so no clip made before goes stale.
- **A frame is drawn again only when something moved.** The clip can no longer count on being still once its texts settled; steps of the mouth repeat the frame between them. This holds for every design: a frame whose list of things to draw is the one before's is not drawn twice. Ten scenes of five seconds took 22 s to draw and encode on the Windows CI machine, and 11 s on Linux with four cores.
- **The pacing check** counts a change of pose as a change of picture, and a moving mouth as none.
- **Out of step.** The editor can move the clip or the narration apart from each other. When the cut plays the clip's words at another time than the narration does, the inspector and the render review say *The mouth does not follow the voice here*. It locks nothing. A clip whose scene waits for a missing picture is left out of the render review's count: it shows nothing. The scene and the inspector say *No video model animates it* for a character, since its mouth and poses do move.
- **The synthetic-content disclosure** turns on for a cut that shows a character of a photorealistic sheet, beside the rule for a realistic performed clip (`needs_disclosure`), whatever the dossier. A sheet in a channel's notes or a learned look counts as photorealistic, as Bardo cannot tell (`photographic_look`). The user can turn it off, as today.
- **In the export for ads** the scene is laid out again per shape, as other designs.

### When pictures change

- **Who shows a picture is a record of its own.** Scenes, renders and videos that went out each keep links, with foreign keys, to the pictures they show: poses, mouths and backdrops. An id inside a composition's text is invisible to the database, and everything below, removals and packages rest on these links.
- **Videos not out yet** follow: keeping a new pose or mouth composes their scenes again, for free, after saying how many, by the rule graphics follow (#504). Scenes that show a linked copy follow too, once its files arrived.
- **Videos that went out keep what they showed.** A render records the pictures its scenes were drawn with, and when its file goes out the video keeps them, apart from the graphics it pins: per sheet and pose or mouth. Each time the video goes out again, what it does not hold yet is added and nothing held is replaced; a scene that shows a pose the video does not hold reads the sheet's current one. *Follow the channel's again* drops the kept pictures with the graphics, and its count takes in scenes whose pictures differ.
- **A picture in use is never erased.** One that was replaced, discarded, dropped by a new description or removed with its owner is **retired**: it leaves the World, but its record and file stay while a scene, a render or a video that went out is linked to it, and go with the last link. This changes four paths of the World that erase a place's picture today: keeping another one, discarding it, a new description and deleting the place. A scene keeps the backdrop it named, and its form says when the place has a newer picture. An archived video brought back composes as before.
- **How it is kept** (#825, migration 0172). `shown_picture` holds a copy of what a World's picture is drawn from (its file, measures and patch) and outlives the World's own row, so that a retired picture is still drawn; three tables link it to scenes, renders and videos. A scene shows, for each place of its sheet, the picture its video holds; else the one the sheet has now; else the newest record of that place; and a pose found nowhere shows the first one. A video holds, with each pose, whether it had mouths when it went out, so a mouth drawn later does not open in it.
- **Where the files stay.** A retired picture's file stays in the folder it is in; live ones go along when the character is made global. The last link gone, the file goes too, at once or when Bardo next opens; never while a render is at work, since its links are written at its end, and never while its folder cannot be reached.
- **What counts as use.** Removing a pose, a mouth or a sheet counts the scenes of its linked copies, which would lose it too. Deleting the original counts its own scenes only: a linked copy keeps its pictures and becomes a character of its own. A composition kept by a scene that was turned to another kind keeps its pictures for when it is turned back, and refuses no removal.
- **A scene whose sheet or picture cannot be read** (a file lost, a folder not found) keeps the clip it has. It says what is missing and, when it needs a new clip, holds the render until the file is back, the user picks another or turns the scene to another kind.

## By hand

*Character* joins the designs of the composed scene's form. The form offers the characters of the video's project and of the global library that have a kept pose, first those in *Who appears*; then the sheet when there is more than one; the poses, each a small picture placed on a word of the narration; the side it stands on, *Face the other way*, *Mouth follows the voice*, the backdrop among the places' kept pictures, the title and the lines. With no character ready, it says how to draw one and opens the World there. The preview is a frame; *Play* plays the clip.

In an ad it is offered by hand like the other designs, with the same line about claims.

As built (#826; `crates/app/src/composed_form.rs`, `character_scenes.rs`, `crates/ui/src/projects/character_form.rs`):

- **Turning to the design** picks the first character offered, in the video's look when it has a sheet there, so the preview shows at once. The lines another design needed and nobody wrote are dropped.
- **Two tracks.** The poses' words go by each other alone and the texts' by theirs, so neither narrows what the other may be placed on. A pose just added asks for its word and does not save without one; the preview shows the others meanwhile.
- **A pose with no time left** (under half a second) is said on its row, from the preview's own reading.
- **Changing sheets** keeps Bardo's poses by key. The user's own are matched by name, as each sheet numbers its own; one with no match becomes the pose at rest.
- **What left the World.** A character, sheet or backdrop the scene still shows is said to have left, and the scene keeps its pictures. An archived item is offered only in a video that shows it already.
- **A backdrop its place replaced.** The look of a picture that left is not kept, so the form offers the last picture the place got (*This place has another picture now*).
- **The way to the World** opens the character on the video's look with its pose sheet in view, in the project's World or in the Global library's. What the World's form holds unsaved of another item is saved first, or stays with what is wrong. The own notes of a loose video, a look the World does not list, are listed for that character.
- **The count before keeping** (*Keeping it composes n scenes again, for free*) compares each scene's fingerprint with and without the new picture, so it counts exactly those that change; scenes of linked copies are in it, videos that went out are not. Nothing is said at zero.
- **Out of step** is a word of the narration heard more than a twelfth of a second, a step of the mouth, from where the clip was drawn for it. A word cut by the clip's own edge does not count, nor does a scene whose poses have no mouth.
- **The claims line** shows for this design in an ad whether or not a text holds a number: a character's words can be a claim.

## Proposed by the planner

- **When.** *Propose composed scenes* is on, the video is no ad, and at least one character in *Who appears* has a kept pose sheet in the video's look with two poses or more. Otherwise the plan's request is byte for byte what it is without this feature. There is no new setting: picking the character is the choice.
- **What it is told.** After the entries, the characters by number: name, the poses by key with what each shows, and which of them speak. The rules: use it for an opening, a turn, a question to the viewer or an aside; never where a drawn scene must show an action or a place; change pose where the sense changes, at most once every two seconds; the limits of composed scenes (never two in a row, at most one scene in three) count it too.
- **What it answers.** The character's number, the poses with their `cue_words`, a title and up to three lines. No sheet id, no flip, no backdrop.
- **What Bardo decides.** The sheet from the number; `stand` stays `left`; the backdrop is the kept picture, in the video's look, of the World place the scene happens in, when it has one. A pose the sheet lacks, or a number that is not in the narration or an entry, makes a drawn scene, as for every design. A first pose's `cue_words` are ignored, since it shows from the start. A later pose whose words are not found is left out.
- **Size**: inside the 350 tokens a composed scene is given today (six poses and three lines are about 300); the characters' lines count as input.

As built (#827; `crates/app/src/composed_plan/characters.rs`, `crates/domain/src/composition/planned.rs`):

- **Ready** means that the sheet in the video's look has two poses in use, the first among them, whose files can be read: a scene is never proposed that would wait for a picture at once. At most three characters, as *Who appears* holds.
- **The request.** The rules of composed scenes stay as they were, byte for byte, and the entries after them; the character's rules and the `<characters>` list come last, before the custom scenes' rules. A pose of Bardo's is told by what it shows, in a few words, not by the text it is drawn from, which says *mouth closed*; the user's own by its name and gesture, as data. Each is marked *speaks* or *silent*. The rules hold the character to its own notes in the fixed cast: one that never speaks is not shown this way.
- **The schema** gains the design only when a character is listed, its poses an enum of the listed keys, so most answers cannot name a pose no sheet has. A character's own list is still held by the reader, as the enum joins them.
- **The answer** is read against the sheet and its poses as they are by then: the job keeps each character's id and sheet, in the request's order. An answer that writes what Bardo or the user decides (`sheet`, `speaks`, `stand`, `flip`, `backdrop`) is refused. A pose the sheet lacks refuses the scene even when its words are not said.
- **The backdrop** is only that of a place picked in *Who appears*, since only those of a plan's places are the World's.
- **Privacy.** The poses' texts go to the provider that plans, which policy version 45 says.

## In a version, a package and a backup

| With | The composition | The sheet |
| --- | --- | --- |
| A version in another language | copied; its texts read *Text in the source language* and its cues move as any (#472); two poses that land on one word keep the later one, and a pose with no word left to land on is dropped | the same: a version stays in the profile |
| A project package | with its scene, ids renamed | the project's own, and through the links every other sheet, place's picture and retired picture that a scene, a render or a video that went out shows, with the global character or place it belongs to |
| A move of a channel to another project (ADR-0047) | with its scene | the move is refused while a scene shows a character or a place of the project left behind, naming them, as it is for a narrator; making them global, or turning those scenes, lets it go on |
| A backup | yes | as the World's pictures |
| A duplicate of the character, or a linked copy | | copied with its kept pictures; a linked copy follows its original and cannot draw, so every table of the sheet names the character it belongs to |
| An item file (`.bardo-item`) | | left out: about 10 MB of pictures; the export says so (its text comes with the screen, #824) |

The mouth needs nothing to travel: a version's own narration moves it, in its own language.

## Privacy

Drawing a sheet sends the picture model the character's appearance, the look's text, the poses' descriptions, its portrait and its own pictures as references, and nothing of any video. Showing it sends nothing. The first slice adds this to the privacy policy, with Google keeping no copy of the request (`store: false`); #828 adds OpenAI, which keeps none of an edit. Planning scenes with a character ready sends its name and what each pose shows to the provider that writes the plan (#827).

## Testing

- **Domain**: format 2 and its refusals; the six designs written as format 1, byte for byte as before; two tracks of cues; the shortest pose; the mouth track over recorded word timings in each content language, with every missing shape; fingerprints of the other designs unchanged; what a kept, replaced or older picture leaves of a sheet; the planner's answers and every fallback.
- **Media**: the patch found on small drawn pictures, with one that changes nothing and one that changes everything; a shifted pose set right; golden frames from a sheet drawn by the test itself, in both shapes, equal on Linux and Windows; the mouth above the caption band in every shape and place.
- **AI**: the recorded request with `store: false` and no background words; an answer with thoughts, a refusal, a refusal twice, a lost answer; tokens counted.
- **App**: no step starts without the one before; a job stopped at any picture pays for none twice; removals refused, through a linked copy too; a video that went out untouched by a new pose, also when it was pinned before it had a character; an old render sent out after a pose was replaced; package and backup with a global character; an ad's and a plain plan's requests unchanged.
- **Windows** (checks under `posed-characters` in `e2e/qa/checks.toml`): ten character scenes composed and timed; a render with sound judged for the mouth.
- **Real key**, in the capture run and inside its budget for this line (`docs/spec/ai-qa.md`): one sheet of ten pictures from a character with a portrait, judged for the same face; a planned video in each language. The models of OpenAI (#828) draw the spike's five characters in a step of their own, `pose-models`, judged beside what Nano Banana 3 drew.

## Not in this feature

- Two characters in one scene, or a dialogue; a character over a drawn scene, a clip or a custom scene.
- Lip-sync on drawn scenes or clips; a mouth driven by phonemes; blinking, breathing, walking, or a character that a video model animates.
- A sheet from a photo, from a persona's look or from the user's own files.
- The whole sheet in one request, a strip of mouths in one request, an edit by mask.
- A different sheet for each outfit: that is another character of the World.

## Acceptance

- A scene with a posed character is composed with no key, no budget and no cost record, and no frame of it reaches a model.
- No picture of a sheet is paid for without its estimate shown and a click; no mouth before its pose was kept; no path pays twice for a picture.
- Changing the visual style, the description or a pose spends nothing by itself and changes no video that went out.
- With no character ready, a plan's request is byte for byte as before; so is an ad's, always.
- Clips of the other six designs do not go stale, and their compositions still open in the Bardo before this one.
- With word timings, the mouth opens and closes within one step (a twelfth of a second) of its word, save where the voice is under the quiet threshold.
- The mouth is above the captions, and every text inside the composed room, in every shape.
- Guide pages and tours in the same PR as each screen change; every interface style, all ten themes and the narrow shell (640 × 600); pt-BR and en-US; new terms in `docs/CONTEXT.md`; both changelogs.

## Slices

One fresh thread each, each a sub-issue of #482. Slices 2 and 3 may run side by side; the one that merges second takes in the other's removals (slice 2 has the buttons, slice 3 the refusal).

1. **#823 The pose sheet: its records and how it is drawn** (after this spec; no screen): the sheet, poses, mouths and their states in `domain`; storage; the request with a see-through ground; the measures and the mouth patch; the job with its three steps, estimates and costs; adding and drawing again; a retired model; duplicates, linked copies, and the project's own sheets in a package and a backup; removal of sheets, which nothing shows yet; the privacy policy.
2. **#824 The pose sheet on the World screen** (after 1): the section on a character, look by look; the three steps with their estimates and reviews, the mouth shown moving; own poses, drawing again, every mark and refusal; Costs and Jobs; guide (World), tour, Ask Bardo's catalog. Visual review.
3. **#825 The `character` design drawn into clips** (after 1; no screen): format 2 and its tracks; the layouts, pictures in the display list, the mouth track and loudness; the fingerprint; the links to the pictures shown, and on them the removals refused, retired pictures, what a video that went out keeps, the scenes composed again when a pose is kept, the move refused and what a package carries; the pacing check, the disclosure and the export for ads; versions. Compositions are made in tests.
4. **#826 Posed characters by hand** (after 2 and 3): the design in the composed scene's form, the backdrop, *Drawn in another style*, what is missing; *The mouth does not follow the voice here* in the editor and the render review; the count of scenes shown before a new pose is kept; guide (Scenes, Edit) and the Scenes tour. Visual review.
5. **#827 Posed characters proposed by the planner** (after 4): the characters' lines, the schema, reading the answer, the place as backdrop, recorded fixtures with the ad's and the plain request unchanged; guide.
6. **#828 Pose sheets on the other picture models** (after 2): the choice of model at the first step, with OpenAI's two models marked as not compared; the comparison itself is part of the capture run of the QA pass.
