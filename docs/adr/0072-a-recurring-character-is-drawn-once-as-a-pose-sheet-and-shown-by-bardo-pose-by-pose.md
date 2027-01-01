# ADR-0072: A recurring character is drawn once as a pose sheet and shown by Bardo pose by pose

- Status: Accepted
- Date: 2026-12-24
- Issue: #482 (part of #468)
- Spec: `docs/spec/posed-characters.md`
- Spike: #481 (`docs/spikes/pose-sheets.md`)
- Amends: ADR-0057 (points 2, 3 and 6: a second format, the design `character`, pictures inside a design and a figure that leaves the composed room at the bottom); ADR-0030 (point 3: in the pose sheet's job, a request the provider refused as prohibited content, with no tokens counted, goes once more)
- Builds on: no scene without its portraits (ADR-0035), the World (ADR-0047), project packages (ADR-0048), paid calls sent once (ADR-0030), visual styles (ADR-0032), the choice of provider (ADR-0061), the cut-out on the computer (ADR-0070)

## Context

A character that comes back in every video is paid for in every scene that shows it: once for the picture, more for the clip, with a face that may drift in both. ADR-0057 reserved a design for a character Bardo would show by itself, if a model could draw one consistent enough.

The spike drew five characters in three styles. Asked for one pose at a time with the first as reference, Nano Banana 3 kept face, clothes, size and place in 30 poses of 30, on a see-through ground. A mouth drawn as an edit of a pose, cut to the mouth and laid back over it, moved with the narration with nothing else moving. A useful set is ten pictures, about US$ 0.43, paid once.

## Decision

1. **A pose sheet belongs to a character of the World, in one look.** It is not a persona's look, which performed takes read and may be a photo, and it is no picture of any video. It holds poses, and for each the mouths drawn from it, with each picture's own provenance.
2. **It is drawn in three steps, each paid with a click after the one before was seen**: the first pose alone, then the poses drawn from it, then the mouths drawn from those. Bardo starts none by itself, run ahead included.
3. **A mouth is kept as a patch.** Bardo finds what an edit changed and lays only that over the pose. The picture stays whole, so the patch can be cut again for free.
4. **Bardo moves the mouth, on the computer**, from the word timings, tempered by loudness, in steps of a twelfth of a second. No model animates the character, and no frame of it reaches one.
5. **`character` is a design of composed scenes, in format 2.** It names a sheet and the keys of its poses, each on a word of the narration, with up to three lines of text beside it and a place's picture or the graphics behind. The other designs stay in format 1, so older versions of Bardo still read them. Composing stays free, with no key, budget or consent.
6. **What was drawn does not change by itself.** A sheet outlives a change of the character's description and of the visual style, and is marked. A scene names its sheet, so it never changes face because a style changed. A video that went out keeps the pictures it was made with, as it keeps its graphics, and no picture's file goes while a scene, a render or such a video shows it.
7. **One model draws a whole sheet; the user picks it at the first pose, among those that draw on a see-through ground, and one nobody has compared says so there.** Every sheet starts on Nano Banana 3, which the spike showed to hold a character, asked through Google's Interactions API with storage off. OpenAI's GPT Image 2.6 Sunburst and Flare are offered beside it since #828, not compared yet; the capture run compares them, and one that does not hold a character is taken out of the catalog, its sheets staying in use. (Amended on 2027-01-01. This point first offered only a model already shown to hold a character. Waiting for a paid comparison kept a working choice from a user who pays for each picture and sees it before the next, and the cost of a poor model is a first pose or two.)
8. **The planner may propose a posed character only from *Who appears***, under *Propose composed scenes*, and never flips it or picks a sheet.

## Consequences

- A channel can have a face in every video for the price of about eight scene pictures, paid once. Showing it more often costs nothing.
- `bardo-media` draws pictures inside a design for the first time, and a composed clip is no longer still once its texts settled, so these clips take longer to make than the others.
- The character stands, gestures and talks. It does not walk, blink or act; an action stays a drawn scene, and the portrait given to both keeps them alike only as far as the model does.
- A user with no Gemini key can draw a sheet on an OpenAI key, with a model whose hold on a character is not known yet.
- A user who changes style draws a new sheet for the new one, or keeps the old face on purpose.
- The World gains files that must outlive their place in it, and links from scenes, renders and published videos that say for how long. A channel no longer moves to another project while its scenes show a character of the one it leaves.
- The mouth follows the narration as it was read. A cut that moves one from the other breaks it, and Bardo says so rather than drawing the clip again for each cut.

## Alternatives considered

- **The whole sheet in one request**: half the price of the six poses one by one in the spike, with open mouths, turned heads and poses that do not swap in place. A sheet is drawn once and used for good, so the saving is not worth it.
- **All ten pictures in one click**: dropped. Every one copies the first pose's face, and a first pose the user does not like would waste the other nine.
- **An edit limited by a mask**, which Google offers: dropped. The mask needs the mouth's place, which the difference finds for free, and the patch works with any model.
- **A rig with bones, or a model that animates the face**: the first needs a character drawn in parts, the second is paid in every scene and drifts.
- **The sheet on the persona**: dropped. The narrator and the character on screen are often not the same, and a persona's look may be a real person's photo.
- **Naming the character and letting the video's style pick the sheet**: dropped. A change of style would change or empty scenes already made.
- **Dropping the sheet with a new description**, as reference pictures are: dropped. It costs about eight times as much, and scenes already made show it.
- **Dissolving from pose to pose**: dropped. It shows two figures at once.
