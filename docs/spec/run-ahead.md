# Run ahead spec

- Status: Proposed. Defaults chosen on 2026-12-11; each slice may revisit its own details before it starts.
- Date: 2026-12-11
- Parent issue: #485 (tracking issue #468)
- Study: `docs/studies/2026-12-video-styles-and-optional-ai.md`, section *Run ahead*
- Builds on: a video's stages and its next step (Overview), production modes and the whole-video estimate (#248), the spend cap (#268), budgets and project budgets, paid calls sent once (ADR-0030), a stopped job gives up its request (ADR-0034), text jobs at work on the same thing (ADR-0036), no scene without its portraits (ADR-0035), the dossier and its check (ADR-0055), found media (ADR-0056), the claims check (ADR-0039), the product check (ADR-0042), the ad review (ADR-0045), the render review and quality gates, the upload review, due times and the background agent (ADR-0006, #87), projects (ADR-0047)
- Decision record: ADR-0058 (`docs/adr/0058-a-video-runs-ahead-only-as-far-as-the-user-marks-on-accepted-risks.md`)

## Goal

Making a video in Bardo is a chain of steps, each started and reviewed by hand: write the script, read it, narrate, plan the scenes, draw, animate, build the cut, render, write the posts, export, upload. For a channel that posts often, most of those reviews are a click on what came out. The user should be able to say "take this video as far as the render" (or as far as the post) and come back to a video that is there, with everything Bardo did on its own listed for a look afterwards.

**Run ahead** is that option. On one video, the user marks the last stage Bardo may reach, reads what may happen and accepts it, and Bardo takes each next step by itself until it gets there, or until something stops it that would have stopped the user too.

## Principles

- **Automatic only where the user asked for it.** Nothing runs ahead unless the user started it, on that video, with the risks accepted. It is never a default, a setting that starts itself, a schedule or a template. This replaces "AI-assisted, never automatic" (ADR-0058); everywhere a run is not going, Bardo works as before.
- **The user's choice and the user's responsibility.** How far a run goes is the user's to mark, Publish included. Bardo says plainly what may happen and keeps the ticked acceptance with its time; it adds no lock of its own on top.
- **The user's own limits hold.** The video's spend cap, the monthly budgets and a model with no price stop a run where they would ask the user. A check that would stop the user stops the run. A failed job stops it.
- **The same steps, through the same doors.** A run takes the step the Overview shows as the video's next step, through the same calls a stage makes, with the same estimates, checks and job rules. It has no path to a provider of its own.
- **Nothing paid twice.** ADR-0030 is unchanged: a run never retries a failed job and never takes the same step twice for the same thing.
- **Everything accepted on the user's behalf says so.** What a run made or accepted is marked *not reviewed* and listed until the user looks.
- **A run adds and never takes away.** It never changes settings, templates or library items, never discards, replaces or deletes what the video has, and never answers a question that Bardo or a network asks the user by name.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands. The names avoid words Bardo already uses: *run* alone (a dossier's research run, the run of a job, a runner), *finish* (a video's grade, #445), *target* (a render target), *mark* (a dossier entry's mark), *flag* (what a check says about a sentence), *report* (an Analytics report, a spike's report), *reach* (an Instagram insight) and *review* alone (a stage's review step).

| Term | Meaning |
| --- | --- |
| **Run ahead** | Bardo taking a video's next steps by itself, up to a **last stage** the user marked, on **accepted risks** (*Adiantar* in Portuguese). Also one such run of a video, from *Start* to its end: a video has at most one going at a time and keeps the ones that ended. |
| **Last stage** | The stage a run ahead goes through, included: any stage of the video after the one it is at, up to Publish. With Publish, a run writes the posts and exports; it **posts** only where the user also chose posting. |
| **Posting** (run ahead) | The choice, inside Publish, to upload or schedule the video to some of the channel's network accounts without an upload review, with the settings the run form holds per account. Takes a tick of its own. |
| **Accepted risks** | The tick on *I accept these risks* under the run form's warning, kept with the run: when it was ticked and which version of the warning it was ticked under; with posting, the second tick and its time. |
| **Halt** | Why a run ahead ended before its last stage, with what the user can do about it: a limit, a check, a failed job, a step only the user can take, or *Stop*. A halted run can be continued. |
| **Not reviewed** | The state of anything a run ahead made or accepted for the user (dossier entries, a script, portraits, images, clips, the cut, renders, post texts, posts) until the user marks it reviewed, edits it or replaces it. Shown on the thing itself and in the **unreviewed list**. |
| **Unreviewed list** | A video's list of what is not reviewed, grouped by stage, with what each run went past (open check flags, quality-gate warnings, the reuse notice, licence conditions) and what it posted. |

## Where it lives

- **On the video.** A *Run ahead…* button (*Adiantar…*) beside the video's stages opens the **run form**. While a run is going, a **run strip** across the video's stages shows the last stage, the step at work (*Clips, 7 of 12*), what the run has spent against the cap (*US$ 2.40 of US$ 5.00*) and *Stop*. After it ends, the strip shows *Reached Render* or the halt with its reason, *Continue* (a halted run) and *Not reviewed (n)*, until the user closes it.
- **On the Overview.** A video with a run going shows *Running ahead: Clips* in place of its next step; a halted one shows *Halted: would pass the spend cap* with *Continue*.
- **In Jobs.** Every job a run started shows *Run ahead* beside its kind. Cancelling it there is the user's own act (see *Stopping*).
- **On the stages.** Each stage with something not reviewed shows the count beside its state; each thing shows *Not reviewed* where it is shown (an entry's row, the script, a scene's picture and clip, the cut in the editor, a render target, a network's post text, a publication).
- **The unreviewed list** opens from the strip, from the counts and from the Publish stage.
- **On Themes** (slice 6): *Approve and run ahead…* beside *Approve* creates the video as *Approve* does and opens the run form on it.

The run form and the list are dialogs of the video, not places of their own: no navigation entry, no Settings tab.

## Starting a run

### The run form

From top to bottom:

1. **Last stage**: the video's stages after the one it is at, in order, Publish last; stages the video skips (Dossier when the video has none and no research is chosen, Capture, Brief) are not offered. It starts at Render the first time and at the channel's last choice after that.
2. **Before the script** (shown on a narrated video that is not an ad, while its dossier holds no confirmed entry): *Research the topic first*, off unless ticked, with the marks (as *Start the dossier* asks them) and the research depth (the channel's, else the profile's); *Write the story bible* when *Fiction* is ticked. With neither, the run starts at Script.
3. **Checks**: *Halt when the script has flagged statements* (on unless unticked). On, a dossier check (and an ad's claims check) whose flags are open when the script is done halts the run before the narration; off, the run goes on and lists them.
4. **Money**: the video's spend cap (editable here, as on the video's settings), what the video has spent, and what the rest of the video would cost in its production mode (the whole-video estimate, plus the research ceiling and the post texts when they are in the run). When the estimate passes the cap, the form says at which stage the run would likely halt; it does not keep the run from starting. With no cap, the warning says so (see below).
5. **Posting** (shown when the last stage is Publish and the video has a channel): one row per network account of the channel that Bardo uploads to, unticked unless ticked, with the settings its upload review would ask (see *Posting*). Kick and a loose video have none: Publish exports only.
6. **The warning**, then *I accept these risks*; with any account ticked for posting, the posting warning and *I accept that Bardo posts this video without my review*.
7. *Start*, enabled once the ticks that apply are ticked.

The form remembers its last choices per channel (last stage, the research choice and depth, the check, the posting rows); it never remembers a tick.

### The warning

In the interface language, plain, and versioned (the version is kept with the ticks, so changing the text asks again on the next run):

- Bardo will take the steps up to *{last stage}* without showing them to you. It will spend up to the video's cap (*US$ 5.00*) on work nobody looked at before it was paid for. *Or, with no cap:* The video has no spend cap: the run spends what the steps cost, up to the monthly budgets.
- A step whose answer is lost may still be charged, and is not sent again (as always).
- What models write and draw is used as it comes: a fact can be wrong, a script can say what the dossier does not back, a picture can show a wrong face, stray text or a logo.
- Everything the run makes or accepts is marked *Not reviewed* and listed, so you can look at it afterwards.
- You can stop the run at any time.

The posting warning adds:

- Bardo will upload this video to *{accounts}* without an upload review: a video nobody watched goes out on your accounts, under your name.
- The networks' rules (AI labels, reused content, made for kids, ads) apply to it as to any post; a post that breaks them can be removed or count against the channel.

### What starts

*Start* saves the run (its last stage, choices, accepted risks and the time) and reads the video's next step at once. Starting is refused while the video has a run going, while its project is archived or its folder cannot be found, and for a video posted already.

## How a run goes

### The loop

A run reads the video's **next step**, the same one the Overview shows, and decides one of: take it, accept it, wait, halt, or end. It reads again when a job of the video ends (completed, failed or cancelled), when the user changes the video, when *Continue* is pressed and when Bardo opens. A step past the last stage ends the run as *reached*.

| Next step | What the run does |
| --- | --- |
| Bardo is working (a job of the video runs, a post is being sent) | Waits. |
| Review the dossier's waiting entries | Confirms them all, those holding a digit included; each becomes *not reviewed*. |
| Write the script | Starts the script job (with the dossier check or the claims check it runs). |
| Review a new script | Accepts it, when the run's own job wrote it; otherwise halts (*a new script waits for you*). |
| Rewrite the script after the brief changed; record again; plan again | Halts: these replace work the video has. |
| Confirm the brief, decide changed claims, complete the brief, fix takes | Halts: they are the user's. |
| Record the narration | Starts the narration job with the video's narrator, as the stage would. |
| Plan the scenes; place a version's scenes | Starts the job. |
| Draw images | Starts the image job for the scenes to draw (portraits first, as the job does). Scenes marked *older face* are not missing and stay as they are. |
| Review new images or clips | Accepts those the run's own jobs made; halts on any that were waiting before (*n new images wait for you*). |
| Animate clips | Starts the clip job for the scenes the production mode animates. |
| Build the cut | Saves the rough cut as the cut, as opening the editor does. |
| Render, render again, resume the render | Renders every target the render review would offer, under *Rendering* below. |
| Export, export again or the rest, resume | Writes the post texts first when they are missing, then exports every network, under *Writing the posts and exporting*. |
| Post | With posting chosen: uploads to each ticked account, under *Posting*. Without: the run has reached Publish. |
| Waiting on a post; posted | Ends as *reached*. |

The dossier steps that come before the next step can (*Research the topic first*, *Write the story bible*) are taken first, in that order, when the form asked for them and the dossier does not have them yet: a new dossier is started with the chosen marks; the research runs at the chosen depth with no instruction; the bible with no wish. Their waiting entries then come up as the next step.

Free steps that only make what the video's own choices describe are taken where they fall: composing a product shot or an end card that waits to be composed, building proxies.

### What it accepts, and the mark it leaves

Everything a run's own job makes, and everything it confirms or accepts, is **not reviewed**:

| Stage | Not reviewed | Cleared by |
| --- | --- | --- |
| Dossier | each entry the run confirmed | the user editing it, re-marking it or *Mark reviewed* |
| Script | the script (and its check) | an edit, a new script the user accepts, *Mark reviewed* |
| Narration | the narration | a new narration, *Mark reviewed* |
| Scenes | the plan, each cast portrait, each scene's picture | an edit of the plan, a new picture the user accepts, *Mark reviewed* |
| Clips | each clip | a new clip the user accepts, *Mark reviewed* |
| Edit | the cut | any edit in the editor, *Mark reviewed* |
| Render | each rendered file, with the warnings its gates raised | a new render the user confirms, *Mark reviewed* |
| Publish | each network's post text; each post the run made | an edit of the text; for a post, *Mark reviewed* only |

The mark belongs to the thing: a version copies it with what it copies, a project package and a backup carry it, and it goes when the thing goes. *Mark all reviewed* on the list asks first. Reviewing changes nothing else: the thing stays as it is.

The **unreviewed list** shows, by stage, each thing with when the run made it, what its job cost, *Open* (the place where it is shown) and *Mark reviewed*; then what the runs went past: open flags of the dossier check and the claims check, quality-gate warnings, the reuse notice, licence conditions and custom banks' licence claims, and the posts with their links. Once the user posts the video by hand, the upload review and the export say how many things are not reviewed, with a link to the list; they never block.

### What halts it

A run halts at the step where the same cause would stop the user, and says what to do:

| Halt | When | What the user does |
| --- | --- | --- |
| **Spend cap** | the next paid step's estimate would take the video's spend past its cap (what the cap question would ask) | raise the cap, change the mode, or go on by hand; *Continue* |
| **Budget** | a monthly budget (the app's or the project's) for that provider is reached | raise it, or wait; *Continue* |
| **No price** | the step calls a model no rate covers | set its price in Costs; *Continue* |
| **Check** | *Halt when the script has flagged statements* is on and the finished script has open flags | look at the flags; edit, check again or *Continue* |
| **Job failed** | a job the run started failed, a lost answer included, or ended with scenes it could not do (a portrait missing, a clip the provider declined, an image refused) | read the failure; retry from Jobs, change the scene, or skip it; *Continue* |
| **No step twice** | the next step after a job is the same step for the same things (images still to draw for the same scenes) | as *Job failed* |
| **Yours to do** | a step from the table above that only the user takes, or that replaces work | do it; *Continue* |
| **Blocked** | the render review blocks every target; the upload review or the export refuses (attribution, specs, the drafts cap, a reconnect, a replaced publication, the ad review, a publish time past) | fix the cause; *Continue* |
| **Stopped** | the user pressed *Stop* | *Continue* |
| **Gone** | the video was deleted, moved out of its channel, or its project archived | nothing: the run ends |

A halt is kept with the run, and the strip and the Overview show it until the user continues, starts another run or closes it. *Continue* keeps the run's last stage, choices and accepted risks, and reads the next step again; changing any of them is a new run, with new ticks. A halt is never answered by the run: it never presses the cap question's *Go on*, never retries a job, never ticks an ad review item.

### Stopping

*Stop* halts the run: nothing new starts. A job the run already started is left to end, and its result is the user's, not the run's: it waits for review like any other and is not accepted or marked. Cancelling that job in Jobs is the user's choice, with the usual rules (ADR-0034).

The user can work on the video while a run goes. Whatever the user does changes the next step, and the run reads it again; what the user accepted or edited is the user's and is not marked. A job the user starts on the video makes the run wait for it, as it waits for its own.

### Rendering

The run renders, in their presets, every network account of the channel (every file target of a loose video), as the render review lists them. A target a quality gate blocks is left out and listed; when every target is blocked, the run halts (*Blocked*). The gates' warnings (reframed output, captions off, a silent mix, loudness, peaks) are listed with the render and do not halt. Each file is *not reviewed*.

### Writing the posts and exporting

When the post texts are missing, the run starts the metadata job, as *Write* on the Publish stage does, and accepts what it writes; an ad's post-text check runs inside it. Chapters go in as the stage would put them; a long video's YouTube post takes the thumbnail only when one is saved (the run draws none). Then the run exports every network whose text is within its limits, one export job, as the stage does. A network whose text breaks a limit is left out and listed; an export the ad review or the attribution would refuse halts the run (*Blocked*).

### Posting

Only with posting chosen, after the export, for each account ticked in the form, the run builds the account's **upload review** exactly as the screen does and starts the upload with the form's settings in place of the user's clicks:

| Network | Settings the form holds (each starts as the review would) |
| --- | --- |
| YouTube | visibility (the account's default), publish now or at a time, made for kids (off), send the saved thumbnail (on) |
| Instagram Reels | publish now or at a time (a due time), *Also show in Feed* (on), the cover frame (the start) |
| TikTok | nothing: a draft goes to the creator's inbox, to be finished in the TikTok app |
| X | publish now or at a time (a due time); the post's price is shown |

The synthetic-content disclosure is what the review sets (on when its rules say so); a run never turns it off. A run never replaces a publication: an account whose upload would replace one is left out and listed. Every block the review raises (not connected, reconnect needed, specs, drafts cap, attribution, credits, an ad review item, a publish time already past, the X budget reached) halts the run for that account; the accounts already started go on. Scheduled posts and due times then follow their own rules: the background agent sends a due post while Bardo is closed if it is on, and a missed post is never sent on its own. Each post is *not reviewed* until the user marks it.

## What a run never does

- Change a setting of any kind: the profile's, a channel's (production mode, defaults, accounts), the video's settings other than the cap the user typed in the form, keys, budgets, prices, appearance.
- Change a template, a persona, a product, a World item or anything in the Global library; save anything to the World; pick who appears; apply a learned style's suggestions.
- Discard, replace or delete what the video has: no planning or narrating again, no new script over one in use, no new picture or clip over one in use, no publication replaced.
- Approve a media candidate or declare an import (slice 7 adds one narrow exception, only when the user ticks it).
- Take a step that ADR-0039 to ADR-0046 leave to the user: confirm a brief, keep or drop changed claims, make a product check, acknowledge an ad review item, choose a commercial disclosure.
- Use the scene chat, a clip edit, an AI bridge, a follow-on clip, a cut suggestion or *Draw again*.
- Retry a failed job, send a lost call again, or answer a budget or cap question.
- Link a manual post, or mark a video posted.
- Start another run, on this video or any other.

## Runs, jobs and the background agent

- **Where it runs.** A run advances only in Bardo's window, in the runner that holds the job queue. When Bardo closes, the run stays *going*: its jobs resume as they always do when Bardo opens, and the run reads the next step then. A call that was in flight when Bardo closed fails its job as a lost answer (ADR-0030), which halts the run.
- **The background agent is unchanged.** It runs due posts while Bardo is closed, a run's scheduled posts among them, and nothing else. Letting it carry a run while Bardo is closed is not in this feature.
- **Jobs.** A run starts its jobs through the same calls the stages make, so ADR-0034 and ADR-0036 hold: a job at work on the same thing makes the run wait; the queue's own retries of a request that never left go on as always. A job a run started records the run's id; that is how Jobs shows *Run ahead* and how a run's spend is summed (its jobs' cost records, under the video as always). No new cost purpose and no change to cost records.
- **Several videos.** Each video has at most one run going; runs on several videos may go at once, and their jobs share the queue as any jobs do.
- **Money.** Before each paid step, the run asks the same question the stage would (the cap, the budget, the price) and halts where the stage would ask. A clip's cost is recorded when the provider accepts it, as always, so clips being made count against the cap.

## What is kept

| Record | Holds |
| --- | --- |
| Run ahead | the video, the last stage, the choices (research and depth, the bible, the check, the posting rows and their settings), the accepted risks (time, warning version; the posting tick and its time), the state (*going*, *halted* with its halt, *reached*), when it started, continued and ended |
| Run step | the run, the step taken (or accepted), the job it started, when |
| Not reviewed | the thing (by kind and id), the run that made or accepted it, when, and when it was cleared and how |

In the database, from one migration (the next free number on `main` when slice 1 starts). They travel with the video:

| With | Runs and steps | Not reviewed |
| --- | --- | --- |
| A version in another language (ADR-0023) | no | copied with the things a version copies |
| A project package | yes | yes |
| A backup | yes | yes |
| The settings file | the form's remembered choices per channel | no |

Deleting a video deletes its runs and marks. A backup restored with a run *going* brings it back halted (*Stopped*), as uploads under way come back failed, so nothing starts on its own after a restore.

## Privacy

A run sends nothing a stage does not send: the same jobs, to the same providers. The privacy policy is unchanged.

## With the interface styles and Ask Bardo

Run ahead lands while the interface is redrawn (#393), under that spec's rules for work that lands meanwhile: it builds on the kit and the parts on `main` the day a slice starts, writes no size by hand once the ratchet exists (#396), uses only the tokens' colours and never asks which style is on. Until the layouts retire (#395) every screen change works in both layouts, in all ten themes and down to the narrow shell (640 × 600); afterwards, in every style. The run strip and the counts sit on a video's stage list, a shared piece; the slices that draw name it in their issues and run between the redesign's slices, never beside one.

The run form and the unreviewed list are dialogs, not places, so the place catalog of Ask Bardo (#418) gains no entry; the help **situation** (#420) gains one line for the open video: running ahead through a stage, at which step, or halted with the halt's kind (never its detail).

Each slice that draws updates the guide (a new *Run ahead* page under Production, in both languages, and the pages of the stages it touches) and the tours in the same PR.

## Testing

- **Domain**: the decision from a next step and a run (take, accept, wait, halt, end) for every step kind; the last stage and what it lets through; *No step twice*; which results a run accepts (its own jobs' only) and which halt; the halt kinds and what *Continue* keeps; the warning version; posting settings per network and the defaults they start from.
- **App** (state tests with in-memory fakes, as the MVP spec says): a run from Script to Render on a fake project, each job started through the stage's own call, and the marks it leaves; a halt at the cap, at a budget, at an unpriced model, at a failed job, at a lost answer, at a flagged script with the check on, and none with it off; the user accepting an image mid-run leaves it unmarked; *Stop* leaves the running job to end and its result unaccepted; Bardo closing and opening mid-run; a run never writes any setting, template or library row (the tables compared before and after); nothing uploaded without posting chosen and ticked; an upload block halts only that account.
- **Storage**: the migration, the travel rules, a restore bringing a going run back halted.
- **Real key** (the regression pass's real-key session): one Short run ahead to Publish with posting to a private YouTube upload, its spend against its cap and estimate, and the unreviewed list afterwards.
- **Windows** (the regression pass's Windows session): a run closed mid-clips and continued on opening; the strip and the list in every interface style.

## Not in this feature

- Starting runs by themselves: on a schedule, from a channel setting, on new themes, or several themes at once.
- The background agent carrying a run while Bardo is closed.
- Quality judged by a model before accepting (the picture check stays deferred, as the study says).
- Choosing among several results (drawing two and keeping the better one).
- Runs on a performance capture's takes, which need the user's recording.
- Approving found media, beyond slice 7's narrow option.

## Acceptance

- No run starts without the user's *Start* on that video with the risks ticked; posting never happens without its own tick and an account ticked.
- A run takes only the steps the video's next step shows, through the stages' own calls, with their estimates and checks, and goes no further than its last stage.
- A run halts where the same cause would stop the user: the spend cap, a budget, an unpriced model, a check that blocks, a failed job, a step that is the user's or that replaces work, an upload or export block; with the check on, a flagged script.
- No job is retried by a run, no lost call is sent again, and no step is taken twice for the same thing.
- Everything a run made or accepted is marked *not reviewed* on the thing and in the list, and stays so until the user clears it; what the user did during a run is not marked.
- A run never writes a setting, template or library item, never discards or replaces what the video has, and never takes a step ADR-0039 to ADR-0046 leave to the user.
- *Stop* starts nothing new and leaves the running job's result to the user.
- The privacy policy is unchanged; guide pages and tours updated in the same PR as each screen change (coverage test in `crates/app/src/guide.rs`); pt-BR and en-US; new terms in `docs/CONTEXT.md`.

## Slices

In order; they share the run record, the run strip and the stage list, so one runs at a time. One fresh thread each, each a sub-issue of #468. Each slice that adds a kind of not-reviewed thing extends the travel rules for it.

1. **Run ahead through the script**: the run record, steps and not-reviewed marks (the migration); the decision of each next step, with every step after Script halting as *Yours to do* for now; the run form with Dossier and Script as last stages, the research and bible choices, the check, the money line, the warning and the tick; the loop on job end, on change and on opening; halts for the cap, budgets, prices, failed jobs, the check, *No step twice*, *Yours to do* and *Stop*; *Continue*; the strip, the Overview line, the Jobs tag, the counts and marks on Dossier and Script, the unreviewed list; the situation line; the guide page and tour. Draws.
2. **Narration, scenes and clips** (after 1): the narration, plan, placing, portrait, image and clip steps; accepting the run's own pictures and clips and halting on others; *older face* left alone; the marks on those stages; the last stage offered up to Clips.
3. **Cut and render** (after 2): the rough cut saved as the cut, the render of every unblocked target, gates' warnings in the list, the marks on Edit and Render; the last stage up to Render.
4. **Post texts and export** (after 3): the metadata step and its acceptance, the ad's post-text check, chapters and a saved thumbnail as the stage does, the export of every network within limits, the ad review and attribution as halts, the marks on Publish; Publish as a last stage without posting; the note on the manual upload review and export.
5. **Posting** (after 4): the posting rows and their settings per network, the posting warning and its tick, uploads and due times through the upload review's own rules, each block halting its account, a run never replacing a publication, the posts in the list.
6. **Approve and run ahead** (after 1; most useful after 5): the button on Themes, creating the video as *Approve* does and opening the form.
7. **Found media in a run** (after 2; may be left out): *Use found media* in the form when *Research the topic first* is ticked: after the research, the media search with the dossier's terms (free), the media review of what it found within its ceiling, and approval of reviewed candidates only, under a licence Bardo offers, with no warning, at a fit of 70 or more, at most 30, each *not reviewed*, then their downloads; the plan may then use them, with their attribution as always. This is the one case in which a run approves found media; ADR-0058 point 9 amends ADR-0056 point 1 for it.
