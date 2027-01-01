---
id: script
title: Script
group: production
place: videos/script
tour: script
---

# Script

The script is what the narrator will say. The text model writes it or you do, you edit it, and every later stage builds on it. It lives at the [Script](bardo:go/videos/script) stage of a project, on a page of its own. Three tabs divide the stage: **Script**, **Music** (its prompt and the tracks made from it) and **Other languages**. A tab with something waiting says so in its name, such as **Music · to review**, or with a dot after it where the window is too narrow for the words. [Show me the stage](bardo:tour/script).

An ⓘ stays beside what costs money (**Generate script** and writing it again, the checks, the music prompt and its tracks, **Make version**) and beside the new version waiting, since accepting it replaces your script. What a version is and what **Versions in other languages** does are sentences of the help menu, behind the **?** in the header, while they are on screen; what **Use this track** does shows under a track that waits for your answer.

<a id="write"></a>
## Generate, then edit

**Generate script** asks the text model for a script built from the **script template** ([Templates](templates.md)), the channel (its name, niche, themes, look and language), the approved idea, the narrator's tone and script style, and the video's [format](projects.md#format): 45 to 60 seconds of narration for a Short, 8 to 10 minutes for a long video, unless the project picks its own [length](projects.md#length). When the idea has a [first line](themes-ranking.md#suggest), the script opens with it: the text model may tighten its wording, not swap it for another opening. The template asks for one through-line from beginning to end, a story in the order it happened or an explanation built step by step, written so it can be shown, because the [scenes](scenes.md#plan) are planned from it. It runs as a job, so you can keep working meanwhile; you need a key for the text model ([Your API keys](api-keys.md#providers)).

An [ad](brief.md) is written from the **ad script template** instead, with what its brief holds: the product, who the ad speaks to, the angle and its format, the brief's numbered claims, the offer, the call to action and what must and must never be said. The template asks for the hook in the first two seconds, the product named by the middle at the latest, short sentences of about four to nine words, and the call to action last, in your words, as a sentence of its own. An ad's script aims 2 seconds under the project's length, so the video ends on time: about 26 to 32 words for 15 seconds, 58 to 70 for 30. It may state only the brief's claims, and the [claims check](#claims) reads it as soon as it is written. For a product of kind *idea*, the text model is told it is a concept: the script speaks of what it would do, and never says it can be bought or used today.

Once the script is here, it is yours: type straight into it and **Save** ([Saving your edits](#save)). It holds up to 60,000 characters. Under the text, a line that follows what you type says how many words it has, [about how long it will run](#runs) and what the video aims at.

A script written while the video [ran ahead](run-ahead.md#unseen) is marked **Unseen** under the text, with **Mark seen**. Editing it marks it seen too.

<a id="own"></a>
## Write it yourself

If you have a text of your own, or no key for the text model, **Write it myself**, beside **Generate script**, opens the page empty for you to type or paste. Nothing exists until you **Save**: what you typed so far is marked **Not saved** and [stays with the video](#unsaved), and **Back** returns to the two ways while the page is empty. The first **Save** makes the script, at no cost, and the [narration](narration.md) opens.

From there it is a script like any other: the same line says how long it runs, each check is a button with its price and none starts by itself, and [running ahead](run-ahead.md) goes on from the narration. You can still have one written: **Regenerate** puts the text model's script [beside yours](#review), and yours stays until you accept the new one.

An [ad](brief.md) needs its brief confirmed first, whoever writes the script, and its [claims check](#claims) waits for you to ask for it. A [version in another language](#versions) is adapted from its original, so it does not offer this.

<a id="page"></a>
## Reading and correcting on the page

The script is set at a reading size, with every sentence of the narration on a line of its own. The breaks are only there to read by: opening a script never changes it, and every break you type or paste is kept as part of the script. A break you delete between two sentences comes back when you save.

What the checks have to say is beside the text, or under it in a narrow window, and each sentence a note points at is marked on the page:

- Click a marked sentence, and its note comes into view beside the text. In a narrow window the note shows right under the text, in short.
- Click a note, or its **Show in the text** button, and the text goes to the sentence.
- A note whose sentence you rewrote or deleted says **These words are no longer in the text**. The other marks stay on their sentences while you type.

Notes about the whole script mark nothing. The marks are never part of the script, and nothing of them is sent. What you copy is the script as you wrote it, without the marks or the lines the page added. **Tab** leaves the text for the next control; undo, copy and paste work as in any field, also from the right-click menu.

<a id="shape"></a>
## Built for its format

A Short and a long video are built differently, and Bardo's template asks for each in its own way:

- **A Short** opens inside the story, with no greeting or preamble. Its first sentences are short, so the [picture can change](scenes.md#plan) with each one. It holds one idea, turns past the middle, and stops on the line that lands instead of summing up.
- **A long video** opens with a promise. Each part opens the next question before it closes its own, something new comes about every one to two minutes, and the end delivers what the title promised.

A project with its own [length](projects.md#length) is built as a Short, whatever its format. Where the video's [learned style](styles.md#in-use) says something else about how a script is built, the style wins.

The template also asks for sentences that are easy to say and to follow by ear, and for none of the stock wording the [script check](#script-check) looks for afterwards. And it shows the writer the first words of the channel's last videos, the ones the [variety notice](uploading.md#variety) compares with, so that the new script opens another way.

<a id="runs"></a>
## About how long it will run

**48 words · about 0:20 · aims at 0:45 to 1:00**: the length is worked out from the text, at about 150 words a minute, the pace the template asks for. A narrator's own **Speed** ([Narrators](personas.md#presets)) counts when an ElevenLabs voice reads with Multilingual v2; Eleven v4 and Google's voices take no exact speed. What the video aims at is its [format](projects.md#format)'s length, or its own [length](projects.md#length) when it has one; an ad aims 2 seconds under it.

A script a quarter or more under the least, or over the most, that the video aims at gets a warning under the text and above the price of the [narration](narration.md#generate) that says by how much. The narration, the scenes and their pictures are all paid for on that length, so this is the cheapest moment to change it. It locks nothing: a script you want short can stay short.

<a id="review"></a>
## A new version to review

**Regenerate** asks for a whole new script without touching yours. When only part of it is wrong, say so first under **What should change**, in up to 500 characters ("open with the storm and cut the insurance part"): the writer then gets your script as saved with your note, does what the note asks and keeps the rest. Left empty, the script is written from nothing, as the first one was.

The note is a direction, not a rule: an [ad](brief.md) still states only its brief's claims, and a video still tells its [dossier](dossier.md)'s entries as they are marked. While the editor holds edits you have not saved, a note waits for you to save them; a question about its cost that was open closes when you start editing. If the writing stops, the note is still in the field to send again.

The new script waits above yours as **New script to review**, with what you asked to change on it:

- **Accept new script** replaces the current one, with the edits you saved in it. Edits you had [not saved](#unsaved) stay on the page.
- **Keep current** throws the new one away.

Until you choose, the Script stage reads **New version to review**.

<a id="save"></a>
## Saving your edits

**Save** keeps what you typed, and a script the text model wrote is marked **Edited**. **Discard changes** goes back to the script as last saved; **Ctrl+Z** brings the edits back, until you open another video or close Bardo. Anything made from an earlier script, such as the narration, then shows as **Out of date** ([Narration](narration.md#stale)).

<a id="unsaved"></a>
## What you have not saved

Text you typed and did not save stays with its video. Open another video or another project, go to another screen, or close Bardo: when you come back it is on the page as you left it, marked **Not saved**, with **Save** and **Discard changes** above it. The same goes for what you wrote under **What should change** and for your edits of the [music prompt](#music): **Generate again** and **Generate music** wait there until you save or discard them, since the first would replace your edits and the second works from the saved prompt.

Until you save, everything else goes by the script as saved: the narration, the checks and the prices. A project you [export](your-projects.md) takes the saved script only. The other stages keep what you typed the same way ([Text you have not saved](projects.md#unsaved)).

When the script itself is replaced while you have unsaved edits, for example because you accepted a new version, the page keeps your edits and a notice says so. **See the new script** shows the saved one to compare. **Save** puts your text in its place, and **Discard changes** shows the new script.

<a id="cost"></a>
## What it costs

Before you generate, the button says what the call will cost at the provider's rates; with something under **What should change**, it counts your script and the note too. For an ad, it includes the claims check that follows the script; for a video whose [dossier](dossier.md) has a confirmed entry, the dossier check that follows it. If the call would go past one of your budgets, Bardo asks before it starts. What the project has spent so far is under its name ([Projects and stages](projects.md#cost)).

<a id="claims"></a>
## The claims check

Only an ad has one; a video is checked against its dossier instead ([The dossier check](#dossier-check)). With every ad script the text model writes, the same job makes a second, small call, to the model of your [AI checks](ai-providers.md#checks), that reads the script and lists what it states about the product: what it is, what it does, what it costs, any number, comparison, result or promise. Each statement is tied to one claim of the [brief](brief.md#claims), or to none. **Claims check**, beside the script, shows the result:

- **Everything it states is backed**, or how many statements have no backing. Each of those is listed with the sentence that makes it and, under it, what it states. A script that states nothing about the product reads **States nothing about the product**.
- **Claims this script uses**, and **Sensitive claims this script uses** apart from them: the ones marked [sensitive](products.md#claims) on the product, which need care.

A statement without backing locks nothing: you decide whether the sentence stays, changes or goes. The Narration stage says above its button when the script it is about to read has such statements, or was not checked as it reads now ([Narration](narration.md#generate)).

A check belongs to the script and the brief it read. Save an edit, change the brief, or change the product's own must-say words, and the card reads **Out of date**; **Check again** checks the saved script and replaces the earlier check. It is a small paid call, at the price in the button. The check reads the script as saved: while the editor holds edits you have not saved, the button waits and a line asks you to save first. A script that has no check yet (one you wrote yourself, an ad written before the check existed, or a check that failed) reads **This script was not checked yet**, and the button is **Check claims**.

A new script waiting for review shows its own check inside its card, above **Accept new script**, and accepting the script keeps that check with it. A check follows the text it read: accept a new script and the current one's check goes with the script it belonged to.

While a check runs, the card says so. If the job wrote the script and then failed in its check, the stage says **The script was written, but its claims check stopped**; running the job again from [Jobs](jobs.md) pays for the check only, and asks first if that would go past a budget.

The check is not a template: its instructions are fixed, so no edit makes it look away. A statement the answer ties to a claim the brief does not hold counts as having no backing.

<a id="dossier-check"></a>
## The dossier check

Only a video with a [dossier](dossier.md) has one, and only once the dossier has a confirmed entry. With every script the text model writes for such a video, the same job makes a second call, to the model of your [AI checks](ai-providers.md#checks) and with no web search, that reads the script and the dossier's confirmed entries and lists what the script states about the world: who did what, when and where, what happened, any name, date, number, cause or record. Each statement is tied to the confirmed entry that backs it, or to none, and the check says how the sentence tells it: **as true**, **as a claim or legend** ("legend has it", "some say"), or **as story**. **Dossier check**, beside the script, shows what needs a look:

- **No confirmed entry backs this**: a statement no confirmed entry says, or one that says more than its entry does (another date or number, a stronger word, a detail the entry does not hold).
- **A myth told as fact**: a statement a [myth](dossier.md#marks) backs, told as true. Tell it as a legend or a claim, or leave it out.

A statement a fact backs is fine however the sentence tells it, and one [fiction](dossier.md#story-bible) backs is the story's to tell. The chip reads **Everything it states is backed**, how many statements to look at, or **States nothing about the world**. Each flagged statement is listed with the sentence that makes it and, under it, what it states.

A flag locks nothing: you decide whether the sentence stays, changes or goes. The Narration stage says above its button how many statements are flagged, or that the script was not checked as it reads now ([Narration](narration.md#generate)).

A check belongs to the script and the confirmed entries it read. Save an edit, or confirm, edit, re-mark, reject or delete a confirmed entry or add one confirmed, and the card reads **Out of date** (a waiting entry changes nothing); **Check again** checks the saved script and replaces the earlier check. It is a paid call, at the price in the button, and it is recorded in Costs as **Dossier check**. While the editor holds edits you have not saved, the button waits. A dossier with no confirmed entry has nothing to check against, and the card says so.

A new script waiting for review shows its own check inside its card, and accepting the script keeps that check with it. If the job wrote the script and then failed in its check, the stage says **The script was written, but its dossier check stopped**; running the job again from [Jobs](jobs.md) pays for the check only. A [version in another language](#versions) is not checked when it is adapted: check it by hand.

The check is not a template: its instructions are fixed, so no edit makes it look away. Waiting and rejected entries, and the pages entries came from, are never sent.

<a id="script-check"></a>
## The script check

**Script check**, beside the script, has the model of your AI checks read how the script holds together and sounds, sentence by sentence, and leave notes you can dismiss or send back to the writer. It does not judge facts. It is on every video, runs when you ask, and by itself where you switched it on: see [AI checks of your work](ai-reviews.md).

<a id="details"></a>
## Where it came from

**Details** lists the provider, the model, the template and its version, the tokens used and when the script was generated. **Show prompt** shows the instructions and the prompt exactly as they were sent. A new script waiting for review has its own details. A script [you wrote](#own) says so in their place: no model was used for it.

<a id="music"></a>
## The music prompt

On the **Music** tab, **Generate music prompt** asks the text model for a prompt for the video's music, from the **music prompt template**, the channel, the idea and the script. Once the video is [narrated](narration.md), the text model also gets when each sentence is spoken and how long the video runs, so the prompt can say at what times the music lifts, holds back and settles; before that it says about how far in. If you wrote it before the narration, generate it again after. The price in the button counts the script. Edit the prompt and **Save** (it and **Discard changes** are off until something changed); **Generate again** replaces it, your saved edits included, and the text cannot be edited while the new one is written. Make the music from it right below ([Music from the prompt](#generated-music)), or **Copy** it into a tool you have the rights to use and import the track in the editor's Media tab.

<a id="generated-music"></a>
## Music from the prompt

Under the prompt, pick who composes beside **Composed by**, each with what a track costs, then **Generate music**:

- **ElevenLabs Music**, the default, composes an instrumental track from the prompt as saved, as long as the narration (from 3 seconds up to 10 minutes). It needs an ElevenLabs key with the **Music** permission on a paid ElevenLabs plan ([Getting each API key](get-api-keys.md#elevenlabs)), and is priced per minute of music.
- **Lyria (Google)** composes from the prompt on your Gemini key, at US$ 0.10 a track whatever its length. Lyria makes songs of about 45 seconds to 5 minutes, so it is offered only for a narration of up to 4 minutes and 45 seconds (every Short); for a longer one it is shown greyed out with that reason. For a narration under 45 seconds Bardo asks for a 45-second song and ends it with the video, with a fade. Lyria takes the length and "instrumental" from the prompt rather than from a setting, so Bardo asks for both in words.

Make the narration first. It runs as a job, and a track that would go past the provider's budget asks you first ([Costs](costs.md)).

The new track waits on the card, marked **New track**, with its length and model. A Lyria track may come back off what was asked; it is already paid for, so it is never thrown away. Its review marks it instead:

- **Shorter than the video** when it ends more than a few seconds before the narration (five seconds, or a tenth of a very short video).
- **May have vocals** when what Lyria wrote beside it says it sings (lyrics, or a description of the song with vocals). Such a track can be used only after you **Play** it.

While a marked track waits unplayed, Bardo composes no other: play it or discard it first, so a paid track is never thrown away unheard.

**Play** it, then:

- **Use this track** puts it on the music track (A2) from 0:00, ducked under the narration as your cut has it, in place of the generated track used before. Music you placed yourself stays. Every cut made later (the rough cut, or a cut that starts over after new scenes or a new narration) starts with the track in use. A track longer than the cut stops at the cut's end, fading out over its last two seconds. If the cut grows later, choose **Use this track** again to fit it to the new length.
- **Discard** deletes it.

**Generate another** makes a new track that takes the place of the one waiting for review; the track in use stays until you use another. A track you used is a media file of the project, so it is also in the editor's Media tab ([The editor](editor.md)), where you can place it again by hand. A track waiting for review is not.

Each track keeps the prompt, the length asked for, the model, what Lyria wrote beside it and the job that made it. ElevenLabs signs its tracks with C2PA content credentials, which say they were made by AI; Google marks every Lyria track with its SynthID watermark, and the card says so. A job that failed shows the provider's reason. ElevenLabs': no Music access on the plan, a key without the Music permission, credits used up, or a prompt ElevenLabs refused (for example one that names an artist; ElevenLabs suggests another wording).

A track composed while the video [ran ahead](run-ahead.md#extras) goes under the voice without waiting for your yes, and is marked **Unseen** beside the title, with **Mark seen**, until you look.

<a id="versions"></a>
## Versions in other languages

On the **Other languages** tab, **Versions in other languages** ([show me](bardo:show/videos/script#script-versions)) makes the same video again for another channel of yours whose language or country differs, such as an English channel for the United States and a Portuguese one for Brazil. The video needs its narration and its scenes planned on that narration first. Each channel it can go to is listed with its language, country and narrator (the channel's default narrator) and what the adaptation costs; **Make version** starts the job.

To translate a script word for word would not do, so the text model adapts it, from the **localization template** ([Templates](templates.md#kinds)): idioms, units, currencies, dates and references for the new country, the facts kept, each sentence about as long to say. It answers with a title and one adapted sentence for each sentence of the narration, so every scene can follow its sentence; any other answer fails the job and nothing is made. Only then does the version start as a project of that channel, with:

- the adapted script and title, for you to review and edit like any script;
- the [opening text on screen](editor.md#opening-text), adapted too, when the original shows one;
- copies of the scene plan (current images and clips, prompts and video model picks) and of the project's media and generated music, each with where it came from;
- what the cut did with them, for when its scenes are placed ([Placing the scenes on a version](scenes.md#place)).

The files are copied into the version's own folder, so removing one project never touches the other. Narration, captions, metadata, thumbnail, chapters, renders and publications are not copied: the version makes its own, for its own audience, as YouTube expects of reused content. The version keeps the original's video format, Short or long. Only the adaptation is billed, on the new project ([Costs](costs.md)).

A channel holds one version of a video; once made, it is listed under **Versions made** with **Open**. On the version, the Script stage says what it is a version of, and **Regenerate** adapts the original's sentences again, with **What should change** when you fill it in; the new adaptation waits for review like any new script. Removing the original keeps its versions.
