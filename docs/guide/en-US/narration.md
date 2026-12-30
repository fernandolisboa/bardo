---
id: narration
title: Narration
group: production
place: videos/narration
tour: narration
---

# Narration

The narration is the script read aloud by the project's narrator, with the time of every word, so scenes, captions and cuts line up with it. It lives at the [Narration](bardo:go/videos/narration) stage of a project. [Show me the stage](bardo:tour/narration).

An ⓘ stays beside the buttons that cost money (**Generate narration**, **Import recording**, **Import capture**). How the player's words work and what the style's delivery notes are for are sentences of the help menu, behind the **?** in the header, while they are on screen; what **Out of date** means shows in a line under that state.

<a id="generate"></a>
## Generating it

**Generate narration** has the voice's provider read the current script with the narrator's voice and generation presets ([Narrators](personas.md#presets)). ElevenLabs bills by character, the same with either of its [models](ai-providers.md#narration-model). With a Google voice each part is two calls on your Gemini key: Gemini reads it, then Gemini Transcribe listens back so every word gets its time for the captions; a part whose heard words don't follow the script closely enough fails, and both calls are in Costs. The ⓘ next to the button says how many characters this script has, and the button what that costs. For an ad, a line above the button says when the script states things no claim of the brief backs, or was not checked as it reads now ([The claims check](script.md#claims)); it is a reminder and holds nothing back. For a video whose [dossier](dossier.md) has a confirmed entry, a line says likewise how many statements the [dossier check](script.md#dossier-check) flags, or that the script was not checked against the dossier as the script and the dossier read now. When there is nothing to check a script against, because the video has no dossier or none of its entries is confirmed, a line says that no check read what the script states, with a link to the [Dossier](dossier.md) stage; a video marked only as fiction, which states nothing about the world, has no such line. And a script [well under or over](script.md#runs) what the video aims at is warned of here too, before you pay; once a narration of that script is recorded, its real length is what counts. It runs as a job; you need the key of the voice's provider, ElevenLabs or Gemini ([Your API keys](api-keys.md#providers)).

The button waits until there is a script and a narrator whose voice its provider still lists. If the narrator's voice was never checked or is missing, the stage says so; fix it on [Narrators](personas.md#voice) or pick another [narrator](projects.md#narrator). With no narrator, neither the video's nor its channel's, **Choose a narrator** takes the button's place and opens the video's settings on that choice.

<a id="play"></a>
## Playing it

The play button plays the narration and highlights each word as it is spoken; the words scroll along with it, unless you scrolled them elsewhere. Click a word to play from there.

Beside the button is the narration's wave: where the voice is loud, where it pauses, and how much was played. Click it, or drag along it, to go to a moment; it goes on playing if it was. With the keyboard on the wave (Tab), Space plays and pauses, the arrows move 5 seconds, and Home and End go to its ends. The first time a narration is opened Bardo makes its wave, which takes a moment; a plain line works the same until then.

Only one thing plays at a time in Bardo: when a voice sample, a track or a preview starts, the narration pauses, and the other way around.

**Details** says which voice and model read it, what it cost, its length and when it was made.

A narration made while the video [ran ahead](run-ahead.md#unseen) is marked **Unseen** beside the title, with **Mark seen**.

While the video has no music, a line under the stages says that a track can now be composed to the narration's length, with **Go to the music** to its card on the [Script](script.md#generated-music) stage.

<a id="check"></a>
## Checking it against the script

The **Narration check** card, under the player ([show me](bardo:show/videos/narration#narration-check)), compares what is heard with the script, word by word, and lists what was skipped, repeated or said otherwise, each with its time and **Play from here**. Every open note is also a mark over the [wave](#play), at its moment: a full one for a serious note, an open one for a minor one. Pick a mark to hear it from there and see its note; the wave stays at the top while the notes scroll, so the next mark is at hand. For a Google voice nothing is sent; for the others the button says the price. [AI checks of your work](ai-reviews.md#narration) says what it finds and what it leaves out.

<a id="delivery-notes"></a>
## Delivery notes from the style

When the video's [learned style](projects.md#learned-style) has its Narration section in use, the stage shows that text as **Delivery notes from the style**. It is text to read beside the narrator's [presets](personas.md#presets): Bardo applies nothing to a narrator and picks no voice.

<a id="stale"></a>
## Out of date

When the script is changed (saved or replaced) after the narration was made, the narration is marked **Out of date**: the words no longer match. **Generate again**, or import a new recording, so they do. Scenes planned on an older narration show as out of date in turn ([Scenes](scenes.md#fit)).

<a id="replace"></a>
## Making it again

A new narration, whether generated, imported or from a capture, replaces the current one. The scenes are timed on the narration, so when they already hold images or clips Bardo asks first and says how many there are. If the script did not change since the scenes were planned, **Fit to the narration** on the Scenes stage keeps all of them afterwards ([Scenes](scenes.md#fit)); if it changed, the scenes have to be planned again and those images and clips go ([Scenes](scenes.md#replan)). The question says which of the two it is.

While scenes, images or clips are being made for the project, a new narration waits for them: let them finish, or cancel them on the [Jobs panel](jobs.md).

<a id="import"></a>
## Importing a recording

Recorded the script yourself? **Import recording** ([show me](bardo:show/videos/narration#narration-import)) takes an MP3 or uncompressed WAV file of up to 500 MB. Bardo shows its name and length and what timing it costs, and **Use this recording** has ElevenLabs time its words against the current script, billed per hour of audio. It replaces the current narration once its words are timed. Read the script as written, so the timing matches.

<a id="capture"></a>
## Importing a capture

Recorded yourself reading the script on camera? **Import capture** takes the video: its speech becomes the narration, in the narrator's voice or your own, and the recording is split into takes at the [Capture](bardo:go/videos/capture) stage. See [Performance capture](capture.md).
