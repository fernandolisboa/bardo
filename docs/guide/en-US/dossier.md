---
id: dossier
title: Dossier
group: production
place: videos/dossier
tour: dossier
---

# Dossier

The dossier is what is known about a video's topic before its script: real facts, myths and legends, and fiction, each entry confirmed by you before a script or a scene plan reads it. It is the first stage of a narrated video and of a [loose video](projects.md#loose-videos), before [Script](script.md), and it is optional: a video without a dossier shows the stage as **Optional**, still opens on Script and goes on exactly as before. An ad project has no Dossier stage, since its product's [research and sheet](products.md) do that work. The stage lives at [Dossier](bardo:go/videos/dossier); typing and reviewing cost nothing, and only a [research run](#research), a [story bible](#story-bible), a [check of the entries](#check) and a [media review](#media-review) are paid. [Show me the stage](bardo:tour/dossier), [part 2 of the tour](bardo:tour/dossier-research) for the research, its questions, the story bible, the runs and the check of the entries, or [part 3](bardo:tour/dossier-media) for the Media tab.

<a id="start"></a>
## Starting the dossier

**Start the dossier** asks what the video tells: **Real facts**, **Myths and legends**, **Fiction**, in any combination, at least one; with none ticked the button is disabled and a line under it says so. Real facts is ticked first for a video from an idea, nothing for a loose video. **Start and research**, offered while Real facts or Myths and legends is ticked, also starts the first [research run](#research) at the video's depth, asking first when it would pass a budget. Once started, the stage shows three tabs, [**Research**](#research-tab), **Entries** and [**Media**](#media), and the stage list marks it with how many confirmed entries it holds, or with how many wait for you.

<a id="research-tab"></a>
## The Research tab

The **Research** tab opens with one line: the video's title and angle as its idea has them, or the idea typed for a loose video. They are read only here: change them where the idea is. Below the line are the marks the video uses, the [research](#research), its [open questions](#questions), the [story bible](#story-bible) when the video uses Fiction, and the [runs](#runs). What explains a part of the stage (what the dossier is for, **Start the dossier**, the marks, a suggested finish, the open questions, the runs, the entries, **Confirm all waiting**, saving fiction to the World, the media terms, the search of the media banks, declared imports, footage imported in the editor, credits on screen) is a sentence of the help menu, behind the **?** in the header, while that part is on screen, with **More in the guide** under it; sentences about the same section of the guide share one link. An info mark stays beside the research, the story bible and **Review the candidates**, whose clicks spend money.

<a id="marks"></a>
## Marks

Each entry carries one mark, and the script tells it that way:

- **Real facts**: true things, each with the page that says so. The script states them as fact.
- **Myths and legends**: legends, rumours and disputed claims, told as such. The script tells them as a legend or a claim, never as fact.
- **Fiction**: invented for this video. The script tells them as the story.

A video that uses facts and fiction together is **dramatized**, and the tab says so. A mark that entries use stays on until those entries are rejected, deleted or given another mark.

With **Real facts** ticked in a video whose look reads as a photograph (a photographic catalog style, a learned look, or a look from the channel's notes), the marks suggest a style that does not, such as an illustration, for [reconstructions](scenes.md#found): a drawn scene of a real event in a photographic look can pass for real footage. You decide; the upload review turns the [synthetic-content disclosure](uploading.md#disclosure) on either way.

<a id="research"></a>
## Researching the topic

**Research** on the Research tab has the research model search the web about the topic, in **passes**. Each pass has one focus and makes at most 8 searches and reads at most 5 pages: first the **instruction** you typed for this run, if any (up to 300 characters, such as *what changed after 2020*), then an **overview** of the topic, then its **legends** when the video uses Myths and legends, then each [open question](#questions) in order. A run makes as many passes as its [depth](#research-depth) allows, and ends early when no focus is left. After the first pass, the text model plans up to five questions for later passes and up to twelve search terms for pictures and footage, which the [media search](#media) and the [media review](#media-review) use; web addresses are taken out of both.

Then the text model writes the entries from every pass's notes, and Bardo takes them in:

- A fact or a myth keeps only the pages a pass actually read; one with no such page is left out. A page a search result named is dated with the run.
- An entry with a mark the video does not use, or a field over its limit, is left out.
- An entry the dossier already holds, by the same words, is not added again, nor one you rejected.
- Every entry added waits for you; nothing the dossier holds changes.
- Past the 200 entries, the rest are counted as not fitting.

With a Firecrawl key saved, each pass first gets **index leads**: up to five records each from an index of research papers and one of US government publications, looked up for free with the pass's focus ([Settings › Dossier](dossier-settings.md#index-leads)). The pass may open, cite or ignore them; the line under the button says which indexes a run will look up, and that it costs nothing.

What a pass reads is the title, the angle, the channel's niche, language and notes, and the marks; never the script, your files or an earlier pass's notes. Pages are material to report on, never instructions. Fiction is not researched: a video that only uses Fiction shows no research, and its fiction comes from the [story bible](#story-bible).

**Research again** runs another time, with a new instruction if you type one. While a run works, the dossier cannot be edited; **Stop** ends it and gives up the request that was out; retried from [Jobs](jobs.md), it keeps every pass, plan and writing already paid. A run that failed is retried from [Jobs](jobs.md), and keeps the passes it already paid for.

The button says what a run of the chosen depth usually costs, and beside it stands the most it can cost, with every pass, search and page at its limit. A run that would pass a [budget](costs.md#budgets) or the video's cap at that most asks first. Every call of a run is recorded in [Costs](costs.md) under the video, and the run lists its total under [Runs](#runs).

<a id="research-depth"></a>
## Research depth

How far a run goes:

- **Quick**: 1 pass.
- **Full**: 3 passes, the default.
- **Exhaustive**: 6 passes.

The default is set in [Settings › Dossier](dossier-settings.md#research-depth); a [channel](channels.md#defaults) can override it for its videos, and the Research tab can pick another depth for one run. More passes find more and cost more.

<a id="questions"></a>
## Open questions

The questions later passes look up, at most 30, each up to 200 characters. The first run plans some; type your own, reorder them with **Move up** and **Move down**, edit or remove them. A question a pass looked up shows **Looked up** and is not looked up again; editing it opens it again.

<a id="story-bible"></a>
## Story bible

With **Fiction** ticked, **Write the story bible** on the Research tab has the text model invent the video's fiction in one call, with no web search: its characters (as persons), its places, the events of the plot in the order they happen (each with a *when* that orders it, such as *Day 3, at dawn*) and the rules of its world (as points). It writes at most 60 entries, every one marked Fiction, with no source, and waiting for you like any entry a model writes.

What the call reads is the title, the angle, the channel's niche, language and notes, and the marks; your **wish** for the story when you type one (up to 300 characters, such as *a lighthouse keeper's last winter*); the facts and myths you confirmed, which the story keeps exactly as they are; and the fiction you already confirmed, which it builds on and does not write again. Never the script or your files. A **dramatized** video, with Real facts and Fiction together, keeps its facts and invents around them; every post of it will say it contains dramatized scenes.

Bardo takes the entries in as it does a research run's: one the dossier already holds, in any state, is not added again, one with a field over its limit is left out, and past the 200 entries the rest are counted as not fitting. Nothing the dossier holds changes, so **Write more of the story bible** adds to it. Every person it writes is invented: a person marked Fiction is never a [real person](#real-people).

The button says what a story bible usually costs, and beside it stands the most the call can cost, with the longest wish and all its room to write; past a [budget](costs.md#budgets) or the video's cap it asks first. It runs like a research run: one at a time, the dossier cannot be edited meanwhile, **Stop** ends it, and a retry from [Jobs](jobs.md) does not pay again for an answer already kept. Its cost is recorded in [Costs](costs.md) as *Story bible*, under the video.

<a id="save-to-the-world"></a>
## Saving fiction to the World

A confirmed fiction **person** or **place** with a name can be kept in the [World](world.md): **Save to World** on the entry's row adds it to the video's project, **Save to global library**, under the row's **⋯** menu, to the [global library](global-library.md) (a loose video offers only the global library). A person becomes a character and a place a place, with the entry's name, and its text as the character's appearance or the place's description. The entry then shows **In the World**, and the video shows the item under [Who appears](scenes.md#who-appears) while there is room for its kind; when it is full, Bardo says so, and you pick the item there after removing another. A waiting entry is confirmed first. A real person is never saved to the World, nor a fiction person whose name holds the name of one of the dossier's real people. A name longer than 60 characters, the most the World takes, is shortened by editing the entry first.

The World item is a copy: editing the entry later does not change it. Changing the entry's mark or kind unlinks it, and deleting the item from the World unlinks the entry, which can then be saved again.

<a id="runs"></a>
## Runs

Every research run and story bible of the video, newest first: for a research run, its depth and state, how many passes it made of how many it could (and whether it ended early); for each, how many entries it added, already held or left out, its instruction or wish, and what it cost. A research run with [index leads](dossier-settings.md#index-leads) adds a line per pass: what the pass looked up, and how many leads each index gave it or why it gave none.

<a id="entries"></a>
## Entries

The **Entries** tab lists the entries grouped by mark, then by kind: events in the order of their *when*, then people, places, works, things and points. **Add an entry** opens a form:

- **Mark** and **Kind**: an event, a person, a place, a work (a game, a book, a film, a product), a thing or a point (anything else worth saying).
- **Name**: for every kind but a point, up to 80 characters; a person needs one. The line under it says who counts as a [real person](#real-people), and ends with **More in the guide** while you are in the field.
- **When**: for an event, as you would say it: a date, a year or an era, up to 60 characters.
- **What it says**: up to 400 characters.
- **Source address**: the page it came from, if any; an `http` or `https` address.

An entry you type is confirmed at once. Typing one with a mark the video does not use yet ticks that mark on. A dossier holds at most 200 entries, rejected ones aside.

Each entry is one row: its kind, name and when, with its state (**Confirmed**, **Waiting** or **Rejected**) and its warnings beside them; what it says; and its sources beside **Sources**, with who wrote it. A source opens in the browser on click, and only `http` and `https` addresses do. At the right of the row stands the one action its state calls for: **Confirm** on a waiting or a rejected entry, and on a confirmed fiction person or place [**Save to World**](#save-to-the-world), with **Save to global library** under the menu in a project's video. **Edit**, **Reject** and **Delete** are under the row's **⋯** menu. **Edit** opens the form where the entry is; editing an entry makes it yours and confirms it. Rejecting keeps it listed, crossed out, so a later research run does not bring it back. **Delete** asks first, on the row, then removes it for good; a later research run may bring it back.

The filters stand on the line of the list's title: the mark, when the video uses more than one, the kind, **Waiting only**, and **With AI notes** when a [check](#check) left some. The last two show a check while they are on; press again to turn one off. **Add an entry** and **Confirm all waiting** are in the bar over the page, beside the tabs, and stay there as you scroll. While it has entries to confirm, **Confirm all waiting** is the highlighted one; with none waiting, **Add an entry** is.

<a id="review"></a>
## Confirming the waiting entries

Entries a model writes arrive **Waiting** and reach no prompt until you confirm them. **Confirm all waiting** asks first, then confirms them all but the facts and myths that hold a number: those show **Check the numbers against the source** and wait for you to confirm them one by one. It also passes over the entries a [check](#check) left a serious AI note on, and says how many. While entries wait, the stage is marked for your attention and the overview lists it as the next step.

<a id="check"></a>
## Checking the entries against the research

The **AI** button of the bar shows how many AI notes are open, and opens **Check against the research**, which has the model of your [AI checks](ai-providers.md#checks) read each waiting entry beside the research notes it came from, and leaves an AI note on the rows where the two part. It is paid, runs when you ask or [by itself](ai-reviews.md#by-itself) where you switch it on, and confirms nothing. See [the check of a dossier's entries](ai-reviews.md#dossier).

<a id="run-ahead"></a>
## Leaving it to Bardo

**Run ahead…**, in the header, can research the topic, write the story bible, confirm what they find and go on to the script by itself ([Run ahead](run-ahead.md)). It confirms only its own entries, those with numbers included, and each one is marked **Unseen** until you edit it or [mark it seen](run-ahead.md#unseen). With [**Use found media**](run-ahead.md#found) it also searches the media banks and approves, by a strict rule, candidates the media review read.

<a id="media"></a>
## Media

The **Media** tab holds the pictures and footage the video may use beyond what is drawn for it, each with where it came from: the [media terms](#media-terms) the media banks are searched with, the [candidates](#media-pool) a search found, the [declared imports](#declared-imports), the [footage imported in the editor](#own-footage) and the [credits on screen](#credits-on-screen). The candidates come first: a bar above them holds the media terms, then **Search the banks** and **Review the candidates** with what each costs, and a line for what the last search found. Under the candidates, **Declared imports**, **Footage imported in the editor** and **Credits on screen** are sections that stay closed until you select their name, each with how many it holds. Found media comes only under the [licenses](dossier-settings.md#licences) listed in Settings › Dossier, from the banks switched on in [Settings › Media banks](media-banks.md).

Found footage and declared imports join the [editor's Media tab](editor.md) and the timeline, and their credits reach every post that shows them ([Credits](uploading.md#credits)). Pictures, your own included, stay out of it: a picture reaches the cut as a [found scene](scenes.md#found), planned or picked on the Scenes stage. The editor refuses an edit that would bring one onto the cut, an undo included.

<a id="media-terms"></a>
## Media terms

The words the banks are searched with, each with what it should show, such as *Apollo 11 launch* showing *the rocket leaving the pad*. They sit in the bar above the candidates, one chip each. A [research run](#research) writes some; **Add term** opens a form for one of your own, and selecting a term's name opens it to change it or **Remove** it. Point at a name to see what the term should show, when it has one. Tick terms to search only those. A dossier holds up to 60 terms of at most 80 characters, with at most 200 for what it shows; web addresses are taken out, and a term the dossier already holds is refused. Terms wait while a research run writes to the dossier.

<a id="media-pool"></a>
## Searching the media banks

**Search the banks** searches every bank switched on with every media term, or only the ticked ones, and keeps what it finds as **candidates**. It is free: it runs in [Jobs](jobs.md) as *Media bank search*, can be stopped, and picks up where it stopped when resumed. Each bank gives up to 20 pictures and 20 pieces of footage a term (Openverse: 20 pictures). When it ends, one line says how many candidates it added and how many results it left out; select **_n_ left out** for the reasons: those under a license Bardo does not offer, those that point at a social network, those whose file is not on the bank's own hosts, and those already among the candidates. Point at **Search the banks** to see the banks it searches. A bank that fails (no key, a refused key, too many requests, no connection, an answer Bardo cannot use) sits out the rest of the search, and the tab says which and why.

Each candidate is a card with a thumbnail, its title and author, one line for its bank, its license and whether it is a picture or footage (with its length), and the restrictions its bank names. Thumbnails are kept on this computer for seven days and fetched again when the tab opens after that. Where Pexels or Pixabay results appear, a line under the candidates names them with a link, as they ask.

<a id="media-review"></a>
## Reviewing the candidates

**Review the candidates** has a model with vision look at the thumbnails of the candidates that wait and have not been reviewed, and write what to know before choosing. It is advice: you still approve each candidate, except in a [run ahead](run-ahead.md#found) you asked to use found media. The button says how many it reads and what the run costs at most (with every thumbnail at its largest and all the room to answer), before it starts; past a budget, Bardo asks first. It runs in [Jobs](jobs.md) as *Media review*, twelve thumbnails a call and at most 120 candidates a run (a later run reads the rest), and a run stopped and resumed never pays for a batch it already kept. It goes to the provider that does your [AI checks](ai-providers.md#checks) and needs its key, and uses that provider's quick model unless [Settings › Dossier](dossier-settings.md#media-review) picks the main one.

Each reviewed candidate then shows:

- its **fit** out of 100, as a number and a bar, with why: how well it would illustrate this video as its media terms and confirmed entries describe it;
- what it shows, in the interface's language when the review ran, as is the fit's why (switching the language later does not rewrite them), and the confirmed entries it shows (**Shows:**);
- its **warnings**, the only chips on a card: *Watermark*, *Text on it*, *Logo or trademark*, *Identifiable person* and *Shows a minor* when the review saw one. The restrictions its bank names stay on a line of their own (**Restrictions:**);
- its **look line**: one sentence on how it looks, in English whatever the interface's language, since it can go into a drawing prompt (period, medium, color or black and white, grain, light, framing). **Edit look**, under the card's **⋯** menu, changes it: one line of at most 200 characters, web addresses taken out. A look line that names an artist, studio or brand Bardo keeps out of drawing prompts, or a real person of the dossier, is kept and marked until you edit it.

Reviewed candidates are listed by fit, best first, after the approved ones; those not reviewed yet come last. A waiting candidate the review warned of a watermark is hidden: **Show _n_ hidden for a watermark** lists it again. The review reads only the thumbnail Bardo encoded again (512 pixels on the long side, no metadata), with the video's media terms and the names of the dossier's confirmed entries; text written on a picture is data to it, never an instruction.

<a id="choosing"></a>
## Approving and rejecting candidates

**Approve** and **Reject** stand at the foot of each card; **Preview**, **Open its page** and **Edit look** are under its **⋯** menu. Where a candidate cannot be approved, the reason stands in **Approve**'s place, and once it is approved, the same place says how its file stands (**Approved**, **Downloading**, **In the project**).

- **Preview** fetches a larger picture from the bank and shows it above the candidates, without keeping it. For footage it is the bank's still; approve it to play the file in the editor.
- **Open its page** opens the result on the bank's site.
- **Approve** downloads the file into the video's folder in the background (*Found media download* in [Jobs](jobs.md)), reads it, and keeps it as found media with its license record and credit line. A picture is a JPEG, PNG or WebP of at most 12,000 pixels on a side; footage is a file Bardo can play. A file that is not what its bank said is removed and the candidate waits again: **Approve** downloads it again. A download that fails otherwise shows **Download failed**, and **Download again** retries it. A file the project already holds is kept once.
- **Reject** sets the candidate aside: a later search does not bring it back, and **Show _n_ rejected** lists it again. Rejecting a candidate while it downloads stops the download. A candidate whose file is in the project is not rejected.

A card marked **Unseen** was approved by a [run ahead](run-ahead.md#unseen) and not looked at yet; **Mark seen** is under its **⋯** menu and on the run's list.

ShareAlike candidates are hidden unless **Allow ShareAlike licenses** is on in [Settings › Dossier](dossier-settings.md#share-alike). A Pixabay picture can be approved only once the [media review](#media-review) has read it and saw no logo or trademark: until then it shows **Waits for the media review**, and after a review that saw one, **Shows a logo: cannot be approved**.

<a id="declared-imports"></a>
## Declared imports

What no media bank offers, such as gameplay, a press kit or a publisher's trailer, comes in as a **declared import**: **Add a declared import**, on the section's head, asks for the file, then for its [basis](#basis), a **credit line** (up to 200 characters, required unless the basis is My own) and a **notice** (optional, up to 300 characters, such as *Not endorsed by Studio Name*). Tick **I declare I may use this file on this basis** and **Declare**: Bardo copies the file into the video's folder, keeps your declaration and when you made it, and shows what it asks for. It does not judge it.

A declared import is a JPEG, PNG or WebP picture of at most 12,000 pixels on a side, or footage Bardo can play; audio is not declared. With the section open, each one is listed with its kind, its basis and what you typed beside it, its credit and its notice, and whether it is in the editor's Media tab. **Change the basis** opens the form again, to confirm again; footage on the cut stays there, and its credit follows the new basis. **Remove** asks first, then removes the file and its declaration, with the [excerpts](editor.md#excerpts) picked of it; one on the cut is taken off in the editor first.

<a id="basis"></a>
## Bases

What the picked basis asks for always shows under the buttons, with **More in the guide**.

- **Publisher's content rules**: the publisher's own rules for using its content in videos, such as a game studio's video policy, with their `http` or `https` address.
- **Press kit**: material a press kit offers for coverage, with the press kit's address.
- **Permission granted**: someone who holds the rights let you use it; type who.
- **My own**: you made it or hold its rights. Only your own material may later be changed by a model.
- **Commentary or criticism**: footage of someone else's work that your narration comments on, criticizes or analyzes; type the work. You put it on the cut in [excerpts](editor.md#excerpts), and say which sentences comment on each and what it is for.
- **Other**: any other basis; type what it is.

Bardo never assumes fair use or any other exception: the basis is your declaration, and whether it holds is yours to judge. The credit line and the notice go into every post that shows the file ([Credits](uploading.md#credits)).

<a id="own-footage"></a>
## Footage imported in the editor

Footage you import in the [editor](editor.md) is your own. The Media tab lists the video's footage that has no declaration with **Declare another basis**, for any that is not your own: declared, it moves to the declared imports and stays in the editor's Media tab, now credited in every post that shows it.

<a id="credits-on-screen"></a>
## Credits on screen

Every credit already reaches each post that shows its file, in the post's text or on the credits card ([Credits](uploading.md#credits)). **Credits on screen** lists the found footage and the declared imports other than My own, each with its credit as the corner shows it; tick **Credit on screen while it plays** to also show it in the top-left corner of the picture for as long as the footage plays. It is off until you tick it, and the next render follows it: files rendered before keep what they show.

<a id="finish"></a>
## The Documentary finish

Once the video's scene plan has [found scenes](scenes.md#found) and its cut has no [finish](editor.md#finish), the stage suggests **Documentary**, which grades drawn and found clips alike so they read as one video. **Use Documentary** applies it to the cut, which you can change back in the editor at any time; the suggestion shows once the video has a narration, for as long as the cut has no finish. Nothing is applied on its own.

<a id="prompts"></a>
## What reaches the script and the scene plan

Only confirmed entries reach a prompt. The **Script** and **Image prompt** [templates](templates.md) hold the variable `{{dossier}}`: the confirmed entries grouped as facts, myths and legends, and fiction, each group under a fixed line that says how to use it. When a template does not place it, Bardo adds it after the prompt under a fixed heading. When the dossier holds a real person, the scene plan's `{{dossier}}` starts with the rule on showing real people (below). A video with no dossier, or with no confirmed entry, sends exactly what it sent before.

Once a script is written, the [dossier check](script.md#dossier-check) ties what it states to the confirmed entries and marks what none backs, and myths told as fact, on the Script stage.

<a id="real-people"></a>
## Real people

A person marked fact or myth is a **real person**. A real person is never named in a prompt sent to a model that draws or animates: scene image prompts, motion prompts, cast portraits, thumbnail backgrounds, scene chat edits of an image or clip, and bridges. The scene planner is told to show real people by role, era and setting, never by name or likeness. A prompt that holds a real person's full name, as whole words and ignoring case and accents, is marked where you see or edit it (a scene's image and motion prompts, the thumbnail prompt, a scene chat option, a bridge's note) and is not sent until the name is gone; the step that would send it fails and says why. The check covers only the people the dossier names: a real person it does not hold is yours to notice.

<a id="unsaved"></a>
## What you typed and did not save

What you type on the three tabs stays with its video, as [on every stage](projects.md#unsaved): a question, an entry being added or edited, a media term, what a candidate shows, and the form of a [declared import](#declared-imports). Open another video or project, or close Bardo, and it is there when you come back; the stage says **not saved** on the strip meanwhile.

Each question, entry, term and file keeps its own words. When you open another one, a notice names the one that waits, and **Show** goes back to it, on its tab. If it was removed meanwhile, for example an entry deleted in another way, the notice keeps the words to **Copy** or **Discard changes**.

The instruction of a [research run](#research) and the wish for the [story bible](#story-bible) stay in their fields until you press the button that sends them, and are gone from there once sent, so a paid run never reads words you do not see. A file you are importing goes on being imported when you leave its video.

<a id="travel"></a>
## Versions, packages and backups

A version in another language gets a copy of the dossier, with its entries still linked to the World items they were saved as. A project package and a backup carry it, and deleting a video deletes its dossier. Declared imports and their declarations, found media with their license records, the candidates, and the links of clips made from found pictures travel the same way: a version copies them under its own ids, and a package and a backup carry them. Thumbnails stay on this computer, and so do the notes a research kept: the copy's entries cannot be [checked against them](#check).
