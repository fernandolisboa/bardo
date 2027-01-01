---
id: personas
title: Narrators
group: production
place: narrators
tour: personas
---

# Narrators

A narrator is a voice from your ElevenLabs account or one of Google's Gemini voices, a tone, a script style and the settings the voice reads with. A narrator belongs to a project, or to the [Global library](global-library.md) for every project to use: one can narrate for several channels, and each channel has a default ([Projects and stages](projects.md#narrator)). They live on [Narrators](bardo:go/narrators). [Show me the screen](bardo:tour/personas).

<a id="library"></a>
## Your narrators

On a project's **Narrators** entry, the list holds the project's own narrators and the global ones its channels and videos use, tagged **Global**; the **Narrators** tab of the Global library holds the global ones. Bardo comes with four global narrators, two in English and two in Portuguese. **New narrator** adds one where you are: to the project on its entry, to the global library on its tab. Picking one opens it for editing, under its name, with its [look](#look) when it has one and where it is used. A channel or video of a project can use the project's narrators and the global ones.

With no project open, a project's **Narrators** entry creates in the global library: **New narrator** opens an empty form, a notice at its top says where it goes and that a project opened in the [project switcher](bardo:show/app#open-project) takes it instead, and the form's button reads **Create in the global library**. It saves the narrator as a global one and opens it on the Global library's **Narrators** tab.

A global narrator is used by reference: saving it changes the narrator of every channel and video that uses it, in every project, so Bardo lists those places (*Project › Channel*, or *Project › Channel › Video*) and asks first. To change it for this project only, **Bring into the project**: Bardo makes an independent copy that belongs to the project, with its look, under a name you can change (if the project already has one by that name, Bardo suggests *Name (Global)*). Changes not yet saved in the form go to the copy, never to the global narrator. What already uses the global narrator keeps it until you pick the copy. Names are unique within a project and within the global library. To change only one channel's narrator, **Duplicate** the narrator and edit the copy; the copy keeps the look. On a project's entry the copy is the project's own; on the Global library's tab it is global.

<a id="voice"></a>
## The voice

**Choose a voice** lists the voices of every provider whose key is saved, each provider under its own heading:

- **ElevenLabs**: the voices in your ElevenLabs account, clones included; each has a free ElevenLabs preview.
- **Google**: the thirty ready-made Gemini voices, each named with its character (*Bright*, *Firm*, *Warm*…). They have no free preview: play a sample with your settings instead ([Hearing it first](#sample)). Clones and voice changing stay with ElevenLabs.

A provider that can't be reached says so under its heading; the others still list. The narrator keeps only a reference to the voice, never audio or keys. Under the chosen voice, Bardo says whether its provider still lists it; narration with a missing voice would fail. You need the key of the voice's provider ([Your API keys](api-keys.md#providers)): ElevenLabs, or Gemini for Google's voices.

<a id="style"></a>
## Tone and script style

**Tone** says how the narrator sounds ("sober, measured, no hype"), and **Script style** how scripts are written for them: structure, sentence length, hooks. The text model reads both whenever it writes a script for a video this narrator narrates.

<a id="presets"></a>
## Generation presets

The presets set how the voice reads. ElevenLabs takes them as they are, except that its **Eleven v4** model has no **Style exaggeration** or **Speed** and leaves them out; both are off in the form, with their values kept, while that model is [the one picked](ai-providers.md#narration-model). Google takes them as a short direction in words read with the text (*pace*, *steady or lively*, *expressive*); it has no setting for **Similarity**, which it ignores:

- **Stability**: higher is steadier and more even; lower is more expressive.
- **Similarity**: how closely the narration sticks to the original voice.
- **Style exaggeration**: amplifies the voice's own style; 0 is off.
- **Speed**: 100% is the voice's normal pace, from 70% to 120%.

<a id="sample"></a>
## Hearing it first

**Hear it with these settings** reads a short sentence (yours to change, up to 250 characters) with the chosen voice and the presets as they are now, saved or not. Each new combination is a short paid call to the voice's provider, recorded in Costs; a combination you already heard plays again for free from this computer.

<a id="share"></a>
## Saving and sharing

**Create narrator** or **Save changes**, at the foot of the form, keeps it; the button lights up while the form has changes. While it is off, the line beside it says why (in a narrow window, the button's tooltip): nothing changed, or the name or the voice is missing. What you do with the narrator itself waits in its **⋯** menu, beside the title ([show me](bardo:show/narrators#persona-share)). There, **Export to file…** saves a package with the narrator, a reference to its voice and its look when it is a drawing, never audio, keys or a photo of you, to use on another computer; **Import from file…**, in the same menu, brings one in. Whoever imports it needs the same voice in their own ElevenLabs account (a Google voice needs only a Gemini key): until Bardo finds it there, the narrator is marked **Voice not checked** or **Voice unavailable** and cannot narrate.

In the same menu, the sharing actions mark a narrator **Shareable** for your other projects, export a copy to one of them, make it global or save it as a `.bardo-item` file; **Import from another project** and **Open item file…** bring one in. A linked copy follows every change of its original and cannot be edited here. See [Sharing between projects](global-library.md#sharing).

<a id="realistic"></a>
## Realistic voices

Tick **Realistic synthetic voice or clone of a real person** when the voice sounds like a real person: a clone, or a professional voice made from someone's recordings. Picking a cloned or professional voice ticks it for you. Networks ask you to label such videos as altered or synthetic content, and Bardo reminds you when you export.

<a id="look"></a>
## The look

The look is the character this narrator appears as in performed clips. A narrator with no look cannot perform. There are two kinds:

- **Drawn**: describe the character under **Describe the character** and choose **Draw**. The text model writes an image prompt from your description with the [look prompt template](templates.md), for an original adult character only: it declines a real, identifiable person, a child or a copyrighted character and says why, even if the template was edited. The picture model (Nano Banana by default) then draws it in a tall 2:3 frame. Both calls are estimated before you start and recorded in [Costs](costs.md). The drawing waits for review under **New drawing to review**: **Keep this look** makes it the look, **Discard** drops it, and **Draw again** replaces it with a new one. You need a key for the text model and one for the picture model ([Your API keys](api-keys.md#providers)).
- **Photo of you**: **Import a photo of me…** takes a PNG or JPEG of you alone, from the waist up, facing the camera on a plain background, 300 to 6,000 px a side and at most 10 MB. Tick **This photo shows me, and only me** first. It becomes the look at once, and it never leaves in a package.

**Realistic look** is always ticked for a photo of you, and ticked for a photoreal drawing: videos where a realistic look performs need the networks' altered or synthetic content label. **Remove look** deletes it after asking; a drawn look costs a new drawing to get back. Changes in this section save at once, without **Save changes**. A narrator imported from a package with a drawn look brings it as a drawing to review.

<a id="look-asset"></a>
## BytePlus asset library

Seedance 2.5 on BytePlus ModelArk refuses real faces in what it is sent, and can take a look from your ModelArk asset library by its id instead of the image ([Getting each API key](get-api-keys.md#byteplus) says how to add one). Under **BytePlus asset library**, pick the **Kind**, paste the **Asset id** (with or without `asset://`) and select **Save asset**:

- A **photo of you** takes only your **Verified likeness**, the one ModelArk verified as you. Until it has one, its takes cannot be sent to BytePlus.
- A **drawn look** can take a **Preset character** from ModelArk's library or a **Virtual portrait** you made there, or go as its image with no asset at all.

An id holds for this look only: it no longer holds once you pick a new drawing or photo. **Remove asset** sends the image again. The id stays on this computer: it never leaves in a narrator package or the settings file, and duplicating the narrator does not copy it.
