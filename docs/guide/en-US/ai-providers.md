---
id: ai-providers
title: Choose who does the AI work
group: getting-started
place: settings/work
tour: work-settings
---

# Choose who does the AI work

Unless a channel or a video picks another, Bardo writes all its text with one provider: video ideas, scripts, scene plans, prompts, titles and descriptions, the scene chat and the answers of Ask Bardo. **Claude** is the default. If you already pay **OpenAI** or **Google**, either can write instead, with your own key. Research on the web, for [dossiers](dossier.md) and [product sheets](products.md), is a choice of its own, and so are the model that draws every picture and who writes down what a capture says.

These choices are in [Settings › Who does the work](bardo:go/settings/work). Until you change them, nothing changes. [Show me around](bardo:tour/work-settings).

<a id="text"></a>
## Text

**Text** ([show me](bardo:show/settings/work#text-provider)) picks who writes every text task:

- **Claude**, the default, by the [Claude route](claude-plan.md#route): your Claude key, or your Claude plan. Its model, Claude Opus 5.6, is only for accounts that let Anthropic keep requests for 30 days, so the key of an organization with zero data retention is refused.
- **OpenAI**, the GPT models, by the [OpenAI route](chatgpt-plan.md#route): paid in dollars from your [OpenAI key](get-api-keys.md#openai), or your ChatGPT plan.
- **Gemini**, Google's Gemini models, by the [Google route](google-plan.md#route): paid in dollars from your [Gemini key](get-api-keys.md#gemini), the same key that draws your scene images, or your Google AI plan.

A provider whose key is not saved yet can't be picked; the field says which key to save. A new choice applies to the next request. A job that is running when you change it fails at its next request with nothing sent, so what one job writes is never split between two providers; retry it to run it with the new choice. Checking what was written can go to a provider of its own: see [AI checks](#checks).

Bardo's templates were tuned on Claude. Another provider writes from the same templates, so read what it writes before you build on it.

The texts on screen name who writes now, the video's own choice included; this guide says *the text model*.

A [channel](channels.md#defaults) can pick its own text model, and so can a [video](projects.md#models), Claude's among them. A task of that video is then written, priced and recorded with it. Video ideas, ad angles, research and Ask Bardo stay with the choice made here.

<a id="model"></a>
## Main model

With OpenAI or Gemini, **Main model** picks the model every text task is written with:

| Provider | Main model (default first) | Quick model |
| --- | --- | --- |
| OpenAI | GPT-6.2 Sol, GPT-6.3 Astra | GPT-6 Luna |
| Gemini | Gemini 4 Neon, Gemini 4 Carbon, Gemini Helium | Gemini 3.5 Flash-Lite |

The quick model answers the short questions of Ask Bardo when you picked the quick one there. The stronger model costs more, and Gemini Helium half of what Gemini 4 Neon does, for simpler videos: the estimate before each job shows its price, and [Costs](costs.md) records each answer under the provider and model that wrote it.

<a id="checks"></a>
## AI checks

**AI checks** ([show me](bardo:show/settings/work#ai-checks)) picks which model checks what was written. It covers these checks:

- the [dossier check](script.md#dossier-check) of a script;
- the [claims check](script.md#claims) of an ad's script and of its [post texts](uploading.md#ad-review);
- the [media review](dossier.md#media-review) of the pictures and footage found;
- the [script check](ai-reviews.md), which reads how a script holds together, when you ask or where you switch it on;
- the [scene plan check](ai-reviews.md#scene-plan), which reads the image prompts before they are drawn, likewise;
- the [picture check](ai-reviews.md#pictures), which looks at the scenes' drawn pictures, when you ask or where you switch it on;
- the [clip check](ai-reviews.md#clips), which looks at five frames of each clip, likewise;
- the [check of a dossier's entries](ai-reviews.md#dossier) against the notes of its research, likewise;
- the [post texts check](ai-reviews.md#post-texts), which reads titles, descriptions, tags, thumbnail and chapters, the same way;
- the check of a [motion guide](clips.md#motion-guide) on its contact sheet;
- the check of the frames of a [custom scene](scenes.md#custom) and of a [written 3D scene](scenes.md#3d-written).

No text model reads the narration: the [narration check](ai-reviews.md#narration) is done by who does your **Transcription**.

**Same as the writer**, the default, has the text model check its own work. Any other model of the list can check instead, and a model from another company may catch what the writer missed; it is never required. The menu shows what checking one script costs with each. A model whose provider's key is not saved is listed and can't be picked: it says which key to save.

A [channel](channels.md#defaults) can pick its own, and so can a [video](projects.md#models). Each starts on **(default)**, which follows the level above; **Same as the writer** is an answer of its own there, so a video can have its writer check even when its channel names another model.

What changes when another model checks:

- **Two providers in one job.** A script and its check are then two requests to two providers, each paid with its own key or plan and held against its own budget. The estimate is the sum, and [Costs](costs.md) has a line for each. Each provider keeps its own route: moving one job's Claude text to your plan leaves OpenAI's where it was.
- **Both keys are asked for first.** If the checker's key is missing, nothing is sent: save it, or set **AI checks** to **Same as the writer**. No other model ever checks in its place.
- **A check that fails keeps the script.** Running the job again from [Jobs](jobs.md) pays for the check only.
- **A motion guide found wrong goes back to its writer.** The model that checks says what is wrong and writes no guide; the one that wrote it corrects it once. The button says what a guide usually costs, and beside it stands the most it can. The [Google AI plan](google-plan.md) takes no pictures, so a guide that needs it for the check or the correction moves to the Gemini key when you let it, or stops before anything is written.
- **A check says who made it**, beside its date. Changing this setting makes no check out of date; checking again uses the new model.

A check points things out and never rewrites: you decide what stays. Which model reads thumbnails, the quick or the main one of the provider that checks, is in [Settings › Dossier](dossier-settings.md#media-review); which one looks at the scenes' pictures and clips is **Who checks pictures and clips** ([show me](bardo:show/settings/work#picture-check-model)), under **AI checks**.

<a id="scene-writing"></a>
## Scene writing

**Scene writing** ([show me](bardo:show/settings/work#scene-writing)) picks who writes and corrects [custom scenes](scenes.md#custom) and [written 3D scenes](scenes.md#3d-written). **Same as text**, the default, is the text model in force for the video. How often a scene comes out right depends on the model that writes it, so this work can have a stronger one of its own; the menu shows about what a scene costs with each. The quick models are not offered: they do not do this work.

Who checks the frames is [AI checks](#checks): **Same as the writer** means this model there. The [Google AI plan](google-plan.md) takes no pictures, so a writing that needs it moves to the Gemini key when you let it, or stops before anything is written.

<a id="research"></a>
## Research on the web

**Research on the web** ([show me](bardo:show/settings/work#research-provider)) picks who searches the web and reads pages for a dossier's passes and a product's research:

- **Claude**, the default, with your Claude key. On the Claude plan too, research stays on the key.
- **OpenAI**, with your OpenAI key and OpenAI's web search, at the main model picked here when OpenAI also writes (else GPT-6.2 Sol). Each search or page OpenAI opens costs US$ 0.01 on top of the tokens; the estimate shows the most a research can cost.
- **Gemini** is listed but can't be picked: Google takes no limit on how many searches a research runs or how much of each page it reads, so a research there would have no ceiling on its cost.

Choosing who writes never changes who researches, and the other way round. A dossier pass researches with the research provider, then the text provider writes up what it found, so both keys must be saved.

<a id="decision-engine"></a>
## Decision engine

**Decision engine** ([show me](bardo:show/settings/work#decision-engine)) picks the engine that ranks video ideas on [Ideas](themes-ranking.md), scores [cut suggestions](editor.md) in the editor and picks a video's [title](uploading.md#titles) among three. The engine calls with its provider's key, from [Keys and plans](api-keys.md), its estimate counts against that provider's budget, and its costs are recorded under that provider.

For now there is one engine, **JEV (TypeSafe)**, so it uses your TypeSafe key. A new choice applies to the next ranking, scoring or pick; a job already queued finishes with the engine it started with. The choice travels in a [settings file](backup.md#settings-file) with your other preferences.

<a id="pictures"></a>
## Picture model

**Picture model** ([show me](bardo:show/settings/work#picture-model)) picks the model that draws every picture: scene images and the cast's portraits, world pictures, thumbnails' backgrounds, product backdrops and concepts, and narrators' looks. The [pose sheet](world.md#poses-model) of a character has a model of its own, chosen on the sheet.

- **Nano Banana 3**, Google's, is the default, paid from your [Gemini key](get-api-keys.md#gemini).
- **Nano Banana Pro**, also Google's, thinks the most before it draws and costs the most; it is paid from the same key. Google has deprecated Nano Banana 2 and names Nano Banana 3 in its place, so a choice of it draws with Nano Banana 3.
- OpenAI's **GPT Image** models, at standard or fine quality, are paid from your [OpenAI key](get-api-keys.md#openai).

The menu shows what one scene picture costs with each model. A model whose provider's key is not saved is listed and can't be picked: it says which key to save. A [channel](channels.md#defaults) can pick its own model, which its videos draw with instead of this one.

A picture job never changes model by itself. It draws with the model in force when it starts, paid with that model's key; without the key, it stops and says which one to save. A model its provider retires draws as the one the provider names in its place; a choice no provider offers any more stops the job with that reason until you pick another. [Costs](costs.md) and each picture's details name the model that drew it, and the estimate before each job prices the model it will use.

<a id="per-video"></a>
## AI models of each video

The text model, the model of the AI checks, the picture model and the video model chosen here and on a [channel](channels.md#defaults) are where each video starts. **AI models of each video** ([show me](bardo:show/settings/work#models-per-video)) says whether a video can have its own:

- **Each video can pick**, the default: a video's settings have a [Models](projects.md#models) group. A video that picks nothing follows its channel.
- **Always the channel's**: no video asks, and every one is made with its channel's models. What videos had picked is kept, and used again when you change this back.

A scene that picked its own video model keeps it either way.

<a id="transcription"></a>
## Transcription

**Transcription** ([show me](bardo:show/settings/work#transcription-provider)) picks who writes down what a [capture](capture.md) says, word by word with each word's time, to check it follows the script before its voice is paid for. It also picks who hears a narration for the [narration check](ai-reviews.md#narration), and who [reads a source video](highlights.md#reading):

- **ElevenLabs**, the default, with your ElevenLabs key. In a source video it also tells who speaks, and laughter, applause and other sounds.
- **Google**, with Gemini Transcribe on your Gemini key (about US$ 0.19 an hour of sound). It can be picked once the Gemini key is saved. In a source video it also tells who speaks, and not the sounds.

The voice of a capture, its cleaning and the timing of its words stay with ElevenLabs whichever you pick. A capture already importing keeps the provider it started with, and the estimate before you import prices the one in force. The same goes for a source video being read, and what is read already stays when you change it.

<a id="narration-model"></a>
## ElevenLabs narration

**ElevenLabs narration** ([show me](bardo:show/settings/work#narration-model)) picks the model your ElevenLabs voices read with, both in a narration and in a narrator's sample:

- **Multilingual v2**, the default: steady over long scripts, and it follows all four [presets](personas.md#presets).
- **Eleven v4**: more expressive, at the same price, US$ 0.08 per 1,000 characters. It follows **Stability** and **Similarity** only.

Play a narrator's [sample](personas.md#sample) under each one before you change a channel's sound. A narration already in the queue keeps the model it was queued with, and narrations you already have stay as they are.

- **Cloned voices.** An instant clone reads with either model. A professional clone needs training for Eleven v4 first: on ElevenLabs' site, open **My Voices** and use the plus button beside Eleven v4. Until then the model refuses it, and the narration fails saying so: pick another voice for the narrator, or Multilingual v2, and generate it again.
- **Words in square brackets.** Eleven v4 takes them as directions to act out, such as a laugh or a whisper. Bardo doesn't want one performed by surprise, so it sends them in parentheses: they are read like the rest of the script, and the captions show the script as you wrote it.

<a id="video-analysis"></a>
## Video analysis

**Video analysis** ([show me](bardo:show/settings/work#video-analysis-provider)) picks who analyses the video files a [learned style](styles.md) is learned from:

- **Google**, the default: Gemini on your Gemini key receives the excerpt's small copy, which Bardo removes from Google once the analysis is back.
- **OpenAI**, once the OpenAI key is saved: GPT-6.3 Astra never receives the file. The copy stays on this computer, and the model asks Bardo for what it wants to see (frames at a rate and size, a cropped part of the picture, or the sound of a stretch), a few turns at most within a budget Bardo holds, then answers. A stop half-way ends with an answer from what was already read. The estimate before you learn is the most those turns can cost, about US$ 5 for a 10-minute excerpt, against about US$ 0.15 with Google; Costs records each turn as it is answered.

YouTube links are always analysed by Google, from their address: OpenAI reads no address. A learning already queued keeps the provider it started with.

<a id="analysis-limit"></a>
## Analysis limit

**Analysis limit** ([show me](bardo:show/settings/work#analysis-limit)) is the most minutes of one [reference video](styles.md#reference-videos) Bardo analyses when a style is learned: 10 by default, from 1 to 60. Type a number and press Enter; a number outside the range goes to the nearest it can be. A longer video is cut there before anything is sent, and an analysis costs more the longer its excerpt is. Reference videos already added keep the excerpts they have. The limit also shows where a reference video is added, and it travels in a [settings file](backup.md#settings-file).

<a id="narration-voices"></a>
## Narration voices

There is no setting for who narrates: the narrator's voice decides. A voice from your ElevenLabs account is read by ElevenLabs, with the model picked under [ElevenLabs narration](#narration-model); one of Google's ready-made Gemini voices is read by Gemini 3.8 Flash TTS on your Gemini key, about US$ 18 per million output tokens (25 tokens a second of speech), and then heard back by Gemini Transcribe to time its words for the captions. Pick the voice on [Narrators](personas.md#voice). Cloned voices, voice changing, cleaning a recording and timing a recording you import stay with ElevenLabs.

<a id="routes"></a>
## Key or plan

**Key or plan** says what pays for the text of a provider you have both for: your API key, or the plan you subscribe to. **Claude route** ([show me](bardo:show/settings/work#claude-route)) is explained in [The Claude route](claude-plan.md#route), **OpenAI route** ([show me](bardo:show/settings/work#openai-route)) in [Use your ChatGPT plan](chatgpt-plan.md#route), and **Google route** ([show me](bardo:show/settings/work#google-route)) in [Use your Google AI plan](google-plan.md#route). The plan itself is set up and checked in [Settings › Keys and plans](bardo:go/settings/keys). Under each route, **When a route can't pay** says whether the other one takes a request the first refused.

<a id="failures"></a>
## When a provider fails

A provider that fails, runs out of credit or has no key fails the job with its reason, which [Jobs](jobs.md) shows led by the provider's name. Bardo never sends the request to another provider by itself: the templates were tuned on one model, and the same request would be paid twice. Fix what the reason says, or pick another provider here, then run the job again.

<a id="privacy"></a>
## What is sent

What a text task sends (the request's text, and pictures for the tasks that look at them) goes to the provider you picked, under that provider's terms. See [Privacy](privacy.md).
