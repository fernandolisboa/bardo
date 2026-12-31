# Run ahead spec

- Status: Accepted. Defaults chosen on 2026-12-11; each slice may revisit its own details before it starts. #506 to #512 are built: what they settled is under *As built (#506)*, *As built (#507)*, *As built (#508)*, *As built (#509)*, *As built (#510)*, *As built (#511)* and *As built (#512)*. #865 added the music and the thumbnail (*As built (#865)*).
- Date: 2026-12-11
- Parent issue: #485 (tracking issue #468)
- Study: `docs/studies/2026-12-video-styles-and-optional-ai.md`, section *Run ahead*
- Builds on: a video's stages and its next step (Overview), production modes and the whole-video estimate (#248), the spend cap (#268), budgets and project budgets, paid calls sent once (ADR-0030), a stopped job gives up its request (ADR-0034), text jobs at work on the same thing (ADR-0036), no scene without its portraits (ADR-0035), the dossier and its check (ADR-0055), found media (ADR-0056), the claims check (ADR-0039), the product check (ADR-0042), the ad review (ADR-0045), the render review and quality gates, the upload review, due times and the background agent (ADR-0006, #87), projects and archived videos (ADR-0047, #336)
- Decision record: ADR-0058 (`docs/adr/0058-a-video-runs-ahead-only-as-far-as-the-user-chooses-on-accepted-risks.md`)

## Goal

Making a video in Bardo is a chain of steps, each started and looked at by hand: write the script, read it, narrate, plan the scenes, draw, animate, render, write the posts, export, upload. For a channel that posts often, most of those looks end in a click on what came out. The user should be able to say "take this video as far as the render" (or as far as the post) and come back to a video that is there, with everything Bardo did on its own listed for a look afterwards.

**Run ahead** is that option. On one video, the user chooses the last stage Bardo may reach, reads what may happen and accepts it, and Bardo takes each next step by itself until it gets there, or until something stops it that would have stopped the user too.

## Principles

- **Automatic only where the user asked for it.** Nothing runs ahead unless the user started it, on that video, with the risks accepted. It is never a default, a setting that starts itself, a schedule or a template. This replaces "AI-assisted, never automatic" (ADR-0058); everywhere no run ahead is going, Bardo works as before.
- **The user's choice and the user's responsibility.** How far a run ahead goes is the user's to choose, Publish included. Bardo says plainly what may happen and keeps the ticked acceptance with its time; it adds no lock of its own on top.
- **The user's own limits hold.** The video's spend cap, the monthly budgets and a model with no price stop a run ahead where they would ask the user. A check that would stop the user stops it. A failed job stops it.
- **The same steps, through the same doors.** A run ahead takes the step the Overview shows as the video's next step, through the same calls a stage makes, with the same estimates, checks and job rules. It has no path to a provider of its own.
- **Nothing paid twice.** ADR-0030 is unchanged: a run ahead never retries a failed paid job and never takes the same step twice for the same things.
- **Everything taken for the user says so.** What a run ahead made or accepted is **unseen** and listed until the user looks.
- **It adds and never takes away.** A run ahead never changes settings, templates or library items, never discards or replaces what the user made or reviewed, and never answers a question that Bardo or a network asks the user by name.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands. The names avoid words Bardo already uses: *run* alone (a dossier's research run, the run of a job, a runner, the run that publishes a due post), *finish* (a video's grade, #445), *target* (a render target), *mark* (a dossier entry's mark), *flag* (what a check says about a sentence), *warning* (a candidate's), *unreviewed* (a candidate the media review has not read), *report* (an Analytics report, a spike's report), *reach* (an Instagram insight) and *review* alone (a stage's review step).

| Term | Meaning |
| --- | --- |
| **Run ahead** | Bardo taking a video's next steps by itself, up to a **last stage** the user chose, on **accepted risks** (*Adiantar* in Portuguese). Also one such run ahead of a video, from *Start* to its end: a video has at most one going at a time and keeps the ones that ended. |
| **Last stage** | The stage a run ahead goes through, included: any stage of the video after the one it is at, up to Publish. With Publish, a run ahead writes the post texts and exports; it **posts** only where the user also chose posting. |
| **Posting** (run ahead) | The choice, inside Publish, to upload or schedule the video to some of the channel's network accounts without an upload review, with the settings the run form holds per account. Takes a tick of its own. |
| **Risk statement** | What the run form says may happen, in plain words, versioned. |
| **Accepted risks** | The tick on *I accept these risks* under the risk statement, kept with the run ahead: when it was ticked and under which version; with posting, the second tick and its time. |
| **Halt** | Why a run ahead ended before its last stage, with what the user can do about it: a limit, a check, a failed or cancelled job, a step only the user takes, *Stop*, or the video gone. A halted run ahead can be continued, except when the video is gone. |
| **Unseen** | The state of anything a run ahead made or accepted for the user (dossier entries, a script, the narration, the plan, portraits, pictures, clips, renders, post texts, posts) until the user marks it seen, edits it or replaces it (*Não visto* in Portuguese). Shown on the thing itself and in the **unseen list**. |
| **Unseen list** | A video's list of what is unseen, grouped by stage, with what its runs ahead went past (open check flags, quality-gate warnings, the reuse notice, licence conditions, a cut never opened in the editor) and what they posted. |

## Where it lives

- **On the video.** A *Run ahead…* button (*Adiantar…*) beside the video's stages opens the **run form**. While a run ahead is going, a **run strip** across the video's stages shows the last stage, the step at work (*Clips, 7 of 12*), the video's spend against its cap with the run's share apart (*US$ 3.10 of US$ 5.00, US$ 2.40 in this run*) and *Stop*. After it ends, the strip shows *Reached Render* or the halt with its reason, *Continue* (when it can) and *Unseen (n)*, until the user closes it.
- **On the Overview.** A video with a run ahead going shows *Running ahead: Clips* in place of its next step; a halted one shows *Halted: would pass the spend cap* with *Continue*.
- **In Jobs.** Every job a run ahead started shows *Run ahead* beside its kind.
- **On the stages.** Each stage with something unseen shows the count beside its state; each thing shows *Unseen* where it is shown (an entry's row, the script, the narration, a scene's picture and clip, a render target, a network's post text, a publication).
- **The unseen list** opens from the strip, from the counts and from the Publish stage.
- **On Themes** (slice 6): *Approve and run ahead…* beside *Approve* creates the video as *Approve* does and opens the run form on it.

The run form and the list are dialogs of the video, not places of their own: no navigation entry, no Settings tab.

## Starting a run ahead

### The run form

From top to bottom:

1. **Last stage**: the video's stages after the one it is at, in order, Publish last; stages the video skips (Dossier when the video has none and no research is chosen, Brief) are not offered. It starts at Render the first time and at the channel's last choice after that.
2. **Before the script** (shown on a narrated video that is not an ad, while its dossier holds no confirmed entry): *Research the topic first*, off unless ticked, with the marks (as *Start the dossier* asks them) and the research depth (the channel's, else the profile's); *Write the story bible* when *Fiction* is ticked. Under the depth, while the research is ticked, *Use found media* (#512), off unless ticked. With neither, the run ahead starts at Script.
3. **Checks**: *Halt when the script has flagged statements* (on unless unticked). On, open flags of the dossier check (or of an ad's claims check) on the script the run ahead wrote halt it before the narration; off, it goes on and lists them.
4. **Money**: the video's spend cap (editable here, as on the video's settings), what the video has spent, and what the rest of the video would cost in its production mode (the whole-video estimate, plus the research ceiling and the post texts when they are in the run ahead). When the estimate passes the cap, the form says at which stage the run ahead would likely halt; it does not keep it from starting.
4a. **Clip drafts** (shown when the video's channel asks for drafts first, #604): *Stop at drafts* (the default) or *Carry on to finals*. Stopping leaves each draft for the user to approve and finish; carrying on makes each accepted draft's final the way its model does (finish or upscale, never a new generation), priced in the estimate above. The form remembers the choice per channel.
4b. **Music and thumbnail** (#865): *Compose the music*, for a video with a narration (or one to come) and no music, when the last stage is Render or later; *Make the thumbnail*, for a long video with none saved, when it is Publish. Both start on and are remembered per channel. Where one cannot be made (no key, a key that may not compose), its choice is off and the form says why. See *As built (#865)*.
5. **Posting** (shown when the last stage is Publish and the video has a channel): one row per network account of the channel that a run ahead may post to, with the settings its upload review would ask (see *Posting*). X, Kick and a loose video have none: Publish exports only.
6. **The risk statement**, then *I accept these risks*; with any account ticked for posting, the posting statement and *I accept that Bardo posts this video without my review*.
7. *Start*, enabled once the ticks that apply are ticked.

The form remembers its last choices per channel (last stage, the research choice and depth, the check, the music and the thumbnail, each account's posting settings). It never remembers which accounts were ticked for posting, nor a risk tick.

### The risk statement

In the interface language, plain, and versioned (the version is kept with the ticks, so a changed text asks again on the next run ahead):

- Bardo will take the steps up to *{last stage}* without showing them to you, and pay for work nobody looked at first.
- Before each paid step Bardo checks its estimate against the video's cap (*US$ 5.00*) and stops when it would pass it; an estimate can be short, so the video can end a little over. *Or, with no cap:* The video has no spend cap: only the monthly budgets you set stop the run, and a provider with no budget is not stopped at all.
- A step whose answer is lost may still be charged, and is not sent again (as always).
- What models write and draw is used as it comes: a fact can be wrong, a script can say what the dossier does not back, a picture can show a wrong face, stray text or a logo.
- *With* Compose the music*:* The music it composes plays under the narration before you hear it: it can clash with the tone of the video.
- *With* Make the thumbnail*:* The thumbnail it makes goes with the YouTube post before you see it: its text can promise what the video does not show.
- Everything the run makes or accepts is marked *Unseen* and listed, so you can look at it afterwards.
- You can stop it at any time.

The posting statement adds:

- Bardo will send this video to *{accounts}* without an upload review: nobody may have watched it.
- What a network already has can only be removed there: stopping the run ahead does not take it back.
- The networks' rules (AI labels, reused content, made for kids, ads) apply to it as to any post; a post that breaks them can be removed or count against the channel.

### What starts

*Start* saves the run ahead (its last stage, choices, accepted risks and the time) and decides at once. Starting is refused, with the reason on the form, while the video has a run ahead going, is archived, is posted or scheduled already, or its project is archived or its folder cannot be found; and on a video whose narration is a performance capture's, whose takes and performed clips are the user's to make.

## How a run ahead goes

### The loop

A run ahead decides one of: take the next step, wait, halt, or end. It decides again when a job of the video ends (completed, failed or cancelled), when the user changes the video, when *Continue* is pressed and when Bardo opens. It **waits** while any job of the video is queued or running, its own or one the user started. Otherwise it reads the video's **next step**, the same one the Overview shows; a step past the last stage ends the run ahead as *reached*.

| Next step | What the run ahead does |
| --- | --- |
| Review the dossier's waiting entries | Confirms those its own research or bible wrote, those holding a digit included (which *Confirm all waiting* leaves for one by one), each unseen; halts (*Yours to do*) when entries the user left waiting before it started are among them. |
| Write the script | Starts the script job (with the dossier check or the claims check it runs). The script it saves is unseen. |
| Review a new script, review new images | Halts (*Yours to do*): a script or picture waits for review only when another is in use, so accepting it would replace work. |
| Rewrite the script after the brief changed; record again; plan again | Halts (*Yours to do*): these replace work. |
| Confirm the brief, decide changed claims, complete the brief, fix takes | Halts (*Yours to do*). |
| Record the narration | Starts the narration job with the video's narrator, as the stage would. |
| Plan the scenes | Starts the plan job. |
| Place a version's scenes | Places them, as the stage's call does (free, no job). |
| Write custom scenes | Writes the custom scenes with no page (#741, `docs/spec/custom-scenes.md`), asked for by the most they may cost. It passes over those that stopped: while one of them holds the stage it halts (*Yours to do*). |
| Look at changed words | Halts (*Yours to do*): Bardo moves no entrance to another word by itself. |
| Film custom scenes | Starts the filming again (free), once. It is reached only when the filming that starts by itself was stopped or failed. |
| Draw images | Starts the image job for the scenes to draw (portraits first, as the job does). Scenes marked *older face* are not missing and stay as they are. |
| Review new clips | Accepts the clips its own clip job made (a scene's first clip waits for review too); halts on any that were waiting before it started. |
| Animate clips | Starts the clip job for the scenes the production mode animates. |
| Make finals | Only with *Carry on to finals*: starts the final of each draft it accepted, as *Make the final* would; a draft its model can no longer finish halts it (*Yours to do*). With *Stop at drafts* it skips this. |
| Build the cut | Halts (*Yours to do*): the video has no cut to render yet. |
| Render, render again | With *Compose the music*, first writes the music prompt, composes a track and puts it under the voice (*As built (#865)*). Then renders every target the render review would offer, under *Rendering* below. |
| Export, export again | Writes the post texts first when they are missing, then, with *Make the thumbnail*, writes, draws and makes the thumbnail (*As built (#865)*), then exports every network, under *Writing the posts and exporting*. |
| Resume a render or an export | Resumes it from its checkpoint (free). It is reached only after *Continue*, since the failure or cancel that left it halted the run ahead first. |
| Export the rest | Halts (*Blocked*): a network was left out of the export, as the next sections say. |
| Post | With posting chosen: starts the uploads of every ticked account at once, under *Posting*. Without: the run ahead has reached Publish. |
| Waiting on a post; posted | Ends as *reached* when the run ahead's own uploads made it so; otherwise ends as *Gone* (the user posted or scheduled it). |

A new kind of next step that this table does not name halts as *Yours to do* until a slice gives it a row. The first known is *Draw 3D scenes* (`docs/spec/3d-scenes.md`, *In a run ahead*).

The dossier's first steps come before Script when the form asked for them and the dossier does not have them yet: a new dossier is started with the chosen marks, the research runs at the chosen depth with no instruction, then the bible with no wish. Their waiting entries then come up as the next step. With *Use found media*, once those are confirmed and before the script, it searches the media banks, has what it found reviewed, and approves and downloads what the rule under *As built (#512)* lets through.

### What becomes unseen

Everything a run ahead's own jobs and calls save, and everything it confirms or accepts, is **unseen**:

| Stage | Unseen | Seen when |
| --- | --- | --- |
| Dossier | each entry it confirmed (those holding a digit listed first) | the user edits it, re-marks it or marks it seen |
| Dossier | each found media it approved (#512) | the user edits its look line, decides on it again where its file did not come, *Mark seen* |
| Script | the script (and its check) | an edit, a new script the user accepts, *Mark seen* |
| Narration | the narration | a new narration, *Mark seen* |
| Scenes | the plan, each cast portrait, each scene's picture, each custom scene's page or the attempt that did not come out right | an edit of the plan, a new picture the user accepts, *Mark seen* |
| Script | the music it composed, on the stage's *Music* tab (#865) | the user uses it, or another track, in its place, *Mark seen* |
| Clips | each clip | a new clip the user accepts, *Mark seen* |
| Render | each rendered file, with the warnings its gates raised | a new render the user confirms, *Mark seen* |
| Publish | each network's post text; the thumbnail it made (#865); each post it made | an edit of the text or of the thumbnail; for a post, *Mark seen* only |

The state belongs to the thing: a version copies it with what it copies, a project package and a backup carry it, and it goes when the thing goes. *Mark all seen* on the list asks first. Marking something seen changes nothing else.

The **unseen list** shows, by stage, each thing with when it was made, what its job cost, *Open* (where it is shown) and *Mark seen*; then what the runs ahead went past: open flags of the dossier check and the claims check, a script well outside the length the video aims at, that no check read what it states, quality-gate warnings, the reuse notice, licence conditions and custom banks' licence claims, a cut rendered without being opened in the editor, and what a long video's YouTube post goes without (a thumbnail, chapters); and the posts with their links. When the user later posts the video by hand, the upload review and the export say how many things are unseen, with a link to the list; they never block.

### What halts it

A run ahead halts at the step where the same cause would stop the user, and says what to do:

| Halt | When | What the user does |
| --- | --- | --- |
| **Spend cap** | the next paid step's estimate would take the video's spend past its cap (what the cap question would ask) | raise the cap, change the mode, or go on by hand; *Continue* |
| **Budget** | a monthly budget (the app's or the project's) for that provider is reached | raise it, or wait; *Continue* |
| **No price** | the step calls a model no rate covers | set its price in Costs; *Continue* |
| **Check** | *Halt when the script has flagged statements* is on and the script it wrote has open flags | look at the flags; edit, check again or *Continue* |
| **Job failed** | a job it started failed, a lost answer included, or ended with things it could not do (a portrait missing, a clip the provider declined, an image refused) | read the failure; retry from Jobs, change the scene, or go on by hand; *Continue* |
| **Stopped** | the user pressed *Stop*, or cancelled one of its jobs in Jobs | *Continue* |
| **No step twice** | the next step after a step it took is the same step for the same things (images still to draw for the same scenes, the same entries still waiting) | as *Job failed* |
| **Yours to do** | a step the table above leaves to the user, or one that would replace work | do it; *Continue* |
| **Blocked** | the render review blocks every target or the cut has missing media; the export leaves a network out or refuses (a text over a limit, the ad review, attribution); every ticked account's upload is refused (see *Posting*) | fix the cause; *Continue* |
| **Gone** | the video was deleted or archived, left its channel, its channel moved to another project, or the user posted or scheduled it | nothing: it ends |

A halt is kept with the run ahead, and the strip and the Overview show it until the user continues, starts another run ahead or closes it. *Continue* keeps the last stage, choices and accepted risks, and decides again; changing any of them is a new run ahead, with new ticks. A halt is never answered by the run ahead: it never presses the cap question's *Go on*, never retries a job, never ticks an ad review item.

### Stopping, and the user working beside it

*Stop* halts the run ahead: nothing new starts. A job it already started is left to end; what it saves lands as it would for the user's own job (a first script or picture is saved, a clip waits for review) and is unseen, since the run ahead started it; nothing waiting is accepted. Cancelling that job in Jobs is the user's choice, with the usual rules (ADR-0034), and halts the run ahead as *Stopped* if it is still going. A job of the run ahead that the user retries from Jobs stays its job: its spend counts in the run ahead's share, and what it saves is unseen.

The user can work on the video while a run ahead goes. The run ahead waits while the user's jobs run, and decides from the video as the user left it; what the user made, accepted or edited is the user's and is not unseen.

### Rendering

A run ahead renders, in their presets, every network account of the channel (every file target of a loose video), as the render review lists them, replacing the last file of each as a render from the stage does: a rendered file is made from the cut and is free to make again. A target a quality gate blocks (over the network's length, no working encoder) is left out and listed; when every target is blocked, or the cut has missing media (which renders black), the run ahead halts (*Blocked*). The other gates' warnings (reframed output, captions off, no music under the narration, a silent mix, loudness, peaks, a long video for an unverified YouTube account) are listed with the render and do not halt.

### Writing the posts and exporting

When the post texts are missing, the run ahead starts the metadata job, as *Write* on the Publish stage does; an ad's post-text check runs inside it. Chapters go in as the stage would put them; a long video's YouTube post takes the thumbnail only when one is saved, by the user or by the run ahead itself (#865). Then it exports every network, one export job, replacing a last export as the stage does. A network whose text breaks a limit is left out of the export by the stage's own rule, so the run ahead halts (*Blocked*) until the text is fixed; so does an export the ad review or the attribution refuses.

### Posting

Only with posting chosen, after the export, the run ahead builds each ticked account's **upload review** exactly as the screen does and starts its upload with the form's settings in place of the user's clicks, all accounts in the same step:

| Network | Settings the form holds (each starts as the review would) |
| --- | --- |
| YouTube | visibility (the account's default), publish now or at a time, made for kids (off), send the saved thumbnail (on) |
| Instagram Reels | publish now or at a time (a due time), *Also show in Feed* (on), the cover frame (the start) |
| TikTok | nothing: a draft goes to the creator's inbox, to be finished in the TikTok app |
| X | no row: its Developer Policy asks that the person sees each post before it is published (*The networks' terms*) |

The synthetic-content disclosure is what the review sets (on when its rules say so); a run ahead never turns it off. An account the review blocks (not connected, reconnect needed, specs, the drafts cap, credits or attribution missing, an ad review item, a publication it would replace, a publish time already past, YouTube's privacy policy not accepted) is left out and listed; the others go. When every ticked account is blocked, it halts (*Blocked*). Scheduled posts and due times then follow their own rules: the background agent sends a due post while Bardo is closed if it is on, and a missed post is never sent on its own. Each post is unseen until the user marks it seen.

A network whose developer terms ask that a person act on each upload gets no posting row; that is a network's rule, not Bardo's lock. They were read before this was built, as the next section says, and are read again before a network is added here.

### The networks' terms

Read on 2026-12-24, for any rule that a person act on each upload:

| Network | What its terms ask | Read in | A run ahead |
| --- | --- | --- | --- |
| YouTube | No automated uploads "without the user's prior specific and express consent"; users "must have final control over the data that will be published", and must "expressly consent to those actions prior to their actual execution" | [YouTube API Services Developer Policies](https://developers.google.com/youtube/terms/developer-policies) (no date shown) | Posts. The consent is the posting tick: it is given for this one video and names the channel, the visibility or the time, and that the texts are the ones on the Publish stage at that moment, which nobody may have read. A change of any of it takes the tick off; another channel connected since leaves the account out |
| Instagram | "Obtain consent from people before publishing content or taking any other action on their behalf" (1.7); nothing per post in the Platform Terms; 100 posts by API in 24 hours | [Meta Developer Policies](https://developers.facebook.com/devpolicy/) (updated 2026-12-01), [Meta Platform Terms](https://developers.facebook.com/terms/) (updated 2026-02-03), [Content Publishing](https://developers.facebook.com/docs/instagram-platform/content-publishing) (updated 2026-10-20) | Posts, on the same tick |
| TikTok | Sending starts only after the user "has expressly" consented to the upload; for a draft, the app tells the user to open the inbox notification and the user finishes the post in TikTok; at most 5 drafts pending in 24 hours. The preview and the per-post choices are asked of Direct Post, which Bardo does not use | [Content Sharing Guidelines](https://developers.tiktok.com/doc/content-sharing-guidelines) (updated 2026-11-30), [Upload Content as a Draft](https://developers.tiktok.com/doc/content-posting-api-get-started-upload-content) (updated 2026-12-16) | Sends the draft, on the same tick; the strip then says to open the notification |
| X | An app that lets people post must, before publishing, "Show exactly what will be published" | [X Developer Policy](https://docs.x.com/developer-terms/policy) (no date shown). The automation rules at help.x.com could not be opened for this reading, only found through a search | **No row.** A run ahead does not stop to show the post, and may have written its text after the tick. The form says so, and the end names X as the user's to post, from the Publish stage and its upload review |

## What a run ahead never does

- Change a setting of any kind: the profile's, a channel's (production mode, defaults, accounts), the video's settings other than the cap the user typed in the form, keys, budgets, prices, appearance.
- Change a template, a persona, a product, a World item or anything in the Global library; save anything to the World; pick who appears; apply a learned style's suggestions.
- Discard or replace what the user made or reviewed: no new script, narration, plan, picture or clip over one in use, no publication replaced, nothing deleted. Rendered files and export folders, made again for free from the cut and the texts, are the only things it makes over.
- Approve a media candidate or declare an import, but for the one narrow case of *Use found media*, only when the user ticks it (*As built (#512)*).
- Take a step that ADR-0039 to ADR-0046 leave to the user: confirm a brief, keep or drop changed claims, make a product check, acknowledge an ad review item, choose a commercial disclosure.
- Use the scene chat, a clip edit, an AI bridge, a follow-on clip, a cut suggestion or *Draw again*.
- Retry a failed paid job, send a lost call again, or answer a budget or cap question.
- Link a manual post, or mark a video posted.
- Start another run ahead, on this video or any other.

## Runs ahead, jobs and the background agent

- **Where it runs.** A run ahead advances only in Bardo's window, in the runner that holds the job queue. When Bardo closes, it stays *going*: its jobs resume as they always do when Bardo opens, and it decides again then. A paid text, image or speech call that was in flight when Bardo closed fails its job as a lost answer (ADR-0030), which halts it; clips and takes resume by their request ids as always.
- **The background agent is unchanged.** It runs due posts while Bardo is closed, a run ahead's scheduled posts among them, and nothing else. Letting it carry a run ahead while Bardo is closed is not in this feature.
- **Jobs.** A run ahead starts its jobs through the same calls the stages make, so ADR-0034 and ADR-0036 hold, and the queue's own retries of a request that never left go on as always. A job it started records its id; that is how Jobs shows *Run ahead* and how its share of the video's spend is summed (its jobs' cost records, kept under the video as always). No new cost purpose and no change to cost records.
- **Several videos.** Each video has at most one run ahead going; several videos may run ahead at once, and their jobs share the queue as any jobs do.
- **Money.** Before each paid step, the run ahead asks the same question the stage would (the cap, the budget, the price) and halts where the stage would ask. A clip's cost is recorded when the provider accepts it, as always, so clips being made count against the cap.

## What is kept

| Record | Holds |
| --- | --- |
| Run ahead | the video, the last stage, the choices (research and depth, the bible, the check, the posting rows and their settings), the accepted risks (time, statement version; the posting tick and its time), the state (*going*, *halted* with its halt, *reached*), when it started, continued and ended |
| Run ahead step | the run ahead, the step taken, the job it started (none for a call), when |
| Unseen | the thing (by kind and id), the run ahead that made or accepted it, when, and when and how it was seen |

In the database, from one migration (the next free number on `main` when slice 1 starts). They travel with the video:

| With | Runs ahead and steps | Unseen |
| --- | --- | --- |
| A version in another language (ADR-0023) | no | copied with the things a version copies |
| A project package | no (a package carries no jobs or costs) | yes, without the run ahead it came from |
| A backup | yes | yes |
| The settings file | the form's remembered choices per channel | no |

Deleting a video deletes its runs ahead and unseen states. A backup restored with a run ahead *going* brings it back halted (*Stopped*), as uploads under way come back failed, so nothing starts on its own after a restore.

## Privacy

A run ahead sends nothing a stage does not send: the same jobs, to the same providers. The privacy policy is unchanged.

## With the interface styles and Ask Bardo

Run ahead lands while the interface is redrawn (#393), under that spec's rules for work that lands meanwhile: it builds on the kit and the parts on `main` the day a slice starts, writes no size by hand once the ratchet exists (#396), uses only the tokens' colours and never asks which style is on. Until the layouts retire (#395) every screen change works in both layouts, in all ten themes and down to the narrow shell (640 × 600); afterwards, in every style. The run strip and the counts sit on a video's stage list, a shared piece; the slices that draw name it in their issues and run between the redesign's slices, never beside one.

The run form and the unseen list are dialogs, not places, so the place catalog of Ask Bardo (#418) gains no entry; the help **situation** (#420) gains one line for the open video: running ahead through a stage, at which step, or halted with the halt's kind (never its detail).

Each slice that draws updates the guide (a new *Run ahead* page under Production, in both languages, and the pages of the stages it touches) and the tours in the same PR.

## Testing

- **Domain**: the decision from a next step and a run ahead (take, wait, halt, end) for every step kind, with a test that lists every kind so a new one cannot be missed; the last stage and what it lets through; *No step twice*; which results are accepted (its own clips and entries only) and which halt; the halt kinds and what *Continue* keeps; the statement version; posting settings per network and their defaults.
- **App** (state tests with in-memory fakes, as the MVP spec says): a run ahead from Script to Render on a fake project, each job started through the stage's own call, and the unseen states it leaves; a halt at the cap, at a budget, at an unpriced model, at a failed job, at a lost answer, at a cancelled job, at a flagged script with the check on, and none with it off; waiting while a job the user started runs; the user accepting a clip mid-run leaves it seen; *Stop* leaves the running job to end and accepts nothing; Bardo closing and opening mid-run; no setting, template or library row written (the tables compared before and after); nothing uploaded without posting chosen and ticked; an upload block leaving out only its account.
- **Storage**: the migration, the travel rules, a restore bringing a going run ahead back halted.
- **Real key** (`run-ahead` in `e2e/qa/checks.toml`): one Short run ahead to Publish with posting to a private YouTube upload, its spend against its cap and estimate, and the unseen list afterwards.
- **Windows** (the regression pass's Windows session): a run ahead closed mid-clips and continued on opening; the strip and the list in every interface style.

## Not in this feature

- Starting runs ahead by themselves: on a schedule, from a channel setting, on new themes, or several themes at once.
- The background agent carrying a run ahead while Bardo is closed.
- Telling the user outside Bardo that a run ahead halted or reached its stage.
- Quality judged by a model before accepting (the picture check stays deferred, as the study says).
- Choosing among several results (drawing two and keeping the better one).
- Videos narrated by a performance capture.
- Approving found media, beyond the narrow option of *As built (#512)*.

## Acceptance

- No run ahead starts without the user's *Start* on that video with the risks ticked; posting never happens without its own tick and an account ticked.
- A run ahead takes only the steps the video's next step shows, through the stages' own calls, with their estimates and checks, and goes no further than its last stage.
- It halts where the same cause would stop the user: the spend cap, a budget, an unpriced model, a check that blocks, a failed or cancelled job, a step that is the user's or that would replace work, an export or upload block; with the check on, a flagged script.
- No paid job is retried by a run ahead, no lost call is sent again, and no step is taken twice for the same things.
- Everything a run ahead made or accepted is unseen on the thing and in the list until the user marks it seen, edits or replaces it; what the user did during a run ahead is not unseen.
- A run ahead never writes a setting, template or library item, never discards or replaces what the user made or reviewed, and never takes a step ADR-0039 to ADR-0046 leave to the user.
- *Stop* starts nothing new and accepts nothing.
- The privacy policy is unchanged; guide pages and tours updated in the same PR as each screen change (coverage test in `crates/app/src/guide.rs`); pt-BR and en-US; new terms in `docs/CONTEXT.md`.

## As built (#506)

Settled while building the first slice; where it differs from the sections above, this holds.

- **The form.** The last stages offered start at the stage of the video's next step; Dossier is offered too while what comes before the script can still be asked. Until #507 to #509 land they end at Script, which is also where the form starts the first time. Stopping at Dossier needs the research or the story bible; either needs a mark. What the marks leave no place for (a research of fiction alone) is unticked where the user sees it.
- **Money on the form.** The line is what the steps up to the chosen last stage cost, not the whole video: that is what the tick pays for. A research and a story bible count at their ceiling, and it then reads *at most*, otherwise *about*. The likely halt is worked out against the cap as typed, and names a missing price or key as well as the cap. The field is named *The video's cap*, since it is not a limit of the run ahead alone. The cap typed is saved on *Start*, through the video's own setting, and nothing is saved before.
- **Where the button is.** *Run ahead…* is an action of the video's header, since the stage strip has no room for one at 640 px. It is shown while the video's next step is one a run ahead can take and none goes; what still refuses it (archived, a recorded performance, the folder missing) is said on the form.
- **Two more halts.** *No key* (the step's provider has none) and *Not started* (the stage's call refused the step for another reason). When a model apart from the writer does the AI checks (#787), a step that ends in a check halts before anything is sent if that model has no key or is no longer offered, and says it is the one that checks; the form names it as the likely halt too. A stage at work with something that is not ready is a wait, never a halt.
- **Once each.** The research and the story bible run at most once in a run ahead, *Continue* included: a failed one goes on without it, and *Retry* in Jobs is how to have it. The script step after a failure is taken again on *Continue*, and the halt says it is paid for again.
- **Steps and jobs.** Every job the run ahead starts is stored with its id as the job is queued, in one write. After a crash between the job and its step, the step is rebuilt from the job, so it is never taken twice.
- **Its own entries.** The entries it may confirm are the ones its own research or story bible added, by the ids the job recorded. Should those be missing, it halts as *Yours to do*.
- **Flags.** The check halts also when Script is the last stage. *Continue* settles the flags it showed; a script changed since is looked at again.
- **Stop and the queue.** A job of its own that still waits for its turn when the user presses *Stop* is cancelled: nothing of it was sent. *Continue* takes that step again, a research or story bible included. One a run already took up is left to end.
- **Gone or waiting.** A video archived, posted, moved or out of its channel ends it. A project archived or a folder not found only holds it: it goes on when the project is back.
- **Unseen.** A script is known by its generation, so one written after it takes its place. The list shows a cost for the script alone: a research pays for all its entries together. A project shared or restored brings unseen states without the run ahead.
- **Where the list opens.** From the strip, and from *Unseen: n* in the header's ⋯ menu, which stays once the strip is closed. The counts are part of the stages' own lines, whose click opens the stage; where a stage has no room for its line, an eye stands beside its name.
- **The Overview.** The featured video, halted, shows what to do about it where its stage's state stood, with *Continue*, which is not the screen's primary action: looking comes first. A row of the table under it has no room for the advice, so it shows the halt and opens the video. Every video with something unseen says *Unseen: n* after its stage's state there, also once its run ahead ended.

## As built (#507)

Settled while building the second slice; where it differs from the sections above, this holds.

- **How far.** The form offers Script, Narration, Scenes and Clips from the video's next step on, and starts the first time at the furthest one built, Clips, until Render lands. *Checks* shows only while the script is still to be written.
- **The estimate.** Past the script it is the whole-video estimate's own calls, kept to the steps up to the last stage; finals count only with *Carry on to finals*. The likely halt names the first step that would meet the cap, a missing price or key, or a step that is the user's.
- **Whose keys and money.** A step runs with the keys and the budget of the video's own project, whichever project is open.
- **No step twice, scene by scene.** Drawing, animating and finishing record which scenes (or drafts) they were for. After a job that ended without some of them, the run ahead halts as *Job failed*, and *Continue* asks only for what is still missing. A step is never taken again for a scene an earlier one of its kind left missing without that *Continue*.
- **Accepting clips.** Only a clip one of the run ahead's own jobs made is accepted, and only into a scene with no clip in use. The final of a draft it made may take that draft's place. Any other clip or picture that waits halts it as *Yours to do*, before it starts and while it goes. Clips land accepted by the run ahead after its job ends, not by the job: after *Stop*, they wait like any other, and *Continue* accepts them.
- **Finals.** One job makes the final of every draft its own jobs made that is still in use, held against the cap together. Drafts whose model no longer takes them halt it once (*Drafts lost*); *Continue* leaves those as drafts. It never makes a new clip in place of a final.
- **Placing the scenes** of a version is a call of the stage, free and with no job. The compositions it draws again are the stage's job, not the run ahead's; it waits for them.
- **The World.** Drawing a scene can first draw, and keep in the World, a picture of a World character, place or object that has none in the video's look. A run ahead saves nothing there, so it halts (*World pictures*) and names both ways on. One whose picture the World has is lent it for free, as always.
- **Yours to do** also covers: no narrator, or one whose voice is flagged; a narration that would leave pictures out of date; a plan that would replace one with pictures; an ad's product picture still to be checked; a scene marked *older face*, which the next step never asks to draw again.
- **Unseen.** The narration, the plan, each portrait, each picture and each clip are known by what generated them, so whatever takes their place is not unseen by mistake. A composed scene's picture and clip come with the plan and are not listed apart; neither is a person's sheet, which stands behind its portrait. Editing a scene's prompt, camera, place or look, the cast, or where a scene's picture comes from marks the plan seen; accepting a picture or a clip by hand marks that one seen. The list shows a cost for the script, the narration and the plan; pictures and clips share their job's.
- **A version** copies the source's unseen states for the pictures, clips and portraits it copies, by file, each with a state of its own from then on.
- **On the stages.** *Unseen* and *Mark seen* stand beside the narration's title and the picked scene's number, a line above the scenes stands for the plan, a portrait carries both in its row, and an eye marks the scene at its number in the table, the reading view and the gallery. The list shows a small picture of what has one, the script's flags at its top, and *Mark these seen* per stage; *Open* picks the first scene with something to look at, and a scene's own row opens that scene. The form keeps the estimate beside *Start*, in sight while a choice changes it.
- **The risk statement** is at version 2: from Scenes on it says pictures and clips are made and put in the video with nobody looking.

## As built (#508)

Settled while building the third slice; where it differs from the sections above, this holds.

- **How far.** The form offers Render too, and starts there the first time. Edit is not offered: the cut is built from the scenes by itself, so stopping at it is stopping at Clips. *Build the cut* still halts as *Yours to do*.
- **Highlights.** A highlight's video is offered Render alone, asks nothing about drafts and estimates nothing: which stretch it cuts, and what a narrator says over it, are the user's to start.
- **The check comes first.** Which encoders work and how loud the mix is take ffmpeg a few seconds, so the run ahead says *checking the cut before the render*, Bardo's window runs the check off its own thread, one at a time, and the run ahead decides again with what it found. A cut changed meanwhile is checked again. The render then starts through the stage's own call.
- **Which files.** With an account on the channel: every account's file that is missing or out of date, and any other file that exists and is out of date. With none: the file of every network the first time, later only those out of date. A file that is current is not made again.
- **Left out.** A network a gate blocks is kept with the run ahead, with the gate, named on the strip once it ended (not when every file is blocked, which the halt says), and said with its reason in the unseen list until a file of that network is rendered. A file out of date that stays blocked does not keep the run ahead going: once it rendered the others, it has reached Render. *Continue* forgets what was left out, so an encoder that works by now is tried again.
- **Blocked** is one halt with its reason: missing media (with how many clips), every file blocked, an ad's product to be checked, an end card or a composed scene that waits to be composed. The form names it as the likely halt when the video is at its render already.
- **No step twice, file by file.** A render records which files it was for, each by its target and the fingerprint of its cut. The same file of the same cut is not rendered twice without *Continue*; a cut the user changed while it rendered is.
- **Resuming.** Only a render the run ahead itself started is resumed, only after *Continue*, and only while every file left would come out as it was ordered. Otherwise (the cut, a preset or a credit changed, an account was added, or the stopped render was the user's) a new render makes the files that are missing or out of date.
- **Drafts.** Going through Render, the choice reads *Keep the drafts* or *Carry on to finals*: with the first, the video is rendered with its drafts.
- **Unseen.** A rendered file is known by its render, which keeps the job that made it and the warnings of its review. A new render of the network takes its place. The list shows a frame of the file and the warnings about that file with it; what goes for the whole cut (captions off, a silent mix, flagged values, a cut never opened in the editor, clips that are drafts) is said once above the files. A file's row opens Render on its network. Videos with a cut from before this slice count as opened, since nobody can tell. The reuse notice and the licence conditions come with found media (*As built (#512)*).
- **On the stage.** An eye at what the network's row says of its file, away from the box that chooses it, and *Unseen* with *Mark seen* beside its name in the inspector, where the last file comes before the settings until it is seen.
- **The risk statement** is unchanged: it says nothing of rendering, which is free and replaces only rendered files.

## As built (#509)

Settled while building the fourth slice; where it differs from the sections above, this holds.

- **How far.** The form offers Publish too, and still starts at Render the first time. With Publish chosen, the line under the stages says that the post texts are written, every network is exported and nothing is posted. A video whose next step is to post it has nothing left to run ahead to; one whose export is at work has, and the run ahead waits for it.
- **Highlights** are offered Render and Publish. Their post texts are the only thing a run ahead of one pays for, and the estimate counts them.
- **The texts are written once.** Only when the video has no post text of any network: writing replaces them all, the user's edits included. An ad's texts for an ad manager and the check of its post texts come from the same job. When a network alone has none (its answer left it out, or its account came later), the others are exported and the run ahead halts, naming it.
- **Which networks.** Those whose file shows the cut as it is and whose last export is not of that file and post. One a render gate left without a current file is not exported, and does not keep the others from going on to Publish.
- **What stands in the way comes last.** The networks nothing blocks are exported first, then the run ahead halts with the reason and the networks: no text, a text that breaks a rule of its network, credits that fit neither the text nor the file (ADR-0056). Fixed and continued, only those are exported.
- **The ad review** (ADR-0045) halts it before anything is exported: the review is of the whole ad, and a run ahead passes no acknowledgement to the export, however it was asked to go. The user reviews and exports on the stage; *Continue* then ends as reached. An ad whose review asks nothing is exported as from the stage. The *Export for ads* is not a network's export and stays the user's.
- **Chapters and the thumbnail** go with the export when they are saved. A run ahead writes no chapters; since #865 it can make the thumbnail.
- **A stopped export** is not resumed: *Continue* starts one for the networks that are not exported as they are now, which is the same work, for free.
- **No step twice.** An export records its networks, each with the fingerprint of its file and post, so the same post of the same file is not exported twice without *Continue*, and one the user edited meanwhile is.
- **Unseen.** Each network's post text, by the network and the generation all of them came from, so one is seen without the others. A change of its text saved by the user marks it seen. A post text is not carried to a version in another language, which gets its own. Only the posts of networks the stage shows are listed: a text left behind by an account that was removed has no row to be looked at on.
- **Reached Publish** says on the strip that the files are exported and nothing was posted.
- **On the stage.** An eye by the network's name in its row, whose last line is about the export and not the text, *Unseen* with *Mark seen* beside its name, and a line above the networks and in the upload review that says how many things of the video are unseen, with *See the list*. Neither waits for it. The review of a batch of highlights' posts shows every text whole, and counts nothing.
- **The estimate** counts the post texts from the script when there is one, and as post texts usually cost before that. A video past its clips is estimated without what its scenes lack, which a run ahead no longer makes there; with nothing left to pay it reads *Free*.
- **The check of the post texts** (#796), where it is on, is counted in the estimate with their writing. The export does not wait for it, and its open notes are counted under Publish in the unseen list while a post text is unseen.
- **The risk statement** is unchanged: exporting replaces only export folders.

## As built (#510)

Settled while building the fifth slice; where it differs from the sections above, this holds.

- **Where.** A *Posting* part of the run form, only with Publish chosen and an account of the channel on YouTube, Instagram or TikTok. Every account starts unticked, every time; the settings under a ticked one are remembered for the channel, but for a time, which starts again at the usual one. An account that cannot be posted to is shown with its reason and cannot be ticked: not connected, to be connected again, the privacy policy not accepted, or a publication of the video there already.
- **The posting statement** (version 1) has a line per ticked account with the network, the connected channel, and the visibility, the time, or that it is a draft, with the answer on made for kids for YouTube, and says that a post cannot be taken back. With only drafts ticked its tick speaks of a draft. What gets posted is said once more in a line beside *Start*. Its tick comes off whenever anything it covers changes, a setting included. *Start* waits for both ticks, and says which is missing.
- **An exported video** whose next step is to post it can be run ahead only to post it; *Start* then asks for an account.
- **One check, then the uploads.** Reading the files' streams and Instagram's limit takes time, so the run ahead says *checking the files before posting* and Bardo's window does it off its own thread, by the check a batch of highlights makes. Then every ticked account's upload starts in one step, through `start_upload`, with what the upload review would refuse still refused.
- **Once.** An account is posted to at most once in a run ahead, *Continue* included: a failed or stopped upload is the user's to try again from the Publish stage or Jobs, since only the user can tell what the network already has. Only an upload still waiting for its turn, taken back by *Stop*, is made again on *Continue*.
- **Left out.** Kept with the run ahead with its reason and named on the strip; the others go. When none went, it halts, and *Continue* tries those again. It is not offered where every reason is a time that passed or a post already there, which it could not change: a new run ahead takes a new time. Besides the review's own blocks: the time went by before the video was ready, another channel is connected than the one named in the statement, a publication of any state is there already, and an ad's review asks for the user.
- **The export comes first.** An export that halts (a text over a limit, an ad's review) halts before anything is posted, for every account.
- **A long video on a YouTube channel that is not verified** is not known to Bardo beforehand: YouTube refuses it, and the run ahead halts with that failure.
- **A cover past the end** of the video, whose length nobody knew when the form was filled, falls back to its first frame.
- **Scheduled posts** end the run ahead as reached: it does not wait for their time, and neither does anything else the user wants to run ahead. *Stop* takes back an upload that waits for its turn, never one that is scheduled with the run ahead over.
- **Unseen.** Each post, by its publication, with where it stands and, once it has one, its link. Only *Mark seen* takes it off.
- **At the end** the strip tells apart what was posted and with what visibility, what is scheduled and for when, what is on its way, the draft that waits in the TikTok inbox, what failed, stopped or missed its time, and the networks that stay the user's to post. It has a warning mark when an account ticked did not get its post. A halt says the same of the posts that went out, and names the network whose upload failed.
- **X** gets no row (*The networks' terms*), so a run ahead never spends on X's per-post price. **The background agent** sends a due Reel as any other.

## As built (#511)

Settled while building the sixth slice.

- **The same approval.** *Approve and run ahead…* approves the idea through the call *Approve* makes, then opens the video on Videos with the run form over it. The form is the one of the video's header, with the channel's last choices, and nothing starts before its *Start*.
- **Closed, or refused.** With the form closed, the video stays, as after *Approve*, and *Run ahead…* in its header opens the form again. What refuses a run ahead is said on the form, as always. An idea that can no longer be approved says so on Themes, and nothing opens.
- **Who appears.** The choice Themes shows under *Video started* is not part of this way: a run ahead never picks who appears. The button's tooltip says to use *Approve* first for a video that needs one. The form, from wherever it opens, says when nothing is picked, the World has something to pick, the scenes are not planned yet and the last stage is Scenes or later; the way to it is to stop at Narration, which opens Scenes, pick there and run ahead again.
- **Where it is not.** *Start a video*, on an approved idea whose video was deleted, and *Approve and start the ad* keep their one button: the video's header has *Run ahead…*, and an ad starts at its brief, which is the user's to confirm.

## As built (#512)

Settled while building the seventh slice.

- **On the form.** *Use found media* stands under the research depth and only while the research is ticked: without the research there are no media terms of its own to search with. It cannot be ticked while no media bank is on, and says where to switch one on. It is remembered for the channel with the other choices. Its hint states the whole rule.
- **When.** Once the research (and the story bible, when asked for) is done and their entries are confirmed, before the script: the review reads candidates against the confirmed entries. Each of the search and the review runs once at most in a run ahead, *Continue* included.
- **The search** uses every media term of the dossier in every bank that is on, as *Search the banks* does. No term, or no bank on by then, skips all of it, and so does a search that finds nothing: found media is something the video may use, never something it waits for.
- **When none was used,** the strip says so once the run ahead is past these steps, going, halted or ended: nothing passed the review, or the search added nothing. It halts nothing, and says nothing while *Continue* may still use some, nor when a file it approved did not come, which its halt told.
- **Only its own search's candidates** are reviewed and approved. One that was in the pool before, that the user searched for, or that the user decided on meanwhile stays the user's. The search's job keeps the ids it added; without that record nothing is approved.
- **The review** is the stage's own, over those candidates alone and at most one run's worth. The estimate counts it at its ceiling, with the research, and the cap, the budgets and the price are asked before it as before any paid step.
- **What may be approved unseen** (`may_approve_unseen`): a candidate that waits, that the review read, with no warning of any kind (its bank's restrictions included), under a licence offered at that moment, ShareAlike only while the user allows it, at a fit of 70 or more. Best fit first, at most 30 in a run ahead, counting those whose download failed. It is asked again as each one is approved.
- **Approved, then downloaded**, through the stage's own call, each marked unseen before its download starts. A download that fails halts, as any failed job; *Continue* goes on without that file, and *Retry* in Jobs or *Download again* on its card is how to have it. The halt names the file by its title.
- **The plan** may then use them by the rules of any found media, attribution included (`docs/spec/dossier.md`).
- **Unseen.** Each one, under the dossier, with its picture, title, author and licence. A click opens its card on the dossier's Media tab, in view and drawn as chosen, where it says *Unseen* and has *Mark seen* under its ⋯ menu. Editing its look line or *Mark seen* takes it off, and so does approving or rejecting by hand one whose file did not come. *Open* on a stage's heading goes to the first thing of its list there, so an entry before a found media opens Entries; an entry's row opens it the same way, whatever the filters hid. One whose file is in the project cannot be rejected, as any found media: a scene that shows it is given another picture on Scenes. A version in another language keeps the state on its own copy.
- **Over the rendered files** the unseen list adds the reuse notice, when the cut is above the reuse threshold, and the conditions of the licences the files show, whoever approved the media: one notice that says they are the user's to check, with a line for each. What a custom bank's description read a licence as stands apart, under the title it has on Publish.
- **The risk statement** is version 3: with found media ticked it says that a picture or footage approved on an AI review can still be wrong, show a person or a logo, or carry a licence its bank got wrong. Ticking the option takes the acceptance off.
- **The privacy policy** is unchanged: the search and the review send what the stage's own buttons send.

## As built (#865)

The run ahead composes the music and makes the thumbnail, where the user leaves both choices on. Where it differs from the sections above, this holds.

- **Two choices, both on.** *Compose the music* and *Make the thumbnail* stand in the form under *Music and thumbnail*, each only when the last stage chosen gets that far and the video lacks it. The last ones are remembered per channel, with the others; a choice the form did not show, or had off for want of a key, leaves the remembered one as it was.
- **Music is offered** for a narrated video, also before its narration exists. An ad and a highlight have a place of their own for theirs and are never offered it. A video with a track in use, with its empty music track muted (*none wanted*), with a track at work, or with one of the user's waiting for a yes is not offered any. ElevenLabs composes it: the provider the stage starts with, whose tracks are as long as a narration (up to 10 minutes).
- **The thumbnail is offered** for a long video YouTube gets a file of, unless a picture is saved. A picture whose design the user changed since is the user's, and so is a text written with no background and no prompt: writing a prompt would replace that text. A design with a background is only made into its picture, for free; one with a prompt is only drawn.
- **Where the steps stand.** The music comes last before the render, so the prompt is written from the narration as it is, and the track is as long: *write the music prompt*, *compose*, *place*. Placing is the call *Use this track* makes, with the same volume and ducking. The thumbnail comes after the post texts, and after an ad's review could halt it: *write the thumbnail*, *draw its background*, *make it*. The first two are the stage's jobs; the picture is made off the window's thread, as the check of a cut is, and only kept while the design is still that one.
- **Each step once.** A run ahead takes each of the six at most once, *Continue* included. A failed one halts it as any job; *Continue* goes on without, and the line under the stages says *It went on without music* or *without a thumbnail* for as long as the video lacks it. The missing one is then in the unseen list with the others (#856). A job the user retries from Jobs is picked up from. A cap, a budget, a missing price or a missing key halts before the step is taken, so *Continue* takes it then.
- **A track an earlier run ahead composed** and left waiting (it was stopped before placing it) is placed, not paid for again.
- **What the form says before *Start*.** No key saved for one of its steps, or a picture model no longer offered: the choice is off and cannot be ticked. Whether an ElevenLabs key may compose cannot be read without a paid request, so the form goes by the last one: when the last music job on that key was refused for want of permission, the choice starts off, says so, and can still be ticked.
- **The estimate and the cap** count both: the music by the narration's length, or by the length the video aims at before there is one.
- **Unseen.** The track by its file, under Script, where its card is; the thumbnail by its design, under Publish. Changing the design or saving another marks the thumbnail seen; using the track or another one marks the music seen. A version in another language takes the music with the cut, but not its unseen state.
- **The risk statement** has a line for each, so its version is 4. Ticking either takes *I accept these risks* off.
- **Runs ahead from before** keep to what their form said: a stored run without the two choices makes neither. No migration.
- **Chapters are not in it.** They do not come with the same step: they are a paid job of their own, so the unseen list keeps saying they are missing.

## Slices

In order; they share the run ahead record, the run strip and the stage list, so one runs at a time. One fresh thread each, each a sub-issue of #468 (filed as #506 to #512). Each slice that adds a kind of unseen thing extends the travel rules for it.

1. **#506 Run ahead through the script**: the run ahead, step and unseen records (the migration); the decision of each next step, every step after Script halting as *Yours to do* for now; the run form with Dossier and Script as last stages, the research and bible choices, the check, the money line, the risk statement and its tick; the loop on job end, on change and on opening, and the wait on any job of the video; halts for the cap, budgets, prices, failed and cancelled jobs, the check, *No step twice*, *Yours to do*, *Stop* and *Gone*; *Continue*; the strip, the Overview line, the Jobs tag, the counts and *Unseen* on Dossier and Script, the unseen list; the situation line; the guide page and tour. Draws.
2. **#507 Narration, scenes and clips** (after 1): the narration, plan, placing, portrait, image and clip steps; accepting its own clips and halting on others; *older face* left alone; unseen on those stages; the last stage offered up to Clips.
3. **#508 Render** (after 2): the render of every unblocked target, the missing-media halt, gates' warnings and the unopened cut in the list, unseen renders; the last stage up to Render.
4. **#509 Post texts and export** (after 3): the metadata step, the ad's post-text check, chapters and a saved thumbnail as the stage does, the export of every network, the halts for a text over a limit, the ad review and attribution, unseen post texts; Publish as a last stage without posting; the count on the manual upload review and export.
5. **#510 Posting** (after 4): first, the developer terms read again as *Posting* says; then the posting rows and their settings per network, the posting statement and its tick, uploads and due times through the upload review's own rules, each block leaving out its account, never replacing a publication, the posts in the list.
6. **#511 Approve and run ahead** (after 1; most useful after 5): the button on Themes, creating the video as *Approve* does and opening the form.
7. **#512 Found media in a run ahead** (after 2; may be left out): *Use found media* in the form when *Research the topic first* is ticked: after the research, the media search with the dossier's terms (free), the media review of what it found within its ceiling, and approval of candidates the review read, under a licence Bardo offers, with no warning, at a fit of 70 or more, at most 30, each unseen, then their downloads; the plan may then use them, with their attribution as always. This is the one case in which a run ahead approves found media; ADR-0058 point 9 amends ADR-0056 point 1 for it.
