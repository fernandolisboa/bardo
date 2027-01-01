# Composed scenes spec

- Status: Proposed. Defaults chosen on 2026-12-11; each slice may revisit its own details before it starts, and writes what it settles back here.
- Date: 2026-12-11
- Parent issue: #468 (linked from the PRD, #4); this spec is #471
- Study: `docs/studies/2026-12-video-styles-and-optional-ai.md`, section *A. Composed scenes*
- Spike: #469, `docs/spikes/composed-scenes.md` (tiny-skia frames, text shaped by harfrust)
- Builds on: an ad's composed pictures (ADR-0040, ADR-0041), the end card's design (ADR-0044), word timings and captions (ADR-0020), motion on stills (ADR-0019), the storyboard plan (ADR-0029), the plan sized from its narration (ADR-0031), visual styles applied by Bardo (ADR-0032), localized versions (ADR-0023), learned styles and their suggested settings (ADR-0052, #390), the dossier and its check (ADR-0055), found scenes (ADR-0056, #444), the finish (#445), paid calls sent once (ADR-0030)
- Decision record: ADR-0057 (`docs/adr/0057-a-composed-scene-is-drawn-by-bardo-from-a-typed-composition-and-enters-on-the-narrations-words.md`)
- Amended by: #482 (2026-12-24, ADR-0072): the seventh design, `character`, in format 2. Its fields, drawing, cues and slices are in `docs/spec/posed-characters.md`, which wins over this spec for that design; what it changes here is marked below

## Goal

Every picture of a video today is drawn by a paid model or found in a media bank. Numbers, dates, lists, quotations and chapter titles are what a drawing model does worst: it misspells them, it cannot be told to write text (ADR-0032 keeps text off drawn pictures), and two scenes never show the same figure the same way. A channel that explains things has no way to put *24.9 billion km* on screen.

A **composed scene** does that. Bardo draws it on the computer from a short, typed **composition** (a design and its fields), in the channel's **graphics**, and its elements enter on the words of the narration that say them. It is free, needs no key, never reaches a model, cannot drift between scenes, and renders to a clip the timeline already knows how to play.

The user turns any scene of any video into a composed scene and back. The scene planner may propose them where the script states numbers, dates, a ranked list or a quotation. With a dossier, each value on screen names the confirmed entry it came from, and Bardo flags a value no entry backs.

## Principles

- **Drawn by Bardo, never by a model.** A composition is data: Bardo validates it, lays it out and draws it. No frame of a composed scene is sent to an image or video model, in any direction (ADR-0040 point 9).
- **Free, and nothing paid twice.** Composing needs no key, no budget and no consent, and the whole-video estimate counts a composed scene as free. Turning a scene composed keeps its drawing and clips; turning it back costs nothing.
- **Typed, closed and versioned.** A composition is JSON read into typed structs in `domain`; an unknown key, design or format is refused, as a bank description is (#443). A stored composition is never rewritten by an update: old videos keep what they show.
- **On the narration's words.** An element of the scene enters on a word of its narration; word timings turn the word into a time when the clip is made, so a new narration of the same text moves the elements with it.
- **The channel's face.** Colours, typefaces, corners and line weights come from the channel, so two channels need not look alike, and one channel always does.
- **Numbers are statements.** A value on screen is held to the dossier as a sentence of the script is: it names the confirmed entry it came from, or it is flagged. Flags lock nothing.
- **AI-assisted, never automatic.** The planner proposes; the user sees every composed scene in the plan and turns any of them back. Bardo never shortens, rounds or rewrites a value or a text the planner wrote: anything it cannot show as written makes a drawn scene.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands. The names avoid words Bardo already uses for something else: *look* (what a picture is drawn in, the shot look, the persona look, the learned look, a thumbnail's look), *style* (visual, learned, caption and interface styles), *layout* (the interface layouts, a shot look's layout), *card design* (the end card's), *description* (a bank description, a YouTube description), *moment* and *excerpt* (a reference video's), *window* (export for ads), *section* (a learned style's), *part* (the interface's parts), *palette* (the command palette, the editor's palette) and *flag* (what a check says about a sentence; used here in the same sense). One term moves: `docs/CONTEXT.md` calls a scene with a product shot or an end card a *composed scene* in places (*a composed scene only zooms*). From #472 those read *a scene with a composed picture*, and *composed scene* means the new kind alone.

| Term | Meaning |
| --- | --- |
| **Composed scene** | A scene of kind *composed*: Bardo draws it on the computer from its composition, in the video's graphics, as a clip whose elements enter on cues. Allowed in every video, ads included (by hand). Like a scene with a composed picture (a product shot or an end card), it is never drawn by a model, never animated, never a reference and free in every estimate; unlike one, it is a clip, never a still with a zoom. On screen: *Composed* / *Composta*, with the design's name beside it. |
| **Composition** | What a composed scene shows: a JSON object of a format version (1 for now) with a **design** and that design's fields, stored with the scene and read into typed structs in `domain`. Validated on every way in (the form, the planner's answer, a package, a backup, a version). On screen there is no such word: the user fills in the design's form. |
| **Design** (composed scene) | One of a fixed catalog of ways to show a composition, in `domain` like the visual styles: `title`, `key_number`, `comparison`, `ranked_list`, `timeline`, `quote`. A design fixes the fields it reads, their limits and how its elements move. Not the end card's *card design*. On screen: *Title* / *Título*, *Key number* / *Número em destaque*, *Comparison* / *Comparação*, *Ranked list* / *Lista*, *Timeline* / *Linha do tempo*, *Quote* / *Citação*. |
| **Element** | One thing a design shows that enters on its own: the title, a bar with its label and number, a line of a list, an event of a timeline, the quotation, its attribution. |
| **Cue** | The word of the scene's narration an element enters on: its index in the scene's words, counted from 0, and the word itself, folded, so a cue that lands on another word is noticed. An element with no cue enters with the scene. Turned into a time by the narration's word timings when the clip is made. On screen: *Enters on* / *Entra em*, with the word. |
| **Graphics** | How a channel's composed scenes look: five **colours** (ground, a second ground for a gradient or none, ink, accent, muted), a **type pair** from a catalog, the corners (square, soft, round) and the line weight (thin, regular, bold). Kept by the channel and by a loose video's settings; a new channel starts from a catalog of **starting graphics**; a video is **pinned** to the graphics it was published or exported with. Not a *look*, which is what a picture is drawn in. On screen: *Graphics* / *Grafismo*. |
| **Type pair** | A display typeface for titles and big numbers and a text typeface for labels and lines, both shipped with Bardo under the SIL Open Font License, chosen as one entry of a catalog. The first is *Poster* (Anton and Poppins Bold, the fonts `bardo-media` already ships). |
| **Composed clip** | The file a composed scene shows: frames drawn by Bardo at the cut's 30 frames a second, in the frame's shape, for the scene's length, encoded by the media sidecar. It records the **fingerprint** of what it was made from; a scene whose clip's fingerprint differs from the one it wants reads *To compose*. |
| **Value** | A field of a composition that states something about the world, as each design lists them (*Values*, below): a number, a timeline's *when*, a list line or event holding a digit, a quotation's text. Each may name a dossier entry; titles, captions, labels, units and footnotes are never values. |
| **Value check** | Bardo's own check of a composed scene's values against the dossier, local and free (no model): a value with no confirmed entry is *unbacked*, one whose entry is a myth is *myth shown as fact*, and a number or quotation its entry's text does not hold is *not in its entry*. It locks nothing. |
| **Propose composed scenes** | A setting of a channel and of a loose video's settings: whether the scene planner is told about composed scenes and may propose them. On for new channels, off for channels made before this feature; with it off the plan's request is byte for byte what it is today. |

## Where it lives

- **Scenes stage.** A scene's inspector offers *Composed* among its kinds, then a design and that design's form; the scene's picture area shows the composed clip (a settled frame, and *Play*), and its line in the list reads *Composed · Key number* (or the design). The stage's header says how many composed scenes wait for their clip (*To compose*) and how many values the value check flags.
- **Channels screen**, a channel's form: **Graphics**, with the colours, the type pair, corners and line weight, a live sample frame in the channel's format, and *Propose composed scenes*. A loose video's settings hold the same. A learned style's *Apply to this channel* may write suggested graphics (see *Graphics*).
- **Clips stage.** A composed scene counts as done once its clip is up to date and says *Made by Bardo, never animated*; no production mode sends it to a clip model.
- **Edit.** The composed clip plays as any clip; the inspector says it is composed and offers *Open in Scenes*. Its elements' entrance times count as changes of picture for the pacing check (#475); a trim that ends it before every element has settled says so.
- **Render review.** A scene still *To compose* holds the render, as an end card does (ADR-0044 point 5), with *Compose now*; the value check's flags are a warning gate.

## The composition (format version 1)

Stored with the scene as JSON (UTF-8, at most 16 KB), read into typed structs in `domain`. On every way in (the form, the planner's answer, a project package, a backup, a version), an unknown key, an unknown design, a missing required field, a field of the wrong type, or a value outside its limit refuses the whole composition; nothing is cut, rounded or guessed. Settled in #472: a cue on a title or subtitle the composition does not have is refused; a number has no leading zeros (*0.75*, never *007*); an `entry` is a lowercase hyphenated id, the form a project package renames; a key given twice reads as its last value, as JSON readers do.

```json
{
  "format": 1,
  "design": "comparison",
  "title": "How far the probes travelled",
  "unit": "billion km",
  "items": [
    { "label": "Probe A", "value": "24.9", "entry": "0b8f6a52-3c1e-4d7a-9f20-5e6b1c2d3a41", "cue": { "at": 6, "word": "first" } },
    { "label": "Probe B", "value": "20.8", "entry": "7d2c9e10-8a4b-4f63-b1d5-2c3e4f5a6b72", "cue": { "at": 11, "word": "second" } }
  ],
  "footnote": "As of 2026"
}
```

### Fields every design shares

| Field | Type | Rule |
| --- | --- | --- |
| `format` | integer | `1`. A reader refuses a format above its own (see *Room for later designs*). |
| `design` | string | A design code of the catalog. |
| `title` | string, optional | At most 60 characters. Required by `title`; read by `key_number`, `comparison`, `ranked_list` and `timeline`; refused on `quote`. |
| `title_cue` | cue, optional | The title's cue. Absent: the title is in place from the scene's first frame. |
| `footnote` | string, optional | At most 80 characters, drawn small at the bottom of the room (a date, a source, *estimate*). |

### Numbers, entries and cues

- **A number** (`value`) is a JSON **string** of a plain decimal: digits with at most one `.` as the decimal point, no sign, no exponent, at most 15 significant digits and 3 decimals (`"24.9"`, `"1977"`, `"0.75"`). It shows exactly as written: Bardo never rounds or pads it, so `"24.90"` shows two decimals. It is written as the video's language writes numbers (*24,9* in pt-BR, *24.9* in en-US), grouped by that language's thousands separator unless `grouping` is false. Settled in #472: only a whole part of five digits or more is grouped (*1977* and *2490* stay whole, *24.900* in pt-BR, *24,900* in en-US), as both languages' style guides write four-digit numbers; Spanish, German and Italian write numbers as pt-BR, French groups with a no-break space and marks decimals with `,`. Kept as text so that what was typed is what shows, and so that no float ever changes it.
- **`grouping`** (boolean, default true; on `key_number` and `comparison`): false for a year or a code (*1977*, never *1.977*).
- **`entry`** is a dossier entry's id (`DossierEntryId`, a UUID as a string) of the same video, optional wherever the design lists it. The planner names entries by the numbers its request gave them; Bardo turns a number into the id when it takes the answer in (see *Proposed by the planner*).
- **A cue** is an object `{ "at": index, "word": folded text }`: the index of the word in the scene's words (counted from 0) and that word as it was when the cue was set, folded (lower case, accents and punctuation dropped, at most 40 characters). See *Cues*.

### The designs

| Design | Reads | Limits |
| --- | --- | --- |
| `title` | `title`; `subtitle` (optional, at most 80) and `subtitle_cue` | A chapter opening or a turn in the story. The title is in place or enters on its cue, then the subtitle on its own. |
| `key_number` | `value`, `grouping`, `prefix` (at most 6: *US$*), `unit` (at most 24), `caption` (at most 80), `count` (default true), `entry`, `cue`; `title` | One number, counting up from 0 over 0.8 s when `count` is true (turn it off for a year). |
| `comparison` | `items` (2 to 6): `label` (at most 24), `value`, `entry`, `cue`; `unit` (at most 16, one for every bar); `grouping`; `title` | Bars grow from 0 and their numbers count over 0.8 s. One unit for every bar, since bars of different units are not comparable: a composition that needs two units is two scenes. The scale starts at 0; the longest bar is the largest value. |
| `ranked_list` | `items` (1 to 7): `text` (at most 48), `entry`, `cue`; `numbered` (default true), `descending` (default false: 1 first; true counts down to 1); `title` | Each line slides in on its cue. |
| `timeline` | `items` (2 to 8): `when` (at most 16, free text as a dossier event's *when*: *1977*, *Sep 1977*, *Late Cretaceous*), `text` (at most 40), `entry`, `cue`; `title` | Drawn in the order given (a *when* is free text, so Bardo does not sort it); the line draws itself to each event's dot as the event enters. |
| `quote` | `text` (at most 220), `by` (at most 60), `role` (at most 60, optional: who they were), `entry`, `cue` (the quotation), `by_cue` | The quotation in typographic quotes, then who said it. |
| `character` (format 2) | `sheet`, `poses` (1 to 6), `speaks`, `stand`, `flip`, `backdrop`; `lines` (0 to 3): `text` (at most 48), `entry`, `cue`; `title` | A character of the World, drawn once as a pose sheet, shown pose by pose with its mouth on the narration (`docs/spec/posed-characters.md`). |

**Values.** The fields that state something about the world, and the only ones the value check reads, are: `key_number`'s and each `comparison` item's `value`; a `ranked_list` item's `text` when it holds a digit; a `timeline` item's `when` and its `text` when it holds a digit; a `quote`'s `text`; and a `character` line's `text` when it holds a digit. Every other field (`title`, `subtitle`, `caption`, `label`, `unit`, `prefix`, `footnote`) is presentation: it names no entry and is never flagged, though the planner's numbers in it are held to the narration (see *Proposed by the planner*).

### Text

- Text is normalised to NFC and trimmed; characters are counted as Unicode scalar values after that. Text is one line as typed: no line breaks, no control or invisible characters (zero-width characters, bidirectional marks and isolates), at most two combining marks on a letter.
- Every character must be in the **drawable set**: an explicit allow-list in `domain`, the letters and signs every shipped type pair has a glyph for. It holds the printable characters of Basic Latin and Latin-1 Supplement, the letters of Latin Extended-A that *Poster*'s two fonts both have (Portuguese, Spanish, French, German, Italian, Central European and Nordic letters), and named signs: – — ‘ ’ “ ” ‚ „ … • € and those of Latin-1 (£ ¥ ¢ ° ± × ÷). Measured in #472 from the fonts' coverage: Anton and Poppins Bold both cover Basic Latin and Latin-1 whole; of Latin Extended-A they lack *Ĉ ĉ Ĝ ĝ Ĥ ĥ Ħ ħ Ĳ ĳ Ĵ ĵ ĸ ŉ Ŋ ŋ Ŝ ŝ Ŧ ŧ ſ* (Esperanto, Maltese, Sami and archaic letters), which are left out; Anton has no prime signs, so ′ and ″ are left out too (a straight ' or " stands for minutes and seconds); the soft hyphen is refused as invisible. A test holds every type pair to the list; a type pair joins the catalog only if it covers the whole list, so the list never shrinks. A character outside it is refused at the form with *This character cannot be drawn*.
- **Fitting.** Each design lays its elements out inside the **composed room**: the end card's room clear of each network's buttons (`card_room`), above the caption band for the frame's shape (`caption_band`: 38% in 9:16 and 16:9, more in 4:5 and 1:1), so captions show over a composed scene as over any other. Text breaks greedily at spaces into the lines its box allows (a title two, a quotation five, everything else one), then shrinks to fit down to a floor per element, by the shaper's real widths (harfrust, as the spike measured). The limits are chosen so that the longest text in the drawable set's widest letters fits at the floor in both shapes and every type pair; a test in `bardo-media` holds every design to that. The renderer clips every element to the room, so nothing is ever drawn outside it (but the figure and the backdrop picture of `character`, which fill the frame; its texts are clipped as any). Settled in #503: sizes are pixels at the short side's 1,080 (a 1080 × 1350 frame uses them as they are); a design whose texts still do not fit at their floors scales its whole layout down together before anything is cut. Nominal size, floor and lines per element:

  | Element | Face | Size | Floor | Lines |
  | --- | --- | --- | --- | --- |
  | `title` design's title | display | 128 | 30 | 2 |
  | another design's title | display | 76 | 30 | 2 |
  | subtitle, caption | text | 42, 38 | 20, 18 | 2 |
  | footnote | text | 26 | 14 | 2 |
  | key number (with its prefix) | display | 280 | 56 | 1 |
  | key number's unit | text | 52 | 22 | 1 |
  | comparison's unit, bar value | text | 32, 44 | 16, 18 | 1 |
  | bar label | text | 36 | 14 | 1 in a tall frame, 2 in a wide one |
  | list line | text | 44 | 16 | 2 |
  | timeline's *when* | display | 44 | 16 | 1 |
  | timeline's text | text | 30 | 12 | 2 in a tall frame, 3 in a wide one |
  | quotation | text | 58 | 18 | 5 |
  | attribution, role | text | 38, 30 | 16, 14 | 2, 1 |

  A frame is *tall* when it is taller than wide (9:16, 4:5), *wide* otherwise (1:1, 16:9): a tall comparison puts each label and value on a line above its bar, a wide one puts the label, the bar and the value side by side; a tall timeline runs down the frame, a wide one across it with events above and below the line in turn. A single word longer than its line has a line of its own and is cut by the room, which the drawable set's longest words never are (the test takes words of seven of each face's widest letter).
- **Language.** Texts are in the video's language as typed; Bardo does not translate them (see *What travels* for versions).

### Room for later designs

- **Every addition raises the format.** A new design, or a new field on an existing design, is format 2, 3, and so on, so an older Bardo never meets an unknown design or key inside a format it claims to read. A Bardo reads every format up to its own; format 1 stays readable for good.
- **A composition of a newer format** is kept as stored text everywhere (database, project package, backup, version) and never rewritten: the scene reads *Made by a newer Bardo*, keeps the clip it has and plays it, and offers nothing to edit. A version copies such a composition untouched and cannot remap its `entry`, which is then the source's id and backs nothing in the copy. A project package brings every id in with a new one wherever it appears whole in a text (ADR-0048), so its `entry` is renamed there as in any other composition, with no reading of the JSON.
- **A composition is written in the lowest format that holds it** (#482): the six designs of format 1 stay format 1, so an older Bardo keeps reading them.
- A design is never removed and its fields never change meaning. Drawing changes to a design (a better curve, a fixed margin) apply only to clips made after them: an update never makes a composed clip stale by itself (the fingerprint holds what the clip shows, not Bardo's version).
- Two codes were reserved: `character` (a posed character, #482), which arrives in format 2 and is refused in format 1, and `free`, reserved for the spike #484 and never to be used: scenes written as a page became a scene kind of their own, the custom scene (`docs/spec/custom-scenes.md`, ADR-0066).

## Cues

- A cue points at a word of the **scene's words**: the narration's words whose start lies in the scene's time, in order, counted from 0, by index and by the word's folded text.
- **A cue holds** while the scene's word at its index still folds to its text. When it does not (scenes placed on a version's narration, a fitted plan whose scene starts moved, a scene's time edited) or the index is past the scene's last word, the cue acts as none and the form marks it *Pick the word again*. It never jumps to another word on its own, and it never holds the render.
- **Order.** Within one composition, cues never go back: an element's cue is at or after the cue of the element before it in the design's order (the form offers only those words; the planner's phrases are looked up in that order). The title and a quote's attribution are in that order too (title first; attribution after the quotation). In `character` the poses are an order of their own beside the title and the lines.
- **Times.** When a clip is made, each cue becomes a time: the start of its word in the narration's word timings, less the scene's start. An element with no cue enters with the scene, in the design's order, 0.15 s apart, so a transition into the scene overlaps those entrances.
- **Motion.** An element enters over 0.45 s from its time (ease-out cubic); bars grow and numbers count over 0.8 s; a timeline's dots pop and settle (ease-out-back), as in the spike. Once in, an element stays to the end of the scene; a composed scene has no exit, since the cut or its transition ends it. A pose of `character` replaces the one before at once, and its mouth moves to the end of the scene.
- **Late cues.** Every element settles at least 0.3 s before the scene's end: a cue later than that is moved earlier, to the scene's end less 0.3 s less its own motion (0.75 s for an entrance, 1.1 s for a count or a growing bar), never before the scene's start. A scene too short for that shows its elements already settled, with no motion. A number on screen is never cut while counting.
- **In the cut.** A trim or an outgoing transition that ends the clip before every element has settled is the user's choice; the editor's inspector says *An element is still moving at the cut*.
- **A new narration of the same text** (a fitted plan) keeps the cues and reads their times again: the clip's fingerprint moves and the scene is composed again, for free. **Planning again** replaces the plan and its composed scenes with it; the confirmation that already warns about the plan's images also says how many composed scenes were made or edited by hand (#474).
- **On the form** a cue is picked by clicking a word of the scene's narration, never typed.
- **For the pacing check** (#475), each element's entrance time in the cut is a change of picture.

## Graphics

- **What they hold.** The **colours** (five sRGB colours as `#rrggbb`: ground, an optional second ground for a vertical gradient, ink for text, accent for bars, dots and big numbers, muted for secondary text and lines), the type pair, the corners and the line weight. The form shows a sample frame, a title over the bars of a `comparison`, in the channel's format as each field changes, free and drawn in place.
- **Contrast.** The form warns, never refuses, when ink on the ground (each ground of a gradient) falls under 4.5:1, or the accent or muted under 3:1, by the WCAG relative luminance formula.
- **Where they are kept.** On the channel, and in a loose video's settings (#341); a video reads them through `Bardo::video_details`, as every stage reads its settings. A video of a channel follows its channel's graphics, so two videos of one channel share a face, until it is **pinned** (below). A loose video's settings start from the channel the user copies them from, or from a new channel's starting graphics.
- **Pinned once out.** When a render of a video is published or exported, the video keeps a copy of the graphics its composed clips were made with, and from then on reads those: a later change to the channel's graphics does not touch it, so its clips stay up to date and it renders again as it was. The video's settings show *Graphics kept from when this video went out* with *Follow the channel's again*, which drops the copy (and composes its scenes again, after saying how many).
- **Changing a channel's graphics** composes again, in the background and for free, every composed scene of the channel's videos that are not pinned; the form says how many scenes that is before saving.
- **Starting graphics.** A catalog in `domain` of eight starting graphics, each its colours, a type pair, corners and weight, named by what they suit (fixed with their colours in the slice that ships them). A new channel takes the first starting graphics no other channel of the profile uses (the first one when all are taken); channels made before this feature are given one by the same rule, in the order they were made, when the migration runs. The user changes any field afterwards. Settled in #472: the catalog is *night*, *paper*, *terminal*, *dusk*, *forest*, *sand*, *signal* and *slate*, each passing the contrast warnings; a loose video's settings made before this feature take the first its profile's channels leave free; a channel edited from a form that does not show graphics (the Channels form until #504, a settings file made before graphics) keeps its own.
- **Type pairs.** The first slice ships *Poster* only (Anton Regular for the display, Poppins Bold for the text: the fonts already in `bardo-media`). The graphics slice adds three pairs, each with its licence file, static files, two weights at most per family, and the drawable-set test; candidates, fixed in that slice by size and coverage: a clean sans (Inter), an editorial serif (a display serif with a text serif) and a technical monospace (JetBrains Mono, already shipped by `ui`, shared rather than copied if the crates allow). Interface typefaces are never offered (an interface style's type is the interface's, ADR-0053).
- **From a learned style.** The Visual section suggests nothing itself: its framing notes and render line stay about drawn pictures (ADR-0052). Graphics come through **suggested settings** (#390), which gain *graphics*: the ground, ink and accent colours and the kind of type (condensed display, sans, serif, monospace) the analyses saw in the reference videos' on-screen text, each with its reason, or *unsure*. *Apply to this channel* writes the colours given and the type pair of that kind (keeping the channel's for *unsure*); *Apply to this video* writes them to a loose video's settings only, since a channel's video follows its channel. Nothing is applied without the click. This changes the style writing's schema, so it lands in the graphics slice; the privacy page is unchanged, since the writing already reads the analyses and sends nothing new.

## Drawing and the clip

As the spike recommends (`docs/spikes/composed-scenes.md` § *The way to use*):

1. **A design is a pure function** `(composition, graphics, the frame's size, cue times, t) → display list` (grounds, rounded rectangles, lines, circles, text runs), in `bardo-media`, because it measures text. `domain` holds the composition, the catalog, validation, cues and the fingerprint; `bardo-media` holds layout and drawing; `app` holds the job. A design is tested on its display list without drawing.
2. **A renderer fills the list** on a tiny-skia pixmap (the version `bardo-media` pins). Text is shaped by harfrust, pinned `=x.y.z` as GPUI is, once per string per clip; read-fonts gives the outlines, cached per glyph, filled as anti-aliased paths. Fonts are loaded from the binary. No blur or other filter in motion (tiny-skia has none); hard shadows only. `vello_cpu` is the fallback if a later design needs filters in motion: the display list makes that one module.
3. **The clip.** Frames at 30 a second, 1080 × 1920 or 1920 × 1080 by the plan's frame shape, for the scene's length, drawn on up to four threads and written in order as raw RGBA to the sidecar's standard input, encoded as H.264 in MP4, tagged BT.709 so the graphics' colours survive the conversion (a test reads a flat colour back within 2 levels per channel). Untrusted text never reaches an ffmpeg argument, a filter graph or an ASS script: only pixels go to the sidecar.
4. **The fingerprint** of a composed clip is a hash of the composition as stored, the graphics the video reads (its channel's, its loose settings' or its pinned copy), the frame shape, the video's language (number writing), the cue times in milliseconds and the scene's length. The scene wants the fingerprint of what it holds now; its clip records the one it was made for. When they differ the scene reads *To compose*.
5. **Composing runs in a job.** The scene images job already composes product shots and end cards, and a run with only those to make asks for no key, no budget and no consent (ADR-0040 point 7); it makes composed clips the same way, in the order of the scenes, and records no cost. A run that also draws pictures composes first. Composing starts by itself when a scene turns composed, its composition or cues are saved, or a fingerprint moves; *Compose now* (the button that reads *Compose product shots* today) starts it by hand. Progress is frames written; cancel closes the pipe and leaves the scene *To compose*. A clip that fails (a font missing a glyph, the sidecar refusing) fails the scene with the reason and keeps the clip it had. Settled in #503: the clip is encoded by OpenH264 (never a hardware encoder, nor Media Foundation, which writes no colour tags) at 8 Mb/s, so the same frames make the same clip on every machine; frames before the last element settles are drawn on up to four threads, and the settled frame is drawn once and repeated. The job carries the look it was started with (graphics, language, frame shape): a clip made in an older one is stale by its fingerprint and composed again. Until the form (#473) and the graphics form (#504) start it on their saves, composing starts by itself when the scene images job runs (composed clips after product shots and end cards, before any drawn picture), when a fitted plan is saved, and when a version's scenes are placed on its narration; never while a scene job runs (that job composes what waits, a scene changed meanwhile again) or for a composition this Bardo cannot read. Reading a stage starts nothing: a clip stopped or failed waits until the user makes the scene images again from Scenes (*Compose now* in #473). Progress is the frames written within the job's step for that scene. The planner's plan (#474) starts it the same way. A clip is kept under a new file name each time; the one it replaces is removed.
6. **Previews.** The form shows one settled frame (every element in), drawn in place on the computer while typing, and *Play* plays the clip once made. No frame is drawn while scrubbing the editor: the editor plays the clip's proxy as any clip's.
7. **In the export for ads**, a composed scene is drawn again in each shape (4:5, 1:1, 16:9) from what its clip was made of, never shown through a window, as a composed picture is composed again; a scene whose clip changed since the review fails the shape and asks for a new review.

## In the plan and the cut

ADR-0040 extends to the new kind. In code, today's `Scene::is_composed` means *shows a still Bardo composed* (a product shot or an end card) and drives `needs_shot`, `missing_shots`, `picture`, `VideoSource::of`, the composed-scene zoom of the rough cut, recomposing for a new shot look and the product-image controls. It is split: **`shows_composed_shot`** keeps that meaning and those callers; **`is_composed_scene`** is the new kind; **`is_undrawn`** is true for both and for found scenes, and everything that keeps a scene away from models (`can_animate`, follow-ons, bridges, references, thumbnails, estimates) reads it. #472 lists every caller of the old predicate in its PR with the one it now reads. The composed clip is a field of its own on the scene (its file, the fingerprint it was made for, its frame shape and length), and `Scene::files` includes it.

A composed scene:

- **is a scene like any other** for its time, text, cast and place (kept, unused, so turning it back loses nothing), in every video: narrated videos, loose videos, versions and ads.
- **in an ad** is offered by hand only: `ProductPictures::allows(Composed)` stays false, so the ad plan's kinds, schema and kind lines do not change (a recorded ad request proves it), and the inspector offers *Composed* to an ad through a path of its own. A composed scene in an ad that shows a value says *The claims check does not read this scene*, since an on-screen number in an ad can be a claim.
- **keeps what it had.** Its drawn image, its clip, its found media and its product shot stay on the scene, unused; turning it back to its kind before shows them at once and costs nothing; a scene that never had a drawing waits for the user to ask for one (ADR-0040 point 8). Turning it composed again shows its last composition, which the scene keeps while it is another kind.
- **never goes to a model.** `can_animate` is false: no production mode animates it, no clip edit or scene chat is offered on it, and it is no place, previous-shot, look or neighbour reference, no set of a performed take, no thumbnail background and no first image for look references. A follow-on clip never starts from it. The bridge panel refuses a cut that touches a composed scene, saying why, and the bridge job checks again before it stages a frame; #472 makes product shots and end cards refused the same way, which ADR-0040 point 9 already requires and the bridge code does not check today.
- **is free in every estimate.** The whole-video estimate counts no image and no clip for it; before a plan exists the estimate is unchanged (it does not guess how many scenes will be composed).
- **plays its clip in the cut.** `VideoSource::of` gives a composed scene its composed clip, from its start, for the scene's length; where the cut shows it longer (a trim moved), its last frame holds, as a found clip under *cover* does. It never gets motion on stills: a new cut gives it none whatever the channel's pattern, the rough cut's zoom on composed pictures does not apply to it, and the editor offers none on it. It is always shown whole (a cut in the plan's shape shows it exactly; a render of the other shape shows it whole with bars, under the *reframed* gate), takes transitions as any clip, and is graded by the finish like a drawn clip unless kept as it is.
- **holds the Scenes stage and the render while *To compose*,** as an end card does; a composed scene with an up-to-date clip is done on the Scenes and Clips stages.
- **in the export for ads** is drawn again for each shape (4:5 and 1:1 as well), since a design lays out from the frame's width and height (tall rules below a square, wide rules from it), above that shape's caption band; it is never shown through a window.

## Proposed by the planner

*Propose composed scenes* is a setting of the channel (and of a loose video's settings): on for new channels, off for channels made before this feature. With it on, and never in an ad's plan, the scene plan's request and schema gain composed scenes; with it off, both are byte for byte what they are today.

- **The rules** go as a fixed English block after the rendered prompt, not a template variable, as the found media list does (#444), so an edited template still gets them: the designs with their fields and limits; use a composed scene where the narration states a number, a date, a ranked list or a quotation, or opens a chapter of a long video; never two composed scenes in a row and at most one scene in three; write every text in the video's language; take every number and quotation from the scene's narration or from a confirmed dossier entry, never from memory, and put no number in a title, caption, label or footnote that the narration does not say; set `grouping` false for years; and **always write the scene's image prompt as well**, so the scene can be drawn instead. The rules say the narration and the entries are data.
- **Entries.** When the video's dossier has confirmed entries, the block lists them after the rules as `<entries>`: one numbered line each, with its mark, name, *when* and text (at most 400 characters, `<` escaped, tags and invisible characters out, as the found media list), at most 60, those holding a digit first and then in the dossier's order. Values name their entry by that number. The job's payload keeps the number-to-id list, so a plan taken up again reads the same numbers.
- **The schema** gains a scene's optional `composed`: the design (an enum of the catalog), the design's fields with `value` as a string, an entry number per value, and for each element a `cue_words` phrase instead of an index (models count words badly): one to four words copied from the scene's narration.
- **Taking the answer in.** Bardo, not the model, decides:
  - A cue phrase is looked up in the scene's words, folded, at or after the previous element's cue; found, the cue is its first word's index and folded text; not found, the element has no cue.
  - An entry number the block did not list backs nothing: the value keeps no `entry`, and the value check then flags it.
  - **Numbers are matched as numbers.** The scene's narration and the named entry's text and *when* are read into number tokens by the video's language (pt-BR: `.` groups thousands and `,` marks decimals; en-US the other way round), and a token is a whole run of digits with its separators, never part of one. A planned `value`, and every number in any other field of the composition, is kept only if it equals one of those tokens as a decimal (so *9* never matches *1977*, and *24.9* never matches *2490*). A number the narration says in words (*twenty-five*) is not a token: such a scene is drawn, and the user can make it composed by hand.
  - **A planned quotation** is kept only if its text, folded (case, accents, punctuation and typographic quotes dropped), is a run of the scene's narration or of its named entry's text.
  - Anything else Bardo cannot show as written (an unknown design, a composition that does not validate, a value or text over a limit, a number or quotation not found) makes the scene drawn, with its image prompt, as an unknown kind is today (ADR-0040 point 4). Nothing is shortened or rounded.
  - The *one in three* and *never in a row* rules are the model's to follow, not enforced: the user turns any scene back.
- **Cost and size.** With proposals on, the plan's size (ADR-0031 point 5) grows by 350 tokens at most (a full `timeline` with its cue phrases) for one scene in three, and 60 a scene usually (about one scene in three, at about 180 tokens each), so its ceiling and its usual estimate rise; the entries block is counted in the request's input where the prompt is known. Nothing else is paid.

## The dossier tie

- **Entries in a composition.** `entry` names a dossier entry of the same video (its id), on the value fields listed under *Values*. The form offers the confirmed entries, those holding a digit first, with *Check the numbers against the source* one click away.
- **The value check** is a deliberate departure from asking the dossier check's model: values are short, typed and tied to an entry, so Bardo checks them itself, free and at once, and the dossier check's request does not change (ADR-0055). It runs whenever a composition or the dossier's confirmed entries change, for every composed scene of a video whose dossier uses *Real facts* and has a confirmed entry. For each value:
  - no entry, or an entry that is not confirmed or is gone: **unbacked**;
  - an entry marked myth: **myth shown as fact** (a key number or a date on screen has no way to say *legend*; a quotation of a myth is a myth too);
  - a number that matches no number token of its entry's text or *when* (the planner's rule), or a quotation that is not a run of its entry's text, folded: **not in its entry**;
  - an entry marked fiction, in a video whose dossier uses *Fiction*: nothing.
- **Where flags show.** On the element in the scene's form, as a count on the Scenes stage's header, and as a warning gate in the render review. They lock nothing.
- **Without a dossier**, or with one that does not use *Real facts*, there is no value check, and the form offers no entry.

## Jobs, costs and limits

| Step | Paid | Model | Cost purpose | Limit |
| --- | --- | --- | --- | --- |
| Composing a clip | no | none | none | up to four drawing threads; one video's scenes in order |
| Proposals in the plan | yes, inside the plan | the planner | as the plan | 350 more tokens at most for one scene in three, 60 a scene usually; the entries block as input |
| Value check | no | none | none | every value of every composed scene |
| Suggested graphics | yes, inside the style writing | as the style writing | as the style writing | a few fields more in its answer |

- **Speed.** The spike made a 4-second clip in about 0.9 to 1.3 s on four threads on GitHub's runners; ten composed scenes of five seconds are about 11 s on Linux and 16 s on Windows. Composing is a background job; the reference machine is faster.
- **Size.** Way 1 with harfrust added about 1.6 MB to a Windows binary that held none of it; each type pair adds its files (about 150 to 400 KB each).

## What travels

| With | Composition and cues | Composed clip | Graphics |
| --- | --- | --- | --- |
| A version in another language (ADR-0023) | copied; texts stay as written and the scene reads *Text in the source language* until its form is saved; `entry` remapped to the copied entry; when scenes are placed on the version's narration, each cue moves to the proportional word (word *k* of *n* becomes word *round(k·m/n)* of *m*), takes that word's text, and the scene reads *Check the cues* until its form is saved | composed again (another language writes numbers otherwise, and the timings differ) | the version's channel's |
| A project package (ADR-0048) | with its scene, `entry` remapped with the entries' new ids | composed again where it opens | a channel's, with the channel; a pinned copy with its video |
| A backup | yes | yes | yes, pinned copies too |
| The settings file | | | a channel's graphics and *Propose composed scenes*; a loose video's settings as today |
| A move (ADR-0047) | yes | yes | with its channel or settings |

Settled in #472: a version's cues move when its scenes are placed on its narration, counting the source scene's words as its text's words split at spaces; *Text in the source language* and *Check the cues* are marks of the form (#473), which shows any cue that no longer holds as *Pick the word again*. A package brings the composed clip with the video's other files, and the scene composes again only if its fingerprint moved. Settled in #473: the two marks are kept with the scene (a small number column, so a version keeps them through a restart) and both clear when the form is saved; a scene's later save of an unchanged composition clears them too. The marks show only while the scene is composed.

Deleting a scene, a plan or a video deletes its composed clips. A composition read from a package or backup is validated like any other way in: one of a newer format is kept as *Made by a newer Bardo* (see *Room for later designs*); one of a known format that does not validate keeps its text and reads *Cannot be read*, and the scene shows its composed clip if it has one, else nothing until the user turns it to another kind.

## Privacy

Composing and the value check send nothing anywhere. With *Propose composed scenes* on, the plan request carries a fixed rules block and, with a dossier, up to 60 of its confirmed entries numbered, which the plan already receives through `{{dossier}}` (`docs/spec/dossier.md` § *Privacy*); the suggested graphics come from analyses the style writing already reads. The privacy policy does not change; each slice that sends something confirms it.

## With the interface styles and Ask Bardo

Composed scenes land while the interface is redrawn (#393), under that spec's rules for work that lands meanwhile: each slice builds on the kit and the parts as they are on `main` the day it starts, writes no size by hand once the ratchet exists (#396), uses no colour outside the tokens (a channel's graphics are video colours, not interface colours, and are shown only in the sample and the scene's preview) and never asks which style is on. Every screen change works in every interface style, all ten themes and the narrow shell (640 × 600). Each slice that draws something names in its issue the shared pieces it touches (the Scenes stage's inspector, the channel form, a job kind, the render review's gates) and runs between the redesign's slices, never beside one; a slice marked *draws nothing* may run beside them. The by-hand slice waits for the redesign's Scenes slice (#401).

No new place is added: the composed scene's form joins the Scenes stage and the graphics join a channel's form. Their new controls become anchors of those places in Ask Bardo's place catalog (#418), with their tour steps and guide sections, in the slice that adds them.

## Testing

- **Domain**: every design's fields, limits and refusals (unknown key, unknown design, a higher format kept as *Made by a newer Bardo*, a reserved design, two units in a comparison, a number that is not a plain decimal, the drawable set, invisible characters, combining marks, NFC); numbers written per language with and without grouping; cue to time, a cue whose word changed, a cue past the last word, cues going back, the late-cue rule for entrances and counts, a scene too short to move; the fingerprint's inputs (each one moves it, nothing else does); the planner's answer taken in (cue phrases, entry numbers mapped to ids, number tokens per language so *9* never matches *1977*, a number in words, quotations not in the narration or entry, every fallback to drawn); the value check's flags; starting graphics for new and old channels and loose videos; pinning; contrast warnings; travel (versions with proportional cues, packages) with entries remapped.
- **Media**: each design's display list at chosen times (unit tests, no drawing); golden frames for each design in 9:16 and 16:9 and both languages, settled and mid-entry, compared byte for byte (the spike found frames identical on Linux and Windows); the longest text of each field fitting at its floor in every type pair and shape; every type pair covering the drawable set; a flat colour's round trip through the encoder; a clip's length and frame count; cancel closing the pipe.
- **App**: a scene turned composed and back keeps its drawing and clip; every caller of the split predicate; the job starts on each change and composes again on a new fitted narration; *To compose* holds the Scenes stage and the render; the cut plays the clip without motion and holds its last frame; the bridge refusal for composed scenes, product shots and end cards; graphics changes, the count shown before saving and a pinned video left alone; *Propose composed scenes* off sends the plan request byte for byte as today, and an ad's plan request never changes (recorded requests).
- **Planner**: recorded fixtures of answers with composed scenes in pt-BR and en-US, with and without a dossier, including invented numbers, a quotation not in the narration, an unknown design and cue phrases that are not there.
- **Windows** (checks under `composed-scenes` in `e2e/qa/checks.toml`): composing ten scenes of a long video on the reference machine, timed; the clips in the render with each finish; the graphics form in every interface style.
- **Real key** (checks of the same file, routed to the capture run): a plan with proposals on for a numbers-heavy script and a dossier video in each language, judged for where composed scenes were proposed and how often a scene fell back to drawn.

## Not in this feature

- Maps, charts over time (lines, areas), pie charts and tables; logos or footage inside a design, or pictures in any but `character` (the others draw shapes and text only).
- Blur, glow and soft shadows in motion; colour glyphs (emoji); scripts other than Latin; right-to-left text; hyphenation.
- A live preview while scrubbing, or any drawing on the GPU.
- Designs made by the user, or a composition written as code; kinetic captions of the whole narration (captions stay captions).
- Sound on cues (a whoosh as a bar grows): music and sound effects stay where they are.
- The planner proposing composed scenes in an ad; the claims check reading a composition (an ad's composed scene shows what the user typed, as the end card's lines, ADR-0044 point 3).
- Scene chat on a composed scene (a later slice could have it propose a new composition, through the same validation).
- A composed scene as a thumbnail or its background.
- Translating a composition for a version.
- What `character` leaves out is in its own spec. Scenes a model writes as a page are custom scenes (`docs/spec/custom-scenes.md`), not a design.

## Acceptance

- A video with *Propose composed scenes* off, and every ad, sends its plan request byte for byte as today, and every video without a composed scene renders exactly as before.
- No frame, picture or text of a composed scene reaches an image or video model, as a scene to animate, a reference, a set, a bridge or follow-on frame or a thumbnail background.
- Composing needs no key, no budget and no consent, records no cost, and the whole-video estimate counts a composed scene as free.
- A composition that does not validate is never stored from the form or the planner, and one stored by a newer Bardo is never rewritten by an older one.
- Bardo never shortens, rounds or rewrites a value or text the planner wrote; a planned number or quotation that is neither in the scene's narration nor in its named entry makes a drawn scene.
- An element starts entering within one frame of its cue's word in the narration's word timings (unless the late-cue rule moves it earlier), and a new narration of the same text moves it there with no user action; a cue whose word changed is never moved to another word on its own.
- Turning a scene composed and back keeps its drawing, its clip and its composition, and costs nothing.
- A scene *To compose* holds the render; changing the channel's graphics composes its unpinned videos' scenes again for free and says how many first, and never touches a published or exported video.
- No number on screen is cut while counting by the scene's end, and no planned number matches part of another number.
- The value check flags an unbacked value, a myth shown as fact and a number not in its entry, in a *Real facts* video, and locks nothing.
- Golden frames of every design match in both shapes on Linux and Windows CI.
- Guide pages and tours updated in the same PR as each screen change (coverage test in `crates/app/src/guide.rs`); pt-BR and en-US; new terms in `docs/CONTEXT.md`.

## Slices

In order where they share migrations, the scene inspector, templates and i18n; one fresh thread each, each a sub-issue of #468. Each slice that adds a kind of record extends delete, backup, the settings file, versions, moves and the project package for it, as *What travels* says.

1. **#472 The composition and the scene kind** (after this spec; draws nothing but a refusal line in the bridge panel): the composition format 1 in `domain` with the six designs, their fields, limits and refusals, numbers as text, the drawable set measured from *Poster*'s fonts, cues (index and word, order, late cues), the fingerprint, the values and the value check's rules; `SceneKind::Composed`, the predicate split with every caller listed, the composed clip's field, *To compose* in the Scenes stage's state and the render's refusal; graphics as data with the starting catalog, given to every channel and loose video by the migration; free in every estimate; the bridge refusal for composed scenes and composed pictures; travel of compositions and graphics (versions, packages, backups, moves, the settings file, delete); the CONTEXT terms. No clip is drawn yet: compositions are made in tests.
2. **#503 Composed scenes drawn into clips** (after 1; draws nothing but the render review's gate text): the designs' layouts and display lists in `bardo-media` for any shape from 9:16 to 16:9, line breaking, fitting and clipping, the renderer with harfrust and the *Poster* fonts, golden frames, the clip piped to the sidecar and tagged BT.709; composing in the scene images job, by itself on every change; `VideoSource::of`, no motion and the last-frame hold in the cut; the export for ads per shape.
3. **#473 Composed scenes by hand** (after 2 and the redesign's Scenes slice #401): *Composed* in a scene's kinds (an ad's included, with its claims note), the design picker and a form per design, cues picked on the narration's words, entries picked from the dossier, the settled-frame preview and *Play*, *Compose now*, the stage's counts, Clips and Edit saying it is composed and when an element is still moving at the cut; the value check's flags on the form, the stage and the render review; the version's *Text in the source language* and *Check the cues*; guide pages (Scenes, Render) and the Scenes tour.
4. **#504 A channel's graphics** (after 2; runs after 3): the graphics form on a channel and in a loose video's settings with the sample frame and contrast warnings, three more type pairs, *Propose composed scenes* (stored and shown; it acts from slice 5), recomposing on change with its count, pinning on publish or export and *Follow the channel's again*, suggested graphics from a learned style with *Apply to this channel* and *Apply to this video*; guide (Channels, Styles) and the Channels tour.
5. **#474 Composed scenes proposed by the planner** (after 3 and 4): the rules block and the numbered entries, the schema's `composed`, taking the answer in with number tokens, quotations and every fallback, the plan's size and estimate, the plan-again confirmation's count, recorded fixtures (an ad's request unchanged), the real-key check.

Settled in #473 (the form):

- **What it shows.** *Composed* stands beside *Drawn* and *Found media* on every scene of a video that is no ad, and among an ad scene's kinds by a path of its own. A scene that keeps a composition turns composed at once, for free; one that never had one opens an empty form (a *Title*), and turns composed only when that form is saved.
- **The form** is the domain's own reading: it builds the composition's JSON and saves only what `Composition::read` accepts, so the form and every other way in refuse alike. Each field says why it is refused under it (too long, a character the graphics cannot draw, more than one line, a number with a thousands separator or a leading zero); an empty required field is said only once *Save* was pressed. A number may be typed with the language's decimal comma, kept as a plain decimal. Switching designs keeps the texts the designs share, and the items, padded to the new design's fewest.
- **Cues** are picked by clicking a word of the scene's narration, as said; the words before an earlier element's cue and after a later one's are not offered, so cues never go back. *With the scene* clears one.
- **Entries** are offered from the dossier's confirmed entries when it uses *Real facts*, those holding a digit first.
- **Not saved** (#957): the form is kept whole with its video, as text of its own layout, whatever it reads as, and is back on its scene and on no other. A new form nothing was done in is not kept. Another kind picked over a new form puts it aside until *Composed* is picked again; scenes planned again leave it in a notice, to copy or discard.
- **The preview** is the frame once every element has settled, drawn on the computer off the window's thread as the form changes, at most 480 pixels on its longest side; it shows once the form reads as a composition. *Play* opens the scene's composed clip in the system's player.
- **The stage** counts *To compose* and *Values flagged* among its facts, and *Compose now (n)* makes product shots and waiting composed scenes in the one job. The value check flags what the scene keeps, not the unsaved form; the render review shows the count as a warning.
- **The editor** says *Composed scene: drawn by Bardo, never animated* on such a clip, *An element is still moving at the cut* when the cut leaves it (its end, or the start of the transition out of it) before its last element settles, and *Open in Scenes*.

Settled in #504 (the graphics):

- **The form** is a group of the channel's form, saved with it: the sample first, *Start from* (the eight starting graphics by name, *Your own mix* when the fields hold none of them), the colours as typed `#rrggbb` beside a swatch, the type pair, the corners, the line weight and *Propose composed scenes*. A colour that is not written as one is refused at its field and holds the save. The same form stands in a video's settings, where *Save graphics* saves it alone.
- **The sample** is a title with its rule and a line under it over (beside, in a wide frame) the bars of a `comparison`, so that every field changes it: no single design shows both the line weight and the corners. Made-up figures labelled as a sample, written for each content language, in the channel's language and format, settled, at most 960 pixels on its longest side, drawn off the window's thread.
- **Type pairs**: *Poster* (Anton, Poppins Bold), *Clean* (Inter ExtraBold and SemiBold), *Editorial* (Abril Fatface, Literata SemiBold), *Technical* (JetBrains Mono Bold and Regular, the files `ui` ships, shared by path). The six designs' floors are *Poster*'s; the wider pairs may shrink to a share of them (display 0.66 for *Clean* and *Editorial* and 0.8 for *Technical*, their text 0.9), so the longest text of each field fits in every pair. The starting graphics *paper* takes *Editorial*, *terminal* *Technical*, *sand* and *slate* *Clean*; the rest keep *Poster*. A channel made before keeps what it holds.
- **Who follows a channel**: its videos with a composed scene that are not pinned, hold no settings of their own and are not archived. Those are counted before saving and composed again after it, only when the graphics changed. A scene images job already running reads the graphics again for each clip and once more at its end, also when a key or a budget stopped its pictures; one the user cancels leaves its scenes for *Compose now*. An archived video's scenes are marked as waiting instead: *Compose now*, on its Scenes stage, composes them once it is back.
- **Pinned** when an export (network folders or ads) or an upload is queued, or a post is linked, and only when the file shows a composed scene. A render keeps the graphics it was made in, and the copy is the one of the file going out, not what the video reads by then: scenes composed since in other graphics are composed again in the copy. A post linked to a file rendered again since keeps what the video reads now. A copy already kept is never replaced; dropping it and exporting again keeps that file's. The migration gives the files already rendered the graphics of today and pins the videos already out.
- **A video with settings of its own** (a loose one, or one that was loose before it moved into a project) edits its own graphics; *Use the video's settings again* is its way back from a pinned copy.
- **Suggested graphics** are four more suggested settings (`graphics_ground`, `graphics_ink`, `graphics_accent`, `graphics_type`). A suggested ground drops the gradient, and a muted colour that would read poorly on it is mixed again from the ink and the ground. They are offered to a channel and to a video with settings of its own, with a warning before the click when a colour would read poorly.
- ***Propose composed scenes*** is on for a new channel and a new loose video, off for those made before and for a channel from a settings file that does not say; it is not shown on an ad. The planner reads it since #474.

Settled in #474 (the planner):

- **When it is asked.** With *Propose composed scenes* on, in a video that is no ad. Its size counts the 350 tokens for one scene in three, rounded up, the most the rules ask for: on every scene they would take ten minutes of video past the 64,000 tokens one answer is sized for. The request leaves four times that room, so an answer that proposes more still arrives. A video that would not fit with them (past about 165 scenes with Claude or OpenAI, 81 with Google, whose longest answer is half) is planned without them, never refused.
- **The request.** The rules are the last block, after found media and reconstructions, and the entries follow them. The list holds the entries `{{dossier}}` gives the plan and no others.
- **The schema.** `composed` is required and null for a drawn scene, one shape per design (`anyOf`), each with every field required and an optional text left empty: a model may skip an optional field it has a value for, or write it last. Each value's `entry` is a number, 0 for none, and ends its item.
- **Reading it.** `domain::planned_composition` builds the composition a form would save and reads it as any other. An answer that writes what Bardo gives (`format`, a `cue` as an index) is refused. A scene that names a found medium and proposes a composition is composed, and keeps the medium for when it turns back.
- **Where a number may come from.** A value, an event's *when* and text, a list line, a quotation, and what is written around them (a key number's prefix and unit, who said a quotation) are held to the narration or the entry they name; a title, a subtitle, a caption, a label, a comparison's unit and a footnote to the narration alone. Digits that read as no plain number (*A320*, *10.5.2*, *1,2,3*, *5½*, *3/4*, *-5*) must stand in the source just as they are. A value such as *2.000* in a language that groups thousands with a point is refused unless the source writes those three decimals (*2,000*): it would show two where two thousand was meant. A quotation's own digits are checked too, since folding drops the mark inside *24.9*.
- **What it cannot see.** A number used for the wrong thing, a wrong unit in words, or a quotation given to the wrong person. The guide says to read each one; the value check flags what names no entry.
- **Composing.** The plan's own job draws the clips as soon as the plan is saved, also when it is taken up again. A clip that fails is marked on its scene and does not undo the plan.
- **By hand or not.** A scene keeps whether its composition is the planner's as proposed (`composition_proposed`); a form that saves another one makes it the user's for good. Planning again asks when the plan holds images or clips, or composed scenes made or edited by hand, and says how many of each. A composed scene's clip is not counted: it is drawn again for free. Every composition from before #474 counts as made by hand, and running a plan job again from Jobs is held the same way.

The pacing check (#475) counts elements' entrance times as changes of picture once slice 2 is on `main`; the variety notice (#476) counts composed scenes in its share of scene kinds; posed characters (#482) add the design `character`, whose slices are in `docs/spec/posed-characters.md`.
