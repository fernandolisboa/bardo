# Topic dossier spec

- Status: Proposed. Defaults chosen on 2026-12-03; each slice may revisit its own details before it starts.
- Date: 2026-12-03
- Parent issue: #433 (part of the PRD, #4)
- Builds on: web research behind a port and reviewed before use (ADR-0037), the claims check of ad scripts (#276), paid calls sent once (ADR-0030), streamed answers (ADR-0031), a stopped job gives up its request (ADR-0034), text jobs at work on the same thing (ADR-0036), visual styles applied by Bardo (ADR-0032), the storyboard plan (ADR-0029), stretched clips (ADR-0033), AI bridges (ADR-0050), clip models that end on a given frame (#362), imported media, the World (#337, #338), learned styles (ADR-0052), projects and packages (ADR-0047, ADR-0048), YouTube data retention and the privacy policy (ADR-0012), costs and budgets
- Decision records: ADR-0055 (`docs/adr/0055-a-dossiers-items-are-marked-sourced-and-reviewed-and-the-script-is-checked-against-them.md`), ADR-0056 (`docs/adr/0056-found-media-come-from-libraries-with-a-known-licence-and-carry-it-to-every-post.md`)

## Goal

A video about something real is as good as what its script knows. Today the script is written from a theme's title and angle and from what the model remembers; nothing says where a fact came from, and every picture is drawn. A history of a game franchise, a mystery, a biography or a space mission is told better with what is actually known about it, with the legends told as legends, and with real pictures and footage where they exist and may be used.

A **dossier** does that work before the script. For a video's topic, Bardo:

- researches on the web, in as many passes as the user asks for, and writes down **facts** with the pages they came from, **myths** with where they circulate, or, for fiction, a **story bible** it invents;
- searches **media libraries** for pictures and footage under licences that allow the video to use them, and recommends the ones that fit;
- waits for the user: every item and every picture is approved, removed, edited or asked for again before anything reaches a script or a scene.

The scene plan then mixes **found scenes** (a picture or a stretch of footage from the pool) with generated ones, and a per-video **finish** makes both read as one video. A generated scene can also start from the last frame of the scene before it, so consecutive shots flow.

## Principles

- **Sourced, marked and reviewed.** Every item of a dossier is a **fact**, a **myth** or **fiction**, and says so wherever it goes. A fact or a myth a model wrote names a page the research read; fiction names none. Nothing a model wrote reaches a prompt before the user confirms it (ADR-0037, ADR-0055).
- **Facts are stated as facts, myths as myths.** The script is checked against the confirmed items: a statement no item backs, or a myth told as a fact, is shown where the user decides. The check locks nothing, as the claims check of ads.
- **Only media the video may use.** Found media come only from media libraries, under a licence Bardo knows and allows; never from a page the research read, never from a social network, and never under a licence Bardo does not recognise. Bardo never assumes fair use (ADR-0056).
- **Every licence travels with its media.** A found picture or clip carries its licence record into the project, its credit into every post that uses it, and its conditions into the review before publishing.
- **The user's own material, declared.** What no library offers (gameplay, a press kit, a publisher's trailer) comes in as an import with the basis the user declares. Bardo keeps the declaration and shows what it asks for; it does not judge it.
- **AI-assisted, never automatic.** Bardo lists and recommends; the user picks. Research again adds and never overwrites what the user reviewed.
- **Nothing paid without an estimate, and nothing paid twice.** Each paid step shows its ceiling first and follows ADR-0030. Searching a media library is free and says so.
- **Originality.** The narration is always written for the video. Found media illustrate it; when they make up too much of the video, Bardo says so before rendering and publishing.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands.

| Term | Meaning |
| --- | --- |
| **Dossier** | What Bardo and the user know about a video's topic before its script: the **marks** the video uses, its **items**, the pages its research read, its **media pool** and its runs. One per video project, optional. Not offered on ad projects, which have their product's research and sheet. |
| **Mark** | What an item is: **fact** (true, with a source), **myth** (a legend, rumour or disputed claim that circulates, with where it does) or **fiction** (invented for the video). A video uses any combination of the three, at least one, chosen on the Dossier stage: *Real facts*, *Myths and legends*, *Fiction*. A video that uses fact and fiction together is **dramatized**. |
| **Item** | One entry of a dossier, at most 400 characters: an **event** (with a *when*, free text: a date, a year, an era), a **person**, a **place**, a **work** (a game, a book, a film, a product), a **thing** or a **point** (anything else worth saying), with its mark, its sources and its state. |
| **Item state** | *Confirmed*, *found* (written by a model; waits for the user) or *rejected* (kept, so a later run does not bring it back as new). Only confirmed items reach a prompt. |
| **Source** | A page an item came from: an address, a title and when it was read, always one the research read. A typed item may have the address the user pastes, or none. |
| **Real person** | A person item marked fact. A real person is never saved to the World, never a reference picture's subject, and never named in a prompt for a model that draws or animates. |
| **Depth** | How far a research goes, in **passes**: *Quick* (1), *Full* (3) or *Exhaustive* (6). A profile setting (Full unless changed), which a channel may override and a run may change. |
| **Pass** | One web research within the limits of ADR-0037 (8 searches, 5 pages, 20,000 tokens of any one page), with one focus: the first pass the overview, each later one a question. |
| **Story bible** | The fiction items of a dossier, written by a call with no tools: characters, places, events in order and the rules of the story's world. |
| **Dossier check** | What the script states about the world, each statement tied to a confirmed fact or myth, or left unbacked; a myth stated as a fact is marked. Like the claims check of ads, it belongs to the text it read and locks nothing. |
| **Media library** | A searchable collection of pictures and footage with a licence per item. **Built-in** libraries have their own adapter (Wikimedia Commons, Openverse, NASA Image and Video Library, Pexels, Pixabay); **custom** libraries are described by a **library description** file. Each is switched on or off in Settings. |
| **Library description** | A YAML or JSON file that tells Bardo how to search a library with one request, where to read each result's fields, how the library's licences map to Bardo's licence codes, which hosts its files come from and whether a key goes in a header or in the query. Data, never code (ADR-0056). |
| **Licence** | One of Bardo's licence codes, each with what it asks for and allows: attribution, modification, commercial use, share-alike and its **conditions** (text shown before publishing). Some are **offered**, some are known and **refused** (any NonCommercial or NoDerivatives licence), and a value no code matches is unknown, which a library's result never gets past. |
| **Media pool** | A dossier's **candidates**: pictures and footage found in the libraries, each with its library, its page, its author, its licence, a thumbnail and, once reviewed, a **description**, a **look line**, a **fit** score with its reasons and its **flags**. A candidate is *waiting*, *approved* or *rejected*. |
| **Media terms** | What a dossier asks the libraries for: short search terms in English, each with what it should show. Written by the research's first pass, edited and added by the user. |
| **Media review** | A paid call in which a model with vision reads a batch of thumbnails and writes, for each, what it shows, its look line, its fit with the dossier and its flags. |
| **Look line** | One English sentence on how a candidate looks (period, medium, colour or black and white, grain, framing), written by the media review. Text only: it can steer a generated neighbour; the picture never goes to a model that draws. |
| **Flag** | Something a candidate's review or its library says to look at before using it: a watermark, text on the picture, a logo or trademark, an identifiable person, a minor, or a restriction the library states (Wikimedia Commons's personality rights or trademark notices). A candidate with a watermark is hidden unless the user shows it. |
| **Found media** | A media asset whose source is **found**: an approved candidate, downloaded into the project folder, with its **licence record**. |
| **Licence record** | What Bardo keeps about a found asset or a declared import, unchanged after it is made: the library, the item's id and page, title, author and author's page, the licence code and its address, the credit line, the conditions, when it was found and downloaded, and the file's size and checksum. |
| **Declared import** | A file the user brings in for a dossier with a **basis**: *the publisher's content rules* (with their address), *a press kit* (with its address), *permission granted* (by whom, typed), *my own* or *other* (typed). It carries a credit line and a **notice** the user types (such as "Not endorsed by …"). Only *my own* may be changed by a model. |
| **Found scene** | A scene of a plan whose picture is found media or a declared import instead of a drawing: a still with motion, or a stretch of footage from an **in point**. One of the **scene kinds**, beside the ad's. |
| **Finish** | How every picture of a cut is graded at render and in the proxies, generated and found alike: *None* (as today), *Neutral* (conformed only), *Documentary*, *Archive*, *Cinematic* or *Vivid*. A channel default and a per-video override; a clip may be kept as it is. |
| **Continuation** | A scene's clip made from the last frame of the scene before it, instead of from its own image, and, with a model that ends on a frame, ending on the scene's image. |
| **Reuse share** | The share of a cut's picture time shown from found media and declared imports other than *my own*. Above the **reuse threshold** (40% unless changed) Bardo shows a notice. |
| **Credits** | The block of credit lines and notices for the found media and declared imports a render shows, in the video's language, added to every post's text, and the **credits card** a render ends on when a network's text cannot hold the required credits. |

## Where it lives

A new stage, **Dossier**, first in a narrated video project and in a loose video, before Script. It is optional: a video that never opens it goes from Script as today, and the stage says *Skipped* until the user starts one. The stage has three parts:

- **The topic**: the theme's title and angle (read only; edited where the theme is), the marks this video uses, and the depth.
- **Items**: grouped by mark, then by kind (events in the order of their *when*, then people, places, works, things and points). Each shows its text, its sources (opened in the browser on click, `http` and `https` only), its state and, for a fact holding a digit, *Check the numbers against the source*. Filters: waiting only, by mark, by kind.
- **Media**: the media terms, the pool as a grid of thumbnails with library, licence and flags on each, a preview on click, and the declared imports. Approved candidates are what the scene plan may use.

**Settings › Libraries** lists every library with its switch, its key when it needs one (in Windows Credential Manager, like every key), the licences it offers, *Test search*, and *Add a library from a file* for custom ones. **Settings › Dossier** holds the default depth, *Allow ShareAlike licences* (off), and the reuse threshold. A channel's settings hold its depth override and its default finish.

## The dossier and its research

### Starting

*Start the dossier* asks for the marks (*Real facts* is ticked for a theme from a niche, nothing for a loose video) and shows the depth and what the run will cost at most. With *Real facts* or *Myths and legends* ticked, the run researches; with only *Fiction*, it writes a story bible and researches nothing.

### A research run (ADR-0055)

One **dossier research job** per run, with progress, cancel and resume, holding the video as its work (ADR-0036): no second run of the same dossier starts beside it, and items are not edited while it runs (edits waiting in the form are saved first).

1. **Passes.** Each pass is one web research through the web researcher port (ADR-0037), with its limits, its single continuation after a pause and its ceiling. The first pass reads the theme, the channel's niche and language and the marks, and writes notes, up to five **questions** for later passes (what is still unclear, disputed or worth a closer look) and up to 12 media terms. Each later pass takes one question, in order: the user's instruction first when the run has one; then, with *Myths and legends* ticked and room for it, one pass on the legends, rumours and disputed claims of the topic; then the first pass's questions. A later pass is told the addresses already read so it looks elsewhere; it gets the question, not the earlier notes, so every pass costs about the same. A pass's notes are kept in the job's checkpoint before the next pass starts.
2. **Writing.** A text call with no tools reads every pass's notes as quoted material and answers in a fixed schema: items with mark, kind, text, *when* and the addresses they came from, and the media terms. The answer is kept once it parses.
3. **Taking it in.** Bardo, not the model, decides what an item's sources are worth:
   - Every item from the answer starts *found*.
   - A fact or a myth that names no page the run read is dropped; a fiction item is stored without the sources it names.
   - An item whose text matches one the dossier holds (ignoring case and spaces) is not added again, whatever its state; a rejected item stays rejected.
   - A dossier holds at most 200 items that are not rejected; a run that finds it full says how many it left out.
   - Media terms are added when they are new.

**Research again** runs the same job with an optional instruction ("find what happened to the studio after 2010"), as its first focus. It adds; nothing confirmed, edited or rejected changes.

### The story bible

With *Fiction* ticked, *Write the story bible* is one text call with no tools: from the theme, the channel's niche and aesthetic notes, the confirmed fact and myth items when there are any, and the user's instruction, it writes fiction items (characters as persons, places, events with their order in *when*, and points for the rules of the story's world), at most 60, every one *found*. A dramatized video's bible keeps the confirmed facts as they are and invents around them.

A fiction person or place can be **saved to the World** as a character or a place (its text as the appearance or description), which links it; a real person cannot.

### Reviewing

Each item is confirmed, edited (an edited model item becomes the user's, confirmed), rejected or deleted. *Confirm all waiting* asks first and skips facts that hold a digit, which stay for one by one. The user adds items by hand, with any mark, confirmed at once.

### What reaches the script and the plan

The Script and Image prompt (scene plan) templates gain the variable `{{dossier}}`: the confirmed items, grouped by mark, each group under a fixed English line that says how to use it (*state as fact*, *tell as a legend or claim, never as fact*, *invented for this story*), events in order. When a template does not place it and the dossier has confirmed items, Bardo adds it after the prompt under a fixed heading, as for a learned style's sections. Found and rejected items never reach a prompt. A video with no dossier sends exactly what it sends today.

### The dossier check

After a script is written or edited, *Check the script* (and a check started by itself when a written script arrives) sends the script and the confirmed items to a text call with no tools, which answers in a fixed schema: each statement about the world with its sentence, what it says and the item that backs it, or none. Bardo keeps the statements and marks:

- a statement no confirmed fact or myth backs: *unbacked*;
- a statement backed by a myth that states it as true: *myth told as fact*;
- in a dramatized video, nothing for statements backed by fiction.

The check belongs to the script text and the items it read; once either changes it is out of date. It locks nothing: the Script stage shows the marks beside the sentences, and the Narration stage says how many are open. Cost purpose *Dossier check*.

**Dramatized videos**: every post's text carries a notice in the video's language, *Contains dramatized scenes and invented details*, placed where each network shows it.

## The media pool

### Libraries (ADR-0056)

A domain port, the **media library**: search with terms, kinds (picture or footage), a page and an orientation, returning candidates; and download one candidate's file to a path with the job's stop. Every adapter lives behind it; no other crate knows a library's protocol. Built-in, with their own adapters:

| Library | Kinds | Key | Licences it brings |
| --- | --- | --- | --- |
| Wikimedia Commons | pictures, footage | none; Bardo's User-Agent | public domain, CC0, CC BY, CC BY-SA, others refused or unknown; a file with several licences takes the most restrictive one it states; restrictions read from its metadata |
| Openverse | pictures | none (an optional key raises its limit) | CC0, public domain mark, CC BY, CC BY-SA, others refused |
| NASA Image and Video Library | pictures, footage | none | US federal government work, with NASA's conditions (no endorsement, no insignia or logos); items that name another rights holder are unknown |
| Pexels | pictures, footage | free key | the Pexels licence |
| Pixabay | pictures, footage | free key | the Pixabay content licence |

Each adapter is checked against the library's current documentation and terms in its slice, with recorded fixtures, and keeps to them: requests a human search makes (no crawling and no mass download), the library's rate limit, its caching rule (Pixabay asks for 24 hours), a User-Agent that names Bardo, its version and the guide site, and a download only after the user approved the candidate (never a hotlink kept in the project).

**Custom libraries** are added from a library description (format below). The Internet Archive is not built in: its licence is a free field many items leave empty; a description may map its licence addresses, and items without one stay unknown.

### Licences

| Code | Attribution | Changes | Commercial | Share-alike | Offered |
| --- | --- | --- | --- | --- | --- |
| `public-domain` (marked public domain, no known copyright) | credited anyway | yes | yes | no | yes |
| `cc0` | credited anyway | yes | yes | no | yes |
| `us-gov` (a work of the US federal government; conditions from the library) | credited anyway | yes | yes | no | yes |
| `cc-by-2.0`, `cc-by-2.5`, `cc-by-3.0`, `cc-by-4.0` | required | yes | yes | no | yes |
| `cc-by-sa-2.0` to `cc-by-sa-4.0` | required | yes | yes | yes | only with *Allow ShareAlike licences* |
| `pexels`, `pixabay` (conditions: never resold unaltered; an identifiable person never shown in a way that offends or implies endorsement) | credited anyway | yes | yes | no | yes |
| any NonCommercial or NoDerivatives CC licence | | | | | refused: a monetized channel is commercial use, and Bardo always crops, scales and grades |
| anything else | | | | | unknown, never offered |

Bardo credits every found item, required or not. *Allow ShareAlike licences* says, when turned on and again in the review before publishing a video that uses one, that a ShareAlike licence may require the whole video to be shared under the same licence.

### Searching

**Search the libraries** runs the media terms (all, or the ones the user ticks) on every library switched on, at most 20 results per term and library. It is free and says so; it needs no Claude key. Results are deduplicated by page and file address; a result whose licence is refused or unknown is left out and counted (*12 left out for their licence*). Thumbnails are kept in a cache on the computer for seven days and never travel. A library that fails or hits its limit does not stop the others; it says why.

### The media review

**Review the candidates** sends the waiting candidates' thumbnails, in batches of 12, with the confirmed items and the media terms, to a model with vision (the quick model, `claude-haiku-5-5`, unless changed in Settings › Dossier). It answers in a fixed schema per thumbnail: what it shows (at most 200 characters, in the interface language), its look line (English), a fit score from 0 to 100 with a reason, the dossier items it illustrates and its flags. The batch's answer is kept before the next batch is sent; a job taken up again never pays for a batch it holds. A thumbnail's text that addresses a model is data: the call has no tools and answers only in its schema. The pool is then ranked by fit, approved candidates first. Cost purpose *Media review*, with its ceiling shown first.

### Choosing

On each candidate: *Approve*, *Reject*, *Preview* (the library's preview in the app; footage plays from the library's preview address while the user watches, and nothing is kept), *Open the page*. Approving downloads the file in a **media download job**: `https` only, from the hosts the library declares, at most 50 MB for a picture and 2 GB for footage, read by the media sidecar like any import and refused if it does not play; then it becomes found media with its licence record. A rejected candidate stays rejected across searches.

**Declared imports** are added on the same tab: the file, its basis, its credit line and its notice. The confirmation and its time are kept, as for an imported picture.

### Media from the research pages, and from networks

The pages the research reads are sources of text. Nothing on them, picture or video, enters the pool. No library may name a host of YouTube, TikTok, Instagram or Facebook, X or Kick, or their media hosts; a description that does is refused. Bardo never downloads from a social network, whatever its licence says (ADR-0052).

### Library description format (version 1)

A description is a YAML file (`.yaml` or `.yml`) or a JSON file (`.json`) with the same layout; YAML is what the guide shows, since it is easier to read and write by hand. Both are read into the same typed description and validated the same way; Bardo writes YAML when it saves or exports one.

```yaml
format: 1
name: Example Archive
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

licences:           # the library's value: Bardo's code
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
- Paths are JSON Pointers into the library's response, which must be JSON. `id`, `page`, `thumbnail`, `file` and `licence` are required; the rest may be missing.
- `key` is optional (`in: header` or `in: query`); the key is asked for in Settings and kept in Credential Manager, never in the file.
- `licences` maps the library's values to Bardo's codes. A value it does not map is unknown; a mapping to a code that does not exist is refused when the file is added.
- Every address is `https`; the search host, the thumbnail and file hosts must be in `hosts`, and a redirect to a host outside it fails the download.
- Adding the file validates it, then *Test search* shows the first results with their licences before the library can be switched on.
- A description is a profile's setting: the settings file carries it and its switch, never its key. A built-in library cannot be replaced by a description of the same name.

A library that needs a sign-in (OAuth) or two requests per result is not described this way; it becomes a built-in adapter.

## Found scenes in the plan

**Scene kinds.** A plan of a video with approved media or declared imports has a new scene kind, **found**, beside *drawn*. The planner gets the approved pool (each candidate's number, what it shows, its kind, its length, the items it illustrates) and may give a scene a candidate number instead of an image prompt. The user turns any scene from drawn to found (picking from the pool) or back; a drawn scene keeps the drawing it had, and a found scene keeps its media while it is drawn.

**A found still** is shown with motion on stills like any still, framed by the cut's framing. **Found footage** plays from its **in point** (the start unless moved, set on the scene with a scrubber) for the scene's length, without its sound. Footage shorter than its scene is stretched within ADR-0033's limit; beyond it the scene says *Footage shorter than the scene* and the cut holds its last frame.

**Generated neighbours.** A drawn scene right before or after a found scene gets *Match the look of the neighbouring footage:* and that candidate's look line added to its image prompt, unless the user turns it off on the scene. It changes the next drawing only. The video's look (ADR-0032) is unchanged: the style's line is still in the prompt.

**Found media never go to a model that draws.** A found picture or a frame of found footage is never a reference shot, a portrait, a place picture, a scene chat image to edit, or the input of a take. It goes to a video model only as the start or end frame of an AI bridge (ADR-0050) or of a continuation, and only when its licence allows changes and it is not a declared import other than *my own*. A clip edit (ADR-0051) is never offered on a found scene.

**Real people.** The planner is told that real people are shown by role, era and setting, never by name or likeness. An image prompt (planned or edited) that names a real person of the dossier is marked and is not drawn until the name is gone. A scene the planner marks as a **reconstruction** (it shows a real event or a real person) is listed on the scene; the user may change the mark.

## The finish

A finish is a fixed set of media-sidecar filters, applied to every clip of the cut in the proxies and the render: generated, found, imported and performed. Every finish but *None* also **conforms** each clip: scaled and cropped to the frame by its framing, at the cut's frame rate, deinterlaced when the source is interlaced, square pixels. *Documentary* lifts contrast lightly and adds fine grain; *Archive* lowers saturation, adds grain and a light vignette and softens; *Cinematic* adds contrast and a warm and cool split; *Vivid* adds saturation and contrast. A clip can be set to *Keep as it is* (conformed only). New channels default to *None*; the Dossier stage suggests *Documentary* for a video whose plan has found scenes, and the user applies it. The finish is part of the cut: saved and undoable. Its exact filters are fixed in its slice and shown on a test card in the guide.

## Continuation

A scene's clip can be a **continuation**: *Continue from the previous scene* on the scene, off unless the user turns it on.

- The clip starts from the last frame the viewer sees of the previous scene in the cut (a clip's last frame read as ADR-0050 reads it; a still's picture as it is) instead of the scene's image; the motion prompt says where it goes.
- With a model that ends on a frame (#362), *and end on this scene's image* is offered, so the clip arrives where the scene was drawn.
- Bardo suggests it (a mark, never turned on by itself) when the planner says a scene continues the one before, in the same place with at least one cast member in common.
- A continuation is tied to the previous scene's picture (file, in point, place and length); once it changes, the clip is stale, as a clip of an image the scene no longer uses.
- After a found scene, it is offered only under the rule above (a licence that allows changes; no declared import other than *my own*).
- It is sent once and priced as any clip of its model.
- **More than one frame**: a model that continues a whole video (an extend) could start from the previous clip's last seconds. Its slice checks which models Bardo has offer it and their price; if one does, it is the same option with that model; if none does, a follow-up issue is filed.

## Originality and disclosure

- **Reuse share.** The Edit stage, the render review and the publish review show the share of the cut's picture time that is found media and declared imports other than *my own*. Above the reuse threshold, a notice says that the networks' rules on reused and unoriginal content (YouTube's reused content, TikTok's eligibility for the For You feed) look at how much of a video is someone else's material, and that the narration and the editing are what make it the channel's own. It never blocks.
- **Synthetic content.** In a video whose dossier uses *Real facts*, a reconstruction scene drawn or animated in a photographic look (a catalog style that `is_photographic`, a learned look, or a look from the channel's notes) turns the synthetic-content disclosure on in the upload review, with the reason. The Dossier stage, when *Real facts* is ticked and the look is photographic, suggests a style that does not read as a photograph for reconstructions; the user decides.
- **Credits and notices.** Every post's text gets the credits block for the media its render shows: a line per item (title, author, licence and the page address, in the order they appear), then the notices: each licence's conditions that apply to a post (NASA's no endorsement), each declared import's notice, the dramatized notice, and the ShareAlike note. Each network's text limit is checked at the Publish stage. When the required credits do not fit (attribution-required licences and declared imports with a credit line), that network's render ends with a **credits card** (composed by Bardo, as the end card of ads, a few seconds after the last word), and the text says *Credits at the end of the video*; the upload review refuses a post that has neither. The export metadata file always carries the full block. A per-item *Credit on screen while it plays* is offered, off by default.

## Jobs, costs and limits

| Step | Paid | Model | Cost purpose | Limit |
| --- | --- | --- | --- | --- |
| Research pass | yes | main model, web search and fetch | *Dossier research* | ADR-0037's per pass; 1, 3 or 6 passes |
| Writing the items | yes | main model, no tools | *Dossier writing* | reads at most every pass's notes |
| Story bible | yes | main model, no tools | *Story bible* | 60 items |
| Dossier check | yes | main model, no tools | *Dossier check* | the script and the confirmed items |
| Media search | no | none | none | 20 results per term and library |
| Media review | yes | quick model with vision | *Media review* | 12 thumbnails a call; 120 candidates a run |
| Download | no | none | none | 50 MB a picture, 2 GB footage |

- **Ceilings.** A run's ceiling is its passes' ceilings (ADR-0037's, each) plus the writing at its usual size; at November 2026 prices a pass's ceiling is about US$ 2.30, and a real pass is expected well under US$ 1, so *Full* shows about US$ 7 at most and usually costs some US$ 2 to 3. The review's ceiling is per batch from the thumbnails' size and the room to write. First guesses, corrected by the usual cost shown beside the ceiling once runs are recorded, and by a real-key run.
- Every paid step is recorded under the video, checked against the provider's budget first, and follows ADR-0030 (sent once, checkpointed, a lost answer recorded at the usual size).
- Searching and downloading count against nothing but the libraries' own limits, which each adapter keeps.

## What travels

| With | Items, marks, sources | Pool candidates | Found media and licence records | Declared imports | Thumbnails |
| --- | --- | --- | --- | --- | --- |
| A version in another language (ADR-0023) | copied | approved ones | copied | copied | no |
| A project package | yes | approved ones | yes | yes | no |
| A backup | yes | yes | yes | yes | no |
| The settings file | depth, libraries and their descriptions and switches, ShareAlike, reuse threshold, a channel's depth and finish | | | | |

A version's credits and notices are in its own language; the items stay as they are (the version's script is adapted from the source's, ADR-0023). Deleting a video deletes its dossier and its found files; a found asset used by a cut is not deleted from the pool while the cut uses it.

## Privacy

The privacy page (both languages) says, and the policy's version rises with it (ADR-0012):

- the theme, the marks, the user's instruction and the confirmed items are sent to Anthropic for research, writing and checks, and the provider's web tools fetch the pages and searches the research makes;
- search terms are sent to every media library switched on, with Bardo's User-Agent and the library's key;
- thumbnails of candidates are sent to Anthropic for the media review;
- nothing of a video, a script or the user's files is sent to a media library.

## With the interface styles and Ask Bardo

The dossier lands while the interface is redrawn (#393), under that spec's rules for work that lands meanwhile: it builds on the kit and the parts as they are on `main` the day a slice starts, writes no size by hand once the ratchet exists (#396), uses no colour outside the tokens and never asks which style is on. Until the layouts retire (#395) every screen change works in both layouts, in all ten themes and down to the narrow shell (640 × 600); afterwards, in every style. Each slice that draws something names in its issue the shared pieces it touches (a video's stage list, Settings, a job kind, a cost purpose) and runs between the redesign's slices, never beside one; the slices marked *draws nothing* may run beside them.

Each new place (the Dossier stage and its tabs, Settings › Libraries, Settings › Dossier) joins the place catalog of Ask Bardo (#418) with its needs, in the slice that adds it, with its guide page and tour.

## Testing

- **Domain**: marks and states, taking an answer in (unread sources dropped, fiction without sources, duplicates, rejected kept, the 200 limit), the `{{dossier}}` text and the fixed headings, the check's marks, the licence table and its refusals, the description's validation (pointers, `https`, hosts, network hosts, unmapped values, codes that do not exist), the reuse share, the credits block and its fit per network, a real person named in a prompt.
- **Adapters**: each built-in library's search and file request against its current documentation, with recorded fixtures (including a refused and an unknown licence, a rate limit and a missing field); a description run against a recorded response; no real key in any slice.
- **Jobs**: a pass's notes and the writing's answer kept across a close and a stop, never paid twice; a review batch never paid twice; a download that stops resumes or starts over without a second copy; a redirect outside the hosts fails.
- **Media**: each finish's filters on a test card in both frame shapes; the conform of interlaced and odd-rate footage; a found clip's in point and stretch; a continuation's first frame equals the previous scene's last frame.
- **Real key** (the regression pass's real-key session): a Full dossier on a game franchise and on a space mission in each language, judged for sources that say what the item says; a review batch billed against its ceiling; the credits fitting on each network.
- **Windows** (the regression pass's Windows session): a pool of 200 thumbnails scrolling smoothly; a 1 GB footage download with a stop and resume; the render with each finish.

## Not in this feature

- Found audio (sound effects or music from libraries). Music stays generated or imported.
- Media taken from any social network, or from a page the research read.
- Fair use, NonCommercial, NoDerivatives or unknown licences.
- A library that needs a sign-in, or a library description that runs code.
- Real people saved to the World, drawn from their photos, or named in a drawing prompt.
- Dossiers on ad projects.
- Translating a dossier's items for a version.
- Checking a finished video against the libraries (Content ID style matching).
- Claude drafting a library description from a library's documentation (a later slice can, on the same format).

## Acceptance

- A video without a dossier sends byte for byte what it sends today, and its stages go from Script as before.
- A fact or a myth a model wrote always names a page its run read; an item with no such page is never stored; fiction is stored without sources.
- Only confirmed items reach a prompt; research again adds and never changes a confirmed, edited or rejected item.
- The dossier check marks a statement no item backs and a myth told as a fact, and locks nothing.
- A Full run's passes and writing are never paid twice across a stop, a close and a retry, and what it records never exceeds the ceiling shown.
- No candidate under a refused or unknown licence is ever shown; with *Allow ShareAlike licences* off, no ShareAlike candidate is shown.
- A file is downloaded only after the user approved its candidate, only over `https` from its library's hosts, and is kept with its licence record.
- No found picture or frame reaches an image model; a found frame reaches a video model only for a bridge or a continuation under a licence that allows changes.
- Every post of a video with found media carries its credits, in its text or on a credits card, and the export metadata file carries all of them; the upload review refuses a post with neither.
- The reuse notice shows above the threshold at Edit, render review and publish review, and never blocks.
- A reconstruction scene in a photographic look in a *Real facts* video turns the synthetic-content disclosure on, with the reason.
- A library description pointing at a social network's host, at an `http` address or at a licence code that does not exist is refused when added.
- The privacy page describes what a dossier sends and to whom, and the policy's version was raised.
- Guide pages and tours updated in the same PR as each screen change (coverage test in `crates/app/src/guide.rs`); pt-BR and en-US; new terms in `docs/CONTEXT.md`.

## Slices

In order where they share migrations, the stage list, templates and i18n; one fresh thread each. Each is a sub-issue of #433. Each slice that adds a kind of record also extends delete, backup, the settings file, versions and the project package for it, as *What travels* says.

1. **The Dossier stage, by hand**: the dossier, marks, items and states, the stage with its Items tab, items typed and reviewed, `{{dossier}}` in the Script and Image prompt templates, travel rules for items.
2. **Research the dossier** (after 1): depth (profile, channel, run), the dossier research job in passes, writing, taking in, research again with an instruction, ceilings and costs, the privacy page.
3. **The story bible** (after 1; runs after 2): the bible call, fiction items, *Save to the World*, dramatized videos and their notice.
4. **The dossier check** (after 2): the check call, its marks on the Script stage, the count on Narration.
5. **Licences, found media and declared imports** (after 1; draws little): the licence catalog, the *found* asset source, licence records, declared imports on the Media tab, travel rules.
6. **Media libraries and the pool** (after 5): the media library port, the five built-in adapters, Settings › Libraries, media terms, the search, the pool grid, approve and reject, the download job, the privacy page.
7. **The media review** (after 6): the vision call, descriptions, look lines, fit, flags, ranking, its ceiling and cost.
8. **Custom libraries** (after 6): the description format in YAML and JSON, its validation, *Test search*, the settings file.
9. **Found scenes** (after 6; runs after 7): the *found* scene kind, the planner's choice from the approved pool, in points, stretch and hold, generated neighbours' look line, the rules on what found media may reach, real people in prompts and reconstructions.
10. **The finish** (independent; draws its picker): the finishes and the conform in proxies and render, the channel default and video override, *Keep as it is*, the test card.
11. **Continuation** (after 9 for found scenes; the generated part may start after 10): the option, its suggestion, ending on the scene's image, stale rules, the licence rule, and the check of models that extend a video.
12. **Credits, reuse share and disclosure** (after 9): the credits block and its fit per network, the credits card, on-screen credits, the reuse share and its notice, the synthetic-content rule for reconstructions, the ShareAlike note.
