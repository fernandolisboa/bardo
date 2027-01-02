---
id: render
title: Review and render
group: editing
place: videos/render
tour: render
---

# Review and render

Rendering turns the cut into the files you publish or share: one per network you tick, in that network's preset. A file never needs an account; only [uploading](uploading.md) does. It takes a while and replaces each network's last file, so the [Render](bardo:go/videos/render) stage first shows what will come out and what stands in the way, and renders only after you confirm. [Show me the stage](bardo:tour/render).

What a render makes and what **This video's settings** change are sentences of the help menu, behind the **?** in the header, each with **More in the guide**. Why a network's last file reads **Out of date** shows in a line under that state.

<a id="review"></a>
## The review

Opening the stage checks the cut and this computer: it measures the mix and tries the video encoders, which takes a few seconds. The figures at the top of the stage describe the cut as it will come out:

| Figure | Says |
| --- | --- |
| Length | How long the cut runs |
| Cut frame | 16:9 or 9:16, as set [in the editor](editor.md#framing) |
| Mix loudness | The mix's integrated loudness, in LUFS |
| Captions | Whether the captions show; **None** when the cut has no words to show |

A figure in amber deserves a look: a silent mix, or captions turned off. **Check again** runs the checks once more, after you change something outside the cut.

<a id="targets"></a>
## Networks and presets

Every network is a target, listed with its handle, its preset, its state and its last file. A network the channel has an [account](bardo:go/accounts) for shows that account's handle. Every other network, and every network of a [loose video](projects.md#loose-videos), shows **File**: Bardo renders the file for you to download, send to someone or post yourself, and it is never uploaded from Bardo. Each network starts from its own preset, and YouTube's follows the project's [format](projects.md#format):

| Network | Frame | Size | Bitrate | Longest |
| --- | --- | --- | --- | --- |
| YouTube, Short | 9:16 | 1080×1920 | 12 Mbps | 3 min |
| YouTube, long video | 16:9 | 1920×1080 | 12 Mbps | 12 h |
| TikTok | 9:16 | 1080×1920 | 10 Mbps | 10 min |
| Instagram Reels | 9:16 | 1080×1920 | 10 Mbps | 15 min |
| X | 9:16 | 720×1280 | 6 Mbps | 2 min 20 s |
| Kick | 16:9 | 1920×1080 | 8 Mbps | 12 h |

All of them use H.264 and aim at −14 LUFS. An account's preset (frame, size, codec, bitrate, length limit and loudness) can change on [Accounts](bardo:go/accounts), for every video of the channel; [this video's settings](#settings) change it for one video.

Tick the networks to render. The accounts not rendered yet, or out of date, come ticked, and so does a file out of date or [gone](#last); the other files do not, so the render stays on the networks the channel is for. A video with no account at all, and nothing rendered yet, starts with one file ticked: the first network in the cut's own frame. The line over the list counts the ticks, **4 of 5 chosen**, and the inspector's heading says **Included** for a network that is ticked. Click a network, or go to it with ↑ and ↓ on the list, to see it in the inspector: its preset, the encoder this computer will use (on the graphics card when it can), its checks, this video's settings and its last file.

<a id="video"></a>
## Watching it first

The inspector plays the video for the network picked ([show me](bardo:show/videos/render#render-video)): press play, click the wave to go anywhere in it, or use the keyboard on the wave (Space plays, the arrows move 5 seconds). Its title says which of two things it is:

- **The video as it is now**: the edit as this network's file would hold it, in its shape, with its captions, credits and credits card. It plays from the light copies the editor uses, so nothing is rendered and nothing costs money. The picture is smaller and softer than the file's, and the render still sets the loudness.
- **The rendered file**: the file itself, once it is rendered and up to date.

**Open the edit** opens the editor at the same moment. When the light copies are missing, Bardo makes them first and says how many are ready; while a render is running they wait for it. If you cancel that job, **Get it ready** starts it again. A part whose file is missing reads **Media offline**, as in the editor.

<a id="settings"></a>
## This video's settings

The inspector's **This video's settings** change the picked network's frame, size, codec, bitrate, length limit and loudness for this video only: say a 16:9 file at 720p to send to a friend, or a longer limit for a file you will post by hand. Each one starts at **Default**, the account's value (or the network's, for a file); blank boxes keep it. **Save settings** keeps them, and the network's last file goes out of date until you render again. **Restore defaults** goes back to the account's or the network's preset. The account's own preset never changes here.

<a id="gates"></a>
## What blocks and what warns

Each check is marked **Blocks** or **Warning**.

- **Blocks** keeps that network out of the render until you fix it: a cut longer than the network takes, or no encoder on this computer for the preset's codec. Both can change in [this video's settings](#settings). The other networks still render.
- In an ad, a scene of the [product in use](scenes.md#product-check) whose product you have not checked keeps the whole video from rendering: the review lists those scenes, and **See scene** opens the first. Check each one there, or use the real image.
- In an ad, an [end card](scenes.md#end-card) not yet composed with its current design, brief offer and logo keeps the whole video from rendering. **Compose now**, beside the count, composes it: it is free.
- A composed scene (a title, a number, bars, a list, a timeline, a quotation or a character Bardo draws itself) whose clip is not made yet for what it shows keeps the video from rendering too. Bardo makes those clips by itself, for free, on the computer, whenever such a scene changes; if one was stopped or failed, **Compose now** makes it again, here or on Scenes ([Composed scenes](scenes.md#composed)). When one cannot be made because a picture of its [character](scenes.md#composed-character) is gone, the review names the scene.
- A [custom scene](scenes.md#custom) that is still to write or to film, or whose words changed, keeps the video from rendering in the same way. Each has a way on that is free: turn it back to what it was, film it, or keep the clip it has.
- A [3D scene](scenes.md#3d) with no clip, or whose clip is out of date, does too. Draw it, keep the clip it has, or turn the scene back to what it was: none of it needs Blender but the drawing. A [written one](scenes.md#3d-written) still to write waits the same way. One that plays a **quick version** is a warning, with **See scene**.
- What keeps the whole video waiting never changes your ticks: the line says it after the count, **4 of 5 chosen · waiting for 2 scenes**, and **Render (n)** comes back once nothing is left to wait for. **Compose now (2)** says how many of those scenes Bardo makes by itself; the others need you, and each has its own line.
- **Warning** lets it render as it is: captions off, no music under the narration (**Go to the music** opens its card on the Script stage; muting the empty music track in the [editor](editor.md) says the video wants none), clips with no media (they render black), a silent mix, a mix far from the network's loudness (the render changes it that much), peaks the render has to limit, a YouTube video over 15 minutes, which YouTube takes only from a [verified account](https://www.youtube.com/verify), values of composed and custom scenes that Bardo's own check flagged against the dossier (the review says how many), clips where a [character's mouth](scenes.md#composed-character) does not follow the voice because the clip or the narration was moved, or stretches where the picture does not change for too long: the [pacing check](editor.md#pacing) lists each one, and a click opens the editor there. When the cut's frame differs from the network's, a 9:16 file takes each clip through its crop window, and a 16:9 file shows each picture whole, a tall one with bars at the sides.

A network whose credits go on a card ([Credits](uploading.md#credits)) reads **Ends on a credits card (n s)** in the inspector: the file ends on it, and the card counts against the network's length limit.

A network's state sums it up: **Ready**, **n to check** (warnings), **Blocked**, or **Checking** while the checks run.

<a id="render"></a>
## Rendering

**Render (n)** asks once more: how many files, that each replaces the network's last one, and how many warnings stay. **Render now** queues one job for all of them. The job runs in the background with its progress on the stage and in Jobs, so you can keep working; **Cancel** stops it, and **Resume** renders the files left, keeping those already done. A render waits while an export is copying the files, and the line says so. With nothing chosen and a file rendered from the cut as it is, **Go to Publish** takes the button's place, until you tick a network again.

<a id="last"></a>
## The last file

Each network keeps its last rendered file. **Rendered** means it matches the cut and preset as they are; **Out of date** means the cut or the preset changed after it was made, a [credit on screen](dossier.md#credits-on-screen) was turned on or off, a file it shows was changed to or from [Commentary or criticism](dossier.md#basis), or the [credits card](uploading.md#credits) it ends on no longer shows the credits the cut needs, so the next render ticks it again; **File gone** means the file was moved or deleted since, so the next render ticks it again too, and the player shows the video as it is now in its place; **Not rendered** means there is none yet. The inspector shows its size, loudness (and whether it hit the target) and encoder, and **Show in folder** opens it. A file rendered while the video [ran ahead](run-ahead.md#unseen) has an eye beside **Rendered** and **Unseen** beside its network's name, with this section above the settings, until you mark it seen or render it again. The Publish stage exports these files, and uploads those with an account behind them.
