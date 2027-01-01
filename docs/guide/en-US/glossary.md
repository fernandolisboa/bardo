---
id: glossary
title: Glossary
group: reference
---

# Glossary

The words Bardo uses, in plain terms.

<a id="strategy"></a>
## Strategy

**Channel**: your brand: its niche, the themes it covers, its look, language, target country and default narrator. It has an account on each network it posts to.

**Niche**: a content market, like "space history".

**Market**: a channel's target country plus the language it speaks. Research is done per niche, market and length of video.

**Niche research**: a job that looks up recent YouTube uploads for your seed niches and scores each one. Results are kept for seven days.

**Competition**: from 0 to 100, how hard a niche is to stand out in. Many uploads, big channels and few views per video push it up.

**Trend**: from 0 to 100, how fast a niche's recent videos gather views.

**Opportunity**: the average of trend and the room competition leaves. Research ranks by it.

**Idea**: a proposed video inside a niche: a title, an angle and the first line of its video, for a Short or a long video. A channel's **themes** are something else: the subjects it always comes back to.

**Idea ranking**: why the decision engine ranks an idea where it does: fit with the channel, trend and competition, each with a score, plus past performance once the channel has published videos.

**Product**: something you advertise: a digital or physical product, a service or an idea, described once in a brief with the facts you stand behind, up to three images and a logo ([Products](products.md)).

**Past performance**: how the channel's own videos did, as the ranking and the request for new ideas read it: each video's first week next to the channel's usual.

**First week**: a video's views seven days after it went live.

<a id="production"></a>
## Production

**Narrator**: who reads your videos, and yours to keep: a voice, a tone, a writing style and voice settings. A channel has a default one, and each video can use another.

**Narrator look**: the character a narrator appears as in performed clips: an original character drawn from your description, or a photo of you. A realistic look needs the networks' synthetic-content label.

**Voice sample**: a short clip to hear a voice before narrating with it. The provider's stock preview is free; a reading of your own sentence with the narrator's settings is a paid call.

**Narrator package**: a narrator saved to a `.bardo-persona` file to move to another computer, with its look when it is a drawing. It never holds audio, keys or a photo of you.

**Video project**: one video in production, from the script to its posts. It starts when you approve an idea.

**Video format**: Short (vertical, under a minute, for every network) or long (16:9, 8 to 10 minutes, for YouTube). Set per channel, changeable per project; it sets the script's length (unless the project picks a [length](projects.md#length)), the shape of pictures and cuts, and YouTube's preset.

**Template**: the instructions Bardo sends the AI for one kind of text (the script, the image prompts, the post texts). Saving a change makes a new version; old ones stay readable.

**Script**: what the narrator says. The text model writes it, and you edit it as you like.

**Version**: the same video made again for a channel in another language or country: its script adapted by the text model, its scenes and cut carried over from the original, its own narration, captions and metadata.

**Narration**: the script read aloud by the project's narrator, with the timing of every word. A changed script makes it out of date.

**Word timings**: when each word of the narration is spoken. They drive the captions, the highlighted word and where cuts snap.

**Capture**: a recording of you reading the script on camera. Its speech becomes the narration, in the narrator's voice or yours, and it is split into takes.

**Take**: a stretch of a capture, 4 to 30 seconds from sentence end to sentence end, that becomes one performed clip.

**Take mode**: what a take's model receives: Recording (the take as recorded), Mesh (your face covered by its drawn mesh) or Depth (you as a depth figure over the set).

**Take analysis**: the face mesh of every take, and the depth and person mask of a take in Depth mode, worked out on your computer, free, with the checks it found.

**Control video**: what a take's model receives for it, built on your computer, free: the take in its mode, with its stretch of the narration. You watch it and approve it before anything is paid for the take.

**Set**: where you appear in a Depth take: your room as recorded, a scene image of the project, or a picture of yours.

**Take model**: the model that makes the narrator perform a take from its control video and the narrator's look, such as Kling 3.0 Motion Control through Higgsfield or Seedance 2.5 Video Edit through Higgsfield or straight from BytePlus ModelArk. Set per channel, changeable per take; it decides which modes a take can be in.

**Take prompt**: what a take model is told about a take: the look, the set and the delivery. The text model writes it from a template, and you edit it.

**Performed clip**: a take's final, made by its take model, reviewed and used: it joins the project's media, where it goes on the cut in sync with its take's narration. Drafts, where the model makes them, come first and are approved before the final.

**Draft deadline**: on BytePlus ModelArk, when a draft can no longer be finished: seven days after Bardo uploaded its files. Past it, only a new draft can be made.

**Asset id**: a look's id in your ModelArk asset library (`asset://…`), sent to Seedance on BytePlus instead of the look's image: your verified likeness for a photo of you, or a preset character or virtual portrait for a drawn look.

**Scene plan**: the narration split into scenes as a storyboard, each scene with an image prompt, the people who come back and the places the video returns to.

**Pose sheet**: a World character drawn as a few poses on a see-through ground, some with the mouth open, in one look ([World](world.md#poses)).

**Place**: a place more than one scene happens in, described once in the scene plan so every scene there is drawn the same ([The same place from scene to scene](scenes.md#same-place)).

**Visual style**: how a video's pictures are drawn (photorealistic, anime, manga, watercolor, clay and so on), picked per channel and changeable per project. Bardo adds it to every scene image, portrait and thumbnail background ([Visual style](channels.md#style)).

**Learned style**: a way of making videos written down as text, in six sections (Visual, Pacing, Script, Music, Narration, Themes) and a render line. It describes technique and names no studio, brand or artist ([Styles](styles.md)).

**Source video**: a long video you bring to take highlights from. Bardo keeps where its file is and never copies or changes it ([Highlights](highlights.md)).

**Reading**: what Bardo knows of a source video once it is read: its words with who says them and when, sounds such as laughter, and where the shot changes ([Read the video](highlights.md#reading)).

**Source credit**: whom a source video is credited to: author, title and address, each with where it came from (the link, the file, what is said or you).

**Highlight**: a part of a source video worth a video of its own, from 10 seconds to 10 minutes long, found by Bardo or marked by you, that you keep or discard ([Find highlights](highlights.md#find)). One you keep can become [a video](highlight.md).

**Reference video**: a video a learned style is learned from: a video file, yours or one you may use this way, or a link to a public YouTube video. Bardo analyses an **excerpt** of it, at most the **analysis limit** long (10 minutes by default), and keeps its **analysis**, **measures** (or, for a link, the model's **estimates**) and **moments**, never the video ([Reference videos](styles.md#reference-videos), [YouTube links](styles.md#youtube-links)).

**Board**: what Bardo keeps to remember a reference video by, only when you tick **Make a board**: small stills of a file at its moments, or a link's moments to open on YouTube. For your eyes only: never offered as a picture or sent to a model ([Boards](styles.md#boards)).

**Style in use**: the learned style a video is made with and the sections of it that are switched on. A channel may hold a **default style**; a video follows it, holds its own, or has none ([Putting a style to use](styles.md#in-use)).

**Render line**: the part of a learned style a drawing model reads: one paragraph in English on medium, line, light, texture and palette ([The render line](styles.md#render-line)).

**Learned look**: the look of a video whose style in use has Visual on: Bardo adds the render line to every image, and an image is in the look when its prompt holds that exact line, so another line is another look ([The learned look](styles.md#learned-look)).

**Pending text**: text Bardo wrote for a field of a learned style from its reference videos, or that arrived in an item file, waiting below the field for you to accept or discard it. It reaches no prompt ([Pending text](styles.md#pending)).

**Names kept out**: a learned style's list of the names its reference videos met. Text that holds one is refused, except in a section where you allowed it ([Names stay out](styles.md#names)).

**Scene**: a stretch of the narration with one image, and optionally a clip.

**Custom scene**: a scene drawn by a moving page a text model writes for it
alone, filmed by a browser on your computer and checked on its frames
([Custom scenes](scenes.md#custom)).

**3D scene**: a scene Blender draws on your computer, from a relief map, a 3D model or a program a text model writes ([3D scenes](scenes.md#3d)).

**Written scene**: a 3D scene built by a small program a text model writes for it alone, checked on three frames ([Written 3D scenes](scenes.md#3d-written)).

**Relief map**: a map of a real place drawn with its height, from ground heights fetched once ([Relief maps](scenes.md#3d-map)).

**Ground**: the heights of a relief map's area, kept with the video so the map draws with no internet.

**Quick version**: a 3D scene's clip drawn at half the size, to judge its movement before the full one.

**Clip**: a short video a video model makes from a scene's image. Optional.

**Slowed clip**: a clip made a little shorter than its scene and played slower to end with it, so fewer seconds are paid for. Only with video models of fixed lengths; the channel sets how far a clip may stretch, or turns it off ([Slowed clips](clips.md#stretch)).

**Motion prompt**: how a scene's image moves in its clip: subject, action, camera.

**Text model**: the model that writes Bardo's text: ideas, scripts, scene plans, prompts and post texts. It is Claude until you pick another under [Who does the work](ai-providers.md#text), and a channel or a video can have its own. The texts on screen name who writes. Who researches on the web is a choice of its own, the **research model**.

**Video model**: the model that makes clips, such as Kling (through Higgsfield, the Higgsfield plan or straight from Kling) or Gemini Omni Flash through Gemini. Set per channel, changeable per scene.

**Generation**: the record of how something was made: provider, model, prompt and template version. Editing the result leaves it as it was.

**Music prompt**: a prompt the text model writes for the video's music. ElevenLabs Music composes a track from it in Bardo, or you use it in your own tool and import the track.

**Generated track**: a music track ElevenLabs Music composed for the project. It waits for review until you use or discard it.

<a id="editing"></a>
## Editing

**Timeline**: the video track and the audio tracks (narration, music, sound effects), with cuts, levels, fades and captions.

**Cut**: your edits to the timeline: split, trim, move, reorder and delete. Saved as you go, and undoable while the editor is open.

**Cut suggestion**: a place where the decision engine thinks the picture could cut, with a score and its reasons. Nothing changes until you accept one.

**Transition**: how the picture goes from one clip to the next around a cut: a crossfade, a pass through black or white, a wipe, a slide or a zoom. Centered on the cut, so the cut and the narration stay where they are.

**AI bridge**: a short clip a video model makes over a cut, from the last frame before it to the first frame after it, so a jump between two places reads as one move. It covers half its length on each side of the cut and never adds time ([AI bridge over a cut](editor.md#bridge)).

**Motion (Ken Burns)**: a slow zoom or pan over a still picture while it shows, so a video of stills does not play as a slideshow. Set per still, with a strength; a channel's new cuts vary it from scene to scene.

**Depth (on motion)**: moving what is near in a still a little more than what is far, so it looks less flat. Read from the picture on this computer. Set per still and per channel.

**In sync**: a performed clip that plays where the cut plays the narration it performs, frame for frame. Trimming, moving or removing a clip before it puts it early or late; **Put back in sync** brings it back.

**Cover (B-roll)**: a scene picture shown over part of a performed clip, from the playhead, while the rest of the take plays on in sync.

**Mix**: how loud each audio track plays, with mute and solo.

**Ducking**: lowering the music while the narrator speaks, or while an excerpt plays its own sound, by an amount you choose.

**Caption**: one line of on-screen text from the narration, timed to its words, with a style per channel or project.

**Spoken word highlight**: the word of a caption being said, lit up in a color while the rest of the line shows in white.

**Framing**: the frame's shape (16:9 or 9:16) and how each clip fills it.

**Excerpt**: a stretch of someone else's work on the cut because your narration comments on it, with the sentences that do and what it is for ([Excerpts for commentary](editor.md#excerpts)).

**Footage map**: a video file you imported or declared, read as text: a list of moments with their times, pictures and words, from which you pick a stretch for the cut ([Footage map](editor.md#footage-map)).

**Light copy**: a smaller copy of a clip that the preview plays, so editing stays smooth. The render always uses the originals.

**Render preset**: a network's output format: shape, resolution, codec, bitrate, longest length and loudness.

**Render**: making the final video file for each network.

**Render review**: what you check before a render: the cut, the mix, the captions and each target network.

**Quality gate**: a problem the render review flags, like a video too long for a network (which blocks that network) or captions turned off (a warning).

<a id="publishing"></a>
## Publishing

**Network**: a social platform: YouTube, TikTok, Instagram Reels, X or Kick.

**Network account**: a channel's profile on one network, with its post defaults and render settings.

**App credentials**: the id and secret of the app you register with a network so Bardo can post for you. Bardo ships none of its own.

**Network connection**: a network account signed in through that network, so Bardo can upload and read its numbers. Sign-ins are kept in Windows Credential Manager.

**Video metadata**: a network's post text for a video: title, description and tags, kept within the network's limits.

**Thumbnail**: the 1280 × 720 picture YouTube shows before a long video plays: a background with big text, saved in Bardo and sent with the upload.

**Chapters**: named parts of a long video's YouTube progress bar, from timestamps in the description. Those Bardo writes start at a sentence of the narration.

**Export**: a folder per network with the rendered file and a text file to copy from, for posting by hand.

**Upload review**: what you confirm before an upload: the file, the post text, the account, the visibility and the AI disclosure.

**Publication**: a video sent or scheduled to one network account, uploaded by Bardo or posted by you and linked by its address.

**Synthetic-content disclosure**: the label networks ask for on videos with a realistic AI voice or person. Bardo turns it on when the narration used a narrator marked as a realistic voice, or the cut uses a performed clip of a realistic look.

**Due time**: when Bardo itself publishes a scheduled Instagram post. Bardo has to be open then, or the background agent running.

**Background agent**: an optional part of Bardo that Windows starts when you sign in, to send posts at their due time while Bardo is closed. Turned on and off in Settings › Publishing.

**Missed post**: a scheduled post whose time passed while neither Bardo nor the background agent was running. Bardo lists it when it opens, and you choose what to do.

<a id="numbers"></a>
## Numbers, jobs and money

**Metrics snapshot**: a post's numbers at one moment. Bardo keeps a history of them.

**Owner metrics**: what only the channel's owner sees on YouTube, like watch time and revenue, read through the connected account. They arrive two or three days late.

**Post insights**: the owner's numbers for an Instagram or TikTok post, read through the connected account.

**Retention drop**: a stretch of a YouTube video's retention curve where viewers leave at least twice as fast as on average in that video. Bardo marks the five largest over the cut.

**Metrics sync**: the job that reads your posts' numbers, when you ask and when Bardo opens.

**Job**: long work (a narration, images, a render, an upload) that runs in the background with progress, cancel and resume.

**Provider**: a paid AI or data service Bardo calls with your own key.

**Provider key**: your API key for one provider, kept in Windows Credential Manager.

**Budget**: a monthly spending limit per provider. Once reached, new jobs for that provider ask before starting.

**Lost answer**: a paid request that was sent and never answered. The provider may have charged for it, so Bardo does not send it again by itself and counts an estimate in Costs. See [A paid request got no answer](troubleshooting.md#answer-lost).

**Decision engine**: the AI that ranks and scores (ideas, cuts, titles) with typed answers and a confidence. It never writes content. You pick it in [Settings › Who does the work](ai-providers.md#decision-engine).

<a id="interface"></a>
## The app

**Interface style**: where each screen places its parts and the shape they take. Bancada is the first (it took the place of the Workspace and Studio layouts), Palco the second and Caderno the third. It also gives the font, the text sizes and the corners. It never changes what a screen does, and never a color ([Settings](settings.md#interface-style)). Not a [visual style](channels.md#style), which is the look of a video's pictures.

**Interface theme**: Bardo's colors. Ten are included, from light and dark to high contrast and terminal looks; the terminal and high contrast ones also keep corners and a font of their own, which the others take from the interface style.

**Guided tour**: a walk through Bardo on your own data: the window dims and one part at a time is lit, with a card that explains it. A tour never changes anything.

**Guide**: the place in the navigation for the tours, the user guide and the keyboard shortcuts.

**User guide**: this guide. The app shows it, and the same pages are in Bardo's documentation.

**Guide page**: one page of the user guide, in English and in Portuguese.
