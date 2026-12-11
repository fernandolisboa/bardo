# Composed scenes spec

- Status: Proposed. Defaults chosen on 2026-12-11; each slice may revisit its own details before it starts, and writes what it settles back here.
- Date: 2026-12-11
- Parent issue: #468 (linked from the PRD, #4); this spec is #471
- Study: `docs/studies/2026-12-video-styles-and-optional-ai.md`, section *A. Composed scenes*
- Spike: #469, `docs/spikes/composed-scenes.md` (tiny-skia frames, text shaped by harfrust)
- Builds on: an ad's composed pictures (ADR-0040, ADR-0041), the end card's design (ADR-0044), word timings and captions (ADR-0020), motion on stills (ADR-0019), the storyboard plan (ADR-0029), the plan sized from its narration (ADR-0031), visual styles applied by Bardo (ADR-0032), localized versions (ADR-0023), learned styles and their suggested settings (ADR-0052, #390), the dossier and its check (ADR-0055), found scenes (ADR-0056, #444), the finish (#445), paid calls sent once (ADR-0030)
- Decision record: ADR-0057 (`docs/adr/0057-a-composed-scene-is-drawn-by-bardo-from-a-typed-composition-and-enters-on-the-narrations-words.md`)

## Goal

Every picture of a video today is drawn by a paid model or found in a media bank. Numbers, dates, lists, quotations and chapter titles are what a drawing model does worst: it misspells them, it cannot be told to write text (ADR-0032 keeps text off drawn pictures), and two scenes never show the same figure the same way. A channel that explains things has no way to put *24.9 billion km* on screen.

A **composed scene** does that. Bardo draws it on the computer from a short, typed **composition** (a design and its fields), in the channel's **graphics**, and its parts enter on the words of the narration that say them. It is free, needs no key, never reaches a model, cannot drift between scenes, and renders to a clip the timeline already knows how to play.

The user turns any scene of any video into a composed scene and back. The scene planner may propose them where the script states numbers, dates, a ranked list or a quotation. With a dossier, each value on screen names the confirmed entry it came from, and Bardo flags a value no entry backs.

## Principles

- **Drawn by Bardo, never by a model.** A composition is data: Bardo validates it, lays it out and draws it. No frame of a composed scene is sent to an image or video model, in any direction (ADR-0040 point 9).
- **Free, and nothing paid twice.** Composing needs no key, no budget and no consent, and the whole-video estimate counts a composed scene as free. Turning a scene composed keeps its drawing and clips; turning it back costs nothing.
- **Typed, closed and versioned.** A composition is JSON read into typed structs in `domain`; an unknown key, design or format is refused, as a bank description is (#443). A stored composition is never rewritten by an update: old videos keep what they show.
- **On the narration's words.** A part of the scene enters on a word of its narration; word timings turn the word into a time when the clip is made, so a new narration of the same text moves the parts with it.
- **The channel's face.** Colours, typefaces, corners and line weights come from the channel, so two channels need not look alike, and one channel always does.
- **Numbers are statements.** A value on screen is held to the dossier as a sentence of the script is: it names the confirmed entry it came from, or it is flagged. Flags lock nothing.
- **AI-assisted, never automatic.** The planner proposes; the user sees every composed scene in the plan and turns any of them back. Bardo never shortens, rounds or rewrites a value or a text the planner wrote: anything it cannot show as written makes a drawn scene.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands. The names avoid words Bardo already uses for something else: *look* (what a picture is drawn in, the shot look, the persona look, the learned look, a thumbnail's look), *style* (visual, learned, caption and interface styles), *layout* (the interface layouts, a shot look's layout), *card design* (the end card's), *description* (a bank description, a YouTube description), *moment* and *excerpt* (a reference video's), *window* (export for ads), *section* (a learned style's) and *flag* (what a check says about a sentence; used here in the same sense).

| Term | Meaning |
| --- | --- |
| **Composed scene** | A scene of kind *composed*: Bardo draws it on the computer from its composition, in the video's graphics, as a clip whose parts enter on cues. Allowed in every video, ads included. Like a product shot and an end card (the other *composed* kinds), it is never drawn by a model, never animated, never a reference and free in every estimate. On screen: *Composed* / *Composta*, with the design's name beside it. |
| **Composition** | What a composed scene shows: a JSON object of format version 1 with a **design** and that design's fields, stored with the scene and read into typed structs in `domain`. Validated on every way in (the form, the planner's answer, a package or backup). On screen there is no such word: the user fills in the design's form. |
| **Design** (composed scene) | One of a fixed catalog of ways to show a composition, in `domain` like the visual styles: `title`, `key_number`, `comparison`, `ranked_list`, `timeline`, `quote`. A design fixes the fields it reads, their limits and how its parts move. Not the end card's *card design*. On screen: *Title* / *Título*, *Key number* / *Número em destaque*, *Comparison* / *Comparação*, *Ranked list* / *Lista*, *Timeline* / *Linha do tempo*, *Quote* / *Citação*. |
| **Part** | One thing a design shows that enters on its own: the title, a bar with its label and number, a line of a list, an event of a timeline, the quotation, its attribution. |
| **Cue** | The word of the scene's narration a part enters on: an index into the scene's words, counted from 0. A part with no cue enters with the scene. Turned into a time by the narration's word timings when the clip is made. On screen: *Enters on* / *Entra em*, with the word. |
| **Graphics** | How a channel's composed scenes look: a **palette** (ground, a second ground for a gradient or none, ink, accent, muted), a **type pair** from a catalog, the corners (square, soft, round) and the line weight (thin, regular, bold). Kept by the channel and by a loose video's settings; a new channel starts from a catalog of starting graphics. Not a *look*, which is what a picture is drawn in. On screen: *Graphics* / *Grafismo*. |
| **Type pair** | A display typeface for titles and big numbers and a text typeface for labels and lines, both shipped with Bardo under the SIL Open Font License, chosen as one entry of a catalog. The first is *Poster* (Anton and Poppins Bold, the fonts `bardo-media` already ships). |
| **Composed clip** | The file a composed scene shows: frames drawn by Bardo at the cut's 30 frames a second, in the frame's shape, for the scene's length, encoded by the media sidecar. It records the **fingerprint** of what it was made from; a scene whose clip's fingerprint differs from the one it wants reads *To compose*. |
| **Value** | A field of a composition that states something about the world: any field holding a digit (a number, a year, a date written in words with a digit), and a quotation's text. Each may name a dossier entry. |
| **Value check** | Bardo's own check of a composed scene's values against the dossier, local and free (no model): a value with no confirmed entry is *unbacked*, one whose entry is a myth is *myth shown as fact*, and a number its entry's text does not hold is *not in its entry*. It locks nothing. |
| **Propose composed scenes** | A setting of a channel and of a video: whether the scene planner is told about composed scenes and may propose them. On for new channels, off for channels made before this feature; with it off the plan's request is byte for byte what it is today. |

## Where it lives

- **Scenes stage.** A scene's inspector offers *Composed* among its kinds, then a design and that design's form; the scene's picture area shows the composed clip (a settled frame, and *Play*), and its line in the list reads *Composed · Key number* (or the design). The stage's header says how many composed scenes wait for their clip (*To compose*) and how many values the value check flags.
- **Channels screen**, a channel's form: **Graphics**, with the palette, the type pair, corners and line weight, a live sample frame in the channel's format, and *Propose composed scenes*. A loose video's settings hold the same. A learned style's *Apply to this channel* may write suggested graphics (see *Graphics*).
- **Clips stage.** A composed scene counts as done once its clip is up to date and says *Made by Bardo, never animated*; no production mode sends it to a clip model.
- **Edit.** The composed clip plays as any clip; the inspector says it is composed and offers *Open in Scenes*. Its cue times count as changes of picture for the pacing check (#475).
- **Render review.** A scene still *To compose* holds the render, as an end card does (ADR-0044 point 5), with *Compose now*; the value check's flags are a warning gate.

## The composition (format version 1)

Stored with the scene as JSON (UTF-8, at most 16 KB), read into typed structs in `domain`. On every way in (the form, the planner's answer, a project package, a backup, a version), an unknown key, an unknown design, a missing required field, a field of the wrong type, or a value outside its limit refuses the whole composition; nothing is cut, rounded or guessed.

```json
{
  "format": 1,
  "design": "comparison",
  "title": "How far the probes travelled",
  "items": [
    { "label": "Probe A", "value": 24.9, "unit": "billion km", "entry": 41, "cue": 6 },
    { "label": "Probe B", "value": 20.8, "unit": "billion km", "entry": 42, "cue": 11 }
  ],
  "footnote": "As of 2026"
}
```

### Fields every design shares

| Field | Type | Rule |
| --- | --- | --- |
| `format` | integer | `1`. A reader refuses a format above its own. |
| `design` | string | A design code of the catalog. |
| `title` | string, optional | At most 60 characters. Required by `title`; read by `key_number`, `comparison`, `ranked_list` and `timeline`; refused on `quote`. |
| `footnote` | string, optional | At most 80 characters, drawn small at the bottom of the room (a date, a source, *estimate*). |
| `title_cue` | integer, optional | The title's cue. Absent: the title is there from the scene's first frame. |

### The designs

| Design | Reads | Limits |
| --- | --- | --- |
| `title` | `title`; `subtitle` (optional, at most 80) and `subtitle_cue` | A chapter opening or a turn in the story. The title enters first, the subtitle on its cue. |
| `key_number` | `value`, `decimals`, `prefix` (at most 6, *US$*), `unit` (at most 24), `caption` (at most 80), `count` (default true), `entry`, `cue` | One number, counting up from 0 over 0.8 s when `count` is true (turn it off for a year). `value` finite, at most 15 significant digits. |
| `comparison` | `items` (2 to 6): `label` (at most 24), `value` (0 or more), `entry`, `cue`; `unit` (at most 16, one for all bars); `decimals` | Bars grow from 0 and their numbers count over 0.8 s. One unit for every bar, since bars of different units are not comparable: a composition that needs two units is two scenes. The longest bar is the largest value; the scale starts at 0. |
| `ranked_list` | `items` (1 to 7): `text` (at most 48), `entry`, `cue`; `numbered` (default true), `descending` (default false: 1 first; true counts down to 1) | Each line slides in on its cue. |
| `timeline` | `items` (2 to 8): `when` (at most 16, free text as a dossier event's *when*: *1977*, *Sep 1977*, *Late Cretaceous*), `text` (at most 40), `entry`, `cue` | Drawn in the order given (a *when* is free text, so Bardo does not sort it); the line draws itself to each event's dot as the event enters. |
| `quote` | `text` (at most 220), `by` (at most 60), `role` (at most 60, optional: who they were), `entry`, `cue` (the quotation), `by_cue` | The quotation in typographic quotes, then who said it. |

- **Numbers.** `value` is a JSON number; `decimals` (0 to 3, optional) fixes how many decimals show, and when absent the value shows as written, with at most 3 decimals. Numbers are written as the video's language writes them (*24,9* in pt-BR, *24.9* in en-US, with that language's thousands separator). Bardo never rounds a value to fit: a value that needs more decimals than `decimals` allows is refused.
- **Text.** Characters are counted as Unicode scalar values after trimming. Text is one line of letters as typed: no line breaks, no control or invisible characters (zero-width, bidirectional marks), nothing outside the **drawable set** (Basic Latin, Latin-1 Supplement, Latin Extended-A and B, General Punctuation, Currency Symbols, Letterlike Symbols, and the combining marks the type pairs render): a character outside it is refused at the form with *This character cannot be drawn*. Every type pair is tested to have a glyph for the whole set.
- **Fitting.** Each design lays its parts out inside the **composed room**: the end card's room clear of each network's buttons (`card_room`), above the caption band (`CAPTION_BAND`, the lower 38%), so captions show over a composed scene as over any other. Text breaks greedily at spaces into the lines its box allows (a title two, a quotation five, everything else one), then shrinks to fit down to a floor per part, by the shaper's real widths (harfrust, as the spike measured). The limits above are chosen so that the longest text, in its widest letters, fits at the floor in both shapes and every type pair; a test in `bardo-media` holds every design to that. Nothing is drawn outside the room.
- **Language.** Texts are in the video's language as typed; Bardo does not translate them (see *What travels* for versions).

### Room for later designs

- A new design is a new code with its own fields, added to the catalog with its form, its layout and its golden frames. It raises the format (2, 3, ...) only when an older Bardo could misread a composition that uses it; an older Bardo refuses what it cannot read and keeps the stored text untouched, so the scene shows *Made by a newer Bardo* and keeps the clip it had.
- A design is never removed and its fields never change meaning. Drawing changes to a design (a better curve, a fixed margin) apply only to clips made after them: an update never makes a composed clip stale by itself (the fingerprint holds what the clip shows, not Bardo's version).
- Two codes are reserved now: `character` (a posed character over a backdrop, #482, specified in this spec's amendment after the pose-sheet spike #481) and `free` (a scene written as a page and drawn by a browser, if the spike #484 sizes it). A composition naming either is refused until its slice lands.

## Cues

- A cue is an index into the **scene's words**: the narration's words whose start lies in the scene's time, in order, counted from 0. A part with no cue enters with the scene, in the design's order, 0.15 s apart.
- When a clip is made, each cue becomes a time: the start of that word in the narration's word timings, less the scene's start. A part enters over 0.45 s from its cue (ease-out cubic), bars and counting numbers over 0.8 s, a timeline's dots pop and settle (ease-out-back), as in the spike. Once in, a part stays to the end of the scene; a composed scene has no exit, since the cut or its transition ends it.
- A part whose cue would enter less than 0.3 s before the scene's end enters at that point instead, so nothing flashes.
- **A new narration of the same text** (a fitted plan, see *Scene plan* in `docs/CONTEXT.md`) keeps the cues as indexes and reads their times again: the clip's fingerprint moves and the scene is composed again, for free. **Planning again** replaces the plan and its composed scenes with it; the confirmation that already warns about the plan's images also says how many composed scenes were made or edited by hand.
- **A cue past the scene's last word** (the scene's words changed: scenes placed on a version's narration, or a fitted plan whose scene starts moved) is treated as no cue, and the form marks it *Pick the word again*. It does not hold the render.
- On the form a cue is picked by clicking a word of the scene's narration, never typed as a number.

## Graphics

- **What they hold.** The palette (five sRGB colours as `#rrggbb`: ground, an optional second ground for a vertical gradient, ink for text, accent for bars, dots and big numbers, muted for secondary text and lines), the type pair, the corners and the line weight. The form shows a sample frame of a `comparison` in the channel's format as each field changes, free and drawn in place.
- **Contrast.** The form warns, never refuses, when ink on the ground (each ground of a gradient) falls under 4.5:1 or the accent under 3:1, by the WCAG relative luminance formula.
- **Where they are kept.** On the channel and in a loose video's settings (#341): a video reads its graphics through `Bardo::video_details`, as every stage reads its settings. A video does not have its own graphics apart from a loose video's settings: two videos of one channel share a face, which is the point.
- **Starting graphics.** A catalog in `domain` of eight starting graphics, each a palette, a type pair, corners and weight, named by what they suit (*Chalk*, *Newsroom*, *Ink*, *Neon*, ...; fixed with their colours in the slice that ships them). A new channel takes the first starting graphics no other channel of the profile uses (the first one when all are taken); channels made before this feature are given one by the same rule, in the order they were made, when the migration runs. The user changes any field afterwards.
- **Type pairs.** The first slice ships *Poster* only (Anton Regular for the display, Poppins Bold for the text: the fonts already in `bardo-media`). The graphics slice adds three pairs, each with its licence file, static files, two weights at most per family, and a test that each covers the drawable set; candidates, fixed in that slice by size and coverage: a clean sans (Inter), an editorial serif (a display serif with a text serif) and a technical monospace (JetBrains Mono, already shipped by `ui`, to be shared, not copied, if the crates allow). Interface typefaces are never offered (an interface style's type is the interface's, ADR-0053).
- **Changing graphics** moves the fingerprint of every composed scene of the channel's videos whose clip is not yet in a render that was published or exported, and composes them again in the background, for free. A video already published keeps its clips until something of its own changes. The form says how many scenes will be composed again before saving.
- **From a learned style.** A learned style's suggested settings (#390) gain *graphics*: the ground, ink and accent colours and the kind of type (condensed display, sans, serif, monospace) the analyses saw in the reference videos' on-screen text, each with its reason, or *unsure*. *Apply to this channel* writes the colours given and the type pair of that kind (keeping the channel's for *unsure*); nothing is applied without the click. This changes the style writing's schema, so it lands in its own slice (the graphics slice) with the privacy page unchanged: the writing already reads the analyses and sends nothing new.

## Drawing and the clip

As the spike recommends (`docs/spikes/composed-scenes.md` § *The way to use*):

1. **A design is a pure function** `(composition, graphics, the frame's size, cue times, t) → display list` (grounds, rounded rectangles, lines, circles, text runs), in `bardo-media`, because it measures text. `domain` holds the composition, the catalog, validation, cues and the fingerprint; `bardo-media` holds layout and drawing; `app` holds the job. A design is tested on its display list without drawing.
2. **A renderer fills the list** on a tiny-skia pixmap (the version `bardo-media` pins). Text is shaped by harfrust, pinned `=x.y.z` as GPUI is, once per string per clip; read-fonts gives the outlines, cached per glyph, filled as anti-aliased paths. Fonts are loaded from the binary. No blur or other filter in motion (tiny-skia has none); hard shadows only. `vello_cpu` is the fallback if a later design needs filters in motion: the display list makes that one module.
3. **The clip.** Frames at 30 a second, 1080 × 1920 or 1920 × 1080 by the plan's frame shape, for the scene's length, drawn on up to four threads and written in order as raw RGBA to the sidecar's standard input, encoded as H.264 in MP4, tagged BT.709 so the graphics' colours survive the conversion (a test reads a flat colour back within 2 levels per channel). Untrusted text never reaches an ffmpeg argument, a filter graph or an ASS script: only pixels go to the sidecar.
4. **The fingerprint** of a composed clip is a hash of the composition as stored, the graphics, the frame shape, the video's language (number writing), the cue times in milliseconds and the scene's length. The scene wants the fingerprint of what it holds now; its clip records the one it was made for. When they differ the scene reads *To compose*.
5. **Composing runs in a job.** The scene images job already composes product shots and end cards, and a run with only those to make asks for no key, no budget and no consent (ADR-0040 point 7); it makes composed clips the same way, in the order of the scenes, and records no cost. A run that also draws pictures composes first. Composing starts by itself when a scene turns composed, its composition or cues are saved, or a fingerprint moves; *Compose now* (the button that reads *Compose product shots* today) starts it by hand. Progress is frames written; cancel closes the pipe and leaves the scene *To compose*. A clip that fails (a font missing a glyph, the sidecar refusing) fails the scene with the reason and keeps the clip it had.
6. **Previews.** The form shows one settled frame (every part in), drawn in place on the computer while typing, and *Play* plays the clip once made. No frame is drawn while scrubbing the editor: the editor plays the clip's proxy as any clip's.

## In the plan and the cut

ADR-0040 extends to the new kind. A composed scene:

- **is a scene like any other** for its time, text, cast and place (kept, unused, so turning it back loses nothing), in every video: narrated videos, loose videos, versions and ads. In an ad it is offered by hand only (the ad scene plan's template and schema do not change).
- **keeps what it had.** Its drawn image, its clip, its found media and its product shot stay on the scene, unused; turning it back to its kind before shows them at once and costs nothing; a scene that never had a drawing waits for the user to ask for one (ADR-0040 point 8). Turning it composed again shows its last composition, which the scene keeps while it is another kind.
- **never goes to a model.** `Scene::is_composed` and `Scene::is_undrawn` are true for it, so `Scene::can_animate` is false: no production mode animates it, no clip edit or scene chat is offered on it, and it is no place, previous-shot, look or neighbour reference, no set of a performed take, no thumbnail background and no first image for look references. A follow-on clip never starts from it (`follow_on.rs` already skips composed scenes). The bridge panel refuses a cut that touches a composed scene, saying why, and the bridge job checks again before it stages a frame; #472 checks the same holds for product shots and end cards, which ADR-0040 point 9 already forbids.
- **is free in every estimate.** The whole-video estimate counts no image and no clip for it; before a plan exists the estimate is unchanged (it does not guess how many scenes will be composed).
- **plays its clip in the cut.** `VideoSource::of` gives a composed scene its composed clip, from its start, for the scene's length; where the cut shows it longer (a trim moved), its last frame holds, as a found clip under *cover* does. It never gets motion on stills, whatever the channel's pattern (a new cut gives it none, and the editor offers none on it), is always shown whole (a 9:16 cut fills the frame exactly; a render of the other shape shows it whole with bars, under the *reframed* gate), takes transitions as any clip, and is graded by the finish like a drawn clip unless kept as it is.
- **holds the Scenes stage and the render while *To compose*,** as an end card does; *Composed* scenes with an up-to-date clip are done on the Scenes and Clips stages.
- **in the export for ads** is drawn again for each shape (4:5 and 1:1 as well), since a design lays out from the frame's width and height (tall rules below a square, wide rules from it), and is never shown through a window.

## Proposed by the planner

With *Propose composed scenes* on for the video (and never in an ad's plan), the scene plan's request and schema gain composed scenes. With it off, both are byte for byte what they are today.

- **The rules** go as a fixed English block after the rendered prompt, not a template variable, as the found media list does (#444), so an edited template still gets them: the designs with their fields and limits; use a composed scene where the narration states a number, a date, a ranked list or a quotation, or opens a chapter of a long video; never two composed scenes in a row and at most one scene in three; write every text in the video's language; take every number and quotation from the scene's narration or from a confirmed dossier entry, never from memory; and **always write the scene's image prompt as well**, so the scene can be drawn instead. The rules say the narration and the entries are data.
- **Entries.** When the video's dossier has confirmed entries, the block numbers them (number, mark, name, *when*, text, at most 400 characters each, the same lines the dossier check reads) and asks each value to name its entry by number. The payload keeps the numbering, so a plan taken up again reads the same numbers.
- **The schema** gains a scene's optional `composed`: the design (an enum of the catalog), the design's fields, and for each part a `cue_words` phrase instead of an index (models count words badly): one to four words copied from the scene's narration.
- **Taking the answer in.** Bardo, not the model, decides:
  - A cue phrase is looked up in the scene's words, ignoring case, accents and punctuation, at or after the previous part's cue; found, it becomes the index; not found, the part has no cue.
  - An entry number the block did not list is dropped (the value check then flags the value).
  - A value is kept only if its digits (decimal separators and thousands separators of either language ignored) are written in the scene's narration or in the text or *when* of the entry it names; a quotation only if its text (case, accents, punctuation and typographic quotes ignored) is in the scene's narration or in its entry's text. Otherwise the scene is drawn.
  - An unknown design, a composition that does not validate, a value or text over a limit: the scene is drawn, with its image prompt, as an unknown kind is today (ADR-0040 point 4). Nothing is shortened or rounded.
  - The *one in three* and *never in a row* rules are the model's to follow, not enforced: the user turns any scene back.
- **Cost.** The plan's estimate (ADR-0031) counts room for a composition in every scene (about 150 output tokens each) while proposals are on, so its ceiling rises a little; nothing else is paid.

## The dossier tie

- **Entries in a composition.** `entry` is the id of a dossier entry of the same video, optional on every value-bearing part. The form offers the confirmed entries, those holding a digit first, with *Check the numbers against the source* one click away.
- **The value check** runs on the computer, free, whenever the scene's composition or the dossier's confirmed entries change, for every composed scene of a video whose dossier uses *Real facts* and has a confirmed entry. For each value:
  - no entry, or an entry that is not confirmed or is gone: **unbacked**;
  - an entry marked myth: **myth shown as fact** (a key number or a date on screen has no way to say *legend*; a quotation of a myth is a myth too);
  - a number whose digits are not in its entry's text or *when*: **not in its entry**;
  - an entry marked fiction, in a video whose dossier uses *Fiction*: nothing.
- **Where flags show.** On the part in the scene's form, as a count on the Scenes stage's header, and as a warning gate in the render review. They lock nothing.
- **Without a dossier**, or with one that does not use *Real facts*, there is no value check; `entry` stays absent. A composition is never sent to the dossier check's model: the script is checked as it is (ADR-0055), and the values are checked here, without a call.

## Jobs, costs and limits

| Step | Paid | Model | Cost purpose | Limit |
| --- | --- | --- | --- | --- |
| Composing a clip | no | none | none | up to four drawing threads; one video's scenes in order |
| Proposals in the plan | yes, inside the plan | the planner | *Scenes* (as the plan) | room for 150 tokens per scene |
| Value check | no | none | none | every value of every composed scene |
| Suggested graphics | yes, inside the style writing | as the style writing | as the style writing | a few fields more in its answer |

- **Speed.** The spike made a 4-second clip in about 0.9 to 1.3 s on four threads on GitHub's runners; ten composed scenes of five seconds are about 11 s on Linux and 16 s on Windows. Composing is a background job; the reference machine is faster.
- **Size.** Way 1 with harfrust added about 1.6 MB to a Windows binary that held none of it; each type pair adds its files (about 150 to 400 KB each).

## What travels

| With | Composition and cues | Composed clip | Graphics |
| --- | --- | --- | --- |
| A version in another language (ADR-0023) | copied; texts stay as written and the scene reads *Text in the source language* until its form is saved; `entry` remapped to the copied entry; cues proportional (word *k* of *n* becomes word *round(k·m/n)* of *m* once scenes are placed on the version's narration) and marked *Check the cues* | composed again (another language writes numbers otherwise, and the timings differ) | the version's channel's |
| A project package (ADR-0048) | with its scene, `entry` remapped with the entries' new ids, or dropped where entries do not travel | composed again where it opens | a channel's, with the channel |
| A backup | yes | yes | yes |
| The settings file | | | a channel's graphics and *Propose composed scenes*; a loose video's settings as today |
| A move (ADR-0047) | yes | yes | with its channel or settings |

Deleting a scene, a plan or a video deletes its composed clips. A composition read from a package or backup is validated like any other way in: one that does not validate keeps its text and reads *Cannot be read*, and the scene shows its drawn picture.

## Privacy

Composing sends nothing anywhere. With *Propose composed scenes* on, the plan request carries a fixed rules block and, with a dossier, its confirmed entries numbered, which the plan already receives through `{{dossier}}` (`docs/spec/dossier.md` § *Privacy*); the suggested graphics come from analyses the style writing already reads. The privacy policy does not change; each slice that sends something confirms it.

## With the interface styles and Ask Bardo

Composed scenes land while the interface is redrawn (#393), under that spec's rules for work that lands meanwhile: each slice builds on the kit and the parts as they are on `main` the day it starts, writes no size by hand once the ratchet exists (#396), uses no colour outside the tokens (a channel's graphics are video colours, not interface colours, and are shown only in the sample and the scene's preview) and never asks which style is on. Every screen change works in every interface style, all ten themes and the narrow shell (640 × 600). Each slice that draws something names in its issue the shared pieces it touches (the Scenes stage's inspector, the channel form, a job kind, the render review's gates) and runs between the redesign's slices, never beside one; a slice marked *draws nothing* may run beside them. The by-hand slice waits for the redesign's Scenes slice (#401).

No new place is added: the composed scene's form joins the Scenes stage and the graphics join a channel's form. Their new controls become anchors of those places in Ask Bardo's place catalog (#418), with their tour steps and guide sections, in the slice that adds them.

## Testing

- **Domain**: every design's fields, limits and refusals (unknown key, unknown design, a higher format, a reserved design, two units in a comparison, a value needing more decimals, the drawable set, invisible characters); numbers written per language; cue to time, a cue past the last word, the late-cue rule; the fingerprint's inputs (each one moves it, nothing else does); the planner's answer taken in (cue phrases, entry numbers, values and quotations not in the narration or entry, every fallback to drawn); the value check's flags; starting graphics for new and old channels; contrast warnings; travel (versions, packages) with entries remapped.
- **Media**: each design's display list at chosen times (unit tests, no drawing); golden frames for each design in 9:16 and 16:9 and both languages, settled and mid-entry, compared byte for byte (the spike found frames identical on Linux and Windows); the longest text of each field fitting at its floor in every type pair and shape; every type pair covering the drawable set; a flat colour's round trip through the encoder; a clip's length and frame count; cancel closing the pipe.
- **App**: a scene turned composed and back keeps its drawing and clip; the job starts on each change and composes again on a new fitted narration; *To compose* holds the Scenes stage and the render; the cut plays the clip without motion and holds its last frame; the bridge refusal; graphics changes and the count shown before saving; *Propose composed scenes* off sends the request byte for byte as today (a recorded request).
- **Planner**: recorded fixtures of answers with composed scenes in pt-BR and en-US, with and without a dossier, including invented numbers, a quotation not in the narration, an unknown design and cue phrases that are not there.
- **Windows** (the regression pass's Windows session, #239): composing ten scenes of a long video on the reference machine, timed; the clips in the render with each finish; the graphics form in every interface style.
- **Real key** (the real-key session, #233): a plan with proposals on for a numbers-heavy script and a dossier video in each language, judged for where composed scenes were proposed and how often a scene fell back to drawn.

## Not in this feature

- Maps, charts over time (lines, areas), pie charts and tables; pictures, logos or footage inside a design (a design draws shapes and text only).
- Blur, glow and soft shadows in motion; colour glyphs (emoji); scripts other than Latin; right-to-left text; hyphenation.
- A live preview while scrubbing, or any drawing on the GPU.
- Designs made by the user, or a composition written as code; kinetic captions of the whole narration (captions stay captions).
- Sound on cues (a whoosh as a bar grows): music and sound effects stay where they are.
- The planner proposing composed scenes in an ad; the claims check reading a composition (an ad's composed scene shows what the user typed, as the end card's lines, ADR-0044 point 3).
- Scene chat on a composed scene (a later slice could have it propose a new composition, through the same validation).
- A composed scene as a thumbnail or its background.
- Translating a composition for a version.
- `character` (#482, after #481) and `free` (#484): reserved codes, specified when their spikes report.

## Acceptance

- A video with *Propose composed scenes* off sends its plan request byte for byte as today, and every video without a composed scene renders exactly as before.
- No frame, picture or text of a composed scene reaches an image or video model, as a scene to animate, a reference, a set, a bridge or follow-on frame or a thumbnail background.
- Composing needs no key, no budget and no consent, records no cost, and the whole-video estimate counts a composed scene as free.
- A composition that does not validate is never stored from the form or the planner, and one stored by a newer Bardo is never rewritten by an older one.
- Bardo never shortens, rounds or rewrites a value or text the planner wrote; a planned number or quotation that is neither in the scene's narration nor in its named entry makes a drawn scene.
- A part enters on its cue's word within one frame of that word's start in the narration's word timings, and a new narration of the same text moves it there with no user action.
- Turning a scene composed and back keeps its drawing, its clip and its composition, and costs nothing.
- A scene *To compose* holds the render; changing the channel's graphics composes its videos' scenes again for free and says how many first.
- The value check flags an unbacked value, a myth shown as fact and a number not in its entry, in a *Real facts* video, and locks nothing.
- Golden frames of every design match in both shapes on Linux and Windows CI.
- Guide pages and tours updated in the same PR as each screen change (coverage test in `crates/app/src/guide.rs`); pt-BR and en-US; new terms in `docs/CONTEXT.md`.

## Slices

In order where they share migrations, the scene inspector, templates and i18n; one fresh thread each, each a sub-issue of #468. Each slice that adds a kind of record extends delete, backup, the settings file, versions, moves and the project package for it, as *What travels* says.

1. **#472 The composition, the designs and the clip** (after this spec; draws nothing): `SceneKind::Composed` with `is_composed`, `is_undrawn` and `can_animate` following it; the composition format version 1 in `domain` with the six designs, validation, cues and the fingerprint; graphics as data with the starting catalog and the *Poster* type pair, given to every channel and loose video by the migration; the renderer, line breaking and fitting in `bardo-media` with golden frames; the composing job; `VideoSource::of`, no motion and the last-frame hold in the cut; *To compose* in the Scenes stage's state and the render's refusal; the bridge refusal; free in every estimate; travel. No screen: compositions are made in tests and by the next slice.
2. **#473 Composed scenes by hand** (after 1 and the redesign's Scenes slice #401): *Composed* in the scene's kinds, the design picker and a form per design, cues picked on the narration's words, entries picked from the dossier, the settled-frame preview and *Play*, *Compose now*, the stage's counts, Clips and Edit saying it is composed; the value check and its flags on the form, the stage and the render review; guide pages (Scenes, Render) and the Scenes tour.
3. **#503 A channel's graphics** (after 1; runs after 2): the graphics form on a channel and in a loose video's settings with the sample frame and contrast warnings, three more type pairs, *Propose composed scenes* (stored, shown; it acts from slice 4), recomposing on change with its count, suggested graphics from a learned style and *Apply to this channel*, the settings file; guide (Channels) and the Channels tour.
4. **#474 Composed scenes proposed by the planner** (after 2 and 3): the rules block and the numbered entries, the schema's `composed`, taking the answer in with every fallback, the plan's estimate, recorded fixtures, the real-key check.

The pacing check (#475) counts cue times as changes of picture once slice 1 is on `main`; the variety notice (#476) counts composed scenes in its share of scene kinds; posed characters (#482) amend this spec with the `character` design after #481.
