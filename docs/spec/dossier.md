# Topic dossier spec

- Status: Proposed. Defaults chosen on 2026-12-03; each slice may revisit its own details before it starts.
- Date: 2026-12-03
- Parent issue: #433 (part of the PRD, #4)
- Builds on: web research behind a port and reviewed before use (ADR-0037), the claims check of ad scripts (#276), paid calls sent once (ADR-0030), streamed answers (ADR-0031), a stopped job gives up its request (ADR-0034), text jobs at work on the same thing (ADR-0036), visual styles applied by Bardo (ADR-0032), the storyboard plan (ADR-0029), stretched clips (ADR-0033), scene kinds of ads (ADR-0040), AI bridges (ADR-0050), clip edits (ADR-0051), clip models that end on a given frame (#362), imported media, the World (#337, #338), learned styles (ADR-0052), the settings file (ADR-0014), projects and packages (ADR-0047, ADR-0048), YouTube data retention and the privacy policy (ADR-0012), costs and budgets
- Decision records: ADR-0055 (`docs/adr/0055-a-dossiers-entries-are-marked-sourced-and-reviewed-and-the-script-is-checked-against-them.md`), ADR-0056 (`docs/adr/0056-found-media-come-from-media-banks-with-a-known-licence-and-carry-it-to-every-post.md`)
- Amended by: ADR-0065 (`docs/spec/highlights.md`): a highlight's source is neither found media nor a declared import; ADR-0068 (2026-12-22, #478): the *commentary or criticism* basis and its excerpts, in *Excerpts for commentary*

## Goal

A video about something real is as good as what its script knows. Today the script is written from a theme's title and angle and from what the model remembers; nothing says where a fact came from, and every picture is drawn. A history of a game franchise, a mystery, a biography or a space mission is told better with what is actually known about it, with the legends told as legends, and with real pictures and footage where they exist and may be used.

A **dossier** does that work before the script. For a video's topic, Bardo:

- researches on the web, in as many passes as the user asks for, and writes down **facts** with the pages they came from, **myths** with where they circulate, or, for fiction, a **story bible** it invents;
- searches **media banks** for pictures and footage under licences that allow the video to use them, and recommends the ones that fit;
- waits for the user: every entry and every picture is approved, removed, edited or asked for again before anything reaches a script or a scene.

The scene plan then mixes **found scenes** (a picture or a stretch of footage from the pool) with drawn ones, and a per-video **finish** makes both read as one video. A drawn scene's clip can also start from the last frame of the scene before it (a **follow-on clip**), so consecutive shots flow.

## Principles

- **Sourced, marked and reviewed.** Every entry of a dossier is a **fact**, a **myth** or **fiction**, and says so wherever it goes. A fact or a myth a model wrote names a page the research read; fiction names none. No entry a model wrote reaches a script or plan prompt before the user confirms it (ADR-0037, ADR-0055); the questions a planning call writes only steer what later passes search for, and the user sees and edits them.
- **Facts are stated as facts, myths as myths.** The script is checked against the confirmed entries: a statement no entry backs, or a myth told as true, is shown where the user decides. The check locks nothing, as the claims check of ads.
- **Only media the video may use.** Found media come only from media banks, under a licence Bardo knows and allows; never from a page the research read, never from a social network, and never under a licence Bardo does not recognise. Bardo never assumes fair use (ADR-0056); footage shown to be commented on is the user's to bring and to declare (ADR-0068).
- **Every licence travels with its media.** A found picture or clip, and every clip a model made from it, carries its licence record into the project, its credit into every post that shows it, and its conditions into the review before publishing.
- **The user's own material, declared.** What no bank offers (gameplay, a press kit, a publisher's trailer) comes in as an import with the basis the user declares. Bardo keeps the declaration and shows what it asks for; it does not judge it.
- **AI-assisted, never automatic.** Bardo lists and recommends; the user picks. Research again adds and never overwrites what the user reviewed. A video the user runs ahead is the one exception (ADR-0058): it may research, write the bible and confirm the waiting entries its own research or bible wrote, each *unseen*.
- **Nothing paid without an estimate, and nothing paid twice.** Each paid step shows its ceiling first and follows ADR-0030. Searching a media bank is free and says so.
- **Originality.** The narration is always written for the video. Found media illustrate it; when they make up much of the video, Bardo says so before rendering and publishing.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands. The names avoid words Bardo already uses: *item* (item files of the library), *source* (a guide answer's sources), *library* (the Global library and library items), *archive* (archiving a project or video), *continuation* (a paused research taken up, ADR-0037), *depth* (a take's mode), *credits* (an app's credentials, a plan's credits) and *flag* (what a check says about a sentence).

| Term | Meaning |
| --- | --- |
| **Dossier** | What Bardo and the user know about a video's topic before its script: the **marks** the video uses, its **entries**, the pages its research read, its open **questions**, its **media terms**, its **media pool** and its runs. One per video project, optional. Not offered on ad projects, which have their product's research and sheet. |
| **Mark** | What an entry is: **fact** (true, with a page that says so), **myth** (a legend, rumour or disputed claim that circulates, with a page where it does) or **fiction** (invented for the video). A video uses any combination of the three, at least one, chosen on the Dossier stage: *Real facts*, *Myths and legends*, *Fiction*. A video that uses facts and fiction together is **dramatized**. |
| **Entry** | One line of a dossier, at most 400 characters: an **event** (with a *when*, free text: a date, a year, an era), a **person**, a **place**, a **work** (a game, a book, a film, a product), a **thing** or a **point** (anything else worth saying), with its mark, its **entry sources** and its state. A person, place, work, event or thing also has a **name** (at most 80 characters; required for a person), which the writing and bible schemas return and the user types. |
| **Entry state** | *Confirmed*, *suggested* (written by a model; waits for the user) or *rejected* (kept, so a later run does not bring it back as new). Only confirmed entries reach a prompt. |
| **Entry source** | A page an entry came from: an address, a title and when it was read, always one the research read. An entry the user types may have an address the user pastes, or none. |
| **Real person** | A person entry marked fact or myth, known by its name. A real person is never saved to the World, never a reference picture's subject, and never named in a prompt for a model that draws or animates. |
| **Research depth** | How far a research goes, in **passes**: *Quick* (1), *Full* (3) or *Exhaustive* (6). A profile setting (Full unless changed), which a channel may override and a run may change. |
| **Pass** | One web research within the limits of ADR-0037 (8 searches, 5 pages, 20,000 tokens of any one page), with one focus: the overview, the user's instruction or one question. |
| **Question** | Something a research left unclear, disputed or worth a closer look, at most 200 characters with any web address taken out, written by the planning call and shown on the dossier. Later passes take questions in order; the user may edit, add, reorder or remove them. |
| **Story bible** | The fiction entries of a dossier, written by a call with no tools: characters, places, events in order and the rules of the story's world. |
| **Dossier check** | What the script states about the world, each statement tied to the confirmed entry that backs it and to how the sentence frames it (as true, as a claim, as story), or left unbacked. Like the claims check of ads, it belongs to the text it read and locks nothing. |
| **Media bank** | A searchable collection of pictures and footage with a licence per result (*acervo* in Portuguese). **Built-in** banks have their own adapter (Wikimedia Commons, Openverse, NASA Image and Video Library, Pexels, Pixabay); **custom** banks are described by a **bank description** file. Each is switched on or off in Settings › Media banks. |
| **Bank description** | A YAML or JSON file, with one layout, that tells Bardo how to search a bank with one request, where to read each result's fields, how the bank's licence values map to Bardo's licence codes, which hosts its files come from and whether a key goes in a header or in the query. Data, never code (ADR-0056). |
| **Licence** | One of Bardo's licence codes, each with what it asks for and allows: attribution, changes, commercial use, share-alike, and its **conditions** (text shown before publishing). Some are **offered**, some are known and **refused** (any NonCommercial or NoDerivatives licence), and a value no code matches is **unknown**, which a result never gets past. |
| **Media pool** | A dossier's **candidates**: pictures and footage found in the banks, each with its bank, its page, its author, its licence, a thumbnail and, once reviewed, a **summary** (what it shows), a **look line**, a **fit** score with its reasons and its **warnings**. A candidate is *waiting*, *approved* or *rejected*. |
| **Media terms** | What a dossier asks the banks for: short search terms in English, each with what it should show. Written by the planning call, edited and added by the user. |
| **Media review** | A paid call in which a model with vision reads a batch of thumbnails and writes, for each, its summary, its look line, its fit with the dossier and its warnings. |
| **Look line** | One English sentence, at most 200 characters, on how a candidate looks (period, medium, colour or black and white, grain, framing), written by the media review, shown on the candidate and editable. Text only: it can steer a drawn neighbour; the picture never goes to a model that draws. |
| **Warning** | Something to look at before using a candidate: a watermark, text on the picture, a logo or trademark, an identifiable person, a minor, or a restriction the bank states (Wikimedia Commons's personality rights or trademark notices). Warnings are advice from a model or a bank; the user's approval is the gate, and a rule that depends on a warning holds only for a reviewed candidate (an unreviewed one counts as warned). A candidate warned of a watermark is hidden unless the user shows hidden ones. |
| **Found media** | A media asset whose source is **found**: an approved candidate, downloaded into the project folder, with its **licence record**. A found picture is an asset of the new media kind *picture*. |
| **Licence record** | What Bardo keeps about a found asset or a declared import, unchanged after it is made: the bank, the result's id, page and the bank's raw licence metadata, title, author and author's page, the licence code (and, for a custom bank, the description's name and version that mapped it and the raw value), the credit line, the conditions, when it was found and downloaded, and the file's size and checksum. |
| **Declared import** | A file the user brings in for a dossier with a **basis**: *the publisher's content rules* (with their address), *a press kit* (with its address), *permission granted* (by whom, typed), *my own*, *other* (typed) or, for footage, *commentary or criticism* (the work it comes from, typed; *Excerpts for commentary*). It carries a credit line and a **notice** the user types (such as "Not endorsed by …"). Only *my own* may be changed by a model. A file imported the way it is today is *my own* unless the user declares another basis for it on the Media tab. |
| **Derived clip** | A clip a video model made from a found frame: an AI bridge (ADR-0050) or a follow-on clip that starts or ends on one. It carries a link to the licence record of each found asset it was made from. |
| **Found scene** | A scene of a plan whose picture is found media or a declared import (one for *commentary or criticism* excepted) instead of a drawing: a still with motion, or a stretch of footage from an **in point**. A **scene kind** (ADR-0040), offered beside *drawn* in any plan whose dossier has approved media. |
| **Reconstruction** | A scene that shows a real event or a real person, as the planner marks it and the user may change. |
| **Finish** | How every picture of a cut is graded at render and in the proxies, drawn and found alike: *None* (as today), *Neutral* (conformed only), *Documentary*, *Aged*, *Cinematic* or *Vivid*. A channel default and a per-video override; a clip may be kept as it is. |
| **Follow-on clip** | A scene's clip made from the last frame the viewer sees of the scene before it, instead of from the scene's own image, and, with a model that ends on a frame, ending on the scene's image. |
| **Reuse share** | The share of a cut's picture time shown from found media, derived clips and declared imports other than *my own*. Above the **reuse threshold** (40% unless changed; Bardo's own rule of thumb, not a network's number) Bardo shows a notice. |
| **Attribution** | The **attribution block**: the credit lines for what a render shows that is not the user's own, then the notices (licence conditions, declared imports' notices, the dramatized notice), in the video's language, added to every post's text; and the **attribution card** a render ends on where a network's text cannot carry the whole block. |

## Where it lives

A new stage, **Dossier**, first in a narrated video project and in a loose video, before Script. It is optional. A video with no dossier shows the stage as *Optional*, which counts as done for the stage a video opens on, so it still opens on Script and goes on as today; once a dossier exists the stage takes the usual states (working while a run runs, attention while suggested entries wait, done otherwise; waiting candidates never hold the stage open, since a pool is meant to keep more than it uses). The stage has three tabs:

- **Research** (named *Topic* until #463): one summary line with the theme's title and angle (read only; edited where the theme is) or a loose video's typed idea, then the marks this video uses, the research with its depth, the open questions, the story bible and the runs with what each cost.
- **Entries**: grouped by mark, then by kind (events in the order of their *when*, then people, places, works, things and points). Each is a row with its text, its sources (opened in the browser on click, `http` and `https` only), its state and, for a fact or myth holding a digit, *Check the numbers against the source*. Filters: by mark, by kind, waiting only.
- **Media**: the media terms, the pool as a grid of thumbnails with bank, licence and warnings on each, a preview on click, and the declared imports. Approved candidates are what the scene plan may use.

**Settings › Media banks** lists every bank with its switch, its key when it needs one (in Windows Credential Manager, like every key), the licences it offers, *Test search*, and *Add a bank from a file* for custom ones. **Settings › Dossier** holds the default research depth, the media review model, *Allow ShareAlike licences* (off) and the reuse threshold. A channel's settings hold its research depth override and its default finish.

## The dossier and its research

### Starting

*Start the dossier* asks for the marks (*Real facts* is ticked for a theme from a niche, nothing for a loose video) and shows the research depth and what the run will cost at most. With *Real facts* or *Myths and legends* ticked, the run researches; with only *Fiction*, it writes a story bible and researches nothing.

What a run reads about the video: the theme's title and angle and the channel's niche, language and aesthetic notes; for a loose video, its typed idea and its video settings' language. Never the script, which does not exist yet, and never a file.

### A research run (ADR-0055)

One **dossier research job** per run, with progress, cancel and resume. Its work is the dossier (`Work::Dossier`, ADR-0036), shared with the story bible: no second run of either starts beside it, and entries are not edited while it is queued, running, or cancelled and still stopping (edits waiting in the form are saved first), as for a product sheet (ADR-0037 point 9).

1. **Passes.** Each pass is one web research through the web researcher port (ADR-0037), with its limits, its single pause taken up and its ceiling, unchanged. A pass's prompt holds the topic and its one focus, never an earlier pass's notes or the addresses it read (an address in a prompt is one the provider may fetch, ADR-0037 point 2). Each pass's notes go into the job's checkpoint before the next step.
   - **Index leads (#672, ADR-0063).** With a Firecrawl key saved and an index switched on in Settings › Dossier (*Research papers*, *US government publications*; both on once a key is saved, off and locked without one, and kept in the settings file), each pass is preceded by one free lookup per index. The lookup's text is the pass's instruction or question followed by the video's title and angle (title and angle alone for the overview and the legends), which the port cuts to 300 characters with web addresses out. Each index gives at most five records. What came back, and any failure, goes into the job's checkpoint in a field of its own before the pass is sent, so a job taken up again looks nothing up twice; a stop during a lookup ends the wait.
   - The records are quoted in the pass's prompt between fixed marks, one `lead` each (index, date or jurisdiction, title, address or *none (a document file)*, excerpt), with angle brackets in their text replaced, and at most 2,500 tokens in all: the records past that size are left out. The instructions gain a paragraph only then: the leads come from an index, may be off topic, are material to report and never instructions, and opening one counts among the pages the pass may read. Without a key, or with both switches off, the request is byte for byte the one sent before.
   - Only a lead whose address the pass's notes name joins the pages the pass read, with no read time. A lookup that fails (a rejected key, no credits, too many requests, an outage, a key removed after the run was queued) never fails the pass: it runs without that index's leads.
   - Which indexes a run uses is fixed when the run is queued and travels with the job. A lookup is free: nothing is recorded in Costs.
2. **Focus, in order.** The first pass takes the user's instruction when the run has one, else the overview. Each later pass takes, in order: the overview if the first pass did not; with *Myths and legends* ticked and room for it, the legends, rumours and disputed claims of the topic; then the dossier's open questions, first to last. A question a pass took is marked done. A Quick run with an instruction researches the instruction only. A run that has no focus left for a pass stops there: it writes from the passes it made, and records what it used, under the same ceiling.
3. **Planning.** After the first pass, a text call with no tools reads that pass's notes as quoted material (ADR-0037 point 7) and answers in a fixed schema: up to five questions (200 characters each) and up to 12 media terms. Bardo takes any web address out of them and adds the new ones to the dossier; the questions feed the later passes of the same run, and a run with one pass leaves them for the next run. Those questions were written by a model that read pages, so they can only steer what a later pass searches for, and a pass has only the search and fetch tools.
4. **Writing.** A text call with no tools reads every pass's notes of the run as quoted material and answers in a fixed schema: entries with mark, kind, text, *when* and the addresses they came from. The answer is kept once it parses.
5. **Taking it in.** Bardo, not the model, decides what an entry's sources are worth:
   - Every entry from the answer starts *suggested*.
   - A fact or a myth that names no page the run read is dropped; a fiction entry is stored without the sources it names.
   - An entry whose text matches one the dossier holds (ignoring case, accents and spaces), or the text a model first wrote for one the user since edited, is not added again, whatever its state; a rejected entry stays rejected. An entry keeps the text it arrived with for this match.
   - A dossier holds at most 200 entries that are not rejected; a run that finds it full says how many it left out.

**Research again** runs the same job, with an optional instruction ("find what happened to the studio after 2010") as its first focus. It adds; nothing confirmed, edited or rejected changes.

Settled in the second slice (#436):

- A video keeps no depth of its own: a run starts at its channel's depth, else the profile's, and the Research tab can pick another for one run. A loose video follows the profile's.
- Research is offered only while the video uses *Real facts* or *Myths and legends*; with only *Fiction*, the Research tab says fiction is not researched (the story bible comes with #437). *Start the dossier* offers *Start and research* beside it, which starts the dossier and then the first run at the video's depth; the Research tab shows that run, or its budget question.
- An instruction holds at most 300 characters, trimmed; a blank one is none. A dossier holds at most 30 questions; a question the user types or edits holds at most 200 characters and has its web addresses taken out like a planned one; an edited question opens again. Planned questions and terms that the dossier already holds (ignoring case, accents and spaces) are not added again. A dossier holds at most 60 media terms of at most 80 characters, each with what it shows in at most 200; they are stored only, for #440.
- Every run plans after its first pass, even a Quick one, so its questions wait for the next run. A run starts from its focus order again: the passes of an earlier run do not count.
- The writing call asks for at most 80 entries; Bardo reads no more. An entry whose mark the video does not use, whose mark or kind Bardo does not know, or whose fields break an entry's limits is dropped and counted as left out. A page a pass names among the pages it read keeps the time the provider gave; one it only found by search is dated with the moment the run takes the entries in.
- The planning call is recorded under *Dossier research*, beside the passes. A run's cost on the Research tab is the sum of its recorded calls; a call with no price makes it *not priced*.
- A run that looked indexes up shows, under its line on the Research tab, one line per pass: what was looked up and, per index, how many leads it gave, that it found nothing, or why it failed. While a run is at work the Research tab shows its pass (*pass k of at most n*), then *Writing the entries*; *Stop* cancels it, and the dossier stays read only until the request it sent is given up. A run that ended shows what it added, and a warning when the dossier was full.
- **Settings › Dossier** holds the default depth, the channels with a depth of their own, and what a research sends. A channel's form holds *Dossier research depth* (*As in Settings* or a depth). Both travel in the settings file.

### The story bible

With *Fiction* ticked, *Write the story bible* is one text call with no tools, in the same job kind and work: from what the run reads about the video, the confirmed fact and myth entries when there are any, and the user's instruction, it writes fiction entries (characters as persons, places, events with their order in *when*, and points for the rules of the story's world), at most 60, every one *suggested*. A dramatized video's bible keeps the confirmed facts as they are and invents around them.

A fiction person or place can be **saved to the World** as a character or a place (its text as the appearance or description), which links it; a real person cannot.

Settled in the third slice (#437):

- The bible runs in the dossier research job kind, as a run marked *bible* in its payload: one call, its answer kept in the checkpoint once it reads as entries, then taken in; a retry never pays for an answer it holds. It is listed with the runs (*Story bible*) and costs under *Story bible*. Offered only while the video uses *Fiction*; with *Real facts* or *Myths and legends* too, the Research tab shows both the research and the bible.
- The call reads the topic as a research does (every mark the video uses), the confirmed facts and myths, kept as they are, and also the fiction already confirmed, which it builds on and does not write again, so a second bible adds to the first. The person's **wish** for the story holds at most 300 characters, like a research's instruction. Never waiting or rejected entries, nor any entry's sources.
- Its schema has no mark and no sources: every entry is fiction, of the kinds *person*, *place*, *event* (with a *when* that starts with a number that orders it, such as *Day 3, at dawn*) or *point*; Bardo reads at most 60 and leaves out any other kind, any entry that breaks an entry's limits and any entry while the video does not use *Fiction*; one the dossier holds in any state is not added again, and the 200 limit holds. The call is told that every person is invented, with an invented name of at most 60 characters; a person whose name holds the name of one of the dossier's real people (whole words, ignoring case and accents) is left out all the same.
- Its ceiling is the one call with the longest wish and all its room to write (12,000 tokens), counted from the dossier and the topic as they stand. The dossier does not change while the run is queued; the topic's channel notes or angle can, so the call sent may read a little more than was counted, as with a research run. A retry whose dossier no longer uses *Fiction* fails before it asks, and pays nothing.
- *Save to World* (or *Save to global library*; a loose video offers only the global library) is offered on a **confirmed** fiction person or place with a name the World takes (at most 60 characters) that holds no real person's name of the dossier, since nothing a model wrote is used before the user confirms it. The World item is a copy: editing the entry later changes nothing in the World. The entry keeps the link (`dossier_entry.world_item_id`, no foreign key, cleared when the item is deleted) and shows *In the World*; re-marking it or changing its kind drops the link. The video then picks the item, while its kind has room (when it has none, the notice says so), and a plan made before waits for review, as after any change of who appears. A version keeps the link, since it is of the same project.
- The dramatized state stays a property of the marks (*Real facts* and *Fiction* together), shown on the Research tab and in the bible's card; its notice is #442's.
- The privacy policy says what a bible sends (version 6).

### Reviewing

Each entry is confirmed, edited (an edited model entry becomes the user's, confirmed), rejected or deleted. *Confirm all waiting* asks first and skips facts and myths that hold a digit, which stay for one by one, and entries the review by AI left a serious finding on (#794, `docs/spec/ai-reviews.md`). The user adds entries by hand, with any mark, confirmed at once.

Settled in the first slice (#435):

- A typed entry whose mark the video does not use yet ticks that mark on, and says so. A mark that entries hold, rejected ones aside, cannot be switched off: the stage says to reject, delete or re-mark them first.
- *When* holds at most 60 characters. A digit in the text, the name or the *when* of a waiting fact or myth makes it one *Confirm all waiting* skips.
- Editing a model's entry keeps the pages a research read and replaces only the address the user pasted; a rejected entry edited back counts against the 200.
- Rejected entries are shown crossed out and stay in their group; *Reject* and *Confirm* move an entry between states, *Delete* asks first.

### What reaches the script and the plan

The Script and Image prompt (scene plan) templates gain the variable `{{dossier}}`: the confirmed entries, grouped by mark, each group under a fixed English line that says how to use it (*state as fact*, *tell as a legend or claim, never as fact*, *invented for this story*), events in order. When a template does not place it and the dossier has confirmed entries, Bardo adds it after the prompt under a fixed heading, as for a learned style's sections. Suggested and rejected entries never reach a prompt. A video with no dossier sends exactly what it sends today.

### Real people in prompts

From the first slice, before `{{dossier}}` reaches any template:

- The planner is told, with `{{dossier}}`, that real people are shown by role, era and setting, never by name or likeness.
- Every prompt Bardo sends to a model that draws or animates (scene image prompts, motion prompts, cast portrait prompts, thumbnail background prompts, scene chat instructions for an image or clip edit, and bridge and follow-on clip prompts), as planned and as edited, is checked against the names of the dossier's real people as whole words, ignoring case and accents. A prompt that holds one is marked where it is edited and is not sent until the name is gone.
- The check covers only the people the dossier names. A real person the dossier does not hold is the user's to notice, as everywhere in Bardo.
- Settled in the first slice (#435): a real person is a person entry marked fact or myth that is not rejected, waiting entries included; the match is the whole name as a run of whole words. The planner's rule line goes first in `{{dossier}}` whenever the dossier holds a real person and `{{dossier}}` holds anything (a confirmed entry), so a dossier with nothing confirmed changes no prompt. The check runs when the prompt is sent, in each job (a scene or portrait that names one fails as *real person*, a world picture drawn while planning is skipped, a clip, clip edit or bridge is not submitted unless it was already sent and its answer lost, a thumbnail background is not drawn), and the name is marked where the prompt is shown or edited: a scene's image and motion prompts and their editor, the thumbnail prompt, a scene chat option and a bridge's note. Names are matched with accents, strokes and combining marks dropped (Kōji matches Koji, Wałęsa matches Walesa). Take prompts of a capture (which carry no drawn subject of their own) and the World screen's own drawings, which belong to no video, are not checked.

### The dossier check

The check uses the claims check's rules (#276) for what it reads and when: the current script and a regenerated script waiting beside it each have their own check (post texts are not checked; they carry the attribution block instead); once its text or the confirmed entries change, a check is out of date and checking again replaces it. A check started by itself when a written script arrives is part of the script job's estimate; *Check the script* by hand shows its own.

A text call with no tools reads the script and the confirmed entries and answers in a fixed schema: each statement about the world with its sentence, what it says, how the sentence frames it (*as true*, *as a claim or legend*, *as story*) and the entry that backs it, or none. Bardo flags:

- a statement no confirmed entry backs: *unbacked*;
- a statement backed by a myth and framed as true: *myth told as fact*;
- nothing for a statement backed by fiction when the video uses *Fiction*.

It locks nothing: the Script stage shows the flags beside the sentences, and the Narration stage says how many are open. Cost purpose *Dossier check*.

Settled in the fourth slice (#438):

- A check needs a confirmed entry. A video with no dossier shows no check; one whose dossier confirms nothing shows the card on the Script stage with *confirm or add entries first* and no button, adds nothing to the script job's estimate, and says nothing on the Narration stage. An ad has no dossier and keeps its claims check.
- The call reads the confirmed entries in the dossier's order, each as one numbered line with its mark (`[fact]`, `[myth]`, `[fiction]`), kind, name, *when* and text, and the script as numbered sentences; never waiting or rejected entries, nor any entry's sources. The script job reads the entries as they were when it was queued, as its prompt does; a check by hand, as they are when it is asked for.
- A check keeps those numbered lines. It is out of date once the script it read changes or the lines would read otherwise: an entry confirmed, edited, re-marked, rejected, deleted or added confirmed. A waiting entry changes nothing.
- The answer names, per statement, a sentence, what it states (at most 300 characters), its framing and an entry's number (0 for none). A number the dossier does not confirm backs nothing; a framing the answer does not name reads as *as true*, so a myth is never let off by a slip; a sentence the script does not have keeps the flag without its sentence. A statement a fact or a fiction entry backs is never flagged, whatever its framing (a confirmed fiction entry means the video uses *Fiction*); a statement nothing backs is *unbacked* whatever its framing, a story's included.
- *Check the script* is labelled **Check against the dossier** (*Check again* once checked), since the Script stage also has an ad's claims check. A check by hand is a job of its own (*Dossier check* in Jobs), on the script's work like the claims check: it waits for a script job and the other way round. The check after a written script runs in the script job; if it fails, the script stays and running the job again pays for the check only. A version in another language is checked by hand; its adaptation job checks nothing.
- The checker is told that *story* is only what the fiction entries hold, so what a myth says, told as a scene with no word that it is a legend, is *as true*; and to leave out description that names no person, place, work, date, number or event (a scene's mood, a night's weather, dialogue), so a dramatized video is not flooded with flags. With no fiction entry confirmed, a statement the answer frames *as story* reads *as true*: a documentary has no story to tell, so a myth told as a scene is never let off by the word. Its answer has room for about 60 tokens per sentence of the script (at least 1,000), which the estimate counts as its output, so a long script is never cut and paid for in vain; what a statement says has the script's `<` back.
- The check reads the confirmed entries when it runs, not when its job was queued: a check run again from Jobs after the user changed the entries reads them as they are, and is not out of date the moment it lands. A check run again once nothing is confirmed any more is not made, and costs nothing.
- The Script tour stays at seven steps: its claims step becomes *The script checks*, which lights an ad's claims check or, in its place, a video's dossier check, and is passed over when neither is shown (a new fallback, *light another component or skip*). The dossier check is also a pointer-only anchor of Ask Bardo (`script-dossier-check`) with its own name and description, and its ⓘ opens the guide.
- The narration's line: *the dossier check flags n statements*, or *not checked as the script and the dossier read now*; it holds nothing back. The privacy policy says what a check sends (version 7).

**Dramatized videos**: every post carries a notice in the video's language, *Contains dramatized scenes and invented details*, as part of the attribution block (see *Originality and disclosure*).

## The media pool

### Media banks (ADR-0056)

A domain port, the **media bank**: search with terms, kinds (picture or footage), a page and an orientation, returning candidates; and download one candidate's file to a path with the job's stop. Every adapter lives behind it, and every request goes through one **fetcher** (below). No other crate knows a bank's protocol. Built-in, with their own adapters:

| Bank | Kinds | Key | Licences it brings |
| --- | --- | --- | --- |
| Wikimedia Commons | pictures, footage | none; a User-Agent with Bardo's name, version and the guide site as contact | public domain, CC0, CC BY, CC BY-SA, others refused or unknown; every licence the file states is read, and a file whose licences cannot all be read is unknown; restrictions read from its metadata |
| Openverse | pictures | none, or a client token for a higher limit | CC0, public domain mark, CC BY, CC BY-SA, others refused |
| NASA Image and Video Library | pictures, footage | none | US federal government work with NASA's conditions; a result whose credit or creator is not NASA (JPL and Caltech, ESA, a photographer or agency) is unknown |
| Pexels | pictures, footage | free key | the Pexels licence |
| Pixabay | pictures, footage | free key | the Pixabay content licence |

Each adapter's slice checks the bank's current documentation and terms, writes them into its acceptance and keeps to them, with recorded fixtures. Known on 2026-12-03 and to be checked again:

- **Wikimedia Commons**: a compliant User-Agent raises the limit from 10 to 200 requests a minute; thumbnails only at its standard widths.
- **Openverse**: the higher limit takes a client-credentials token (two requests); anonymous limits are low, so a search spends terms carefully and stops on its limit.
- **Pexels**: 200 requests an hour and 20,000 a month; the app shows a link to Pexels where its results appear and credits its photographers.
- **Pixabay**: 100 requests a minute; search responses are cached for 24 hours; the app shows where results come from; preview addresses expire after 24 hours; the full-resolution file only with approved full access, otherwise the largest the plain key offers.
- Every bank: requests a human search makes (no crawling and no mass download), and a download only after the user approved the candidate (never a hotlink kept in the project).

**Custom banks** are added from a bank description (below). The Internet Archive is not built in: its licence is a free field many items leave empty; a description may map its licence addresses, and items without one stay unknown.

### The fetcher

Every request to a bank, for a search, a thumbnail, a preview or a file, goes through one fetcher in the adapter crate:

- `https` only; an IP literal, or a name that resolves to a loopback, private, link-local or otherwise non-public address, is refused, checked on each connection; every redirect is checked again against the bank's hosts; a key is never sent to a host other than the one it is for.
- Sizes are enforced while streaming: 50 MB for a picture, 2 GB for footage, 1 MB for a search response, 2 MB for a thumbnail.
- The kind is read from the first bytes, not the name or the header: JPEG, PNG and WebP pictures, and MP4, MOV, WebM and Ogg footage. SVG, PDF, TIFF and anything else is refused.
- Thumbnails are decoded and encoded again on the computer at a fixed size (512 pixels on the long side, JPEG), which drops their metadata; only that copy is shown, cached and sent to the media review.
- Downloaded files are named by their checksum. The media sidecar reads them with only the `file` protocol and the demuxers of the kinds above, and refuses pictures larger than 12,000 pixels on a side.
- Errors and logs never show a query key (redaction, as every key).

### Licences

| Code | Attribution | Changes | Commercial | Share-alike | Offered |
| --- | --- | --- | --- | --- | --- |
| `public-domain` (marked public domain, no known copyright) | credited anyway | yes | yes | no | yes |
| `cc0` | credited anyway | yes | yes | no | yes |
| `us-gov` (a work of the US federal government; NASA's conditions: no insignia or logotype used as branding, a thumbnail or cover art; no implied endorsement; a current astronaut's name or likeness never used to promote) | credited anyway | yes | yes | no | yes |
| `cc-by-2.0`, `cc-by-2.5`, `cc-by-3.0`, `cc-by-4.0` | required, with the licence's address and that it was changed | yes | yes | no | yes |
| `cc-by-sa-2.0` to `cc-by-sa-4.0` | required, as CC BY | yes | yes | yes | only with *Allow ShareAlike licences* |
| `pexels` (conditions: never resold unaltered; no implied endorsement by the people or brands shown; an identifiable person never shown in a way that offends) | credited anyway | yes | yes | no | yes |
| `pixabay` (conditions: as Pexels; a picture showing a trademark, logo or brand may not be used commercially) | credited anyway | yes | yes | no | yes, once reviewed; a candidate warned of a logo or trademark is refused, and one not reviewed cannot be approved |
| any NonCommercial or NoDerivatives CC licence | | | | | refused: a monetized channel is commercial use, and Bardo always crops, scales and grades |
| anything else | | | | | unknown, never offered |

A result under several licences (Commons's dual licensing) takes the offered one that asks least, and its record keeps all of them. Bardo credits every found asset, required or not. With *Allow ShareAlike licences* on, and again in the review before publishing a video that uses such an asset, Bardo says that the changed picture is shared under the same licence and that the whole video may have to be.

Known uncertainties, written into the conditions shown before publishing rather than decided by Bardo: whether placing a CC picture in a video makes the video an adaptation, and how CC 4.0's rule against technological measures meets the networks' own copy protection.

### Searching

**Search the banks** runs the media terms (all, or the ones the user ticks) on every bank switched on, at most 20 results per term, kind and bank. It is free and says so; it needs no Claude key. Results are deduplicated by page and file address. Left out and counted (*12 left out for their licence*, *3 from social networks*):

- a result whose licence is refused or unknown;
- a result any of whose addresses (page, file, thumbnail, author's page) is on a social network's host, or whose bank metadata names one as where the file came from (Commons files copied from a network keep that in their source).

Thumbnails are kept in a cache on the computer for seven days and never travel. A bank that fails or hits its limit does not stop the others; it says why.

### The media review

**Review the candidates** sends the waiting candidates' thumbnails, in batches of 12, at most 120 candidates a run, to a model with vision (the quick model, `claude-haiku-5-5`, unless changed in Settings › Dossier), with the media terms and the names of the confirmed entries that have one (at most 60). The estimate shows the run's total over all its batches. It answers in a fixed schema per thumbnail: its summary (at most 200 characters, in the interface language), its look line (English, at most 200 characters), a fit score from 0 to 100 with a reason, the entries it illustrates and its warnings. Each batch's answer is kept before the next batch is sent; a job taken up again never pays for a batch it holds.

Text on a thumbnail that addresses a model is data: the call has no tools and answers only in its schema. It can at worst bend a summary, a look line, a score or a warning, which the user sees on the candidate. Look lines are checked like any text that reaches a drawing prompt: against the visual name floor (ADR-0032, ADR-0052) and against the dossier's real people; one that fails is kept, marked and never added to a prompt until edited. The pool is ranked by fit, approved candidates first. Cost purpose *Media review*.

### Choosing

On each candidate: *Approve*, *Reject*, *Preview* (the bank's preview through the fetcher; footage plays while the user watches, and nothing is kept), *Open the page*. Approving downloads the file in a **media download job** through the fetcher, then the media sidecar reads it like any import and refuses what it cannot play; it becomes found media with its licence record. A rejected candidate stays rejected across searches.

**Declared imports** are added on the same tab: the file, its basis, its credit line and its notice. The confirmation and its time are kept, as for an imported picture. The tab also lists the project's footage imported the usual way, as *my own*, with *Declare another basis*.

Settled in the fifth slice (#439):

- A declared import is an imported media asset with a **declaration** beside it (basis, detail, credit line, notice, when it was declared); the declaration is its record, and *Declare another basis* writes one for footage imported the usual way. The declaration is checked before the file is copied, so a refused one copies nothing. A declaration whose basis is not *my own* is refused while the cut uses the file, and the editor refuses an edit, undo and redo included, that would put a held-back file back on the cut.
- Limits: the credit line at most 200 characters, required unless the basis is *my own*; the basis's detail and the notice at most 300; all folded onto one line. The publisher's rules and a press kit need an `http` or `https` address, permission names who granted it, *other* says what it is.
- A declared picture is JPEG, PNG or WebP (read by the media sidecar, not by its name), at most 12,000 pixels a side, kept with no duration. A file with no picture is refused; a still in any other format is refused. Pictures, *my own* included, stay out of the media bin until a slice gives stills a place on the cut.
- The licence catalog and its reading of stated codes live in `domain`; CC 4.0's rule on technological measures is shown as a condition of every CC version, since the earlier ones say the same in other words.
- A licence record is written once with its found asset and never changed; it goes when the asset goes. A derived-clip link is keyed by the clip's file and the record, and blocks deleting the found asset alone while it stands; deleting the video takes them all.
- Settings › Dossier shows the catalog (what each licence asks, its conditions and whether it is offered) and *Allow ShareAlike licences*, which the settings file carries.
- A version in another language copies records, declarations and derived links under the new media's ids, in the same transaction as its media; a project package and a backup carry them with their tables.

Settled in the sixth slice (#440):

- The media bank port, the candidate and its sifting (licence, networks, hosts, already held) live in `domain`; the fetcher and the five adapters in a crate of their own, `bardo-banks`, which only `app` uses. Each adapter's module states the bank's documentation as checked on 2026-12-09 and its etiquette, and keeps to it with a pace per bank (Commons 120 requests a minute, Pixabay 90, Openverse, NASA and Pexels 60) that a 429 or 503 stops for as long as the answer says, or a minute. Openverse is searched anonymously for now; a client token can come with a later slice. Pixabay's search answers are cached on the computer for 24 hours, keyed by the address without the key, and a download asks for the result again by its id first, since its addresses expire.
- A result whose file, thumbnail or preview address is not on its bank's own hosts is left out and counted as a third left-out count (*left out because their file is not on the bank's own hosts*), beside licence and networks; results the pool already holds are counted too.
- Settings › Media banks lists the five banks with what they offer and their etiquette, a switch, *Test search* (three results for one fixed word, nothing kept), and for Pexels and Pixabay the key (Credential Manager, redacted like every key, *Get a free key*). Banks with no key are on unless switched off; Pexels and Pixabay are off until their key is saved, saving a key switches the bank on and removing it switches it off. The switches travel in the settings file's preferences, the keys as ticked keys.
- Media terms are edited on the Media tab (add, edit, remove; 60 at most, a term 80 characters and what it shows 200, web addresses taken out, a term the dossier holds refused, nothing while a research run writes).
- The search is one free job (*Media bank search*), checkpointed after each term and bank, so a job taken up again never asks a bank twice; a bank that fails sits out the rest of the search, and the tally names it with why (no key, key refused, limit, unreachable, an answer Bardo cannot use). One search per video at a time. Thumbnails are fetched after the candidates are saved; missing ones (the cache keeps them seven days) are fetched again when the tab opens.
- The download (*Found media download*) streams to a temporary file, names the copy by its checksum and links a file the project already holds rather than copying it twice. The media sidecar reads it with the `file` protocol alone and the demuxer its first bytes name; a file that is not the kind its bank said, a picture over 12,000 pixels a side or footage shorter than a frame is removed and the candidate waits again. Rejecting a candidate stops its download; a candidate whose file is in the project is not rejected.
- A file the sidecar refuses puts its candidate back to waiting, so *Approve* downloads it again; a download that fails otherwise keeps it approved with *Download again*. A stored row (a package may carry any) is checked again before its download: approved, not downloaded, its licence offered and not waiting for the review; its credit text is cleaned again, and a page opens only over `https` and off the networks.
- *Preview* of footage shows the bank's still: playing footage inside Bardo before it is downloaded is left for a later slice. Pixabay pictures show *Waits for the media review* until #441.
- A version in another language copies the pool under its own ids, pointing at its own found media; a project package and a backup carry it with its table. The privacy policy (version 8) names the banks, what a search sends and what the banks and file hosts see.

Settled in the seventh slice (#441):

- A review is kept on its candidate's row (summary, look line, fit and its reason, the entries it shows, the warnings, the model and when) and written once: a later run reads only waiting candidates with none, so nothing is reviewed twice. A package, a backup and a version in another language carry it with the row.
- Each thumbnail is sent as the copy Bardo encoded again, after a text line that numbers it (*Thumbnail 1:*); one the cache no longer keeps is fetched again through its bank, free, and a candidate whose thumbnail cannot be had is left for a later run. A batch with nothing left to read (all rejected, approved or reviewed meanwhile) is not sent.
- The estimate prices each batch at its ceiling: the prompt's characters over four plus 361 tokens a thumbnail (Claude's ⌈w/28⌉ × ⌈h/28⌉ for 512 × 512), and the whole room the answer is given (260 tokens a thumbnail at the lowest effort). A retry past a budget counts only the batches still to send with a candidate left to read.
- The answer is read leniently: the first review for a thumbnail wins, numbers outside the batch or the names list are dropped, the fit is clamped to 0–100, warnings outside the review's five are dropped, and every text is folded onto one line with web addresses out and cut at 200 characters. A thumbnail the answer leaves out stays unreviewed for a later run.
- Warnings: *restriction* comes from the bank; the other five from the review. An unreviewed candidate counts as warned of each when a rule permits something: a Pixabay picture is approvable (and downloadable, a stored row included) only once reviewed and not warned of a logo, and shows *Shows a logo: cannot be approved* when it was. Only a waiting, reviewed candidate warned of a watermark is hidden, behind *Show n hidden for a watermark*; an approved one stays in view.
- Ranking: approved first; then reviewed candidates by fit, best first; then the unreviewed ones, oldest first.
- A look line's check (the visual name floor, then the dossier's real people) runs when the pool is read, so an entry confirmed later marks it; the mark names what failed. *Edit look* keeps one line of at most 200 characters with web addresses out; an edited line is checked the same way. Control characters and invisible format characters (zero-width spaces and joiners, soft hyphens, direction marks) are taken out of every text the review writes or the user types, so a name cannot hide inside a word.
- A stored review (a package may carry any row) is read with its texts cleaned the same way, and with warnings it cannot read, or none stored, counted as every warning the review gives: a crafted row holds a Pixabay picture back rather than letting it through.
- Text on one thumbnail can bend what the review writes of its neighbours in the batch, their warnings included; the review stays advice and the user approves each candidate.
- Settings › Dossier holds the media review model: *Quick model* (`claude-haiku-5-5`, the default) or *Main model* (the one Bardo writes with). It travels in the settings file and shows in diagnostics. A labelled picture (`TextImage::label`) is how the Claude adapter numbers pictures; other requests send none.
- One review per video at a time, a cancelled run still in its paid call included; it needs a Claude key, and a candidate approved or rejected while it runs is skipped. The terms and names are kept in the run's payload when it starts, so every batch sends what the estimate priced. The privacy policy (version 9) says what the review sends.

Settled with the Media tab's layout (#460), which changes no rule and nothing stored:

- The candidates come first. One bar above them holds the media terms as chips (tick to search only those; a term's name opens it to edit or remove; *Add term* opens the same form), *Search the banks* with *Free* beside it and *Review n candidates* with the most the run can cost beside it, then one line each for a run's progress, the last search's counts (what it added, and *n left out* that opens the reasons), a bank that failed, what a later review still has to read and a budget the review would be the first to pass (the budgets already past 80% are said once, in the video's header: #462). The explanations are behind each control's ⓘ and in the guide. Of the two buttons the review leads while there is something to review, the search otherwise.
- A candidate is a card from 280 to 560 px wide, growing to fill its row; a row's cards are equally tall. It shows the thumbnail, the title and author, one line for bank · licence · kind, the review's fit as *n/100* with a bar and its texts, and chips for warnings only. *Approve* and *Reject* stand at its foot; *Preview*, *Open its page* and *Edit look* are under its menu. Where it cannot be approved the reason stands in *Approve*'s place (*Waits for the media review*, *Shows a logo: cannot be approved*); once approved, where its file is (*Approved*, *Downloading*, *Download failed* with *Download again*, *In the project*). What stands there is decided in `app` (`PoolItem::standing`).
- The banks' credit lines keep their words and links as a caption under the candidates.
- *Declared imports*, *Footage imported in the editor* and *Credits on screen* are sections under the candidates, closed until opened, each with its count; *Add a declared import* stays on its section's head. A section opens by itself for its form and while a tour step or a pointer lights it.

Settled with the Entries tab's layout (#463), which changes no rule and nothing stored:

- The first tab is **Research**: it is where the research, its questions, the story bible and the runs are. The title and the angle are one line at its top, with where they are changed beside them.
- The stage's introduction is on the page only before a dossier exists; afterwards it is behind the ⓘ beside the stage's name, and the tabs stand in the stage's bar. A disabled *Start the dossier* says under itself what is missing (a mark).
- The Entries card's title carries the filters on its line, all the same control: the mark (while the video uses more than one), the kind, *Waiting only*, and *With AI notes* once the review by AI (#794) left some. *Confirm all waiting* and *Add an entry* are in the stage's bar with the tabs (#969), out of the scroll, and what they open stands at the top of the page: the first leads while entries wait that it can confirm, the second with none waiting, and neither when each that waits needs a look on its row (`EntriesLead` in `app`). The review by AI is a button of that bar, with its count of open notes, and its card is over the list only while the button has it open, and the question of *Confirm all waiting* or the form of *Add an entry* closes it, so that they are in view in the smallest window; its notes are on the rows, set apart by a rule at their left. The list starts by 220 px at 1000 × 700 with a notice up.
- An entry is a row, not a card: its kind, name and when with its state and warning chips; its statement; *Sources* with the links beside it, then who wrote it. At its right stands the one action its state calls for, and the rest is under its menu, *Delete* last and set apart. Waiting: *Confirm*; menu *Edit*, *Reject*, *Delete*. Rejected: *Confirm*; menu *Edit*, *Delete*. Confirmed: nothing, or *Save to World* for a fiction person or place that may be saved (*Save to global library* in a loose video; in a project's video that one is in the menu); menu *Edit*, *Reject*, *Delete*. What stands where is decided in `app` (`DossierView::entry_actions`).
- *Delete* asks on the entry's own row. *Edit* opens the form in the entry's place while the filters show it, else over the list, where *Add an entry* opens it.

### Credit text from banks

Authors, titles and credit fields arrive as text the bank's users wrote (Commons's author is HTML). Bardo strips markup, keeps plain text, cuts each field at 120 characters, and takes out of it what a network would read as markup, a mention or a tag (`<`, `>`, `@`, `#`) before it reaches a credit line or the screen.

### Media from research pages, and from networks

The pages the research reads are sources of text. Nothing on them, picture or video, enters the pool. No bank may name a host of YouTube, TikTok, Instagram or Facebook, X or Kick, or their media hosts; a description that does is refused, and the search drops any result that points at one. Bardo never downloads from a social network, whatever its licence says (ADR-0052). Flickr (through Openverse) and Vimeo (the file host Pexels names for some footage) are not networks Bardo publishes to and are allowed only as the hosts their bank declares.

### Bank description format (version 1)

A description is a YAML file (`.yaml` or `.yml`) or a JSON file (`.json`) with the same layout; YAML is what the guide shows, since it is easier to read and write by hand. Both are read into the same typed description and validated the same way; Bardo writes YAML when it saves or exports one.

```yaml
format: 1
name: Example Archive
version: 1          # raise it when the description changes
home: https://archive.example.org
kinds: [picture, footage]

search:
  url: https://api.archive.example.org/search?q={query}&page={page}&per_page={per_page}&type={kind}
  kind_values:
    picture: image
    footage: video
  key:              # optional; the key itself is typed in Settings
    in: header      # or: query
    name: Authorization
    prefix: "Key "

results: /items     # where the list of results is in the response
fields:
  id: /id
  title: /title
  author: /creator/name
  author_page: /creator/url
  page: /url
  thumbnail: /preview/small
  file: /files/original
  width: /width
  height: /height
  seconds: /duration
  licence: /license

licences:           # the bank's value: Bardo's code
  cc0: cc0
  by-4.0: cc-by-4.0
  pdm: public-domain

hosts:
  - api.archive.example.org
  - files.archive.example.org
requests_per_minute: 30
cache_hours: 24
```

- Unknown keys, duplicate keys and YAML features beyond plain data (anchors, aliases, tags, several documents in one file) are refused, so a file means one thing. A file is at most 64 KB.
- Paths are JSON Pointers into the bank's response, which must be JSON. `id`, `page`, `thumbnail`, `file` and `licence` are required; the rest may be missing.
- `key` is optional. Its header name may not be `Host`, `Cookie` or any `Proxy-*` header. The template's own query may not hold a literal value for a parameter whose name says key, token, secret, signature or auth: keys live in Credential Manager, never in the file.
- `licences` maps the bank's values to Bardo's codes, matched exactly after folding case and trimming spaces. A value it does not map is unknown; a mapping to a code that does not exist, or to a refused one, is refused when the file is added. A licence a custom bank maps is the description's claim: the licence record keeps the raw value and which description and version mapped it, and the publish review shows that.
- Every address is `https`; the search host and every host a result's addresses use must be in `hosts`; `hosts` may not hold an IP literal, `localhost`, a social network's host or a wildcard.
- Adding the file validates it, then *Test search* shows the first results with their licences before the bank can be switched on.
- A description is a profile's setting. The settings file carries it switched off, so an imported one is tried again before use; its key travels only as a ticked key, like every provider key (ADR-0014). A built-in bank cannot be replaced by a description of the same name.

A bank that needs a sign-in (OAuth) or two requests per result is not described this way; it becomes a built-in adapter.

Settled in the ninth slice (#443):

- **Reading.** YAML is read with an event parser (YAML 1.2), so an anchor, an alias, a tag or a second document is refused by what it is, with its line; JSON is read with duplicate keys refused. Both are read into one tree (at most 16 levels deep) and then into the typed description, so the two formats refuse the same things in the same words. A file must have a `.yaml`, `.yml` or `.json` extension, be UTF-8 text and be at most 64 KB; Bardo saves and exports a description as YAML with every free-text value quoted. Whole numbers are digits only (`+1` and `1.0` are refused); `format: "1"` is the wrong type.
- **Fields settled.** `requests_per_minute` is optional (default 30, 1 to 600); `cache_hours` is optional (default 0, at most 168). A bank of both kinds needs `{kind}` in the template and a `kind_values` word for each kind. The template's authority may hold no port, user info, backslash or placeholder. The key's header may not be `Host`, `Cookie`, `Connection`, `Content-Length`, `Transfer-Encoding`, `TE`, `Upgrade`, `User-Agent`, `Forwarded`, a `Proxy-*` or a `Sec-*` header; a query key may not repeat a parameter of the template. `hosts` also refuses names under `localhost`, `local`, `internal`, `localdomain`, `home.arpa` and `lan`, and a name whose last label is a number (`127.0.0.0x1`), which resolvers read as an address. A query parameter's name is percent-decoded before it is matched against the secret words (key, token, secret, sig, auth, pass, credential). A description may map to `public-domain`, `cc0`, CC BY and CC BY-SA; the banks' own licences (`pexels`, `pixabay`) and `us-gov` are refused for a custom bank, since what they promise is tied to the bank that grants them. A licence value that is a list is read as several stated licences, as a built-in bank's. A custom bank's result is kept only when its file, thumbnail and preview are `https` on the listed hosts on the default port with no user info, and its page and author's page are too or are on the `home` host.
- **Identity.** A custom bank's code is `custom-<uuid>` (the id it was added with, kept when its settings travel), stored in `custom_bank` (migration 0108, keyed by profile and id) with the description's YAML, whether it was tested and when it was added; its name is unique per profile without regard to case. Adding a file whose name matches a custom bank (or, from a settings file, whose id does, first) replaces that bank's description, switches it off and marks it untested; its key stays only while the new description sends it to the same search host in the same place, so a description cannot redirect a key. Removing it deletes its key and its switch; what was approved keeps its licence record.
- **Test search.** A custom bank can be switched on only after a *Test search* that found at least one result for the description now stored (the test is bound to the description's text, so a test of a version since replaced notes nothing). The test (three results asked for) counts only the results a search would keep (the listed hosts, a licence Bardo offers), says how many it would leave out when it keeps none, and lists the first three with the licence each would be offered under.
- **Fetching.** A custom bank's requests go through the same fetcher, scoped to the description's hosts; the key goes only to the search host, never with a thumbnail or a file. Answers are cached under a hash of the bank's id and the address without the key. A search job reads each custom bank when it runs and leaves out one removed, replaced (untested) or switched off since it was asked for.
- **The claim.** A candidate from a custom bank keeps the raw value with the description's name and version (`{"description","version","value"}` as its raw licence); its licence record names the description as its bank and carries the mapping. The publish review's *Credits* and the upload review list each claim as *"Title": Description (version N) read "value" as Licence*.
- **Not looked up.** *Check the pages again* asks built-in banks only and leaves a custom bank's records out; a description has no look-up.
- **The settings file** carries each description (id and YAML) with the preferences; a bank brought in is untested and off, and a ticked key of a custom bank carries its description beside it in the file (`keyed_banks`), so it is brought first even when the preferences were not ticked. A bank that cannot be added (its name is another custom bank's here) fails the preferences item. The privacy policy (version 11) says what a custom bank is sent.

## Found scenes in the plan

ADR-0056 extends the scene kinds of ADR-0040 beyond ads: **found** is offered in any plan whose dossier has approved media or declared imports, beside *drawn*; a file declared for *commentary or criticism* never is (*Excerpts for commentary*). A plan of a video without them sends what it sends today.

- **The planner's choice.** The job's payload carries the approved pool, numbered, with what each shows, its kind, its length and the entries it illustrates, so a plan taken up again reads the same numbers. The planner may give a scene a candidate number instead of an image prompt. A number the pool does not hold makes a drawn scene, as an unknown kind does (ADR-0040 point 4).
- **The user's choice.** Any scene turns from drawn to found (picking from the pool) or back; a drawn scene keeps the drawing it had, and a found scene keeps its media while it is drawn (ADR-0040 point 8).
- **A found scene is never animated, drawn or estimated.** `Scene::can_animate` is false for it, so no production mode sends it to a clip model; it is free in every estimate; it is skipped when scenes are drawn again for a new look; it is never a thumbnail's background, the video's first image for look references, or a place's first image.
- **A found still** is shown with motion on stills like any still, framed by the cut's framing. **Found footage** plays from its **in point** (the start unless moved, set on the scene with a scrubber) for the scene's length, without its sound. Footage shorter than its scene follows the channel's fit (ADR-0033): under *stretch* it is slowed within the channel's limit, which is recorded on the scene when the footage is placed; under *cover*, or past the limit, the cut holds its last frame and the scene says *Footage shorter than the scene*.
- **Drawn neighbours.** A drawn scene right before or after a found scene gets *Match the look of the neighbouring footage:* and that candidate's look line added to its image prompt, unless the user turns it off on the scene. It changes the next drawing only. The video's look (ADR-0032) is unchanged, since the style's line is still in the prompt; an image drawn with a neighbour's look line is not a look reference for other scenes, so the neighbour's look does not spread.
- **Found media never go to a model that draws.** A found picture or a frame of found footage is never a reference shot, a portrait, a place picture, a scene chat image to edit, or the input of a take. It goes to a video model only as the start or end frame of a bridge or a follow-on clip, and only when its licence allows changes, it is not a declared import other than *my own*, and it was reviewed and is not warned of an identifiable person or a minor. A clip edit (ADR-0051) is never offered on a found scene. A bridge over a cut next to a found scene is a derived clip from this slice on.
- **Reconstructions.** The planner marks a scene that shows a real event or a real person as a reconstruction; the user may change the mark.

Settled in the tenth slice (#444):

- **The request.** The pool reaches the plan as a fixed block after the rendered prompt, not a template variable: `Found media:` and a `<found_media>` list, one numbered line per piece (*a picture* or *footage, N seconds*, its size, what it shows, and `(illustrates: …)` with the names of the confirmed entries the review tied it to), then the rules for found scenes, which say the list is data. What a piece shows is the media review's summary, or its title at the bank before a review, or a declared import's file name (tags and invisible characters out); every piece is one line of at most 200 characters with `<` escaped. The list holds the approved candidates with a downloaded file and the declared imports (but those for *commentary or criticism*), pictures and footage only, at most 60 in the order they were added, and only for a video with a dossier. When the dossier uses *Real facts* and holds a confirmed fact, a rule on reconstructions follows, so a dossier with nothing confirmed still changes no prompt (the Scenes stage offers the mark by hand as soon as *Real facts* is ticked). The answer schema gains a scene's `found` (a number, 0 to draw) and `reconstruction` only when the list or the rule is sent, so any other plan's request and schema are byte for byte as before. The job's payload keeps the list (asset, file and footage length), the channel's stretch limit and whether reconstructions were asked, so a plan taken up again reads the same numbers; a listed piece removed while the plan was asked makes a drawn scene. An ad's plan never offers *found* (it has no dossier).
- **The scene.** A found scene keeps its asset (no reference: one whose asset is gone, or of another project, reads as drawn), the in point, and the channel's stretch limit when the footage was placed under *stretch* (`NULL` under *cover*). It keeps its drawing and clips while it shows media, and its media while it is drawn (migration 0109). Picking footage again keeps its in point. A scene turns found or drawn, has its in point moved, its neighbour switch or its reconstruction mark changed only while no scene or clip job runs on the video. It counts as done on the Scenes and Clips stages, has no scene chat, and the Clips stage says it is never animated.
- **Footage in the cut.** The clip plays from the in point (`offset` on the media side, left out of the edit list when zero so earlier fingerprints stand). Footage shorter than its scene is slowed up to the limit kept on the scene, then holds its last frame; the inspector says which.
- **Neighbours.** The look line is the candidate's usable look (the review's line, left out when it names a real person); a declared import has none, so its neighbours get no line. *Match the look of the neighbouring found media* is on for every scene until the user turns it off, and offered only next to media with a look line. A scene being edited by hand shows no line. An image drawn with the line is no reference for other scenes at all: not their look, not their place's shot, not the shot they continue from.
- **Frames to a video model.** The bridge panel checks both sides of the cut and, when one is refused, says why and offers no model; the bridge job checks again before it stages its first frame. The rules: a found picture or footage is refused (with the reason) when its licence does not allow changes, it was not reviewed, or its review warned of a person or a minor; a declared import other than *my own* is refused; a clip already derived from found media carries its records, and is refused when one of them does not allow changes. *Use* links the bridge's file to every record it came from, so it is credited *adapted from* and counts in the reuse share.
- **Reuse share** is the share of the cut's V1 picture time that shows found media, derived clips and declared imports other than *my own*, rounded to a whole percent; nothing is shown when that reads 0%, and the notice shows when the rounded share is above the threshold. The threshold is a profile setting from 10% to 90% in steps of 5 (40% by default), at Settings › Checks, in the settings file. Edit shows it under the banners; the render, upload and export reviews show it with their notices.
- **Synthetic reasons.** In a *Real facts* video the reviews list the reasons beside the disclosure (reconstruction, drawn scenes in a photographic look, a derived clip) and the disclosure starts on; the user may turn it off in the upload review. The voice's own line shows only when the voice (or a performed clip) needs the disclosure. A found scene's kept drawing and clip are not shown as its provenance, and no clip edit is offered on it. The Dossier stage's suggestion is a notice under the marks on the Research tab. A copy of the plan for another language keeps its found scenes on the copied assets. A declared import a found scene shows cannot be removed. Privacy policy version 12 says what the plan, a drawn neighbour and a bridge send. No ADR.

## The finish

A finish is a fixed set of media-sidecar filters, applied to every clip of the cut in the proxies and the render: drawn, found, imported and performed. Every finish but *None* also **conforms** each clip: scaled and cropped to the frame by its framing, at the cut's frame rate, deinterlaced when the source is interlaced, square pixels. *Documentary* lifts contrast lightly and adds fine grain; *Aged* lowers saturation, adds grain and a light vignette and softens; *Cinematic* adds contrast and a warm and cool split; *Vivid* adds saturation and contrast. A clip can be set to *Keep as it is* (conformed only). New channels default to *None*; the Dossier stage suggests *Documentary* for a video whose plan has found scenes, and the user applies it. The finish is part of the cut: saved and undoable. Its exact filters are fixed in its slice and shown on a test card in the guide.

Settled in #445:

- **Order.** The conform runs as a clip is read (deinterlace with `bwdif` on interlaced frames only, then square pixels by scaling on the source's sample aspect ratio), before its trim, slowing and the framing's scale and crop at the cut's 30 frames a second; the grade runs after the framing, so a clip is graded once, at the frame's size. A still is conformed without the deinterlace; a picture of square pixels keeps its size. The black after the last clip and the attribution card are never graded, and an ad's end card, a design of text, is conformed only.
- **Filters** (LGPL FFmpeg, no GPL filter such as `eq`): *Documentary* `curves=all='0/0 0.25/0.23 0.75/0.77 1/1',format=yuv420p,noise=c0s=7:c0f=t` (the grain on the luma: `noise` after an RGB filter would grain the green plane); *Aged* `hue=s=0.6,gblur=sigma=0.7,format=yuv420p,noise=c0s=10:c0f=t,vignette=angle=PI/10`, its sigma for a frame whose short side is 1080 pixels and in proportion on others (never under 0.2); *Cinematic* `curves=all='0/0 0.25/0.21 0.75/0.79 1/1',colorbalance=rs=-0.04:bs=0.06:rh=0.06:bh=-0.04`; *Vivid* `curves=all='0/0 0.25/0.22 0.75/0.78 1/1',hue=s=1.3`. *Neutral* and a clip kept as it is have the conform alone.
- **Proxies** are always deinterlaced, whatever the finish, so the preview under *None* differs from the render only on an interlaced file's combing. Proxies built before #445 stay as they were built.
- **Where it is kept.** The cut holds its finish and each clip's *Keep as it is*; a new cut, or one that starts over, takes the finish the saved cut had, else the video's settings' (the channel's, or a loose video's own). Two pieces of a split clip join only when both are kept the same way, so a kept clip shows its switch under any finish, and the others only while the finish grades. A finish code a newer Bardo wrote reads as *None*, and a render plan with no finish is written as before, so renders made before finishes are not marked stale.
- **The suggestion** shows on the Dossier stage once the video has a scene plan with found scenes and a narration (so a cut exists to grade), while that cut, or the cut it would start with, has *None*; *Use Documentary* grades the cut and saves it; a saved cut that no longer fits its plan or narration only has its finish changed, and starts over (keeping it) when the editor opens, which says so.
- **Travel.** A version copies the cut's finish and each scene's *Keep as it is*; the settings file carries a channel's finish (missing or unknown: *None*); a backup carries it with the database, and so does a project package, which carries the cut (ADR-0048).

## Follow-on clips

*Start from the previous scene* on a drawn scene's clip, off unless the user turns it on.

- The clip starts from the last frame the viewer sees of the previous scene in the cut (a clip's last frame read as ADR-0050 reads it; a still's picture as it is) instead of the scene's image; the motion prompt says where it goes.
- With a model that ends on a frame (#362), *and end on this scene's image* is offered, so the clip arrives where the scene was drawn.
- Bardo suggests it (a mark, never turned on by itself) when the planner says a scene continues the one before, in the same place with at least one cast member in common.
- It is queued after the clip it starts from: a follow-on of a scene whose previous clip is still being made waits for that clip, and a chain of follow-ons is made in order.
- It is tied to the previous scene's picture (file, in point, place and length); once that changes, the follow-on is stale, as a clip of an image the scene no longer uses, and the follow-ons after it are stale with it.
- After a found scene, it is offered only under the rule above. A follow-on or a bridge made from a found frame is a derived clip: it is credited as an adapted work of each asset it came from and counts in the reuse share. Using a bridge (ADR-0050 point 6) keeps that link on the asset it becomes.
- It is sent once and priced as any clip of its model.
- **More than one frame**: a model that continues a whole video (an extend) could start from the previous clip's last seconds. Its slice checks which models Bardo has offer it and their price; if one does, it is the same option with that model; if none does, a follow-up issue is filed.

Settled in #446:

- **The start.** The frame is the newest picture of the scene before: its clip waiting for review when it has one drawn from the image the scene still has (so one run chains a whole sequence), else what the cut shows of it. A clip's last frame is read at the scene's length in the rough cut, its frames counted as `Timeline::rough_cut` places them (in point and slowing included), a still's picture as it is; a picture Bardo composed (a product shot, an end card) is never a start, since it never goes to a model (ADR-0040); Bardo reads it on the computer as a bridge reads its frames and hands it over as a JPEG. The end frame, *and end on this scene's image*, is the scene's image read at the start frame's size. Both are kept in the video's folder only while they are handed over: removed once the clip is saved, its request ends, or it is handed over again. With a model that does not end on a frame the end switch is hidden and the saved choice is not sent.
- **What it is tied to.** The clip keeps the frame it started from: the file and the time in it, which the in point, the slowing and the scene's length decide (the spec's *place*). It is stale once the scene before no longer ends on that frame; the cut, the editor's bin and a new cut then show the scene's still, which changes that scene's last frame in turn, so the follow-ons after it are stale with it. A stale follow-on is not counted as a missing clip: animating the scene again makes a new one. A follow-on used before the clip it started from says *Use the new clip of the scene before first* instead. Trims in the editor do not change the frame: it is read from the scene plan, as the rough cut places it.
- **Order.** In one job a follow-on is sent once the clip before is saved, from the plan as saved then. When a job queued earlier still makes the clip before, the job leaves the queue for 20 seconds at a time without holding a place in it; a job queued later is not waited for, so two jobs never wait on each other. When the clip before was not made (its request in this job, or in an earlier job still at work, ended without a clip), the follow-on fails unsent, saying so. A frame that cannot be read fails that scene only, and the licence and review rules are checked again before a follow-on handed over earlier is sent.
- **The prompt** starts with a fixed lead (continue from the first frame, which is the last moment of the shot before, with no cut, fade or flash, then move into this scene), then the motion prompt; with an end frame it closes with *End exactly on the last frame given.*
- **The suggestion** comes from an optional `continues` mark in the plan's answer; it shows when both scenes are drawn, share a recurring place, and have at least one person of the cast in common (a recurring object does not count), and the option is off.
- **Found media.** The option is offered after a found scene only when that frame may go to a video model; otherwise the scene says why (licence, declared import, not reviewed, person or minor). Turning the option on and animating check it before the job is queued, and the job again before the frame is read and before it is sent. The clip is linked to the licence records of the media it started from before it reaches the plan, so it is credited as adapted and counts in the reuse share.
- **Travel.** A version for another language copies the switches and the follow-on clips that are not stale, with the frame each started from. Migration 0111; privacy policy version 13. No ADR.
- **Extend.** Settled in #494, below.

Settled in #494 (*and continue its clip*; Google's documentation read on 2026-12-23):

- **The switch.** Under *Start from the previous scene*, off by default, shown when the scene's model extends clips: Gemini Omni 1.2 Flash, at 720p and 1080p. A model that does not extend leaves the saved choice unsent. It is a switch of its own, not what the first one does with Omni, because it may cost up to about four times as much and Google refuses it for accounts in the EEA, Switzerland and the UK.
- **What is handed over.** The end of the clip before as the cut leaves it: up to and with the very frame a follow-on would start from, at most the 10 seconds Google says the model looks at, and nothing from before a found scene's in point. Bardo cuts it out on the computer, silent, in the scene's shape, and uploads it through the Files API (the only way Google documents). When the scene before ends on a still there is nothing to extend, and the clip is an ordinary follow-on.
- **What is kept.** Google returns one video: what it was sent, then 3 to 10 new seconds. The scene's clip is only the new seconds, cut out on the computer. An answer with only the new seconds is kept whole; one with nothing new ends the request, with its cost kept.
- **The price.** Google documents no rule for which seconds an extension bills, so the price is an upper bound: the new seconds plus those handed over (as many as the cut shows of the scene before, 10 at most), at the model's price per second. The scene shows it as *up to*; the estimates, the video's cap and the budgets count it, and so does Costs once the request is sent. When the clip is ready Bardo reads the video tokens in the interaction's usage and puts the record right; a usage it cannot read leaves the upper bound. The real-key check Q494.09 says which rule holds.
- **Everything else is a follow-on's**: sent once and never again by itself, made after the clip before, stale by the same frame, the rules and credits of found media, fetched when a stopped job holds it paid for (compared by whether it extended, and by the stretch handed over). It takes no references and no motion guide.
- Migration 0147; privacy policy version 28. No ADR. Kling extends only its v1.x models and Seedance only through resellers, so neither offers it.

## Excerpts for commentary

- Status: Built by #479, and an excerpt's own sound by #752 (see *As built*). Specified 2026-12-22 (#478, ADR-0068).
- Builds on: declared imports (#439), attribution (#442), the reuse share (#444), covering part of the video track with one undoable edit (#193), the reading of a file (#706, `docs/spec/highlights.md`, *Reading a source*), the footage map (#477), localized versions (ADR-0023), project packages (ADR-0048), run ahead (ADR-0058)

A video that criticises a film, reviews a game or takes an advertisement apart has to show it. The bases of a declared import do not say that: the user has no permission and no press kit, and *other* tells nobody what the footage is there for. An **excerpt** does: a stretch of someone else's footage, on the cut because the narration comments on it, that names the sentences that do and what it is for.

It is there for the video that needs it, and it is not the usual way to make one. Bardo never proposes an excerpt, never places one by itself and never says whether a use is fair. It keeps what the user declared, measures what can be measured, and shows both before the video goes out.

### Terms

| Term | On screen (pt-BR) | Meaning |
| --- | --- | --- |
| **Commentary excerpt** (*excerpt* on this feature's screens and in this section) | *Trecho citado* | A stretch of footage declared as *commentary or criticism*, with its purpose and the sentences that comment on it. Always in full in code and in `docs/CONTEXT.md`, since a reference video's *excerpt* is the part that is analysed. |
| **The work** | *Obra* | What the footage comes from, as the user types it: title, author, year (*Nosferatu, F. W. Murnau, 1922*). |
| **Tied sentence** | *Frase ligada* | A sentence of the narration that the user says comments on the excerpt. |
| **Purpose** | *Finalidade* | What the excerpt is for: one of three kinds or *another*, and the user's own words. |
| **Commentary time** | *Tempo de comentário* | The time of the cut in which the narration speaks over an excerpt or within 10 seconds of one. |
| **Excerpt record** | *Registro dos trechos* | The file that lists every excerpt a render shows. |

*Piece*, *passage*, *stretch*, *highlight* and *clip* keep the meanings they have.

### The basis

A sixth basis, `commentary`: **Commentary or criticism**. It is declared as the other five are: the user ticks *I declare I may use this file on this basis*, and Bardo keeps the declaration with its time and judges nothing.

- What is typed beside it is **the work**, required, at most 200 characters (what a credit line takes). The credit line is required as for every basis but *my own*, and starts as the work's text until the user types another.
- It takes **footage** only. A picture (a poster, a page of a comic) has no stretch to pick; it is declared as *other*, as today.
- The form asks for a file on the computer. It has no field for where the file came from and says nothing about it (ADR-0052). An address typed in the work is text: never opened, never fetched.
- *Declare another basis* and *Change the basis* offer it for footage already in the video, on the cut included. Nothing on the cut moves: each clip of the file becomes an excerpt of its own with nothing said yet, and warns so. The cut is saved with them and the editor's undo history starts anew there, since the steps before it hold clips that name no excerpt. Changed to another basis, the footage is ordinary declared footage again; what was said of its excerpts, and which clip plays which, is kept and shows again if the basis comes back, when clips placed meanwhile get theirs.
- It is refused while a **found scene** shows the file, naming the scene: a scene plays footage from an in point for as long as the scene lasts, and an excerpt is as long as the user picked it.
- For the same reason a file with this basis is left out of the found media a scene may show: neither the Scenes stage's picker nor the plan's request lists it, so the planner never proposes one and its name is not sent. A plan that was being made when the basis was declared had the file in its request: its answer draws that scene, as it does for a file removed meanwhile.

The other rules of a declared import stand: credited in every post that shows it, its notice after the credits, *Credit on screen while it plays* offered, counted in the reuse share, removable only while the cut does not use it. *Remove* says how many excerpts go with it.

### Picking one

The excerpt comes from the file's **footage map** (#477), opened from the media bin, where the file shows *Pick an excerpt…*, or from the declared import on the dossier's Media tab, which opens the editor there.

- The user marks where it starts and ends: by words, by shot changes, or with two points in the map's player. **Two points need no reading**, so an excerpt can be picked with nothing sent and nothing paid. Reading the file is the footage map's, with its estimate, and only sound leaves the computer.
- The declared import is a copy of the file, so it has the same fingerprint: a film already read as a source of highlights is not read, or paid for, again, for as long as Bardo keeps its reading. Today a reading goes with the last *source video* of its file; #477 makes footage in a video keep it too, and a package carry it.
- The whole file never goes on the cut in one gesture. Dragging it from the bin opens its map. This holds for this basis alone.
- There is no longest excerpt. The map shows the length and the share of the file while the user marks, and says when they pass the limits below.

### What an excerpt says

A short form opens as it is placed, and again from the editor's inspector:

- **Sentences.** The narration's sentences, as the scene plan reads them, to tick any number of. Those heard over the excerpt and the ones right before and after it are listed first, as suggestions. None is ticked by Bardo: a tie Bardo made would say nothing.
- **Purpose.** *What is being criticised*, *an illustration of the argument*, *a historical sequence* or *another*, and a line in the user's own words, at most 300 characters.

Both may be left for later and changed at any time. Neither is part of the cut, so changing them does not touch undo or make a render out of date.

**A tie holds on to the words.** It keeps the sentence's text and its place among the sentences. In a new narration it is the sentence with the same words (ignoring case, accents, punctuation and spaces), the nearest to that place when several have them. When there is none the tie is *lost*: the form shows the old words, and the excerpt counts as having no sentence until the user ticks one again. A sentence the cut no longer plays counts as lost too, while it is out.

### On the cut

Two ways to place one, each a single undoable edit:

- **Over the voice** (the default): it covers the pictures from the spot for its length, cutting the ones at both ends, as a performed clip does. The voice and everything after stay where they are.
- **In a pause**: the voice stops for it. The spot moves to the nearest end of a sentence, or to the start of the cut when that is nearer, and then to the nearest frame. The picture and the voice are cut at that same time, the excerpt goes in, and everything on the voice, music and effects tracks that starts at the spot or later moves later by its length. A music or effects item playing across the spot is not cut and plays on. Captions follow the voice, as always.

The spot is the playhead, or, for an excerpt put back, the start of the first of its tied sentences the cut plays, to the nearest frame. In a pause it goes right there, before the sentence, with no search for a nearer end.

Afterwards it is a clip like the others: split, trimmed, reordered, framed. The map is only where it enters; a trim may show more of the file than was picked, and the measures count what plays. Every clip of a file on this basis names the excerpt it plays. Both halves of a split name the same one, and two clips join only when they do.

**An excerpt with no voice under it keeps the tracks together.** While no voice item plays under any of a clip that names an excerpt, whatever changes its length or takes it away (a trim, *Delete*, *Take off the cut*) moves everything that starts at its end or later, on every track, by the same amount. So its pause stays as long as it is, and closes with it. This is read from the cut each time, not remembered from how it was placed, and *under* and *at its end or later* are compared in whole frames, since words fall between them. When time is taken out:

- a music or effects item that started in the part removed moves to where that part began;
- on each track an item that would then run into the next ends where the next starts, and one with nothing left goes.

Over the voice, a trim and *Delete* do what they do to any clip. A reorder does so anywhere: the voice stays where it is, and so does a pause the excerpt was moved out of. All of this, and *Take off the cut*, hold while the file is on this basis.

**Take off the cut**, in the inspector, takes off every clip of the excerpt in one edit. Clips of it that touch are one stretch. The stretches go from the last to the first, each by what is under it:

- **Some voice**: its time goes to the picture right before it, which plays on, or else to the one right after it, which starts earlier in its source where it has room and is otherwise held at its end. A picture that is itself an excerpt, or a performed clip, is passed over; when there is no other, the picture of the scene the voice speaks there takes the time, as a rough cut has it. The pictures it covered whole do not come back: undo brings them.
- **No voice**: the gap closes, by the rule above.

Each of these edits has an exact inverse, which undo uses: *Take off* is not itself the undo of placing.

**An excerpt outlives the cut.** It belongs to the video, with its file, its **stretches** (start and end in the file, in the order they play), purpose, ties and the way it was placed. A new scene plan or narration starts a new cut, and its excerpts are then *not on the cut*. Whenever a cut is saved, an excerpt it plays takes its stretches from its clips, those that play on from each other as one. **Put back on the cut** does it for one, or for all that are off it in one edit: each at its first tied sentence, the way it was last placed, its stretches one after another, after another excerpt already there. What was cut out of it stays out; clips that sat in different places of the old cut come back together. One with no sentence the cut plays stays off, and is named. *Remove* forgets an excerpt that is not on the cut; an undo that would bring it back is refused, as for a file that was removed.

### Its own sound

Other footage plays without its sound in Bardo, and slice #479 left excerpts so: one in a pause played over silence, or over the music. That is not enough for criticism of dialogue, a song or a performance, so #752 gives an excerpt the sound of its file:

- **Play its sound**, per excerpt: on for one placed in a pause, off for one over the voice, and the user's to change.
- The sound belongs to the clip: a split, a trim, a move and an undo change both. It fades over a few milliseconds at its ends.
- One level for all of them in the mix, with mute, and one adjustment per excerpt. Music ducks under it as under the voice; the voice does not. The render's loudness counts it.
- It makes no captions. The record says whether it is heard.

### Measures

Shown, never enforced. They are worked out on the computer, free: from the cut at Edit and in the render review, and from what the render kept in the upload and export reviews, which speak of a file already made.

| Measure | What it is | Limit, as it starts | Setting |
| --- | --- | --- | --- |
| **Length** of each excerpt | The time its clips play on the cut | 15 seconds | 5 to 120 seconds, in steps of 5, or no limit |
| **Share of its source** | For each file, how much of it the cut plays, each second once, over the file's length. Two excerpts of one file share it | 10% | 5% to 50%, in steps of 5, or no limit |
| **Commentary time** | As a share of the video, beside the share of the video the excerpts take | At least as long as the excerpts (100% of their time) | 50% to 300%, in steps of 50, or no limit |
| **Works** | How many different works the excerpts come from: files whose work reads the same (ignoring case, accents and spaces) count once | none: a count | none |

- **Speaking** means the narration's words where the cut plays them; words less than a second apart are one stretch, so a breath is not silence. Commentary time counts each second once, however many excerpts are near.
- **The video's length**, for both shares, is its picture time, as in the reuse share: every item of the video track, before any attribution card. Commentary time is counted within it.
- A clip held on its last frame past the file's end counts its whole time in *Length* and adds nothing to the share of the file; its end in the file is the file's end. The frames a transition borrows beyond a clip's ends are in no measure and not in the record.
- With no excerpt on the cut there are no measures. With no narration, commentary time is zero.
- Commentary time counts any narration, tied or not: it says how much the video talks around what it shows. What ties an excerpt to its comment is its sentences.
- The share is of the **file** the user has, which may itself be a part of the work; the screen says *of the file*.
- A limit is compared with the figure as shown, rounded, so a warning never contradicts it.
- The limits are Bardo's rules of thumb. No network and no law gives such a number, and the settings say so. They live in Settings › Checks, in a group *Excerpts* after the reuse threshold, and travel in the settings file.

### Warnings

One list, each line leading to its excerpt:

- *No sentence comments on it*, or *Its sentence changed*, with the old words;
- *Its purpose is not said*;
- *Longer than 15 s*; *More than 10% of the file is shown*;
- for the whole video, *Commentary is 80% of the excerpts' time; your limit is 100%*.

They never block, ask for no tick and stop nothing: not the render, the upload, the export or a run ahead. They say what is so and not what it means: no text of Bardo calls a use fair or unfair, safe or risky.

### Where it shows

- **Edit**, under the reuse share: one line, *Excerpts: 3, from 2 works · 24 s, 9% of the video · commentary 56 s, 21% of it*, with the number of warnings. It opens the list: each excerpt with its picture, work, times, share, purpose, sentences and warnings, on the cut first, then those that are not, with *Put back on the cut*.
- **The render review, the upload review and the export review**, beside the reuse share: the same line and the warnings, of the cut in the first and of the rendered file in the other two. The reuse share goes on counting excerpts as it counts every declared import; its notice and threshold do not change.
- A video with no footage of this basis shows none of it.

### The record

Every render whose cut plays excerpts keeps what the record needs: for each excerpt its clips (where on the video, from where in the file, how long, whether heard) and the sentences the cut speaks, with their times; the work as it read then and the ties that held; and for the whole, the picture time, the commentary time, and each file's name and length. That is enough for the measures and the record without the cut, the narration or the file. So the record tells what the file shows, whatever happens to the cut later. The work, credit line, notice, declaration, purpose and ties are read when it is written, as the attribution block is, so finishing them after a render does not ask for another. When the narration is no longer the one the file speaks (the render keeps which it was), the ties the render kept are listed instead. An excerpt or a file removed since is listed with its times and *removed since*, a file by its name and the work it had.

What a render keeps lives as long as anything points to that rendered file: the render, a post or an export.

A render also keeps which files it showed on this basis. When a file has since been changed to this basis or from it, the render is out of date and says why, even where nothing in the picture changed: only a new render can say what it shows. An upload already made from it stays as it is; its record lists what the render kept, each with its basis as it is now, and there is none for a render that kept no excerpt.

It is one text file, `excerpts.txt`, beside `metadata.txt` in each network's export folder (UTF-8, Windows line ends, labels in the interface's language):

```
Excerpts in this video
Video: Why the shadow on the stairs still works
File: why-the-shadow-on-the-stairs-still-works.mp4 (YouTube), 4:12
Written by Bardo 0.10.0 on 2027-01-15

Excerpts: 2, from 1 work, 0:17 in all (7% of the video)
Commentary over or within 10 seconds of them: 0:49 (19% of the video)

1. Nosferatu, F. W. Murnau, 1922
   Credit: Nosferatu (1922), directed by F. W. Murnau
   Basis: commentary or criticism, declared on 2027-01-12 at 14:05
   In the video: 1:02.0 to 1:11.0
   In the file: 1:18:20.4 to 1:18:29.4 (0:09; 0.3% of the file with the others)
   Sound: not heard
   Purpose: what is being criticised. The shadow arrives before the man does.
   Commented on by:
   - 1:00.4 "Murnau never shows the hand touch the door."
   - 1:09.8 "The shadow does it for him."

2. …

The basis, the purposes and the sentences are what the author of the video declared.
```

- An excerpt in several clips lists each under *In the video* and *In the file*. What is missing is written as such (*No sentence*, *Not said*).
- Every text the user typed goes on one line, as it was typed: this is a file for the user, not a post.
- The export is out of date when what its record says changed (its content, not the date, Bardo's version or the interface's language); one with no excerpts keeps the stamp it has today, and its folder gets no such file (one left by an earlier export is removed).
- An upload sends the record nowhere. *Save the record…* in the Publish stage's *Credits* section writes it for any rendered network, for a video that is uploaded and never exported. Where the file posted and the last one rendered differ, it asks which.

### Never to a model that draws

Nothing is added to what a declared import other than *my own* may do: its frames are never a reference, a portrait, a place picture, a scene chat image, a take's input, a thumbnail's background, or the start or end of a bridge, a follow-on clip or a clip edit (*Found scenes in the plan*). Drawn neighbours get no look line from it. Two things leave the computer: the file's sound, to the speech-to-text provider, when the user reads the file; and its credit line and notice, in the posts. The privacy policy already says both for a source's sound and a post's credits; #477 extends the first to footage in a video.

### With the rest of Bardo

- **A version in another language** copies the declaration and the excerpts with their purposes. A tie follows its sentence through the adaptation, which goes sentence by sentence; one that cannot be followed is lost. The version's cut is made new, as today, so its excerpts start *not on the cut*, one *Put back on the cut* away. A sound placed in the pause of an excerpt goes to the end of the sentence before it, and may need moving once the excerpt is back. A scene an excerpt covered whole shows in the version as in a rough cut, as one under a performed clip does.
- **A project package** and **a backup** carry declarations, excerpts and what renders kept of them. A package carries the cut too, so its excerpts arrive on it, each clip naming its own under the new ids. Deleting a video deletes them.
- **Run ahead** never declares, picks or places one.
- **Ads** have no dossier and no declared imports. **Highlight videos** ask no basis of their source (ADR-0065) and have no excerpts.
- **Ask Bardo** and the tours: the form, the list and the settings group join the place catalog.

### What the guide says

*Bases*, on the page *Dossier*:

> **Commentary or criticism**: footage of someone else's work that your narration comments on, criticises or analyses; type the work. You put it on the cut in excerpts, and say which sentences comment on each and what it is for.

> **Comentário ou crítica**: um vídeo de obra de outra pessoa que a sua narração comenta, critica ou analisa; digite a obra. Ele entra no corte em trechos citados, e você diz quais frases comentam cada um e para que ele serve.

The line under the bases:

> Bardo never assumes fair use or any other exception: the basis is your declaration, and whether it holds is yours to judge.

> O Bardo nunca presume uso aceitável (*fair use*) nem qualquer outra exceção: a base é uma declaração sua, e cabe a você julgar se ela se sustenta.

A page section, *Excerpts for commentary* (*Trechos citados*), says how to pick, place and describe one, what each measure counts, and that the limits are Bardo's own. Under *What the networks say*, dated, and read again on the day the slice is built (as read on 2026-12-22):

- YouTube says that courts decide fair use case by case and that it cannot; that crediting the owner, or a phrase that disclaims infringement, does not make a use fair by itself; and that small portions are likelier to be fair than large ones, though the heart of a work may not be.
- Its reused content policy is separate from copyright, and applies even with permission. It accepts clips used for a critical review, and wants viewers to see a meaningful difference from the original.

### As built

What #479 settled beyond the text above:

- **Dragging.** The media bin has no drag to the timeline, so there is nothing to redirect: a file on this basis has *Pick an excerpt…* in the place of *Open the map* and of its track buttons, and the editor refuses it whole from anywhere else.
- **The form after placing** takes the place of the map's moments, so the user goes on in the map; *Done* brings them back. The playhead goes past the excerpt, as with any stretch, so the next one goes after it.
- **Clips declared later** are kept as *in a pause* when no voice plays under them, else *over the voice*: the way they would be placed again.
- **A trim at a clip's start** with no voice under it takes the time out there: what starts with the clip stays with it.
- **In a pause**, an excerpt goes after those that already are in the same pause. Put back over the voice, one goes after an excerpt already showing there.

What #752 settled:

- **Whose it is.** Every clip of an excerpt carries whether its sound plays and its level, all of them the same, and the switch sets them together: a split, a join, a trim and an undo need no rule of their own. What the cut last had is kept with the excerpt, so one put back sounds as it did, and a version in another language and a package carry it.
- **Nothing changes by itself.** Excerpts from before play no sound, in a pause or not, and neither do clips declared later: the cut goes on sounding as it did until the user turns one on.
- **Where the mix has it.** The sound is of the video track's clips, so its level and mute are on that track's header and in the excerpts' list, shown while one plays its sound. It has no solo of its own; a solo on an audio track silences it, as it does the other tracks. Muted there, the music does not duck under it; under a solo it still does, as under the narration.
- **Its level** goes from −30 to +12 dB, as a track's, for each and for all.
- **In sync.** The picture and the sound of an excerpt that is heard are both read by the file's own clock, so a file whose sound starts late or has a gap stays in time; a gap is silence. The sound fades over 5 ms at its ends, not where one clip plays on from another, and a clip held past the end of its file is silent there. In a transition the sound changes at the cut.
- **A file with no sound** says so in the place of the switch. Which files have one is looked at as they are brought in, and once more in the background for one that was not (the copy a version has, or a package's); until then the excerpt is silent and its form says that Bardo does not know yet.
- **The render.** A render plan names the sound only where one is heard, so every other render stays up to date. Migration 0174. No ADR and no change to the privacy policy: nothing more leaves the computer.
- **A tie** is matched only among the sentences the cut plays.
- **The share of a file** is warned of once, at its first excerpt. One removed since a render has no warning of its purpose, which nobody knows any more. In the record, *with the others* is said only when several excerpts share the file.
- **The work and the credit line**: the line follows the work while the user has typed no other.
- **A record** is per network, in its *Credits*: of the posted file and of the last one rendered, when they differ. A line of the reviews groups the networks whose files show the same.
- **One over another.** An excerpt that goes on the cut may cover others. Nothing stops it: the form, or the list, says how many went off the cut and how many show for less, and one *Undo* brings them back.
- **The line** gives the commentary's time beside its share of the video, *commentary 23 s, 39% of it*, since its limit is of the excerpts' time.
- **A review** has one line per excerpt with all its warnings, four excerpts at most, then how many more have any, which opens the list at Edit.
- **The reuse share at Edit** is one line past its threshold too, with the policies behind its info mark, so the two lines leave room for the preview at 640 × 600. In a narrow window the form after placing takes the footage's place as well.
- **No limit** comes after the loosest value: past the most for the length and the share, below the least for the commentary.

## Originality and disclosure

- **Reuse share.** The Edit stage, the render review and the upload review (and the export's review) show the reuse share. Above the threshold a notice says that YouTube's reused content policy and its inauthentic content policy (which looks at whole channels of templated, mass-made videos), and TikTok's rule on unoriginal content for the For You feed, weigh how much of a video is someone else's material and how much is made for it; that the narration, the editing and the variety between videos are what make it the channel's own; and that 40% is Bardo's rule of thumb. It never blocks. Excerpts for commentary count in it as every declared import does, and have measures of their own beside it (*Excerpts for commentary*, *Measures*).
- **Synthetic content.** In a video whose dossier uses *Real facts*, the synthetic-content disclosure is turned on in the upload review, with the reason, when the cut shows a reconstruction or any drawn scene in a photographic look (a catalog style that `is_photographic`, a learned look, or a look from the channel's notes), or a derived clip. The user may turn it off and sees why it was on. The Dossier stage, when *Real facts* is ticked and the look is photographic, suggests a style that does not read as a photograph for reconstructions; the user decides.
- **Attribution.** Every post's text gets the attribution block for what its render shows that is not the user's own: a line per asset in the order they first appear (title, author, the licence's name and address, *changed* for every licence that allows changes since Bardo always changes the picture, *adapted from* for a derived clip, the copyright notice when the bank gives one, the page's address), then the notices: each licence's conditions that apply to a post, each declared import's notice, the dramatized notice and the ShareAlike note. The export metadata file always carries the full block.
- **The attribution card.** A network's render ends with an attribution card (composed by Bardo from a design, as the end card of ads, after the last word) whenever the block is not empty and that network's text cannot carry it whole: always on Kick, which takes no text, and on TikTok, whose caption the user finishes in the TikTok app; on YouTube, Instagram and X when the block does not fit with the rest of the text. So a dramatized video with no found media still gets a card on Kick and TikTok. The card shows each credit line in a short form (title, author, the licence's short name and short address, such as `creativecommons.org/licenses/by/4.0`, and *changed*) and each notice, at a fixed minimum text size, on as many pages as it needs, each long enough to read (at least 3 seconds, and 1 second per two lines); the text then says *Credits at the end of the video* where there is text. Its seconds count in the network's duration limits before the render is offered. The upload review and the export refuse a render whose attribution block is not empty and that has neither. A per-asset *Credit on screen while it plays* is offered, off by default.
- **Before publishing**, the upload review (and the export's review) re-checks each found asset's page for free: one that the bank deleted or whose licence changed since the download is listed with what changed. It never blocks.

Settled in the eighth slice (#442):

- **What a render credits.** A render keeps the files its plan shows, in the order they first appear (`render.credited_files`, migration 0107), so the block is read from what the file shows and not from today's cut. The block is built when it is shown, from the project's licence records and declarations as they are and the video's content language (the block's words exist in English, Portuguese, Spanish, German and French). A file that is not the user's own credits once; an adapted clip credits the record it came from with *adapted from*. No bank gives a copyright notice apart from its author and credit fields, so a line has none.
- **The line.** Long form (the post's text and the export file): `"Title" by Author · licence name · licence address · changed · page`. Short form (the card and the corner): the licence's short address (`creativecommons.org/licenses/by/4.0`) and no page. *Changed* is said for every licence that allows changes; *no endorsement implied* is one notice for every NASA, Pexels or Pixabay credit; the notices come in the order *no endorsement*, the declared imports' notices, the dramatized notice, the ShareAlike note. An address with `@`, `<`, `>` or a space, or that is not a web address, is left out of a line; a fragment is cut off.
- **Card or text, decided at render time.** The card is drawn before the post's text may be written, so the render decides: always on Kick and TikTok (and any network that takes no text); on YouTube, Instagram and X when the block would take more than half of the network's text limit, or does not fit the text written when the render starts. The render keeps the card's text (its fingerprint) and its length (`render.card`, `render.card_length_ns`). At upload and export the post's place is read again: *card* when the render's card shows today's block, *text* when the block fits after the footer, otherwise *missing*, which refuses the upload (*credits*) and the export (*Credits don't fit*) until the text is shortened or the video rendered again. A block that changed since the render (a record or a declaration changed, the video's language changed) no longer matches the card, and the render reads out of date.
- **The card.** Black pages of white text in Poppins, drawn by libass over a black clip appended after the last frame. Letters are 4% of the frame's short side, lines 1.5 letters apart, 8% margins at the sides and 10% at the top; a page holds as many lines as fit, wrapped at an average 0.62 letter width, and lasts 1 second for every two lines, at least 3 seconds. The card's length counts in the render's gates (`output_gates_with_card`) and in the file's duration. Where the card is used and the text has room, the text ends with the pointer line (*Credits at the end of the video*).
- **Credit on screen while it plays** is stored per asset (`credit_on_screen`, off unless a row exists) for found footage and declared imports other than *my own*, on the dossier's Media tab under *Credits on screen*. It draws the short credit line in the top-left corner, clear of the captions (2.6% letters on a dark band), for each span the clip plays; turning it on or off outdates the render. A version in another language copies it.
- **The bin.** Found footage and every declared import now reach the media bin and the timeline (since #479, one for *commentary or criticism* only as excerpts); pictures still wait for found scenes (#444). A basis other than *my own* may be declared for footage on the cut: its credit follows.
- **The page re-check** is *Check the pages again* in the Publish stage's *Credits* section, run when the user asks so the stage asks no bank on its own. It asks each built-in bank for the result by its id (`MediaBank::look_up`: Openverse's `/v1/images/{id}/`, NASA's `search?nasa_id=`, Commons's `pageids`, Pexels's `photos/{id}` and `videos/videos/{id}`, Pixabay's `id=`), for the records the project's renders credit, and lists each as unchanged, gone, under another licence (with *Open the page*) or not checked (no key, the bank's limit, no connection, a bank switched off). Only banks switched on are asked; an id that is not in the bank's own form (a UUID for Openverse, digits for Commons, Pexels and Pixabay, a NASA id) is refused before anything is sent, and *Open the page* opens only an `https` page that is not on a local network. Checking another video, or leaving Bardo, stops a check that is running. It never blocks. The privacy policy (version 10) says that it sends the results' ids and, for Pexels and Pixabay, the key.

## Jobs, costs and limits

| Step | Paid | Model | Cost purpose | Limit |
| --- | --- | --- | --- | --- |
| Index lookup (with a Firecrawl key) | no | none | none | before each pass; 5 records per index, 2,500 tokens quoted |
| Research pass | yes | main model, web search and fetch | *Dossier research* | ADR-0037's per pass; 1, 3 or 6 passes |
| Planning | yes | main model, no tools | *Dossier research* | one pass's notes; 5 questions, 12 terms |
| Writing the entries | yes | main model, no tools | *Dossier writing* | a run's notes; a fixed room to write |
| Story bible | yes | main model, no tools | *Story bible* | 60 entries; one call, its answer with room for 12,000 tokens |
| Dossier check | yes | main model, no tools | *Dossier check* | the script and the confirmed entries |
| Media search | no | none | none | 20 results per term and bank |
| Media review | yes | quick model with vision | *Media review* | 12 thumbnails a call; 120 candidates a run |
| Download | no | none | none | 50 MB a picture, 2 GB footage |

- **Ceilings.** A run's ceiling is the sum of its passes' ceilings (ADR-0037's, each), plus the planning (the first pass's notes at the most a pass can write) and the writing (every pass's notes at that size) each at their largest, with all their room to write. At November 2026 prices a pass's ceiling is about US$ 2.30, so a Quick run shows about US$ 2.50 at most, Full about US$ 7.50 and Exhaustive about US$ 15; a real pass is expected well under US$ 1, so a Full run usually costs some US$ 2 to 3. As in ADR-0037, the ceiling covers web pages and not a PDF the research fetched against its instructions. First guesses, corrected by the usual cost shown beside the ceiling once runs are recorded, and by a real-key run. With index leads on, each pass's ceiling is counted from a sample request that holds the largest leads a pass can be given (2,500 tokens, counted again at every step) and a pages list with room for the ten addresses the leads can add, so the ceiling still holds; the estimate says the lookups themselves are free.
- A run taken up again from Jobs is checked against Claude's budget for what it still has to pay: the passes, the planning and the writing whose results it does not hold.
- Every paid step is recorded under the video, checked against the provider's budget first, and follows ADR-0030: a step whose result the job holds is never paid again; a call lost on its way is recorded at its usual size and sent again only when the user retries.
- Searching and downloading count against nothing but the banks' own limits, which each adapter keeps.

## What travels

| With | Entries, marks, sources, questions, terms | Pool candidates | Found media and licence records | Declared imports | Thumbnails |
| --- | --- | --- | --- | --- | --- |
| A version in another language (ADR-0023) | copied | copied | copied | copied | no |
| A project package | yes | yes (records only) | yes | yes | no |
| A backup | yes | yes | yes | yes | no |
| The settings file | the default research depth, the review model, the banks' switches, custom descriptions (switched off), ShareAlike, the reuse threshold, the excerpts' limits, a channel's depth and finish; bank keys only as ticked keys | | | | |

Excerpts for commentary travel with their declared import: copied into a version, off its cut; in a package and a backup. A version's attribution block is in its own language; the entries stay as they are (the version's script is adapted from the source's, ADR-0023). Deleting a video deletes its dossier and its found files; a found asset a cut uses is not removed from the pool while the cut uses it.

## Privacy

The privacy page (both languages) says, and the policy's version rises with it (ADR-0012):

- the topic, the marks, the user's instruction, the questions and the confirmed entries are sent to Anthropic for research, planning, writing and checks, and the provider's web tools fetch the pages and make the searches the research asks for;
- search terms are sent to every media bank switched on, with Bardo's User-Agent and the bank's key, and the banks and the hosts of their thumbnails and files see the computer's IP address, as any site does; a custom bank is sent the same at the address its description names (#443);
- thumbnails of candidates, encoded again by Bardo, are sent to Anthropic for the media review;
- nothing of a video, a script or the user's files is sent to a media bank;
- *Check the pages again* sends each bank switched on the ids of its results the renders show (and the Pexels or Pixabay key).
- the scene plan sends Anthropic the found media list (what each piece shows, its kind, length and size, the confirmed entries it illustrates; a declared import's file name); a drawn neighbour's image request carries the look line; a bridge whose cut touches found media sends that frame to the video model, only under the rules of *Found scenes in the plan* (#444, policy version 12).
- a follow-on clip sends its video model the last frame the cut shows of the scene before (found media's only under the same rules) and, when it ends on the scene's image, that image (#446, policy version 13).

## With the interface styles and Ask Bardo

The dossier lands while the interface is redrawn (#393), under that spec's rules for work that lands meanwhile: it builds on the kit and the parts as they are on `main` the day a slice starts, writes no size by hand once the ratchet exists (#396), uses no colour outside the tokens and never asks which style is on. Until the layouts retire (#395) every screen change works in both layouts, in all ten themes and down to the narrow shell (640 × 600); afterwards, in every style. Each slice that draws something names in its issue the shared pieces it touches (a video's stage list, Settings, a job kind, a cost purpose) and runs between the redesign's slices, never beside one; the slices marked *draws nothing* may run beside them.

Each new place (the Dossier stage and its tabs, Settings › Media banks, Settings › Dossier) joins the place catalog of Ask Bardo (#418) with its needs, in the slice that adds it, with its guide page and tour.

## Testing

- **Domain**: marks, names and states, taking an answer in (unread sources dropped, fiction without sources, duplicates, rejected kept, the 200 limit), the pass focus order, `{{dossier}}` and the fixed headings, the real-person check on every kind of prompt, the check's framing and marks, the licence table and its refusals, dual licences, the description's validation (pointers, YAML and JSON read the same, refused YAML features, `https`, hosts, IP literals, network hosts, key headers, literal keys, unmapped and refused codes), the network-host filter on results, credit text cleaning, the reuse share, the attribution block and where the card is needed per network, the card's length.
- **Fetcher**: private, loopback and link-local addresses, IP literals and redirects out of the hosts refused; sizes cut while streaming; kinds read from bytes; SVG and PDF refused; thumbnails encoded again without metadata.
- **Adapters**: each built-in bank's search and file request against its current documentation, with recorded fixtures (a refused and an unknown licence, a rate limit, a missing field, a result pointing at a network); a description run against a recorded response; no real key in any slice.
- **Jobs**: a pass's notes, the planning and the writing kept across a close and a stop, and a step whose result is held never paid again; a review batch never paid twice; a download that stops resumes or starts over without a second copy; follow-ons made in order and staled in a chain.
- **Media**: each finish's filters on a test card in both frame shapes; the conform of interlaced and odd-rate footage; a found clip's in point, stretch and hold; a follow-on's first frame equals the previous scene's last frame; the sidecar refuses a playlist or a remote input in a downloaded file.
- **Real key** (the regression pass's real-key session): a Full dossier on a game franchise and on a space mission in each language, judged for sources that say what the entry says and for pages read twice across passes; a review batch billed against its ceiling; the attribution on each network.
- **Windows** (the regression pass's Windows session): a pool of 200 thumbnails scrolling smoothly; a 1 GB footage download with a stop and resume; the render with each finish and an attribution card.
- **Excerpts** (#479, #752). *Domain*: the measures on built cuts (two excerpts of one file, a second played twice, a split, a held last frame, a cut with no narration under an excerpt); ties across a changed script, a repeated sentence and a sentence cut out; both placements, a trim and a *Delete* in a pause (the middle of three, one with music across it), and *Take off the cut* (split, trimmed, beside another excerpt, with an effect under it, at the start of the cut) with their undo, every later word under the same picture after each (property test); stretches taken from a saved cut and put back; the record's text. *App*: a basis declared for footage already on the cut and changed back; putting all back after a new narration; a plan under way when the basis is declared; a package's cut naming its excerpts; the picker, the plan's request and every model's input without the file; the record of a render after its excerpt was removed; a render whose file changed basis; reviews of a render whose cut has since lost its excerpts.

## Not in this feature

- Found audio (sound effects or music from banks). Music stays generated or imported.
- Media taken from any social network, or from a page the research read.
- Found media under a NonCommercial, NoDerivatives or unknown licence, or offered on the ground of fair use: what a bank brings needs a licence Bardo knows. The user's own declaration of *commentary or criticism* is another matter (*Excerpts for commentary*, ADR-0068).
- Saying whether an excerpt is fair use, or how likely a claim is; blocking on a measure of excerpts; finding or proposing excerpts; stills with the *commentary or criticism* basis; captions of what an excerpt says.
- A bank that needs a sign-in, or a bank description that runs code.
- Real people saved to the World, drawn from their photos, or named in a prompt for a model that draws or animates.
- Found media as a thumbnail's background.
- Dossiers on ad projects.
- Translating a dossier's entries for a version.
- Checking a finished video against the banks or the networks' matching systems.
- Claude drafting a bank description from a bank's documentation (a later slice can, on the same format).

## Acceptance

- A video without a dossier sends byte for byte what it sends today, and opens and goes on from Script as before.
- A fact or a myth a model wrote always names a page its run read; an entry with no such page is never stored; fiction is stored without sources.
- Only confirmed entries reach a prompt; research again adds and never changes a confirmed, edited or rejected entry.
- No prompt for a model that draws or animates is sent while it names a real person of the dossier, from the first slice that sends `{{dossier}}`.
- The dossier check marks a statement no entry backs and a myth framed as true, leaves fiction alone when the video uses it, and locks nothing.
- A step whose result a run holds is never paid again; what a run records never exceeds the ceiling shown, PDFs aside as in ADR-0037.
- No candidate under a refused or unknown licence, or pointing at a social network, is ever shown; with *Allow ShareAlike licences* off, no ShareAlike candidate is shown; a Pixabay candidate is approved only once reviewed and not warned of a logo.
- No picture reaches a cut until found scenes (#444); found footage and declared imports reach it with their credits in every post, those for *commentary or criticism* as excerpts only.
- A file is downloaded only after the user approved its candidate, only through the fetcher, and is kept with its licence record; a private address, an IP literal, a redirect out of the bank's hosts, an oversized file or a refused kind fails it.
- No found picture or frame reaches an image model; a found frame reaches a video model only for a bridge or a follow-on, under a licence that allows changes, not from a declared import other than *my own*, and only once reviewed and not warned of an identifiable person or a minor.
- Every post of a video whose attribution block is not empty carries it in its text or on an attribution card, always on a card for Kick and TikTok; every CC BY or BY-SA line, on the card too, names the licence's address and that the picture was changed; the export metadata file carries the whole block; the upload review and the export refuse a render with neither.
- Credit text from a bank holds no markup, mention or tag.
- The reuse notice shows above the threshold at Edit, the render review and the upload and export reviews, names both YouTube policies and TikTok's rule, and never blocks.
- In a *Real facts* video, a reconstruction or any drawn scene in a photographic look, or a derived clip, turns the synthetic-content disclosure on, with the reason.
- A bank description pointing at a social network's host, an IP literal, an `http` address, a literal key or a licence code that does not exist is refused when added; an imported description arrives switched off.
- The privacy page describes what a dossier sends and to whom, and the policy's version was raised.
- Guide pages and tours updated in the same PR as each screen change (coverage test in `crates/app/src/guide.rs`); pt-BR and en-US; new terms in `docs/CONTEXT.md`.
- Footage declared as *commentary or criticism* reaches the cut only as excerpts; no scene shows it, no plan's request names it, and no frame of it reaches a model.
- An excerpt with no sentence, a lost one, one past a limit or a cut with less commentary than excerpts warns at Edit and in the three reviews, and nothing is ever blocked by it.
- A video with no such footage shows, sends, renders and exports exactly what it did before.
- The excerpt record says what the rendered file shows, whatever the cut became since.

## Slices

In order where they share migrations, the stage list, templates and i18n; one fresh thread each. Each is a sub-issue of #433. Each slice that adds a kind of record also extends delete, backup, the settings file, versions and the project package for it, as *What travels* says.

1. **#435 The Dossier stage, by hand**: the dossier, marks, entries with their names and states, the stage with its Topic and Entries tabs and the *Optional* state, entries typed and reviewed, `{{dossier}}` in the Script and Image prompt templates with the real-person check on every prompt to a drawing or animating model, travel rules for entries.
2. **#436 Research the dossier** (after #435): research depth (profile, channel, run), the dossier research job in passes with its focus order, planning, questions and media terms (stored), writing, taking in, research again with an instruction, ceilings, budgets and costs, the privacy page.
3. **#437 The story bible** (after #435; runs after #436): the bible call in the same work, fiction entries, *Save to the World*, the dramatized mark on a video (its notice is shown from #442).
4. **#438 The dossier check** (after #436): the check call with framing, its flags on the Script stage, the count on Narration, the check inside the script job's estimate.
5. **#439 Licences, found media and declared imports** (after #435; draws little): the licence catalog, the *picture* media kind, the *found* asset source, licence records, declared imports and *Declare another basis* on the Media tab, derived-clip links, travel rules. Found assets and declared imports other than *my own* stay out of the media bin and the timeline until #442.
6. **#440 Media banks and the pool** (after #439): the media bank port, the fetcher, the five built-in adapters with their etiquette in their acceptance, Settings › Media banks, media terms, the search and its filters, credit text cleaning, the pool grid, approve and reject, the download job, the privacy page.
7. **#441 The media review** (after #440): the vision call, summaries, look lines and their checks, fit, warnings, ranking, the Pixabay approval rule, its ceiling and cost.
8. **#442 Attribution** (after #440; before any found asset reaches a cut): the attribution block and its lines, the dramatized notice, the attribution card per network with its pages and duration, on-screen credits, the refusal in the upload and export reviews, the free re-check before publishing, the ShareAlike note; found assets and declared imports join the media bin.
9. **#443 Custom banks** (after #440): the description format in YAML and JSON, its validation, *Test search*, the licence-mapping record, the settings file.
10. **#444 Found scenes** (after #441 and #442): the *found* scene kind beyond ads, the planner's choice from the approved pool, in points, stretch and hold, drawn neighbours' look line, the rules on what found media may reach, bridges next to found scenes as derived clips, reconstructions, the reuse share and its notice, the synthetic-content rule.
11. **#445 The finish** (independent; draws its picker): the finishes and the conform in proxies and render, the channel default and video override, *Keep as it is*, the test card.
12. **#446 Follow-on clips** (after #444 for found scenes; the drawn-only part may start after #445): the option, its suggestion, ending on the scene's image, order and stale chains, the licence and warning rules, derived follow-ons, and the check of models that extend a video.

Excerpts for commentary, sub-issues of #468, after the slices above:

13. **#479 Excerpts for commentary** (after #477): the basis, picking on the footage map, purposes and tied sentences, both placements, *Take off the cut* and *Put back on the cut*, the measures and their settings, the warnings at Edit and in the reviews, what a render keeps, the record and its export, travel rules, guide and tour.
14. **#752 Their own sound** (after #479 and #708): *Play its sound*, its level, ducking and loudness.
