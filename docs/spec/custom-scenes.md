# Custom scenes spec

- Status: Proposed. Defaults chosen on 2026-12-22; each slice may revisit its own details before it starts, and writes what it settles back here.
- Date: 2026-12-22
- Parent issue: #468 (linked from the PRD, #4); this spec is #739
- Spike: #484, `docs/spikes/html-scenes.md` (*free scenes written as HTML*); every number here that names no other source comes from it
- Study: `docs/studies/2026-12-video-styles-and-optional-ai.md`, section *Spike: free scenes written as HTML*
- Builds on: composed scenes (ADR-0057, `docs/spec/composed-scenes.md`), word timings (ADR-0020), paid calls sent once (ADR-0030), a stopped job gives up its request (ADR-0034), text jobs at work on the same thing (ADR-0036), localized versions (ADR-0023), project packages (ADR-0048), the dossier (ADR-0055), a provider per kind of AI work (ADR-0061)
- Decision record: ADR-0066 (`docs/adr/0066-a-custom-scene-is-code-a-text-model-writes-checked-on-its-frames-and-run-behind-guards.md`)
- Amended by: #788 (*AI checks*, #787, may name a model apart from *Scene writing* for the frame checks)
- Amends: ADR-0057 (the reserved design `free` is not used: a custom scene is a kind of its own), ADR-0061 and `docs/spec/openai-and-google.md` (one choice more, *Scene writing*, which starts as the text provider)

## Goal

Composed scenes show a number, a list, a timeline or a quotation, exactly and for free. They do not show an iceberg under its waterline, a piston turning, a decision tree filling in or a scam unfolding in a chat. A drawing model does those badly too: it cannot be trusted with text, and its clip cannot be told to move on a word.

A **custom scene** does. The text model writes the scene as one HTML page with CSS animation, for this scene alone; Bardo checks the page, films it in a browser already on the computer, has a model look at the frames so that what is wrong is corrected, and gives the user a clip that enters on the narration's words, in the channel's colours and typefaces. By estimate it costs about 30 US cents to write and nothing to film, now or later.

It is the last thing to reach for, not the first: a design of composed scenes that fits is free, exact and faster.

## Principles

- **A design first.** The planner proposes a custom scene only where no design fits, and only if the user turned that on.
- **Checked on its frames, always.** Of twenty pages the spike wrote, six were right as first written, and the checks that need no model caught three of the other fourteen. A model's look at the frames is part of making the scene, not an option.
- **At most two corrections, then the user.** Bardo never pays a third time in the hope of a better one.
- **The page is hostile.** It is written by a model from a script that may quote anything. It has no script, no network, no file and no browser of the user's, and each of those is held by more than one guard.
- **Paid once, filmed as often as needed.** What costs money is the text. The text is kept, so new word timings or new colours film it again for free.
- **AI-assisted.** The user asks for the scene, sees what it costs first, and can say in their own words what to change.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands. The issues and the spike say *free scene*. The spec does not: across Bardo *free* means that something costs nothing, and this scene is paid for. *Look* is what a picture is drawn in, *brief* a product's or an ad's, *request* what the user writes in the scene chat, *review* the user's, *source* a source video or a sheet's, *draft* a cheap clip; the terms below avoid them.

| Term | Meaning |
| --- | --- |
| **Custom scene** | A scene of kind *custom*: a text model writes its **page**, a browser on the computer films it, and the scene shows that **filmed clip**. In every video but an ad. Never drawn or animated by a model, never a reference, a set, a bridge or follow-on frame, or a thumbnail background; unlike a composed scene, writing it is paid. On screen: *Custom* / *Livre*. |
| **Scene code** | The text a model wrote that a scene is made from, kept with the scene: a page for a custom scene, and a script for a 3D scene (#733). Shared term. |
| **Page** | The scene code of a custom scene: one HTML document with its styles and shapes inside, moved by CSS animation, at most 12,000 characters. |
| **Subject** (custom scene) | What the scene must show, in the user's or the planner's words, at most 1,000 characters. On screen: *What it shows* / *O que mostra*. |
| **Page contract** | The fixed English instructions a page is written under, with a version number kept on each page. Bardo's, not a template the user edits. |
| **Frame check** | The step in which a model that reads pictures is shown frames of what its scene code made, with the subject and what the free checks found, and either accepts it or says what is wrong. The writer, when it checks its own scene, answers the corrected scene code with it; a **checker** of its own (*AI checks*, #787) answers what is wrong and no code, and the writer corrects. Shared with 3D scenes. On screen: *Checking the frames* / *Conferindo os quadros*. |
| **Correction** | A new scene code from the writer: in its own frame check, after a checker's, or after a page that was refused or could not be drawn. At most two for each time the scene is written. Shared. |
| **Change note** | What the user asks to change in a scene made from scene code, in their own words. It starts a new writing from the current code. Shared. On screen: *Ask for a change* / *Pedir uma mudança*. |
| **Filmer** | The part of `bardo-media` that films a page: it finds the browser, starts it behind the guards, holds the page's clock and hands frames to the sidecar. |
| **Filmed clip** | The clip a filmer made from a page, with the **fingerprint** of what it was made from and the browser that filmed it. |
| **Test page** | The page Bardo films to decide whether a browser may be used. |
| **Scene writing** | Who writes and corrects scene code: a choice under *Who does the work*, by default *Same as text*. On screen: *Scene writing* / *Escrita de cenas*. |
| **Propose custom scenes** | A setting of a channel and of a loose video's settings: whether the planner may propose them. Off until the user turns it on. |

## Where it lives

- **Scenes stage.** A scene's inspector offers *Custom* among its kinds, then *What it shows*, the estimate and *Write it*. Once made: the clip and *Play*, who wrote it, who checked it and how many corrections it took, the numbers on screen with where each comes from, *Ask for a change*, *Write from scratch*, and the page's text to read and copy. The stage's header counts *To write* and *To film*, with *Write custom scenes (n)* and *Film now (n)*.
- **Channels screen** and a loose video's settings: *Propose custom scenes*, beside *Propose composed scenes*.
- **Settings › Who does the work**: *Scene writing*.
- **Settings, Custom scenes**: the browser: those found, each with the result of its test, *Automatic* or one of them, *Use another…* for a path, *Test again*.
- **Clips stage.** A custom scene counts as done once its clip is up to date, and says *Written for this scene, never animated*.
- **Edit.** The clip plays as a composed clip does; the inspector says *Custom* and offers *Open in Scenes*.
- **Costs**: purpose *Custom scenes*. **Jobs**: *Custom scenes* (writing) and *Filming*.

## The scene kind

`SceneKind::Custom` (code `custom`) joins drawn, product in use, product shot, end card, found and composed. It is not a design of the composition: a composition is typed data that Bardo draws, and that promise of ADR-0057 stays whole. The design code `free` that ADR-0057 reserved stays reserved and is never given a meaning.

A custom scene:

- **is offered by hand in every video but an ad.** An ad's claims check would not read it and the product may never be drawn by a model (ADR-0040), so an ad's kinds, plan request and schema do not change. A highlight (ADR-0065) has no scene plan, so none there.
- **is undrawn.** `Scene::is_undrawn` is true for it, so everything that keeps a composed scene away from image and video models keeps this one away: animation, clip edits, the scene chat, references, sets, follow-on clips, bridges (refused with the reason, on the panel and again in the job), thumbnails. Its frames do go to who checks them, and to who writes the scene when that is another model and has to correct it (*Who writes*), and to no other model.
- **is not free.** Today `is_undrawn` also stands for *costs nothing* in the estimates. #741 lists every caller in its PR and gives the estimates a predicate of their own.
- **keeps what it had.** The drawing, clips, found media and composition the scene had stay on it, unused; turning it back shows them and costs nothing; turning it custom again shows its last page and clip.
- **plays its clip in the cut** as a composed clip: from its start, for the scene's length, the last frame held where the cut shows it longer, no motion on stills, whole with bars in a render of the other shape, transitions and the finish as any clip.
- **is no footage.** The clip is the scene's, not an item of the media bin, and a footage map (#477) never lists it.
- **counts** in the variety notice's share of kinds (#476), and its word times count as changes of picture for the pacing check (#475).
- **does not turn the synthetic-content disclosure on** by itself: it is a graphic, as a composed scene is.

### Its states

| State | When | What the user can do |
| --- | --- | --- |
| *To write* | it has a subject and no page | *Write it*, or another kind |
| *Writing* | its job runs: *Writing*, *Filming the frames*, *Checking the frames, correction 1 of 2* | cancel |
| *Stopped* | a writing ended before its verdict: cancelled, an answer lost (the writer's or the checker's), a model that cannot answer (its key, its credits, its budget, or no longer offered), the browser unable to run, or brought back by a backup | *Go on*, with what is left of the estimate; *Write from scratch*; *Discard the change*, where the scene has a clip or another kind to go back to; or another kind |
| *To film* | it has a page, and no clip or one whose fingerprint differs | nothing, or another kind: filming is free and starts by itself; *Film now* after a stop or a failure |
| *Words changed* | the narration's words the page waits for are no longer the ones it was written on | *Film it with the new words*, *Ask for a change*, or another kind |
| *Review* | a newer version waits beside the one in use | *Use new* or *Keep current* |
| *Ready* | its clip is up to date | |
| *Made by a newer Bardo* | its page is of a newer format or contract | its clip plays; nothing to edit |

*To write*, *To film* and *Words changed* hold the Scenes stage and the render, as *To compose* does; so does *Stopped* on a scene whose kind is custom and that has no clip in use yet. A scene whose change was stopped keeps its clip in the cut and holds nothing. *Write custom scenes (n)* takes the stopped ones up too, never starts one over, and says how many of them lost an answer and may be charged twice. When a clip cannot be filmed again (no browser passes on this computer, the page no longer passes Bardo's own reading of it, or its clip takes too long on this computer), the scene says why and offers **Keep this clip**: the clip is taken as it is for what the scene wants now, and holds nothing until something changes again.

## Proposed by the planner

After #474, whose rules it extends. *Propose custom scenes* is **off for every channel**, new and old. A design is free; this is paid, takes a browser, and nineteen in twenty is the best case measured. The user turns it on knowing that.

With it on, the plan's request and schema gain custom scenes only if *Scene writing* has a model that can answer (its key saved or its plan ready), the model *AI checks* names can too, and a browser has passed its test on this computer. Otherwise, with it off, and in every ad, the request is byte for byte what it is without them.

- The rules, a fixed block after those of composed scenes: use *custom* only where the narration explains something that has to be seen moving or exact, and no design shows it; never for a map, a flag, a real person or a brand's logo; never two in a row and at most one scene in five; write `subject`, one to three English sentences on what is seen and what each part does; and always write the scene's image prompt as well.
- The schema gains a scene's optional `custom: { subject }`. A scene that has both `composed` and `custom` is composed. A subject that is empty or over its limit makes a drawn scene. The plan grows by at most 120 tokens a scene and about 20 usually.
- **The plan writes no page and spends nothing on one.** A proposed scene arrives *To write*, with its subject to read and edit; the user presses *Write custom scenes (n)* after seeing the estimate, or turns any of them back to drawn.

## The page contract

It starts from `spikes/html-scenes-probe/scenes/contract.md`; that file and the twenty briefs beside it are the starting fixtures. Version 1 says, besides what that file says:

- **Something is on screen by 0.5 s**, and everything has settled 0.3 s before the end. Motion that goes on is for shapes that hold no text.
- **What is drawn beside a number is in proportion to it**: a bar, a level, a distance, a share.
- **No maps, coastlines, borders, flags, logos or likenesses of real people.** Asked for one, the model answers that it cannot, with its reason, instead of a page. Maps come from elevation data in 3D scenes (#735); the panel says so.
- **Text is in the page.** The CSS property `content` may only be empty. A number that counts up is a composed scene's *key number*.
- **Typefaces**: the display and the text face of the video's graphics by name (*Poster*: Anton and Poppins), Barlow for running text and JetBrains Mono for code.
- **Nothing flashes** more than three times in a second.

The request of a writing holds the contract filled in (frame, room, faces, language), the scene's subject, its narration as numbered words, and, with confirmed dossier entries, the `<entries>` block of composed scenes. Narration, subject and entries are marked as data, with `<` escaped. **The same holds for every later call**: the page goes as Bardo wrote it out again, without comments, and the page, the findings (which quote it) and the change note are marked as data; the instructions say that words seen in a frame are part of the scene and never addressed to the model.

The answer is JSON by schema: either `cannot` with a reason, or `page` and `numbers`. Every answer that brings a page, a corrected one included, brings its own `numbers` with it. `numbers` lists every number on screen with its origin: a word of the narration, an entry's number, or *scale* (an axis mark, a count, a step). See *Numbers on screen*.

## Writing it

The writer is one state machine in `domain`, with no knowledge of what makes the pictures; a **maker** gives it three things, behind a port: read this scene code (or say why not), give me these frames and their faults, make the clip. A maker fails in two ways, and says which. **The code cannot be drawn** (too heavy, or an error of its own) is the code's fault and is treated as a refusal. **The maker cannot run** (no browser that passes) is not, costs nothing, and leaves the writing *Stopped* where it was. When a frame does not come, or the browser dies, twice, the filmer ends that browser, starts the same program afresh and films the test page alone: if that comes, the page is at fault, one that kills its browser included. The filmer is the maker of custom scenes; Blender is the maker of 3D scenes.

1. **Write.** The model answers a page, or *cannot*. *Cannot* ends the writing with the reason; the call is paid.
2. **Read.** Bardo parses the page and refuses what is not allowed (*Reading the page*). A refused page costs a correction: the reasons go back to the model with the page and with no frames. A page the browser cannot draw, or whose clip would, by its six frames, take too long (*Limits of a page*), is refused the same way. An answer that does not read as the schema asks counts the same.
3. **Take frames.** The filmer takes six, at 10%, 30%, 50%, 70%, 86% and 98% of the scene's length (the first never later than 0.5 s), each 1,024 pixels on its longest side, and runs the free checks. This is not the clip yet.
4. **Check the frames.** The model gets the subject, the narration's words with their times, the page, the six frames each with its time, and what the free checks found. It answers `right`, or what is wrong. When the writer is who checks, the same answer brings a corrected page with its `numbers`; a checker of its own answers no page, and is not told that it wrote one. It is asked first whether what is drawn is true (does the crank turn the piston, do the lines cross where they should), then whether everything is in its place, readable and on time. An answer of *right* beside a finding of the free checks is kept, and the finding is shown to the user.
5. **Correct**, at most twice, back to step 2. After a checker of its own, a correction is a call to the writer, with the subject, the narration's words, the page, the six frames and the findings: the checker's and those of the free checks, as data. It answers a page and its `numbers`, or *cannot*.
6. **After the second correction** the frames are checked once more, for the verdict alone.
7. **Film** the accepted page into its clip.

**The first version of a scene is used as soon as it is made**, as a first picture and a composed clip are: the user asked for it, sees it there and can turn it back for free. Every later one waits for the user: *Use new* / *Keep current*.

**Still wrong after two corrections**, or *cannot*: nothing more is paid. The scene goes back to the kind it was before (a proposed one becomes drawn, with the image prompt the planner wrote, and waits as any scene to draw). The last page and the six frames already taken are kept on the scene as an attempt: *This did not come out right*, with what is wrong in one sentence each, *Use it anyway*, *Ask for a change* and *Discard*. Its clip is made only on *Use it anyway*. A last page that was refused leaves only the reasons. When the writing was a change to a scene that already had a clip, the scene stays custom, its clip stays in use, and the attempt is shown the same way.

**A change note** starts at step 1 with the version the user asked it on (the one in use, the one waiting, or the attempt), its six frames and the note in place of a blank start; two corrections at most again; the result always waits for review, takes the place of a version already waiting, and on a scene that went back to another kind turns it custom only when used. It shows its estimate first and keeps no conversation: the note is stored with the version it made. The scene chat (ADR-0049) is not offered here: it proposes ways of editing a picture or a clip with a model that draws, each with its own price, and here there is one way and one price.

*Write from scratch* starts from the subject alone.

### Paid once

- Each call is written down before it is sent and is never sent again by itself (ADR-0030). An answer is saved before anything is done with it.
- The **writing record** keeps the scene, the subject or note, the page as it stands, how many corrections are spent and which call is next. A job stopped between calls takes up at the next one: a page already paid for is never written again, and frames are taken again for free.
- A lost answer, and a job cancelled while a call is out (ADR-0034), leave the scene *Stopped* with *The answer was lost and may have been charged*, whichever of the two models was asked. *Go on* sends that call again, to the model it belongs to: a check to who checks, a correction to who writes, from the last page, or from the subject when the first call was the one lost. A correction the record says is owed is the writer's even when *AI checks* has been changed since.
- **A checker that cannot answer** (no key, no credit left, its budget reached, or a model no longer offered) leaves the scene *Stopped* too, with its reason and with the page already paid for kept. Nobody else judges the frames in its place, the writer included, unless the user changes *AI checks* and presses *Go on*. What can be known before the first call is said then, and nothing is sent.
- *Go on* shows what is left of the estimate and goes through the cap and the budgets again. **The limit counts answered calls: four when the writer checks, six when a checker of its own does** (the page, three frame checks and two corrections). A lost one is recorded in Costs at its usual size (ADR-0030) and is not among them, so a user who goes on after a loss may pay above the highest figure, and *Go on* says so.
- A browser that fails costs nothing: the filmer tries again by itself (*The filmer*), and if it cannot, the writing is *Stopped* with the reason.
- One writing per scene at a time (`Work`, as the scene chat's); the scenes of a job one after the other. It is refused while the plan is stale (#262), or while another job draws, animates, writes or films scenes of the video.

### What it costs

First guesses, at Claude Opus 5.6's US$ 4 in and US$ 20 out per million tokens, to be replaced by what the real-key check of #741 measures:

| | Tokens in | Tokens out, thinking included | US$ |
| --- | --- | --- | --- |
| Writing the page | 2,000 | 5,000 | 0.11 |
| A frame check that accepts | 13,000 | 1,500 | 0.08 |
| A frame check that corrects | 13,000 | 5,000 | 0.15 |
| **Right at once** | | | **0.19** |
| **Usual** (the spike's rate: 0.85 corrections, 1.85 frame checks a scene) | | | **about 0.32** |
| **At most** (three frame checks, two of them correcting) | | | **about 0.50** |

That is with one model for both. With a checker of its own, each correction is a call apart: the check costs what one that accepts does, whatever it finds, and the correction has the same page, frames and words to read.

| | Tokens in | Tokens out, thinking included | US$ |
| --- | --- | --- | --- |
| A frame check, whatever it finds | 13,000 | 1,500 | 0.08 |
| A correction by the writer | 13,000 | 5,000 | 0.15 |
| **Usual** (0.85 corrections, 1.85 frame checks) | | | **about 0.39** |
| **At most** (three frame checks, two corrections) | | | **about 0.65** |

With a checker at half the price (GPT-6.2 Sol's in `rates.toml`) about 0.31 and 0.53. Each call is priced with the model it goes to, and the estimate names both providers when they are two.

A change note adds the six frames of the current clip to its first call, about US$ 0.04, so its highest figure is US$ 0.54, or US$ 0.69 with a checker of its own.

The panel shows the usual and the highest of the models in force: *About US$ 0.32, at most US$ 0.50*, and, with a checker of its own, who checks. The whole-video estimate counts the usual figure for each scene *To write* and what is left for each one *Stopped*; the spend cap and the budgets are read against the highest before each scene starts. As everywhere, going over asks the user first, with that figure, and halts a run ahead; asking before the first call keeps a scene from being left half made. The spike's frames were full size; at 1,024 pixels they should take about half the tokens, so the figures err high. As for a plan, the sizes are padded guesses and not limits a provider enforces. A plan request (Claude's, ChatGPT's) is recorded at US$ 0 with its value, as always. Cost purpose: *Custom scenes*, for every call of a writing.

### Who writes

*Scene writing* is a kind of AI work of its own (ADR-0061): **Same as text**, the default, or a provider and model of the text catalog that reads pictures. The reason ADR-0061 asks for: how often a page comes out right belongs to the model that writes it, and this work needs one that reads pictures, which writing a script does not.

**Who checks the frames is *AI checks*** (#787, ADR-0061 point 13), the video's, else its channel's, else Settings'. *Same as the writer*, the default, means the *Scene writing* model here, and not the text model. A model named there takes over the frame checks alone: it never writes or corrects a page.

- The *Scene writing* model writes the page and every correction. With *Same as the writer*, or with that same model named, it does the frame checks too, and a check that finds something wrong brings the corrected page in one answer. The quick models are not offered for either.
- The provider's own route applies (key or plan), with its switches. The Google AI plan takes no pictures, so a writing never starts there, whichever of the two models would need it (a correction carries the frames too): it goes by the rules of a request the plan cannot take (`docs/spec/openai-and-google.md`), before the first call and not after it.
- Nothing switches provider or model by itself. The page keeps who wrote it and who checked it, and a change note is written and checked by the choices in force on the day.
- When #607 lets a video choose its text model, *Same as text* follows the video's.

## Reading the page

Bardo does not search the text for bad words; a page can be written around that. It parses the page with a real HTML parser and a real CSS parser and keeps only what it knows. **What the browser gets is written out again by Bardo from what it parsed**, without comments and never as the model's own text, so the two cannot read it differently.

- **Elements**: the document's own, `meta charset`, `style`, plain text and layout elements (`div`, `span`, `p`, headings, `b`, `i`, `strong`, `em`, `br`, lists, tables), and SVG's shapes, text, groups, gradients, clips, masks, patterns and markers. No links, media, frames, forms, embeds, `foreignObject`, SVG `use`, `image`, `a`, or SMIL.
- **Attributes**: `class`, `id`, `style`, `lang` and the geometry and paint attributes of those SVG elements. No event handlers, no address of any kind.
- **CSS**: `@keyframes` is the only at-rule. Properties and functions are allow-lists. `url()` takes `#id` of the page alone. No `@import`, `@font-face`, `@property`, `image-set`, `attr`, `element`, `env`, `:hover`, transitions, or scroll and view timelines. `content` is empty or refused.
- **What is the filmer's to set**: a page that declares `--wN`, `--end` or a colour's variable, uses `!important` or `animation-play-state`, or changes `display` inside `@keyframes` is refused. Each would put its motion out of the filmer's hands: a word's time replaced, an animation running on, one born after the clock was taken.
- **What the lists settled** (#740, `crates/media/src/filmer/read`): `font-family` names the contract's families and nothing after them, no `serif` or `sans-serif` to fall back to; a list's marks are plain ones (`disc`, `decimal`), since others write characters no reading sees (an ordered list still numbers its lines by itself, which *Numbers on screen* has to count); no `will-change`, `backdrop-filter`, `cursor` or `resize`; at most 64 elements, or brackets in CSS, one in another; a page whose written form does not read back as itself is refused. A refusal names what was found, on one line and cut short, since it goes back to a model.
- **Selectors**: elements, classes, ids, `*`, descendants, children and siblings, `:root`, `:nth-child` and its like. No other pseudo-class, and of the pseudo-elements `::before` and `::after`, in either spelling.
- **Words**: when a page first comes in, a `--wN` the narration does not have is refused, since its element would show from the start. From then on `--wN` is a **slot** of the page, kept with a map from each slot to a word of the scene (its index and folded text). Later readings hold the page to its map, not to the count of words.
- **Text**: every character is one that all the contract's typefaces have; only the contract's families are named.
- **Size**: 12,000 characters, 2,000 elements.

### Limits of a page

What cannot be read is measured in the browser, on the six frames: more than 200 animations, or a clip that at the pace of those frames would take more than ten times its own length, and the page cannot be drawn. A clip that passes twice that while it films is stopped with the same reason: inside a writing, where the page was already accepted, that ends it as *did not come out right*, with no further call and only the reasons kept; when a clip already made is being filmed again, the scene keeps the one it has and says that it cannot be filmed again. `backdrop-filter` is refused outright, and `filter` and `mix-blend-mode` are counted within that pace. **There is no memory limit** (#740): without unsafe code a Job Object can only be given a working-set limit, which moves memory to the disk and stops nothing. What holds instead is the size of a page, the count of its animations, the pace, a deadline on every call, and a browser that is ended whole; one that runs out of memory ends by itself, and the page is refused as one that ends its browser.

An unknown name refuses the page with that name; nothing is silently dropped, because a page with a hole in it is worse than one refused. #740 fixes the lists so that the spike's twenty final pages pass, but for the counter in the password scene, and each hostile page of the spike does not.

A page is read again every time before it is filmed: one from a package, a backup or an older Bardo is as untrusted as a new one. If the lists got shorter meanwhile, the scene keeps its clip and says that it cannot be filmed again.

## The free checks

Run in the browser, on the settled page unless said otherwise, by Bardo's own code through the protocol (the page's scripts stay off): text outside the room; text over text; text under 34 px as seen; an animation that ends after the last 0.3 s; endless motion on an element with text; nothing drawn by 0.5 s (read from the pixels of the first frame); text drawn by a typeface that is not Bardo's. With them goes one from *Numbers on screen*: a number with no origin. They are findings for the frame check, not refusals, and those left at the end are listed on the scene.

When a page is filmed again (new timings, new colours) they run again and nothing is paid: a new finding shows as *Check this scene: …* with *Ask for a change*.

## Numbers on screen

A page states things about the world as a composition does, and Bardo can read its text: the numbers in it are read as tokens in the video's language, by the rule of composed scenes (a whole run of digits with its separators, never part of one).

- A number on screen that `numbers` does not list, one said to come from the narration that its words do not hold, or one said to come from an entry that does not hold it, has **no origin**: a finding for the frame check, and shown on the scene if it stays.
- One marked *scale* is listed on the scene as *Not from the script*, and is not a finding.
- **With a dossier that uses *Real facts* and has a confirmed entry**, the value check's flags apply to every number that is not *scale*: *unbacked* (no confirmed entry named, the narration alone included), *myth shown as fact*, *not in its entry*. They show where a composed scene's do (the scene, the stage's count, the render review), run again when entries change, and lock nothing.
- Nothing checks that a drawing is true to its number, or true at all, but the frame check and the user's eyes. The guide says so.

## The filmer

### The browser

- **Found** in their usual places: Edge, Chrome, Brave, Helium. *Automatic* uses the first in that order that passes, so Edge on most computers. Any other browser built on Chromium can be given by its path. Opera is left out by name, by path too, until a later version is measured: it loses an animated outline now and then, so a test page can pass and a scene fail.
- **Offered only after it films the test page.** The page has text in Bardo's typefaces, a path that changes shape and an animation on a word, and Bardo compares pixels at three times, with a tolerance. The first page a browser opens may be given up and is opened again, up to four times (Helium).
- **What failed is said by step**: *did not start* (its sandbox cannot start is this one too; Bardo never turns the sandbox off to get through); *did not open its control channel* (some workplaces switch remote debugging off by policy, which Bardo cannot change); *opened no page that answers*; *drew the page wrong*; *could not be kept off the network*; *took too long*.
- **The network guard is tried, not assumed.** A browser ignores a flag it does not know without a word, and a computer's policy can overrule a proxy. So the test also opens a handful of the spike's hostile pages with only the first guard on, against a listener of Bardo's on the loopback address. One knock and the browser is not offered.
- **Tested again** when its version is not the one that passed, and once each time Bardo runs, since a computer's policy can change without an update: before the next filming, by itself and for free. A clip already made is never outdated by a browser's update.
- **When the chosen one fails**, the job stops with the step and a link to Settings. *Automatic* tries the next one found; a browser the user picked is never swapped for another.
- **When none passes**, *Custom* stays in the list of kinds, disabled, with the reason and what to do (update Edge, or install Chrome); the planner is told nothing of custom scenes; nothing else in Bardo changes. Scenes already made keep playing.
- The choice, the paths and the test results belong to the computer: never in the settings file, a backup or a package.

### The guards

All four, always, on top of the reading above. Each is there because another alone let something out in the spike, or may after an update:

1. **No network in the browser**: names resolve to nothing and the proxy does not exist, the loopback address included. The one that held alone.
2. **Every request intercepted** and refused, but for the page itself, served from an address of Bardo's own making, and Bardo's fonts, which are data inside it.
3. **A content policy** that allows inline styles and Bardo's fonts as data, and nothing else.
4. **The page's scripts off.**

And around them: the browser's sandbox on; an empty profile made for the run and removed after, never the user's; no window and no sound; a browser already open left alone; the page never written to disk nor opened as a file. The page is also served with a permissions policy that gives it nothing of the computer: no screen capture, camera, microphone, clipboard, place or list of fonts. A page asking for the screen gets nothing even with every guard off, since a browser with no window has nobody to choose what is shared; a test holds that.

**No port is opened** (#740). The browser is driven over two pipes it inherits (`--remote-debugging-pipe`), with no unsafe code: nothing another program can find or connect to. On Windows a program Bardo itself starts in the instant between making the pipes and starting the browser (ffmpeg, a plan run) inherits a copy; it is a program Bardo chose and knows nothing of them, and Bardo watches the browser's process rather than the pipe to know that it ended.

### The clock and the frames

- Animations start paused, by a style of the filmer's. Once the fonts are in, each one's time is set for each frame, and the frame is taken. Frames are taken in the order they play, dealt among up to four tabs of one browser, each in a window of its own.
- 30 frames a second, in the frame's size (1080 × 1920, 1920 × 1080), for the scene's length, as JPEG at quality 95, piped to the sidecar and encoded as a composed clip is (OpenH264, 8 Mb/s, BT.709). The page's text never reaches an ffmpeg argument.
- **Every call has a deadline.** A picture that does not come in 5 s is asked for once more; then the clip starts again in a new browser, once; then the maker says which of its two failures it was (*Writing it*).
- **Nothing is left behind.** The browser and all it started end with the job, a cancel, a failure or Bardo itself (the Job Object that plan runs use on Windows, joined before the browser can start a child, or checked for strays after). The profile is removed when the job ends; one left by Bardo being killed is removed at the next start.
- About as long as the clip plays: 5 to 7 s for five seconds on a four-processor runner. No graphics card.
- Frames are the same to the eye between browsers and systems, not to the byte. Tests compare with a tolerance (a pixel is off when a channel differs by more than 40 of 255, at a quarter of the size; at most 1% may be).

### When a clip is filmed again

The **fingerprint** is of the page as stored, the five colours of the video's graphics, the frame the page was laid out for (kept with it, never the video's present one), its map of slots, the times in milliseconds of those words, and the scene's length. When what the scene wants differs, it reads *To film*, and filming starts by itself wherever composing would: free, in the background, never while a job of the scenes runs, and never by only opening a stage.

- **A new narration of the same text** moves the word times: filmed again.
- **The channel's colours change**: filmed again, and the graphics form counts these scenes with the composed ones. A video pinned to its graphics is not touched.
- **The channel's typefaces, corners or line weight change**: not filmed again. The page was laid out for the faces it names; the scene says *In the typefaces it was written with*, and *Ask for a change* is there.
- **The words themselves change** (a scene's edges moved, a version): *Words changed*. Bardo never moves an entrance to another word by itself. *Film it with the new words* points each slot of the map at the word now in its place, the last word for a place past the end. The page's text does not change. A request that carries the page later carries its map.
- **The video's shape changes**: a page is laid out in pixels, so it cannot follow. The fingerprint does not move: its clip plays whole with bars, holds nothing, and the scene says so; *Write from scratch* makes one in the new shape.

## What is kept

With the scene: the subject; the page, its format (1), its contract's version, the frame it was laid out for, the typefaces it names and its map of slots; `numbers`; who wrote it, who checked it, how many corrections, the findings left, the change note it came from; the filmed clip with its fingerprint and the browser's name and version. The same again for a version waiting for review; an attempt keeps its six frames in place of a clip. No history beyond those: a page replaced is gone, with its clip.

The page is kept as the model wrote it. A page of a newer format or contract is kept untouched as *Made by a newer Bardo*. A change to the contract touches no page already written.

## What travels

| With | Page and subject | Filmed clip |
| --- | --- | --- |
| A version in another language (ADR-0023) | copied; entries remapped; each slot of the map moves to the proportional word, as a cue does; the scene reads *Text in the source language* and *Words changed*, and *Ask for a change* is filled in with a note that asks for its texts in the new language | filmed again once the user settles the words |
| A project package (ADR-0048) | yes, entries under their new ids; read as hostile before it is ever filmed | yes: it plays on a computer with no browser that passes |
| A backup | yes | yes |
| A move (ADR-0047) | yes | yes |
| The settings file | *Propose custom scenes* with the channel; *Scene writing* with the other choices of who does the work | |

A writing under way travels with a backup only, and comes back *Stopped*. Deleting a scene, a plan or a video deletes its pages, attempts and clips. Planning again replaces the plan's custom scenes: the confirmation says how many were paid for.

## In a run ahead

*Write custom scenes* is a new kind of next step (`docs/spec/run-ahead.md`), between planning and drawing. A run ahead takes it through the stage's own call, with its estimate, cap and budget checks. The run ahead's table has its row, and one for filming.

- A scene it wrote is **unseen**, with its findings and its flags beside it in the unseen list, until the user looks, edits or replaces it. This is what matters most here: the judge of the page was a model, and by default its own writer.
- A scene that did not come out right goes back to drawn, by the rule above, and the next step draws it. Its attempt is listed.
- *To film* is waited for, since filming starts by itself; if it was stopped or failed, the run ahead starts it again once, for free. *Words changed*, which every version in another language arrives in, halts as *Yours to do*.
- A writing that is *Stopped*, a lost answer included, halts it as *Job failed*. *Continue* does not press *Go on* for the user: a run ahead writes the scenes *To write* and passes over the *Stopped* ones, and while one of those holds the stage it halts as *Yours to do*.
- It never writes a change note, never uses an attempt and never writes a scene again.

## Shared with 3D scenes

3D scenes (`docs/spec/3d-scenes.md`, ADR-0067) are drawn by the user's Blender. What follows is designed here once, and that spec takes it as it is and says what its maker sets:

| Piece | One design | What each maker sets |
| --- | --- | --- |
| **The writing** | write, read, take frames, check them, at most two corrections, a last verdict; the first version used, later ones reviewed; *cannot*; back to the former kind when it does not come out right, the attempt kept as its code and frames, its clip made only if the user uses it; the two failures of a maker; *Stopped* and *Go on*; who writes and who checks, one model or two | whether the clip of an accepted code is made at once (a page's is) or waits for the user (one that takes minutes or hours); its contract; what *read* means (a page is parsed and rewritten; a script is measured and its imports and names checked, which holds nothing by itself) |
| **The frame check** | one request and one answer: subject, words with times, scene code, frames with their times, findings of the free checks; *right*, or what is wrong, with a corrected code and whatever its maker asks beside it when the writer checks. After a checker of its own, one request to the writer more: the same, with the findings, answered by the corrected code | how many frames and how large (six of 1,024 pixels for a page, three small ones in the Blender spike); its own first question |
| **The writing record** | the call written down before it is sent and whose it is, the state after each answer, taken up where it stopped | nothing |
| **The stored scene code** | the code, its format and contract, who wrote it, who checked it, corrections, findings, the note; kept by a newer format untouched; travels as above | what else it needs (Blender's version, assets with their basis, samples) |
| **The fingerprint** | code, colours, the frame it was made for, word times, length | what else changes its picture. A clip that takes minutes to draw waits for the user instead of starting by itself |
| **The change note** | the note, the current code and its frames; the estimate first; the result reviewed; no conversation | nothing |
| **Scene writing** and **AI checks** | one choice each for both kinds of scene, and the cost figures shown the same way | its own sizes and its own purpose in Costs |
| **Keep this clip** | when the maker is not on this computer | nothing |

**Not shared: the wall.** A browser brings a sandbox of its own, and the guards above close what it leaves open. Blender has none, so #733 needs one from the operating system. Scenes Bardo's own scripts draw from typed data (relief maps, turntables) have no scene code, no frame check and no change note.

An error a script raises when it runs is *the code cannot be drawn*, and its text goes to the model, as data, as the reason.

The state machine, the record and the port of a maker land with #741, written for one maker and holding no word about pages; #736 adds the second.

## Jobs, costs and limits

| Step | Paid | Model | Cost purpose | Limit |
| --- | --- | --- | --- | --- |
| Writing, checking, correcting | yes | *Scene writing*; the frame checks, *AI checks* | *Custom scenes* | at most four answered calls a writing: one page and three frame checks, fewer checks when a page was refused before its frames; at most six with a checker of its own, whose two corrections are calls apart |
| Filming a clip | no | none | none | one browser at a time, four tabs |
| Testing a browser | no | none | none | 60 s for its first start, 20 s after |
| Free checks, numbers | no | none | none | |
| Proposals in the plan | inside the plan | the planner | as the plan | 120 more tokens a scene at most, about 20 usually |

A correction spent on a page refused before its frames were taken replaces a frame check that corrects, so no path has more than four answered calls. With a checker of its own it replaces that check's correction, and the check is not made, so no path has more than six.

## Privacy

The provider of *Scene writing* receives what the text provider does for other work: narration, scene prompts and confirmed entries. New is what it gets back to look at: the page it wrote and frames of it. With a checker of its own, that provider gets the subject, the words, the page and the frames, and what it finds goes to the writer's. They hold nothing else of the user's. The privacy policy gains that line, in a new version, with #741. Filming sends nothing anywhere: the browser has no network.

## Testing

- **Domain**: the writing as a state machine over a fake maker (right at once; one, two corrections; still wrong; *cannot*; refused before the frames, once and twice; code that cannot be drawn and a maker that cannot run; stopped before and after every call; a lost answer, the first call's included, and *Go on*), at most four answered calls on every path, and six with a checker of its own; with one, each call sent to the model it belongs to, a checker that cannot answer, and *Go on* after *AI checks* changed; with *Same as the writer*, the same requests as if there were no such choice; the former kind given back; the fingerprint's inputs; words that hold, moved and past the end; number tokens and origins per language; the flags; the estimate, usual and highest.
- **Media**: the reading of a page (the spike's twenty pass but for the counter, every hostile one refused, a page written back and read again is the same; each way a page could take the clock or a word's time from the filmer refused); the guards one by one, with a listener for each way out in the spike's list, on Windows CI with Edge; a page that never finishes drawing leaves no process and no profile; a page over the pace refused; each step of the browser's test failing, against a stand-in, the network one with a browser started without its guard; six stored pages filmed and compared with stored frames within a tolerance.
- **App**: the kind turned on and back; every caller of `is_undrawn`; estimates that count it; cap and budget before a scene starts; *Keep this clip*; the plan's request byte for byte unchanged with the setting off, with no browser and in an ad.
- **Text model**: recorded fixtures for each answer (page, *cannot*, right, wrong with and without a corrected page, malformed) and each provider.
- **Checks that come with a slice** (`docs/spec/ai-qa.md`): `e2e/qa/slices/custom-scenes.toml`, lines `Q740`, `Q741`, `Q742`.
- **Real key** (#741): the spike's twenty briefs on each provider's model, the corrections each needed, and what each cost: about US$ 6 a provider, so it is a row of its own, off unless it is approved by name. The capture run itself makes one writing with a correction on each provider, about US$ 1 in all. The spike's own count, by Claude: 6 with none, 11 with one, 2 with two, 1 never. Judged by a reviewer that did not write them, since the spike's judge did.

## As built (#741)

What the slice settled, or does otherwise than the sections above:

- **`is_undrawn` still says only that no picture model touches a scene.** There is no second question beside it: the estimates of pictures and clips leave undrawn scenes out as before, and what writing the custom ones costs is counted on its own.
- **`<` in a page stays.** Narration, subject, note and entries go with every `<` escaped. A page cannot, or it would not be one: only a `<page` or `</page` inside it is, so that nothing in it closes the block it stands in.
- **The entries go only to who answers a page**: with the page, a correction, and the check of a writer that corrects. A check for the verdict alone, and one by a checker of its own, get none.
- **What a writing asks for.** The scene keeps its record from before the first call, so a job that could not start for want of a key, a price or a budget leaves the scene as it was, and not *Stopped*.
- **A change keeps the frame its page was laid out for**, whatever the video's is now. *Write from scratch* takes the video's.
- **The typefaces a page may name** are those of its video's pair and the two of the contract; the filmer has the faces of all four pairs, and draws the few signs a face lacks with one of its own that has them.
- **The next step** comes in this order: the custom scenes to write, the stopped ones included; the images to review; the images missing; the words that changed; the clips to film. Pages are written first because one that does not come out right leaves a scene to draw.
- **The Scenes stage counts a custom scene among the scenes that have their picture.** What it waits for has notes of its own (*2 custom to write*, *1 with new words*, *1 to film*). A version waiting for review holds nothing.
- **The pacing check** (#475) takes the time of each word a page waits for as an entrance half a second long, as an element of a composed scene is. What moves on a page without a word is not known to it, so it may list a page that moves on its own.
- **What a writing made has an id of its own**, on its page or its attempt, with the job and the time: what a run ahead leaves unseen is known by it, and a version in another language carries it with the page. Anything the user does with the scene marks it seen.
- **The spend cap in a run ahead's form** is read against the most the writing may cost, and the total it shows is the usual figure.
- **Retry from Jobs** goes on with a writing that stopped, but not one whose answer was lost: only *Go on*, which says that it may be charged twice. It leaves out the scenes that are another kind by now, or got a page meanwhile.
- **What a scene keeps as a custom scene is saved apart from the rest of it**, so that a job that saves its clip never writes over an answer that was paid for, nor the other way round.
- **A restored backup** fails the writing jobs that were under way in it: what they had still to pay may have been paid after it was made. The scenes read *Stopped* or *To write*.
- **A version in another language always asks about its words**, even when they fall on the same places or the page waits for none: its texts are in the source's language.
- **The files** of a custom scene are `filmed-<id>.mp4` and `attempt-<id>.jpg`, in the video's folder.
- Nothing ran with a real key. The cost table stands as estimated until the comparison of the twenty briefs is approved and run (`Q741.09`).

## As built (#742)

What the screens settled, or do otherwise than the sections above:

- **The field is called *What it must show*** (*O que deve mostrar*). *What it shows* is already the name of the row that picks the scene's kind, right above it.
- **Picking *Custom* changes nothing yet.** The scene becomes custom with *Write it*, or with *Save for later*, which leaves it *To write* for *Write custom scenes (n)*. *Cancel* closes the field. A scene that was custom before comes back at once with what it had, whatever the browsers do.
- **The browser is a tab of its own in Settings**, *Custom scenes*, with a tour and a guide page. *Scene writing* stays beside *AI checks* on *API keys*.
- **The test starts by itself**, once each time Bardo runs: when that tab opens, or the Scenes stage of a video that may have a custom scene shows its plan, or *Propose custom scenes* is switched on; and again when the browser picked was not in that test. One that ends with no answer is not repeated by itself. It is hidden and free. What it found is kept in memory; between runs only which version of which browser passed is.
- **Without a browser that passes, what is paid is off**, with the reason and the way to that tab: *Write it*, *Write the change*, *Go on* and *Write custom scenes (n)*. While the first test runs they are off too, and say so. What is free stays: turning the scene to another kind, *Save for later*, *Use new*, *Discard*, *Keep this clip*. A browser picked by hand that fails while another passes has words of its own: pick *Automatic* or that one.
- **A state for a clip that could not be made**, *Not filmed*, apart from *To film*: it says why, and offers *Film now* and, where there is a clip, *Keep this clip*.
- **What a writing leaves on a scene that is another kind by now** comes first in the inspector, above that kind's own sections, and shows in the grid as *Review custom*, *Stopped custom* or *Failed custom*, short enough for the list's column. Turning a scene to another kind marks what a run ahead left unseen there as seen.
- **A clip shows by one of its frames**, from four fifths of its length, where what it draws has arrived. *Play* opens the clip in the computer's player, as for a composed scene.
- **The price beside *Propose custom scenes*** is the most one scene may cost with the text model and the checker of that channel or video; without a price (a plan), the line says that it is told before writing.
- **The two figures come in the cost line of every paid step**, *about X, at most Y*, with who checks when that is another model. That of *Write custom scenes (n)* stands in full right under the stage's bar, not beside the button. The question before a step past the cap calls the highest figure *up to*, says what the step adds, and says that what is left of the video besides this step is the usual one (#978). It names the step and its scene.
- **Not saved** (#958): the subject typed and each change asked for are kept with the video under names of their own (`unsaved_text`), and go back to their scene alone. A change is known by the page of the version it is of, so it follows that version from review into use, and a notice keeps it once no version has that page. The subject of a scene that never was custom waits aside when another kind is picked. Nothing is written from a saved subject while another is typed.

## Not in this feature

- Custom scenes in an ad; a custom scene as a thumbnail; sound in a page.
- Maps, flags, logos, likenesses; pictures, footage or product images inside a page.
- Scripts, canvas or WebGL in a page; a page brought or edited by the user; a contract the user edits.
- Numbers that count up; text written by a style.
- A preview that moves while it is written, or in the editor; filming on a graphics card.
- A browser bundled or downloaded by Bardo; Firefox and Safari.
- A second opinion on top of the frame check: one model judges each frame check, the writer or the one *AI checks* names.
- Undoing to an earlier page.

## Acceptance

- With *Propose custom scenes* off, with no browser that passes, and in every ad, the plan's request is byte for byte as without this feature.
- No frame or text of a custom scene reaches an image or video model.
- No page reaches a browser before Bardo read it and wrote it out again, and none of the spike's ways out gets out on Windows with Edge.
- No path has more than four answered calls (six with a checker of its own) or a third correction, and Bardo never sends a call again by itself; a job stopped at any point goes on from the last paid answer.
- A page that cannot be drawn costs a correction and never leaves a scene with no way on.
- The panel shows the usual and the highest cost before the user pays, and asks again when the highest does not fit the cap or a budget.
- A scene that did not come out right costs nothing more by itself and never enters the cut by itself.
- New timings of the same words, and new colours, film the clip again for free; nothing films again because a browser updated.
- With no browser that passes, the kind says why and what to do, clips already made play, and nothing holds the render that the user cannot clear.
- When a job ends in any way, no browser process and no profile of it is left; after Bardo is killed, the next start removes the profile.
- Guide pages and tours in the same PR as each screen change; every interface style, all ten themes and the narrow shell (640 × 600); pt-BR and en-US; new terms in `docs/CONTEXT.md`; both changelogs.

## Slices

In order, one fresh thread each, each a sub-issue of #468.

1. **#740 The filmer** (after this spec; no screen, nothing paid): the reading of a page and its lists; finding and testing browsers; the guards; the clock, frames and clip; the free checks; deadlines and cleaning up; Barlow and JetBrains Mono beside the fonts `bardo-media` ships.
2. **#741 Written and corrected by the text model** (after #474, #504 and #740; draws only what the stage needs to compile): the kind, its states and storage; the writing, its record and the port of a maker; the contract; *Scene writing*; numbers and flags; estimates, cap and costs; filming again by the fingerprint; travel; the planner's proposals, whose setting is stored and off; the next step; the privacy policy; the real-key check.
3. **#742 On screen, and the browser in Settings** (after #741): the kind in the inspector with everything under *Where it lives*, the review and the attempt, *Ask for a change*, *Words changed*, *Keep this clip*; *Propose custom scenes* on the channel; *Scene writing* and the browser in Settings; guide pages, tours and Ask Bardo's catalog.
