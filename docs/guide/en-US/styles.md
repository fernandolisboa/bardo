---
id: styles
title: Styles
group: production
place: styles
tour: styles
---

# Styles

**Styles** is where the ways your videos are made live. It has two parts: **Visual styles**, the catalog of looks Bardo draws a video in, and **Learned styles**, ways of making videos written down as text: how they look, how they cut, how the script is built, the music, the narration and the subjects. The open project's styles live on [Styles](bardo:go/styles); what every project can use lives on the [global library's Styles tab](bardo:go/library/styles). Writing a style costs nothing: a style is text. Only the analysis of a [reference video](#reference-videos) is paid. [Show me the screen](bardo:tour/styles).

<a id="parts"></a>
## Visual styles and learned styles

The switch at the top of the screen chooses the part:

- **Visual styles** lists the 26 looks of the catalog (photorealistic, anime, manga, watercolor, clay and so on). They are Bardo's own and are not edited here.
- **Learned styles** lists the styles you wrote, and is where you write a new one.

<a id="catalog"></a>
## The catalog of visual styles

Pick a style of the catalog to read **What Bardo adds to every image**: the words, in English because that is what drawing models read, that go into every scene image, cast portrait and thumbnail background of a video in that style. A style whose pictures read as photographs or film says so.

The catalog is here to browse. A style is chosen in a channel's settings ([Visual style](channels.md#style)) or on one video ([Visual style](projects.md#style)).

<a id="learned"></a>
## Your learned styles

A learned style is a description of technique, never a copy of a video. The list shows:

- the open project's own styles;
- its **linked copies**, tagged **Linked**, which follow a style of another project;
- the **global** styles, tagged **Global**, that every project can use.

With no project open, on the global library's tab, the list holds the global styles alone and a new style is created there.

**New learned style** opens an empty form; picking a style opens it for editing. A name is unique among the styles of the same owner, ignoring case: a project and the global library may each have an *Atlas*. A global style is used by reference: editing it changes it for every project. **Bring into the project** makes a copy of the project's own instead.

For now a style is kept, edited and shared. Using one on a channel or a video comes in a later version.

With no project open, a project's **Styles** entry has nowhere to save a new style: **Create style** stays disabled and says so beside it. **Create in the global library** saves what the form holds as a global style instead, and opens it on the Global library's **Styles** tab, so nothing you typed is lost.

<a id="sections"></a>
## Name and sections

- **Name** (required): at most 80 characters. It is yours, to find the style again, and never goes into a prompt.
- Six **sections**, each at most 4,000 characters, any of which may stay empty:
  - **Visual**: framing notes, such as kinds of shot, composition and how the camera sits.
  - **Pacing**: how long scenes run, how the opening cuts, how shots vary.
  - **Script**: how it opens, how it is divided, how it ends, sentence length, the kind of hook.
  - **Music**: family of genre, mood, tempo, instruments, how it behaves under the voice. Never an artist or a track.
  - **Narration**: how it is delivered: pace, energy, pauses. Nothing about who speaks.
  - **Themes**: the territory of subjects, kinds of angle, patterns of title and hook.

What you type is the section's text as soon as you save.

<a id="render-line"></a>
## The render line

The **render line** is the part of a style a drawing model reads: one paragraph in English, at most 1,000 characters, on medium, line, light, texture and palette. It is kept apart from the **Visual** section, whose framing notes are for whoever plans the scenes. Line breaks become spaces, so it is always one paragraph. It may stay empty.

A render line may not begin with the opening words of a style of the catalog: that would be the catalog style under another name. Describe the look in your own words.

<a id="names"></a>
## Names stay out

A style describes technique and names no one. On every save Bardo checks the render line and each section for names of studios, franchises, brands and artists. A field that holds one is marked with the name to take out, and nothing is saved until every marked field is clean. The check looks for whole words, in any case and with or without accents, so an ordinary word that merely contains a name is left alone. A name that is also an ordinary word (*marvel*) is refused all the same: use another word.

<a id="in-use"></a>
## Putting a style to use

A learned style acts only where you switch it on, and only through the sections you switch on.

- A channel may have a **Default style**: on [Channels](channels.md#default-style), under the form, pick a learned style and the sections in use. It is optional.
- Every video has **Style for this video**, in its [settings](projects.md#learned-style): it follows its channel's default, holds a style of its own with its own sections, or has none.

Four sections have a switch, and each goes to one place. **Script** and **Narration** go into the script prompt, **Pacing** into the scene plan and **Music** into the music prompt. A section with no text has nothing to switch on. The Visual section and the render line do not act on a video yet, and Themes is for the ideas step.

A switched-on section's text is added after the prompt, under a heading that says what it is for; a [template](templates.md#variables) that places the section's variable decides where the text goes instead. Where the narrator and the style disagree, the narrator's tone decides the wording and the style decides the structure. With every section off, nothing is added.

Nothing already made changes when you change a style's text, a channel's default or a video's choice: the next script, scene plan and music prompt follow it.

<a id="reference-videos"></a>
## Reference videos

A learned style can be learned from videos. Under the actions, **Reference videos** lists the videos a style of yours is learned from, at most 8. A **reference video** is a video file on this computer that is yours or that you may use this way. Bardo analyses an **excerpt** of it and keeps what was written about it: descriptions, measures and moments. It never keeps the video, its sound or a transcript.

**Add reference video** asks for:

- the **file**;
- a **label**, if you want one, to tell the videos apart. Bardo never fills it from the file's name and never sends it in a prompt; without one the video is called by its number;
- where the **excerpt starts**, as minutes and seconds (`1:30`). Bardo analyses from there for at most the [analysis limit](api-keys.md#analysis-limit), 10 minutes unless you changed it, and says which part that is;
- your **confirmation** that the video is yours or that you may use it this way. Nothing is analysed without it.

Before you start, the form shows the most the analysis can cost. That price is a ceiling: what is recorded in [Costs](costs.md#style-analysis) is never more. An analysis that would take Gemini past its budget asks first. It needs a Gemini key ([API keys](api-keys.md)).

**Add and analyse** starts a **Style learning** job, which also appears on [Jobs](jobs.md), where you can stop it. For each video Bardo makes a small copy of the excerpt (360 lines, two frames a second, mono sound), sends it to Google's Gemini API, has it analysed, and asks for its removal as soon as the analysis ends; Google removes it within 48 hours in any case. The small copy on your computer is deleted however the job ends. If a removal fails, Bardo keeps the file on a list and asks again when a later learning ends and when Bardo next starts. See the [privacy policy](privacy.md#shared).

While a style is being learned, its reference videos cannot be added, relabelled or removed, and the style cannot be deleted. A video whose analysis fails does not stop the others: it says why, and **Analyse the ones without an analysis** tries it again, with its price shown first. An analysis whose answer arrived is never paid for twice, even when the job stopped right after. Removing a reference video removes its analysis and measures; the style's text does not change.

A linked copy holds no reference videos and learns nothing further; **Unlink** it to make it the project's own.

<a id="analysis"></a>
## What an analysis holds

**Details** on a reference video opens its label, **Remove** and what was kept:

- **Measures**, taken from the file itself by Bardo and not by the model: shots per minute, the average and the median shot, and how loud the sound is in LUFS. The share of the excerpt that has music is the model's estimate, and says so.
- The **analysis**: the video's subject and what it taught about each of the six sections, in the language Bardo was in when it ran. A section the video taught nothing about says so.
- **Moments**: times in the video worth looking at again, each with a line on what it shows.
- **Names it met**, listed only so they can be kept out of a style's text.

An analysis describes technique. It holds no quoted passage longer than 8 words: a longer one is taken out before anything is saved, and every field has a cap. The analysis does not change the style's text by itself.

<a id="delete"></a>
## Where it is used, and deleting

Beside the actions, **Where it is used** lists the projects that hold a linked copy following the style, the channels whose default style it is and the videos that hold it as their own. **Delete** shows the same list before anything is removed: each of those copies keeps the text it has and becomes independent, and says so once; each of those channels and videos goes to no style, and a video left without its own style does not start following its channel. Everything already written with the style stays as it is. Deleting cannot be undone.

<a id="sharing"></a>
## Sharing with other projects

Under the actions, **Sharing** marks a style **Shareable** for your other projects, exports a copy to one of them, makes it global or saves it to a `.bardo-item` file; **Import from another project** and **Open item file…** at the top bring one in. A linked copy follows every change of its original and cannot be edited until you **Unlink** it, which keeps its text. A style's file holds its text alone, without its reference videos. A linked copy holds none either; an independent copy takes the analyses, measures and moments along, never the path of a file. Text that arrives in a file passes the same check for names before it is kept, and the file opens as an independent copy; a Bardo older than this one refuses a style's file. See [Sharing between projects](global-library.md#sharing).

<a id="backup"></a>
## Backups and project packages

[Backups](backup.md) carry your styles, and a [project package](your-projects.md#export) carries the project's own, each with the reference videos' analyses, measures and moments. The [settings file](settings.md) does not: it carries preferences, not your work. It does carry the name of a channel's [default style](channels.md#default-style) and its sections, and a copy of Bardo that has a style of that name gives it to the channel. Deleting a project deletes its styles; the global ones stay.
