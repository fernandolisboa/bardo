---
id: ai-reviews
title: AI checks of your work
group: production
---

# AI checks of your work

Bardo can have a model read what was made for a video and say what would make it better. It is one more opinion, from the model of your [AI checks](ai-providers.md#checks): it changes nothing, holds nothing back and starts nothing paid. You read each note and decide.

Today it reads the **script**, on the [Script](bardo:go/videos/script) stage, and the **post texts**, on the [Publish](bardo:go/videos/publish) stage. The checks against facts are others: the [dossier check](script.md#dossier-check) and an ad's [claims check](script.md#claims).

<a id="script"></a>
## The script check

**Check the script**, in the **Script check** card under the script ([show me](bardo:show/videos/script#script-check)), sends the script as numbered sentences, with the video's title, angle, target length and language. The model looks for:

- an opening that gives no reason to stay;
- parts out of order, or a thread that is lost;
- the same idea said twice;
- stretches that drag;
- sentences hard to say or to follow by ear;
- something the title or the script promises and never gives;
- an ending that stops short or goes on too long;
- wording that sounds made by a machine.

**It does not judge facts.** The card says so, and says when nothing else checks them either: a video with no [dossier](dossier.md), or whose dossier has no confirmed entry yet. A script with no notes is not a script that is true.

A [version in another language](script.md#versions) is read beside the script it was adapted from, and the model also looks for meaning lost or changed, idioms carried over word by word, and units, dates or names left as they were.

The price and the model that will check are under the button. The check reads the script as saved, so save your edits first. It runs as a job of its own ([Jobs](jobs.md)), one at a time for each video: if it fails or you cancel it, the script and its job stay as they were.

<a id="notes"></a>
## The notes

Each note quotes the sentence it is about, says what is wrong, why it matters and what would fix it, and is **Serious** or **Minor**. One about the whole script, or whose sentence the model got wrong, stands under **On the whole script**. **Nothing to point out** means the model had no note.

With more than five open, the minor notes fold behind one line under the serious ones; select it to read them.

- **Dismiss** puts a note aside. The line with how many are dismissed, under the list, opens them, and **Bring back** undoes it.
- **Write again with these notes** sends the script and the notes still open, the folded ones too, to the model that writes, which writes the whole script again. It follows the same rules as any writing of the script: the dossier, or the brief of an ad. The new script waits [for your review](script.md#review) beside the current one, and the price is under the button.

The check belongs to the text it read. Change the script and the card says **Out of date**: the notes stay for you to read, nothing is sent by itself, and **Check again** reads the script as it is now. Changing who does your AI checks puts none out of date; the card says which model made it and when.

A new script waiting for review has its own check inside its card. Accepting the script brings the check along.

<a id="post-texts"></a>
## The post texts check

**Check the post texts**, in the **Post texts check** section under a network's fields ([show me](bardo:show/videos/publish#publish-texts-check)), reads everything a video is posted with in one request: each network's title, description and tags, the [thumbnail](uploading.md#thumbnail)'s text with its picture, and the [chapters](uploading.md#chapters). Beside them goes what is said in the video. Only what you have is read, and the section lists it. The model looks for:

- a title or a thumbnail that promises what the video does not give;
- a title and a thumbnail that say the same thing;
- a first line that wastes what the network shows before *more*;
- tags that are not about the video;
- a chapter named for something else than what is said there;
- a tone that does not fit the network;
- slips of spelling, grammar or wording;
- thumbnail text that is hard to read small.

It does not judge length or number of tags, which Bardo already counts, an ad's claims, which have [their own check](uploading.md#ad-review), or the networks' policies. The credits, the footer and the disclosure Bardo adds are not read.

Each note stands where its text is: under the network's fields, in the thumbnail's card or under the chapters. A note on all the texts together shows under every network, with a heading of its own, and goes out of date when any of them changes. **Edit** goes to the field, and **Dismiss** puts the note aside. Nothing is rewritten for you. The [export and upload reviews](uploading.md#review) say how many notes are open; they do not wait for them, and there is nothing to tick.

**Only what you change goes out of date.** Edit TikTok's caption and the notes on YouTube stay current. The thumbnail is read together with YouTube's title, so changing that title puts both out of date. Changing what is said in the video puts all of them out of date. Checking again reads all the texts once more.

The check reads the texts as saved. With the [Google AI plan](google-plan.md) as the checker, the thumbnail's text is read without its picture, since that plan takes none, and the section says so.

For a batch of highlights, one button checks the texts of all of them: see [Schedule the posts of all of them](highlights.md#posting).

<a id="by-itself"></a>
## Checks that run by themselves

Every check is off until you ask for it. Tick **Check each new script** under **Checks that run by themselves**, in a [channel's](channels.md#defaults) production defaults, and each script written for its videos is checked when the writing ends. **Check each new set of post texts** does the same when Bardo writes a video's metadata. In a video's settings, the same group follows the channel or answers for that video alone; a loose video answers there too.

- Its price joins the estimate of the script or of the metadata, so you see both before you start.
- It starts only when the writing ends well, and only if it still fits the video's [spend cap](projects.md#mode) and the budget of the provider that checks. When it does not fit, or that provider has no key, it does not start, and the card says why. Nothing is asked in the middle of your work, and neither the script nor the texts are held.
- Editing or accepting a script starts nothing, and neither does editing a post, a thumbnail or a chapter.
- The script of a video that [runs ahead](run-ahead.md) is checked too. The run does not wait for it or stop at its notes: the list of what you have not seen says how many are open.

The switches go with the channel in the [settings file](backup.md#settings-file), and the checks of a video with its backup and its package. A version in another language starts with none.
