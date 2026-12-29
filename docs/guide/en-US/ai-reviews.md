---
id: ai-reviews
title: AI checks of your work
group: production
---

# AI checks of your work

Bardo can check what was made for a video and say what would make it better. It is one more opinion: it changes nothing, holds nothing back and starts nothing paid. You read each note and decide.

It checks seven things: the **script**, on the [Script](bardo:go/videos/script) stage, the **scene plan** and the **pictures** drawn from it, on the [Scenes](bardo:go/videos/scenes) stage, their **clips**, on the [Clips](bardo:go/videos/clips) stage, the **entries a research wrote** in a [dossier](bardo:go/videos/dossier), and the **post texts**, on the [Publish](bardo:go/videos/publish) stage, all read by the model of your [AI checks](ai-providers.md#checks); and the **narration**, on the [Narration](bardo:go/videos/narration) stage, compared with its script word by word. What the script states is checked elsewhere: the [dossier check](script.md#dossier-check) and an ad's [claims check](script.md#claims).

<a id="script"></a>
## The script check

**Check the script**, in **Script check**, beside the script ([show me](bardo:show/videos/script#script-check)), sends the script as numbered sentences, with the video's title, angle, target length and language. The model looks for:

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

The button says the price, with the model that will check beside it. The check reads the script as saved, so save your edits first. It runs as a job of its own ([Jobs](jobs.md)), one at a time for each video: if it fails or you cancel it, the script and its job stay as they were.

<a id="scene-plan"></a>
## The scene plan check

**Check the plan**, behind the **AI** button of the bar over the scenes ([show me](bardo:show/videos/scenes#scene-plan-check)), reads the image prompts before anything is drawn, while a mistake costs a sentence and not a picture. Each goes with what its scene says and for how long, its place, who appears and how it is shot; with them go the video's [style](scenes.md#style), the descriptions of the people and places that come back, and the names your [dossier](dossier.md) confirmed. The model looks for:

- a prompt that does not show what the scene says;
- two scenes in a row that would look the same;
- a character, a thing or a place described two ways;
- a prompt that asks for text, or for something image models do badly;
- one picture kept for too long while the narration moves on. Once the editor's [pacing check](editor.md#pacing) lists that scene, only that check says so.

It reads words, not pictures: what comes out of a good prompt can still be wrong, and that is what the [picture check](#pictures) is for. Composed scenes and found media have no prompt to check.

**The notes stand with their scene**, right over its image prompt; the row and the card say how many and how many are serious. A note that compares two scenes stands on one of them and has **See scene N** for the other. **Edit prompt** opens the prompt for you to change: nothing is rewritten for you.

**Editing a scene clears its notes**, and the notes that compared another scene with it. Changing the description of someone or of a place clears those of the scenes that show them. The other scenes keep theirs, and **Check the rest** reads only the ones you changed. **Check them all again**, once all were read, sends all of them. A new plan starts with no notes.

A long plan goes 40 scenes at a time, and each answer is kept before the next is asked for: a check that stops midway goes on with what is left. The price of **Generate images** stays what it was; the check has its own. The scenes to draw whose prompt has a serious note open are named under it, and you can draw them anyway. Once every scene has a picture, a plan that was never checked is no longer offered for it.

<a id="pictures"></a>
## The picture check

**Check the pictures**, behind the same button once there are pictures ([show me](bardo:show/videos/scenes#picture-check)), sends the drawn pictures, six at a time and made smaller (1,024 pixels on the long side), each with what its scene says, the prompt it was drawn from, its place and who appears, and the portraits it was drawn with. A picture in use and a new one waiting for you are read alike. The model looks for:

- a picture that does not show what the scene says;
- the wrong number of people, limbs, fingers or things;
- a deformed face, hand or object;
- garbled or stray text;
- a watermark or a logo;
- a character unlike the portrait;
- something out of the time or the place of the story.

Composed scenes, found media and what you import are not sent. Nothing is said of how an ad's product looks: [that check is yours](scenes.md#product-check).

**The notes stand with their scene.** Its row and its card say **To look at**, with how many notes and how many are serious, and the **AI** button over the scenes counts those still open. Pick the scene to read the notes under its picture. A new picture that waits for you still says **Review**: that choice is yours. A note on the picture in use has **Change this picture**, which opens the [scene's chat](scenes.md#chat) with the note written in it: change the words, and send it if you agree. Press it on a second note to ask for both in one change. [Draw again](scenes.md#redraw) is where it always was. Neither starts by itself.

**Each picture is paid for once.** The notes belong to that picture: one drawn again starts with none, and is the only one **Check the new pictures** sends. A check that stops midway keeps the notes it made, and running it again reads only what is left. **Check them all again**, once every picture was read, sends all of them.

On [Clips](clips.md#animate), the scenes whose picture has a serious note open are named beside the price of animating them. You can animate them anyway.

**Who checks pictures and clips**, in [Settings › Who does the work](bardo:show/settings/work#picture-check-model), picks the **main model** of your AI checks (the default) or the **quick model** of the same provider, cheaper, which misses more. The [Google AI plan](google-plan.md) takes no pictures: the check goes to the Gemini key when you let it, or stops before anything is sent.

<a id="clips"></a>
## The clip check

**Check the clips**, behind the **AI** button of the bar on the Clips stage ([show me](bardo:show/videos/clips#clip-check)), looks at **five frames of each clip**, spread over what plays of it, beside the picture the clip started from and the motion you asked for. Clips go up to four at a time. The model looks for:

- a face, a body or a thing that changes from one frame to the next;
- people or things that appear, vanish or merge;
- a motion other than the one asked for;
- a frame that breaks from the picture it started from;
- text that breaks.

**It sees frames, not the video.** A fault between two frames, a jerk or a wrong speed goes unseen, and the line says so. Play a clip before you use it: a clip with no notes is not a clip without faults.

Your computer takes the frames, at no cost, when the clips are about to be sent, and throws them away when the check ends. Only the frames and the pictures beside them are sent, never the clip. A [clip played in slow motion](clips.md#stretch) is looked at as it plays.

**What it reads.** A clip in use and a new one waiting for you, a clip you [edited](clips.md#chat), and the [AI bridges](editor.md#bridge) that wait on the timeline. Composed scenes, found media, what you import and performed takes are not read. Whether an ad's product stays the same [is yours to check](clips.md#product-check).

**The notes stand with their scene**, as on the pictures: its row and its card say how many and how many are serious, and **To look at** when nothing else waits for you there. **Change this clip** opens the [scene's chat](clips.md#chat) on the clip with the note written in it, unsent. The chat changes the clip in use, so use a new clip first to change it there. A bridge's notes stand under it, in the editor, while it waits, and its band over the cut shows how many they are.

**Each clip is paid for once.** The notes belong to that clip: a new one starts with none, and is the only one **Check the new clips** sends. A [draft](clips.md#drafts) is read once: its final is the same clip in full size, shows what was said of the draft and is not read again by itself. **Check them all again** reads everything, finals too.

**Who checks pictures and clips** picks the model for both, and the [Google AI plan](google-plan.md) takes no frames either: see [The picture check](#pictures).

<a id="notes"></a>
## The notes

A note on a script quotes the sentence it is about, one on a prompt stands over it, and one on a picture or a clip stands under it. Each says what is wrong, why it matters and what would fix it, and is **Serious** or **Minor**. One about the whole script, or whose sentence the model got wrong, stands under **On the whole script**. **Nothing to point out** means the model had no note.

With more than five open, the minor notes fold behind one line under the serious ones; select it to read them.

- **Dismiss** puts a note aside. The line with how many are dismissed, under the list, opens them, and **Bring back** undoes it.
- **Write again with these notes** sends the script and the notes still open, the folded ones too, to the model that writes, which writes the whole script again. It follows the same rules as any writing of the script: the dossier, or the brief of an ad. The new script waits [for your review](script.md#review) beside the current one, and the button says the price.

The check belongs to the text it read. Change the script and the card says **Out of date**: the notes stay for you to read, nothing is sent by itself, and **Check again** reads the script as it is now. Changing who does your AI checks puts none out of date; the card says which model made it and when.

A new script waiting for review has its own check inside its card. Accepting the script brings the check along.

<a id="dossier"></a>
## The check of a dossier's entries

A [research run](dossier.md#research) reads web pages, keeps notes, and has the entries written from those notes. **Check the entries**, in **Check against the research**, behind the **AI** button of the bar over the **Entries** tab ([show me](bardo:show/videos/dossier#dossier-check)), sends each entry that waits for you beside the notes of the passes it came from. The model says of each:

- **Matches the research**: nothing to point out;
- **The research notes say otherwise**: they say less than the entry, or something else;
- **Not in the research notes**: none of them holds what it says;
- **Number, date or name differs**: a number, a date, a place or a name is not the one in the research notes;
- **Contradicts another entry**: two entries cannot both be so. The note stands on both rows and quotes the other entry; dismiss it once;
- **Myth marked as fact**: the notes tell it as a legend, a rumour or a disputed claim.

**It reads the research notes, not the pages.** If the research misread a page, this check does not see it, and the card says so. To check the page itself, open the entry's source.

What it finds is an **AI note**, apart from the research notes. It stands under its entry and can be dismissed and brought back like any other. The **With AI notes** filter lists only those entries. Nothing is confirmed, rejected or changed: **Confirm** works on an entry with a note as on any other. Only [**Confirm all waiting**](dossier.md#review) passes over the entries with a serious AI note still open, and says how many. It confirms those with only minor ones, and says how many before you answer.

- **What it reads.** The entries a research wrote that wait for you, and those a [run ahead](run-ahead.md) confirmed that you have not looked at. An entry you typed or edited came from you, not from a note, so it is not read; one you edit loses its note. Fiction is not read either.
- **A large research** goes in groups of up to 40 entries, each with only the notes those entries need. Each answer is kept before the next is asked for, so running a stopped check again from [Jobs](jobs.md) pays only for what is left.
- **After another research**, the button reads the entries not read yet, and says how many. With none left, **Check them all again** reads them all.
- **The research notes stay on the computer where the research ran.** In a video that came in a package, or in a version in another language, the entries are there and the research notes are not: the card says so and offers no check. What a check had already said comes with the package, and the card still shows when it was made.

<a id="narration"></a>
## The narration check

The **Narration check** card, under the player of the [Narration](bardo:go/videos/narration) stage ([show me](bardo:show/videos/narration#narration-check)), compares what is heard in the narration with the script it read. No text model reads it: the words are written down by the provider you picked under [Transcription](ai-providers.md#transcription), and compared on your computer. The card names who heard it. It finds:

- words of the script that were **not said**, or **said otherwise**;
- words **said twice**, and words that are **not in the script**;
- a sentence **cut short**;
- a **long silence** inside a sentence.

Each note has its time, what the script says and what was heard. **Play from here** starts a second before, and the same button pauses it, so you can judge by ear: a transcriber mishears too. A number, an abbreviation or a hyphenated word written in another way than it is said ("1943", "US$ 5", "Dr.") gives no note, and a name written otherwise is only **Minor**.

**What it costs.** A narration read by a Google voice was already heard, when its words were timed: nothing is sent. One made before this check existed, one read by ElevenLabs, an import or a capture is heard once, billed by its length, with the price in the button and the provider beside it. A long one goes in parts, and each part heard is kept, so a check that stops half way goes on from there, and nothing is paid for twice.

The check belongs to that narration. Make or import another and the card says **Out of date**. If only the script changed, the narration was still compared with the text it read, and the card says so.

To mend something, generate the narration again or import another recording: either replaces the whole narration.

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

Every check is off until you ask for it. Tick **Check each new script**, **Check each new scene plan**, **Check each new picture** or **Check each new clip** under **Checks that run by themselves**, in a [channel's](channels.md#defaults) production defaults, and each script written for its videos is checked when the writing ends, each scene plan when the planning does, each picture when the drawing does, and each clip, bridges too, when its job does. **Check the entries of each research** does the same for the entries a research run writes, **Compare each new narration with its script** when a narration is generated, imported or taken from a capture, and **Check each new set of post texts** when Bardo writes a video's metadata. In a video's settings, the same group, with shorter names, follows the channel or answers for that video alone; a loose video answers there too.

- Its price joins the estimate of the script, the scene plan, the pictures, the clips, the research, the narration or the metadata, so you see both before you start.
- It starts only when that work ends well, and only if it still fits the video's [spend cap](projects.md#mode) and the budget of the provider that checks. When it does not fit, or that provider has no key, it does not start, and the place of its notes says why. Nothing is asked in the middle of your work, and nothing is held.
- Editing or accepting a script, editing a scene, choosing between two pictures or two clips, editing or confirming an entry, or editing a post, a thumbnail or a chapter, starts nothing.
- A video that [runs ahead](run-ahead.md) is checked too. The run does not wait for it or stop at its notes: the list of what you have not seen says how many are open.

The switches go with the channel in the [settings file](backup.md#settings-file), and the checks of a video with its backup and its package. A version in another language starts with none.
