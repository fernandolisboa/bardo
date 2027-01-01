---
id: run-ahead
title: Run ahead
group: production
---

# Run ahead

**Run ahead** lets Bardo take a video's next steps by itself, up to a stage you choose. It takes the same steps, in the same order, at the same prices as when you press the buttons, and stops wherever it would have to ask you. You start it for one video at a time, and accept what may go wrong before it starts. Today it goes from [Dossier](dossier.md) through [Script](script.md), [Narration](narration.md), [Scenes](scenes.md), [Clips](clips.md) and [Render](render.md) to [Publish](uploading.md), where it writes the post texts and exports. It posts only to the accounts you tick for it.

<a id="start"></a>
## Starting it

**Run ahead…**, in the header of an open video, opens the form. It is there while the video's next step is one Bardo can take. In a window under 1200 px wide the button is its icon alone; its tooltip has the name and, while it is off, why. **Approve and run ahead…**, beside **Approve** on [Ideas](themes-ranking.md#review), starts an idea's video and opens the same form on it. The form asks:

- **Last stage**: Bardo goes through this stage and stops before the next one. Going through Scenes with nothing picked under [Who appears](scenes.md#who-appears), the form says that the scene planner will make up the cast and the places. To use your World instead, stop at **Narration**, pick on Scenes and run ahead again; once the video has a narration, pick there first.
- **Before the script**: for a video whose dossier has no entries yet, whether to research the topic first, how deep, and whether to write the story bible. A video with no dossier also asks what it uses: real facts, myths and legends, fiction. Each runs once at most. With the research ticked you can also tick [**Use found media**](#found).
- **Halt when the script has flagged statements**: on unless you turn it off. When the [dossier check](script.md#dossier-check), or an ad's [claims check](script.md#claims), flags something in the script Bardo wrote, it halts and you decide. Off, it goes on, and the flags are listed with what is unseen. It is asked only while the script is still to be written.
- **Clip drafts**: when the video's model makes [drafts first](clips.md#drafts), whether to stop at the drafts, or to carry on and make the final of each draft it made. Going past the clips, the first choice keeps the drafts and renders the video with them.
- **Music and thumbnail**: when the video has no music and Bardo goes through Render, **Compose the music**; when a long video has no saved thumbnail and Bardo goes through Publish, **Make the thumbnail**. Both are on unless you turn them off. When one cannot be made, for want of a key, its choice is off and the form says why. See [Music and thumbnail](#extras).
- **Money**: **The video's cap**, for the whole video and not only for this run, which you can change here, what the video has spent, and what the steps up to the last stage cost. A research and a story bible count at the most they can cost. When Bardo can already tell where it would halt, the form says so; you can start anyway.

When a stage holds text you typed and [did not save](projects.md#unsaved), a line at the top of the form names it: Bardo goes by what is saved. You can start anyway.

Under them is what may happen when nobody is looking, and **I accept these risks**. **Start** works once that is ticked. Bardo remembers your choices for the channel's next video, never a tick. With **Publish** as the last stage, the form also asks [where to post](#post).

An archived video cannot run ahead, nor one narrated by a [recorded performance](capture.md), nor one whose project folder is missing: the button is off, its tooltip says which, and so does a line under the stages, with **Unarchive** or **Locate…** where that solves it. A video that is posted, or with nothing left for Bardo to do, does not offer it. A [highlight](highlight.md) can run ahead to its render or through Publish.

<a id="strip"></a>
## While it goes

A line under the video's stages says how far it goes, the step at work, what the video has spent against its cap and how much of that was this run. The [Overview](overview.md#next-steps) shows **Running ahead** in place of the video's next step, and [Jobs](jobs.md) marks the jobs it started with **Run ahead**.

You can keep working. While a job of yours runs on the video, it waits; then it goes on from the video as you left it. What you write, confirm or accept stays yours. It never replaces a script, an entry, a picture or a clip that is in use: when a step would, it halts. The clips its own jobs made are put in their scenes by itself; one that already waited for you stays yours to keep or discard, and so does a scene that shows an older face.

It saves nothing to your [World](world.md). A scene that shows someone or something the World has no picture of yet would have that picture drawn and kept there, so it halts and leaves the drawing to you.

**Stop** starts nothing new, and a step still waiting in Jobs for its turn is cancelled. A step already sent to a provider ends by itself, since it is paid for, and what it saves is there as unseen. To cancel it too, use [Jobs](jobs.md#cancel).

It goes on only while Bardo is open. Close Bardo and it picks up when you open it again, without taking or paying for a finished step a second time.

<a id="found"></a>
## With found media

**Use found media**, off until you tick it, lets Bardo add pictures and footage from the [media banks](media-banks.md) to the [dossier](dossier.md#media) after the research, so the scene plan can use them. It needs a bank switched on. Before the script it takes three steps, each once at most:

1. It searches every bank switched on with the dossier's [media terms](dossier.md#media-terms), for free.
2. It has the [media review](dossier.md#media-review) read what that search found, paid as when you press the button; the form counts it at the most it can cost.
3. It approves and downloads what passes, the best fit first and at most 30.

A candidate passes only when the review read it and warned of nothing, its bank names no restriction, its license is one Bardo offers, and its fit is 70 or more. The others wait for you on the Media tab, and so does everything that was there before: Bardo approves only what its own search found.

Nothing found, or nothing that passes, does not stop it: the script comes next, and the line under the stages says that no found media was used, and why. The [credits](uploading.md#credits) go with every post, as always. The review reads a small version of each picture, and for footage one still, so look at what it approved: it is in the list of what you have [not seen](#unseen).

<a id="extras"></a>
## Music and thumbnail

With **Compose the music** on, Bardo writes the [music prompt](script.md#music) from the narration just before the render, has ElevenLabs compose a track as long as the narration, and puts it under the voice as **Use this track** does. A prompt you already wrote is used as it is. An ad and a highlight are not offered it.

With **Make the thumbnail** on, Bardo writes the [thumbnail](uploading.md#thumbnail)'s text and background prompt from the script after the post texts, has the background drawn, makes the picture and sends it with YouTube's export. What you already started is kept: a background you picked is made into the thumbnail with your text, for free.

- Both prices are in what the form says the steps cost, and count toward the video's cap.
- Bardo never replaces music in use, a track that waits for your yes, or a thumbnail you saved. An empty music track you muted means that you want no music.
- Each is paid for once. If one fails, the run halts, and **Continue** goes on without it: the line under the stages says so.
- An ElevenLabs key needs the **Music** permission, on a paid plan. Bardo learns that only by trying: when the last try was refused, the choice starts off, and you can turn it on once you have given the permission.

Listen to the music and look at the thumbnail afterwards: both are in the list of what you have [not seen](#unseen).

<a id="render"></a>
## At the render

At Render it first checks the cut and this computer's encoders, for a few seconds, and then renders a file for every account of the channel that has none or an old one; a video with no account gets a file for each network. A network that a check [blocks](render.md#gates) goes without a file, and Bardo says which; the list of what you have not seen and the Render stage say why. Rendering is free and replaces only the last file of each network. If you never opened the cut in the [editor](editor.md), the list of what you have not seen says so.

<a id="publish"></a>
## At the posts and the export

At Publish it writes every network's [post text](uploading.md#metadata) when the video has none, and [exports](exporting.md) a folder for each network, with its file, its text, the chapters you saved, and the thumbnail, yours or the one it [made](#extras). Texts the video already has are used as they are: writing them again would replace them all, so Bardo leaves that to you. A text that breaks a rule of its network, or that has no room for its credits, keeps only that network out: the others are exported, and then it halts.

It never acknowledges an item of an [ad's review](uploading.md#ad-review) for you: for an ad with something to acknowledge, it writes the texts, checks them and halts before the export.

<a id="post"></a>
## Posting

With **Publish** as the last stage, the form lists the channel's YouTube, Instagram and TikTok accounts under **Posting**. None is ticked, and with none ticked nothing is posted: the run ends with the files exported. Tick the ones Bardo may post this video to and choose how, as the [upload review](uploading.md#review) would ask:

| Network | What you choose |
| --- | --- |
| YouTube | once processed or at a time, the visibility, made for kids, and whether to send the saved [thumbnail](uploading.md#thumbnail) |
| Instagram | once processed or at a time, Also show in Feed, and the cover frame |
| TikTok | nothing: a draft arrives in the app's inbox, and you finish and post it there |

**What gets posted** then says, account by account, what goes out, that nobody may have watched the video or read its texts, and that what a network already has can only be removed there. It takes a tick of its own, **I accept that Bardo posts this video without my review**, which comes off when you change anything in it. Bardo remembers the settings for the channel's next video, never which accounts you ticked. A video that is already exported can run ahead just to be posted.

X is not on the list: it asks apps to show you each post before it goes out, and a run ahead does not stop to show it. Post there from the [Publish stage](connect-x.md#upload). Kick takes no uploads from apps.

After the export, Bardo checks the files and starts every upload at once. An account that something blocks is left out and named, and the others go: it is no longer connected, another channel is connected in its place, the video already has a post there, or the time you chose went by before the video was ready. The label for [synthetic content](uploading.md#disclosure) is set as the upload review sets it, and never taken off. A scheduled post follows the usual [rules](uploading.md#schedule), so a Reel needs Bardo open or the [background agent](background-agent.md) at its time.

Each account is posted to once. If an upload fails, the run halts and does not send the video again, not even when you continue: look at the Publish stage, where you can try again. The line under the stages names the network, and says which posts went out.

If every account was left out because its time went by, or because the video already has a post there, continuing would change nothing and is not offered: post from the Publish stage, or close the line and run ahead again with a new time.

<a id="halts"></a>
## When it halts

It halts with the reason and what to do about it, on the video and on the Overview:

| Reason | What to do |
| --- | --- |
| It would pass the video's spend cap | Raise the cap, or take the step yourself |
| A provider's [budget](costs.md) is reached | Raise the budget, or wait for next month |
| A model has no price | Set its price in Costs |
| There is no key for a provider | Save it in [Settings › Keys and plans](api-keys.md) |
| The model picked for the [AI checks](ai-providers.md#checks) has no key, or is no longer offered | Save its key, pick another model, or set **AI checks** to **Same as the writer** |
| The script has flagged statements | Look at them on the Script stage; continuing goes on with them as they are |
| A step failed, or its answer was lost | Read why in Jobs and retry it there, or continue; without the music or the thumbnail, continuing goes on without it |
| You stopped it, or cancelled its job | Continue when you want |
| The last step changed nothing | Look at what it left; continuing takes it once more |
| The World has no picture yet of something the scenes show | Draw the images yourself this once, or draw that picture in [World](world.md), and continue |
| A draft can no longer be finished | Make a new clip for the ones you want better; continuing leaves them as drafts |
| The cut shows clips whose file is missing | They would render black: put the files back or make those clips again |
| No network's file can be rendered | Change the cut, or the network's [settings](render.md#settings), on the Render stage |
| The product, the end card or a composed scene waits for something | Check it or compose it on [Scenes](scenes.md) |
| A custom scene is to write, stopped, or its words changed | Write it, go on, film it with the new words, or turn it back on [Scenes](scenes.md#custom) |
| A 3D scene is to set up or to write, its words changed, its program came in a package, or only the processor can draw it | Set it up, write it, use the new words, or draw it yourself on [Scenes](scenes.md#3d) |
| An ad's review waits for you | Review it and export on the Publish stage |
| A network has no post text while others do | Generate them again there, which replaces them all, or go on without it |
| A post text breaks a rule of its network, or has no room for its credits | Fix or shorten it there; what could be exported is exported |
| No account you ticked could be posted to | Fix what the line says of each, and continue; or post yourself on the Publish stage |
| A found file could not be downloaded | Retry it in Jobs, or continue without it |
| The next step is yours | Take it: confirming your own entries, choosing between two scripts, a new picture or a clip that waits for you, picking a narrator, a narration the scenes were not planned on |
| The video was archived, moved or posted | Nothing: this run ends here |

**Continue** goes on from there, with the same choices. After a failed step it takes the step again, and pays for it again, unless you retried it from Jobs first; a failed research, story bible, media search, media review, music or thumbnail is not run again by Bardo, and the run goes on without it. When some pictures or clips of a step failed, the others are kept, and continuing makes only what is still missing. A render that stopped goes on with the files that are left, for free, or starts over if you changed the cut, and an export that stopped goes on with the networks that are left. An answer that was lost may have been charged, so Bardo never sends it again by itself.

A provider's price is known only after the call, so the video can end a little over its cap.

<a id="unseen"></a>
## What you have not seen

Everything Bardo wrote or confirmed for you is **Unseen** until you look at it: each entry it confirmed in the dossier, each [found media](#found) it approved, the script, the narration, the scene plan, each portrait, each scene's picture, each clip, the music it composed, each rendered file, each network's post text, the thumbnail it made and each post. The stages show how many, the thing itself says so (an eye at the scene's number, **Unseen** once you pick it), and **Unseen** on the line under the stages opens the list, by stage, with a small picture where there is one, when each was made and, for the script, the narration, the music and the plan, what it cost. When no line shows there, the list is in the header's ⋯ menu. Entries with a number come first, since a wrong number is the easiest mistake to miss. At the top are the statements the check flagged, counted, a [length well outside](script.md#runs) what the video aims at, and that [no check read](narration.md#generate) what the script states. These last two never stop the run. The open notes of the [script check](ai-reviews.md#by-itself), of the [scene plan check](ai-reviews.md#scene-plan), of the [picture check](ai-reviews.md#pictures) and of the [clip check](ai-reviews.md#clips), which never stop the run, are under the script, the scenes and the clips, those of the [check of the dossier's entries](ai-reviews.md#dossier) under the dossier, those of the [narration check](ai-reviews.md#narration) under the narration, and those of the [post texts check](ai-reviews.md#post-texts) under Publish. The run goes past a video with no music when you left that choice off, or it failed, and past a long one whose YouTube post has no thumbnail or no chapters: both are said here, over the files and the post texts. The rendered files come with what their checks warned of and, when the cut shows found media, what its licenses ask for, which is yours to check, and the notice on how much of the cut it takes, and the posts with where they stand and a button that opens them on the network.

**Open** takes you to the stage, on the first thing of its list there; a click on an entry, a found media, a scene, the music, a file, a post text or the thumbnail in the list opens that one. **Mark seen** takes one off the list, **Mark these seen** takes a stage's, and **Mark all seen** asks first. Editing an entry, a found media's look, the script, the scene plan, a post text or the thumbnail marks it seen too, and so does putting something else in its place. A post leaves the list only when you mark it. Marking changes nothing else, and nothing is held back while something is unseen: the Publish stage and the upload review only say how many there are, with a way to the list.

The marks stay with the video: a copy in another language, a [backup](backup.md) and a shared video keep them. A backup brings a run back stopped, never going.
