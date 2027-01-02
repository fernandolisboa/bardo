---
id: editor
title: The editor
group: editing
place: videos/edit
tour: editor
---

# The editor

The editor is where the scenes and the narration become a cut: you trim it, mix its sound, caption it and frame it, then send it to the render. It opens over the whole window from the [Edit](bardo:go/videos/edit) stage of a project, once the scenes are planned and narrated, and **Videos** at its top left takes you back. The cut saves itself after every edit. [Show me the editor](bardo:tour/editor), or [part 2 of the tour](bardo:tour/editor-more) for the mix, captions, framing, motion on stills, performed clips, AI bridges and cut suggestions.

F1 opens this guide over the editor, and **Back to the editor** returns to it as you left it. Esc closes a tour; the **Editor tour** button in the top bar (Shift+F1) takes it back to the step it closed on.

<a id="preview"></a>
## Preview and playback

The preview in the middle plays the cut from light copies of your images, clips and narration (**Light copy**), so it starts at once while the render uses the full files. Bardo builds those copies in the background when the editor opens; you can edit meanwhile, and the preview plays once they are ready. **Space** plays and pauses, **←** and **→** step one frame, and **Home** and **End** jump to the start and the end.

A clip whose file is gone, or whose copy failed, shows in red with the reason above the timeline; **Make the copy again** builds it again.

<a id="timeline"></a>
## Timeline and tracks

The cut runs left to right on five tracks:

| Track | Holds |
| --- | --- |
| CC | Captions, following the narration's words |
| V1 | The video: one clip per scene, then any footage you add |
| A1 | The narration, with its waveform and words |
| A2 | Music |
| A3 | Sound effects |

Click the timeline to move the playhead, and click an item to select it: the playhead goes there and the inspector on the right shows its properties. **Esc** clears the selection. With the keyboard, **Ctrl+←** and **Ctrl+→** select the item before or after on the track, and **↑** and **↓** go to the track above or below; **Tab** reaches the buttons and the panels ([every key](shortcuts.md#editor)). Ctrl and the scroll wheel zoom, or use − and + at the end of the toolbar: the playhead stays where it is on the screen.

The five tracks share the height of the timeline, so they are all in view. For taller ones, drag the timeline's top edge up; double-click it to go back. With the ring on that edge, ↑ and ↓ do the same and Enter goes back. In a narrow window, the last tools of the toolbar are under **⋯**.

With nothing selected, the panel on the right is about the whole cut: how long it is, its excerpts and other checks when it has any, its [finish](#finish) and the style of its [captions](#captions).

The bin on the left lists the project's **Scenes** (click one to jump to its clip; one with no picture yet says **To compose** or **No clip**) and its **Media**: **Import files…** adds video and audio files from your computer, and each file's buttons put it on a track at the playhead. Music generated at the Script stage shows here once you use it ([Music from the prompt](script.md#generated-music); while the music track is empty, **Go to the music** on it takes you there), and so does each performed clip you use at the Capture stage ([Using a performed clip](capture.md#use)), whose **Put on the cut** places it in sync with its take ([Performed clips](#performed)). **Open the map**, under a video file, finds a stretch of it by reading ([Footage map](#footage-map)). Footage you comment on has **Pick an excerpt…** instead ([Excerpts for commentary](#excerpts)). A third tab, **Text and rhythm**, holds the [opening text on screen](#opening-text).

<a id="cuts"></a>
## Cutting

- **Split (S)** cuts the selected item at the playhead, or the clip under the playhead when nothing is selected.
- **Trim** an item by dragging either end, or press **[** or **]** to move its start or end to the playhead.
- **Reorder** a clip by dragging it between two others, or with **Alt+←** and **Alt+→**. On the audio tracks, the same keys move the selected piece one frame. Moving the clip of a [character of your World](scenes.md#composed-character) away from its narration leaves its mouth out of step: the inspector says **The mouth does not follow the voice here** until they line up again.
- **Delete** (or **Remove from the cut** in the inspector) takes the selection out.

The video track closes its gaps: trimming or removing a clip moves the clips after it. Audio pieces move freely and stop at their neighbours, and removing one leaves silence.

<a id="transitions"></a>
## Transitions

A cut goes straight from one clip to the next. A transition blends them instead, for a moment around the cut:

| Transition | What it does |
| --- | --- |
| Crossfade | The next clip fades in over the one before |
| Through black, Through white | Down to black (or up to white), then into the next clip |
| Wipe ← → | An edge moving across uncovers the next clip |
| Slide ← → ↑ ↓ | The next clip pushes the one before out of the frame |
| Zoom | The clip before zooms in and gives way to the next |

**Transition (T)** in the toolbar puts the channel's default transition (set on the [channel](channels.md#defaults)) on the cut nearest the playhead and selects the clip after it; a cut that already has a transition keeps it. With a clip selected, the inspector's **Transition in** picks how the picture comes into it: **Cut** or one of the transitions, its **Length** (0.1 to 2 s), and **Use on every cut** to put the same choice on all of them. A transition shows on V1 as a band across its cut; click it to select the clip it leads into.

A transition is centered on its cut: the clip before plays on for half of it and the clip after starts half of it early. The cut does not move, so the video stays as long as it was and in sync with the narration. Where a clip's file has no picture past its edge, its edge frame holds for that half. A transition never runs longer than the clips beside it: next to a short clip it plays shorter, and the inspector says for how long. The first clip opens the video and has no transition in. Splitting a clip leaves a plain cut between the halves, and a transition moves with its clip when you reorder.

The preview and the render draw transitions the same way. When two clips jump between places and a transition still reads as a jump, ask for an [AI bridge](#bridge) over the cut.

<a id="bridge"></a>
## AI bridge over a cut

When two clips show the same subject in two very different places, even a transition reads as a jump. An **AI bridge** asks a video model for a short clip that starts on the last frame before the cut and ends on the first frame after it, so the picture moves from one to the other.

Select the clip after the cut and click **Smooth with AI** in the inspector's **AI bridge**. Pick a **Model** (only models that can end a clip on a given frame show: Kling, and Higgsfield with its API key or its plan; a model offered by both says whose it is), a **Length** in whole seconds and, if you like, a **Note for the model**, such as "a slow pan across the room". The price shows before you ask, from the [rate table](costs.md); over a budget or the video's cap, Bardo asks first. **Make bridge** sends it once, as a job you follow in Jobs, and it is billed as a *bridge clip* only when the provider takes it.

A note you type and do not send is kept with its cut: another cut, another video or closing Bardo does not lose it. The clip's **AI bridge** says that it waits, and **Smooth with AI** opens with it in the field, so a bridge never starts from a note you do not see. **Cancel** drops it. When the cut is gone, a line over the timeline shows the note, one at a time, to **Copy** or **Discard**.

The bridge goes over the cut, half its length on each side, replacing that much of the clip before and of the clip after. It never adds time, so the narration, captions and music stay in sync. A length that would leave either clip without a frame of its own is not offered; when none fits, the panel says the clips around the cut are too short.

While it is made, and once it is, the bridge waits on V1 as a band over the cut, and nothing on the cut changes. **Preview on the cut** plays it in place from a second before; **Use** lays it over the cut in one edit that **Ctrl+Z** takes back, and it joins the **Media** tab as an AI bridge; **Discard** drops it. A bridge the provider failed says so: **Try again** asks anew, and the failed one costs nothing. A bridge still being made is cancelled from Jobs. If the clips around the cut change after you asked (a trim, a move, a new clip), the bridge no longer fits and can only be discarded; discarding one still being made cancels it. Where the [clip check](ai-reviews.md#clips) is on, a bridge is looked at as a clip is, for the price said beside its own, and its notes stand under it while it waits. A cut takes one bridge, and a bridge that would reach into a neighboring one is refused.

A bridge whose cut touches found media (a [found scene](scenes.md#found), found footage on the cut, or a clip made from it) starts or ends on that media's frame, so it is offered only when the media may go to a video model: its licence allows changes, and the media review read it with no warning of an identifiable person or a minor; a declared import that is not your own never goes. Otherwise the panel says why and offers no model, and a bridge already asked for is checked again before its frames are sent. **Use** credits the bridge as an adapted work of that media, and it counts as [someone else's material](#reuse).

<a id="reuse"></a>
## Someone else's material

When the cut shows found media, clips made from it, or [declared imports](dossier.md#declared-imports) that are not your own, Edit, the [render review](render.md), the [upload review](uploading.md) and the [export review](exporting.md) show the share of the cut's picture time they take: **Someone else's material: N% of the picture**. Above the threshold in [Settings › Checks](checks-settings.md#reuse-threshold) (40% unless you change it), the line turns into a warning, whose info mark (in the reviews, a notice) says that YouTube's reused content policy and its inauthentic content policy, and TikTok's rule on unoriginal content for the For You feed, weigh how much of a video is someone else's material. Your narration, your editing and the variety between your videos are what make it your own. The notice never blocks anything.

<a id="footage-map"></a>
## Footage map

Finding the 20 seconds that matter in 40 minutes of footage is quicker by reading than by scrubbing. Every video file in the **Media** tab that you imported, and every [declared import](dossier.md#declared-imports), has a **footage map**: the file as a list of **moments**, each with its time, a picture and what is said in it. A new moment starts at each change of shot and at each new passage of speech. Select **Open the map** under the file; the map takes the place of the preview and the inspector until you select **Close the map** or press **Esc**.

A narration taken from your own [recording](capture.md) shows that recording at the top of the tab as **Your recording**. **Bring into the media** makes it footage of the video, with a map like any other.

**What it costs.** Opening the map, playing the file and marking a stretch cost nothing and send nothing. Reading has two choices:

- **Read speech and shots** sends the file's sound to the provider under [Transcription](ai-providers.md#transcription) and finds the changes of shot on your computer. The button says the price, and over a budget Bardo asks first. The picture is never sent.
- **Only find the shots, free** runs on your computer and sends nothing. A file with no sound has only this one. You can read the speech later.

The reading is a job you can follow in [Jobs](jobs.md). It goes in parts, kept as each is done, so stopping it, closing Bardo or a failure never pays for a part twice. What is read is kept with the file: it is there when you open Bardo again, it serves the same file in another video or in [Highlights](highlights.md#reading), it travels in the video's package, and it goes when nothing uses the file any more. If you put another file in its place, the map notices when it opens and starts unread.

**Find and mark.** Type words in the search field to go through the places where they are said. Then mark a stretch in any of three ways:

- Select a moment's picture; **Shift**-select another to go as far as it.
- Drag over the words, to take just them. Selecting one word plays from it.
- Play the file and select **The stretch starts here** and **The stretch ends here** beside its time, or press **I** and **O**. This works with nothing read.

**Add to the cut** puts the stretch on the video track, with its start and its end already trimmed, at the join nearest to the playhead, and the next one you add goes after it. Its picture plays there without its sound, as any footage on the cut does. **Ctrl+Z** takes it off again. As with any clip you add, the clips after it play later and the length of the cut follows the video track, while the narration, the captions and the music stay where they were; in a highlight, each clip takes its voice and its captions with it, and only the music stays. A note over the timeline says so.

The map changes nothing in what may enter a video: it reads your own files and the imports you declared. Media [found](scenes.md#found) in a bank and clips made by a model have no map.

<a id="excerpts"></a>
## Excerpts for commentary

A video that criticizes a film or takes an advertisement apart has to show it. Footage you declared as [Commentary or criticism](dossier.md#basis) goes on the cut in **excerpts**: stretches that your narration comments on, each with the sentences that do and what it is for. Bardo never proposes one, never places one by itself and never says whether a use is allowed.

**Pick one.** Under the file, in **Media**, select **Pick an excerpt…** (the same button is under the file on the dossier's Media tab). Its [map](#footage-map) opens. Mark a stretch by moments, by words or with two points in the player; two points need nothing read, so nothing is sent or paid. The map says how long the stretch is and how much of the file, and whether that passes one of your limits. Then choose how it goes in, at the playhead:

- **Over the voice** covers the pictures for its length. The voice and everything after stay where they are.
- **In a pause** stops the voice for it, at the end of the sentence nearest to the playhead. Everything after moves later by its length; music that is already playing goes on.

One placed over the voice may cover another excerpt: Bardo says how many, and **Ctrl+Z** brings them back. The whole file never goes on the cut in one click.

**Its sound.** An excerpt in a pause plays its own sound, and one over the voice does not, so two people never speak at once unless you ask for it. Select one of its clips to turn **Play its sound** on or off and to set its **Level** beside the others. The sound belongs to the clip: what you split, trim, move or undo changes both. The music ducks under it, and the voice does not. A file with no sound says so. While one plays its sound, the video track's header (V1) shows the level of all of them, **M** there mutes them all, and a click on it opens their list, with the same **Level** and **Mute**. Turning a sound on or off asks for a new render. Excerpts get no captions.

**Say what it is for.** A form opens as you place it, and is in the inspector whenever one of its clips is selected. Tick the **sentences that comment on it**: those heard over it, and right before and after, come first, and Bardo ticks none. Then pick a **purpose** and, if you like, say it in your own words. You can leave both for later. They are not part of the cut, so changing them asks for no new render. In a new narration a tick stays with its words; when the words are gone, the form shows them and asks for another sentence.

**On the cut** it is a clip like the others: split it, trim it, move it. While no voice plays under one, trimming or deleting it moves everything after it on every track, so its pause stays as long as it is. **Take off the cut** takes off all its clips in one step: the picture beside them fills the time, or the pause closes. An excerpt outlives the cut: after a new narration or a new scene plan, it waits in the list as **Not on the cut**, and **Put back on the cut** puts it where the first of its sentences starts. **Remove** forgets it.

**The line above the timeline** says how many excerpts the cut shows, from how many works, their time, their share of the video and the **commentary**: the time your narration speaks over them or within 10 seconds of them. **Show them** lists each with its picture, times, share of its file, purpose, sentences and warnings. The [render](render.md), [upload](uploading.md) and [export](exporting.md) reviews say the same, naming the first four excerpts that have warnings.

**The warnings** say what is so: no sentence comments on one, its sentence changed, its purpose is not said, it is longer than 15 seconds, more than 10% of its file is shown, or commentary is shorter than the excerpts together. The numbers are Bardo's own rule of thumb, no network's and no law's, and are yours to change or turn off in [Settings › Checks](checks-settings.md#excerpts). They block nothing.

**What YouTube says** (read on December 25, 2026):

- On [fair use](https://support.google.com/youtube/answer/9783148): courts decide it case by case, and YouTube cannot. Crediting the owner, or writing that no infringement is intended, does not make a use fair by itself. Small portions are likelier to be fair than large ones, though not when they are the heart of the work.
- On [reused content](https://support.google.com/youtube/answer/1311392): this policy is separate from copyright and applies even with permission. It accepts clips used for a critical review, and wants viewers to see a meaningful difference from the original.

<a id="excerpts-record"></a>
## The record of the excerpts

Each network's [export](exporting.md) folder gets an `excerpts.txt`: every excerpt its file shows, with the times in the video and in the file, the work, the credit, your declaration, the purpose and the sentences. **Save the record…**, in the network's [Credits](uploading.md#credits), writes the same file for a video you upload. It is for you, and it is sent nowhere.

<a id="pacing"></a>
## Pacing check

Bardo looks for the stretches of the cut where the picture stays the same for too long. When there are any, a line above the timeline says how many and how long the longest is. **Show them** lists them in the inspector, which is where they are whenever nothing is selected: each gives when it starts and how long it lasts, and a click puts the playhead there. A long list starts with the first eight, and **Show all** brings the rest. The [render review](render.md#gates) lists them too, and a click there opens the editor on that stretch.

- **What changes the picture**: a cut to another picture, a clip while it plays, [motion on a still](#motion), a transition, and an element of a [composed scene](scenes.md#composed) coming in. A still split in two with nothing changed between the halves is one stretch, and a clip that ran out holds its last frame.
- **The limit**: 5 seconds in a Short and 10 in a long video, until you change it in [Settings › Checks](checks-settings.md#pacing). With a [learned style](styles.md) in use whose reference files were measured, the limit is the median shot of those files, between 2 and 30 seconds, unless you switched off the style's **Pacing** for the video.
- **What is left out**: a scene with no media, which has its own warning, and end cards, which stand still to be read.

A stretch goes away when you cut to another picture, give the still a motion, or trim it. A long stretch can also be what the scene needs: the check is Bardo's rule of thumb and never blocks anything. It runs on this computer and costs nothing.

<a id="snapping"></a>
## Snapping to words

With **Snap to words** on, cuts, trims and caption edges land between the narration's words when they come close, so a cut never clips a word; a thin line marks the word while you drag. Hold **Alt** while dragging to place freely, or turn the switch off.

<a id="retention"></a>
## Retention over the cut

Once the project's video is on YouTube, the channel's YouTube account is connected on [Accounts](bardo:go/accounts) and a [metrics sync](performance-metrics.md#sync) has read its audience retention (YouTube reports it 2 to 3 days after the video goes up), **Retention** on the timeline's toolbar draws the curve in a row under the ruler, at the cut's own times. The steepest drops, where viewers leave at least twice as fast as on average in that video, are shaded and numbered, the five largest at most. The list of drops takes the inspector's place: each gives its time, how many viewers leave there, the scene shown and the sentence spoken. Click a drop, on the row or in the list, to put the playhead on it. Turning **Retention** on hides the cut suggestions, and the other way round. Until the project has a curve, **Retention** stays greyed out; point at it to see why.

The curve lines up with the cut only while the cut plays as it did when the video was rendered for YouTube. The mix, captions, framing and motion on stills do not change that; a trim, a move or a new narration does. Then the row stays empty and the list says that the cut changed, giving each drop's time in the published video. Undo back to the rendered cut and the curve lines up again. Nothing about the drops is stored: they are worked out from the curve each time.

<a id="undo"></a>
## Undo and redo

Every edit, including transitions, the mix, captions, framing and motion, can be undone with **Ctrl+Z** and redone with **Ctrl+Y** (or **Ctrl+Shift+Z**), or with the arrows at the top. The history lasts while the editor is open. If the scenes or the narration change after you edited, the editor says so and the cut starts over from the rough cut.

<a id="mix"></a>
## The mix

Click an audio track's header to pick the track: the inspector shows its **Level** (−30 to +12 dB), **Mute** and **Solo**. **M** and **S** on the header do the same. A track that will not play, muted or left out by another track's solo, dims its name. The sound of your [excerpts](#excerpts) has its level and its **M** on the video track (V1), and a solo on another track silences it too; V1 then says **Excerpts silent**.

Select an audio piece to set its **Fades**: a fade in at its start and a fade out at its end, drawn as ramps over the piece.

<a id="ducking"></a>
## Ducking

**Duck music under narration** lowers the music while the narration speaks and brings it back in the pauses, following the words. It does the same under an [excerpt](#excerpts) that plays its own sound. Pick the music track (A2) to set **Duck by**, from 1 to 30 dB; the track's header shows the depth while ducking is on.

<a id="captions"></a>
## Captions

Captions are made from the narration's words and sit on the CC track. Select one to edit it in the inspector:

- **Text**: Enter applies it; the timing stays.
- **In** and **Out**: drag the caption, or either of its ends, on the track; its edges snap to the words.
- **Style**: pick one of the caption styles. The style applies to every caption in the project, so you can also pick it with nothing selected. In a 9:16 video every style sits about a quarter of the way up, over what TikTok, Reels and Shorts write at the bottom; in 16:9, all but the large capitals sit near the bottom.
- **Spoken word**: the color the word being said lights up in, while the rest of the line shows in white, as in most Shorts; **Off** shows each line in its style's own color. Only the color changes, so a line never moves or rewraps. Each word lights up when the narrator starts saying it. If you rewrite a caption with more or fewer words than were spoken, its time is shared out over the new words by their length; mending a word keeps the timing. It applies to every caption in the project.

A highlight with [captions in another language](highlight.md#languages) has a second field, the translation, and the choice of what shows. Mending what is said leaves the translation as it is until you have that sentence translated again. While the opening line shows in the other language, **Text and rhythm** has a field for it there too.

**Remove from the cut** takes a caption out.

**Show captions** turns them all on or off in the preview and the render; the [Render stage](render.md#review) says when they are off.

An ad's [end card](scenes.md#end-card) says the call to action itself: no caption shows while it is on screen, in the preview or the render. A new cut of an ad ends 1.5 seconds after the last word, the card on screen for at least 2.5 seconds, and its generated music is made long enough to run under it.

<a id="opening-text"></a>
## Opening text on screen

Many people watch a Short with the sound off, and decide in its first seconds. **Text and rhythm**, beside **Scenes** and **Media**, puts a line of text over the picture then:

- **Opening line on screen**: **Off**, **First 3 seconds** or **The whole time**.
- **What it says**: the line, in at most 90 characters. Leave the field to apply it. A longer one is shortened to the sentences that fit, or to its first words.

A new Short starts with it on for 3 seconds, saying the first line of its [idea](themes-ranking.md), shortened to what fits. It starts off in a long video, in one whose idea has no first line, in one whose first 3 seconds have a [composed](scenes.md#composed) or [custom](scenes.md#custom) scene, which has text of its own, and in every video you already had: turn it on, or write a line, and it shows. Turning it on, off or changing it is one step of [Undo](#undo), and costs nothing.

The line sits near the top, under what the networks write there and well above the captions, whichever their style. When it only repeats the first caption word for word, the tab says so: the same text would show twice at once. It also says when a scene under the line has text of its own. Your list of [covered words](highlights.md#touches) covers it too, and the tab shows how it reads on screen; the captions of a narrated video are never covered.

A [version in another language](script.md#versions) gets the line adapted with its script, in the same request, once its scenes are placed. A version made without that adaptation starts with it off. An ad has its own texts on screen and no opening line; a highlight has more in this tab ([Text and rhythm](highlights.md#touches)).

<a id="framing"></a>
## Framing: 16:9 or 9:16

The switch over the preview sets the cut's frame shape: 16:9 (landscape) or 9:16 (vertical). A new cut starts in the shape of the video's [format](projects.md#format): 9:16 for a Short, 16:9 for a long video. Changing it is an edit you can undo.

In 9:16, a clip whose picture is 16:9 is cropped from it. Select a clip and keep the playhead on it: the preview shows the whole picture, dimmed outside the 9:16 window. Drag the window to choose what stays in view, or use the inspector's **Framing**: **Fit** shows the whole picture with bars above and below, **Over a blur** puts a blur of the picture in place of the bars, **Fill** crops at the center, and moving the window makes it **Custom**. A 9:16 render for a network goes through each clip's crop window too; a 16:9 render shows each picture whole, a tall one with bars at the sides.

<a id="who-speaks"></a>
## Who speaks

A [highlight](highlight.md) starts with **Who speaks**: in each shot, the window holds the person who is speaking, and glides after them if they move. A shot here is a stretch with one window: a new one starts where the picture changes, or where another person takes over talking.

Select the clip and keep the playhead on it. The preview shows the whole picture, with a numbered outline on each face, and plays the vertical video when you press play. In the inspector, the arrows go from one shot to the next, and each shot takes:

- **Automatic**: whoever speaks. When nobody is seen speaking, the largest face.
- **Person 1**, **Person 2** and so on, from left to right. A click on a face in the preview does the same.
- **Centered**.
- A place of your own: drag the window, or use − and +.

A change is for that shot only and is undone like any edit. **Fit** and **Over a blur** are for the whole clip; [split it](#cuts) to use them in one part.

<a id="two-windows"></a>
## Two windows in a shot

**Layout of the shot** says how many windows it has:

- **One window** is the one described in [Who speaks](#who-speaks).
- **Two people** puts one person above the other.
- **Screen and camera** is for a stream or a lesson: the camera above, the screen below.

Under **Layout of the shot** you see what Bardo suggests when it is not what the shot has. With two windows, the preview shows the whole picture with both of them on it, and beside it the frame they make. Drag a window to move it. In the inspector:

- **Height of the top window** sets how the frame is split, and **Swap top and bottom** trades their places.
- **Top** and **Bottom** say what each one shows: a person, the camera, the screen, or the **Whole picture** over a blur of it. **Zoom** brings it closer or further, and the two positions under it move it with − and + instead of dragging.
- When Bardo did not find the camera, it starts around the smallest face. Drag it over the camera and set its size once: it stays there for the whole shot.

The captions go on the line between the two windows, off the faces, and the credit and the opening line go beside them. To have two windows wherever they fit, turn them on in [Text and rhythm](highlights.md#framing).

<a id="finish"></a>
## Finish

The finish grades every picture of the cut the same way, drawn, found, imported and performed alike, so pictures from different sources read as one video. It applies in the preview and in every render. The button with the palette over the preview shows the cut's finish by name; pressing it clears the selection, and the inspector lists the six to pick from with what the one in use does. Changing it is an edit you can undo. A new cut takes its [channel's finish](channels.md#finish); channels start with **None**, and cuts made before finishes keep **None**.

Every finish but **None** first **conforms** each clip: deinterlaced when its source is interlaced, given square pixels, then scaled and cropped to the frame by its [framing](#framing) at the cut's 30 frames a second. The grade comes after, on the framed picture.

| Finish | What it does | Filters (FFmpeg) |
|---|---|---|
| **None** | Plays each picture as it is, as cuts did before finishes. | none |
| **Neutral** | Conforms only: deinterlaced and square pixels. | none after the conform |
| **Documentary** | Lifts contrast lightly and adds fine grain. | `curves` (0.25→0.23, 0.75→0.77), `noise` 7 |
| **Aged** | Lowers saturation, adds grain and a light vignette, softens. | `hue` saturation 0.6, `gblur` 0.7 on a 1080-line frame (scaled to the frame), `noise` 10, `vignette` π/10 |
| **Cinematic** | Adds contrast and a warm and cool split: cool shadows, warm highlights. | `curves` (0.25→0.21, 0.75→0.79), `colorbalance` |
| **Vivid** | Adds saturation and contrast. | `curves` (0.25→0.22, 0.75→0.78), `hue` saturation 1.3 |

The test card shows each finish in a 16:9 and a 9:16 frame. **Neutral** looks like **None** on it, as the card is neither interlaced nor of non-square pixels.

**None** and **Neutral**

![None: the test card as it is](../images/finish-none.jpg)

**Documentary**

![Documentary](../images/finish-documentary.jpg)

**Aged**

![Aged](../images/finish-aged.jpg)

**Cinematic**

![Cinematic](../images/finish-cinematic.jpg)

**Vivid**

![Vivid](../images/finish-vivid.jpg)

To leave one clip out, select it and turn on **Keep as it is** in the inspector, shown while the finish grades or the clip is kept: that clip is conformed only, as under **Neutral**. Each piece of a split clip keeps the switch, and two pieces join again only when both have it the same way. The black after the last clip, an ad's end card and the credits card are never graded.

The preview plays from light copies, which are always deinterlaced; so under **None** an interlaced file shows its combing only in the render.

<a id="motion"></a>
## Motion on stills

A still picture does not have to sit still. Its **Motion** moves the view over it while it shows, the effect known as Ken Burns, so a video made mostly of stills does not play as a slideshow:

| Motion | What it does |
| --- | --- |
| Zoom in | From the whole picture in toward its middle |
| Zoom out | From the middle out to the whole picture |
| Pan ← → ↑ ↓ | Closer in, the view travels across the picture from one edge to the other |

Select a still and pick its motion in the inspector, or **None** to keep it still, and its **Strength**: **Subtle** (8% closer), **Medium** (15%) or **Strong** (25%). **Use on every still** puts the selected still's motion on all of them (with **None**, it takes motion off every still), and **Vary every still** gives them zooms and pans in turn at the selected still's strength, so no still moves the way the one before it did. A still without motion shows the channel's strength, the one a picked motion takes. A new cut starts with the channel's motions, varied unless you set otherwise on the [channel](channels.md#defaults).

The motion moves over the picture as it is framed: the 9:16 window in a vertical cut, the whole picture in a 16:9 one. Where the picture shows with bars (**Fit** in 9:16, or a tall picture in 16:9), the bars move with it. It lasts the clip's whole time on screen, transitions included, so the picture never stops while it shows. Splitting a still gives each piece the whole motion. Clips move on their own, so motion plays on stills only: a scene that gets a clip keeps its still's motion unplayed, and plays it again if the scene shows its still once more. A picture Bardo composed from a product image ([The scenes of an ad](scenes.md#ad)) is always shown whole and only zooms: no pan or framing is offered for it, and a pan put on every still plays on it as a zoom in of the same strength, so the product stays whole in the frame and clear of the captions. An ad's [end card](scenes.md#end-card) holds still, so its lines are read: it takes no motion.

The preview and the render draw the motion the same way, smoothly to a fraction of a pixel; a moving still takes a little longer to render than one that stays still.

<a id="motion-depth"></a>
## Motion with depth

With **With depth** on, what is near in the picture moves a little more than what is far, so the still looks less flat. The switch is under the motion's strength, for each still, and works with all six motions. **Use on every still** and **Vary every still** carry it to the others.

- **Styles that hold it.** Photos, paintings, 3D and most other [visual styles](channels.md#style) take depth well. Pixel art, flat illustration, 2D cartoon, chalkboard, pencil, ink, manga and comic pictures have thin lines or flat areas that depth may bend: a new cut leaves it off for them. You can still turn it on for one of them; the inspector says what to look for. The two buttons keep it on the still you selected and leave it off on the others of that kind, unless every still is of that kind.
- **Reading the depth.** This computer reads each still once, with a model that comes with Bardo: nothing is sent and nothing is charged. It takes about a second per still on most computers and shows in Jobs as **Depth of stills**. Until it is ready the preview moves the still without depth. A new picture for the scene is read again.
- **When it fails.** The inspector says why and offers **Try again**; when it is the model that is missing or did not run, and not the picture, Jobs says so too. A render tries once more by itself; if the depth still cannot be read, the still moves without it, and **Last render** says how many did.
- **What it costs.** Time: a still with depth takes about 2 to 3 times as long to render as one that only moves.

A picture Bardo composed from a product image takes no depth, which would bend the product.

<a id="performed"></a>
## Performed clips

A [performed clip](capture.md#use) plays your own delivery of a take, so it only works where the cut plays that take's narration. In the **Media** tab each one is tagged with its take ("Take 2"), and **Put on the cut** places it on V1 where the cut plays the start of its take, covering what lies there for the clip's length (or the take's, when the clip came back longer). When the cut has left that part of the narration out, Bardo says so and places nothing: put the narration back on A1 first.

**Performed clips in rough cuts**, at the top of the **Media** tab once the narration has performed clips, makes each rough cut play the latest performed clip of every take in sync, with the scene pictures between them. It is on unless you turn it off. A cut you have edited stays as it is; a rough cut you have not touched yet changes at once.

Select a performed clip and the inspector says whether it plays with its narration: **In sync with the narration**, how far early or late (in hundredths of a second, so a single frame shows), or that its narration is cut away (put the narration back on A1, or remove the clip). Trimming, moving or removing a clip before it shifts it. **Put back in sync** lengthens or shortens the clip before it to move it back, and the clip after it the other way, so the rest of the cut stays where it was. A clip before it is never stretched past the end of its file; when nothing can take the difference, trim or move the clips around it by hand. A clip that is off sync says so on V1 too.

**Cover with a scene picture** shows a scene over part of the performance (B-roll): pick the **Scene** (the one under the playhead at first) and the **Length** (0.5 to 10 s), then **Cover from the playhead**. The playhead must be over the selected clip, and the cover stops where the clip ends, and the rest of the take plays on in sync after it. Undo brings the take back whole.

In a 9:16 cut, a clip whose model keeps your framing starts with its crop window on your face, as it was found when the take was analyzed; a motion-control clip starts centered, like other footage. A performed clip of a narration the project no longer uses is plain footage: no take, no sync. A version in another language shows the scene pictures where this cut plays performed clips, since they speak this language.

<a id="suggestions"></a>
## Cut suggestions

**AI cut suggestions** shows where a cut would land well. **Suggest cuts** sends the points where a sentence ends, the narrator pauses or the scene changes to the decision engine (TypeSafe, with your own key), which scores each one; the button says what it costs. Nothing changes until you accept one.

Each suggestion is a pin on the ruler with its score. Click a pin to see why (**Sentence end**, a pause, **Scene change**, **Topic shift**), then **Accept (A)** to split there or **Reject (R)** to drop it; **N** moves to the next one. While suggestions show, the list replaces the inspector: **Accept all above** a score, **Show from** to hide weak ones, and **Undo** on any row you decided. **Suggest again** scores the points without a cut and replaces the list.

<a id="render"></a>
## Leaving to render

**Review & render** at the top right closes the editor and opens the project's [Render stage](render.md), where the cut is checked and rendered for each network. It shows once the cut has something in it.
