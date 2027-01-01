---
id: channels
title: Channels
group: publishing
place: channels
tour: channels
---

# Channels

A channel is one niche for one market: a subject, a language, a country and a narrator. Everything else hangs off a channel: its research, its video ideas, its projects and its [network accounts](network-accounts.md). Channels live on [Channels](bardo:go/channels). [Show me the screen](bardo:tour/channels).

<a id="list"></a>
## Your channels

The list shows each channel with its niche and country. The screen opens on the channel you used last, the one whose video you opened or made last, or on the first of the list while there is no video. Pick another to edit it beside the list; **New channel** empties the form for a new one.

A new channel asks first for its name, then for its niche, language, country and narrator. The name is all it needs. Look and themes, videos, production, editing and graphics are closed under them, each with the values it starts with under its name, in three lines at most: click a name, or the values under it, to open the group and change them, now or later.

**Create channel** (or **Save changes**), at the foot of the form, comes on when there is something to save. While it is off, the line beside it says why (in a narrow window, the button's tooltip): nothing changed, or the channel has no name yet. A channel belongs to one [project](your-projects.md); **Move to another project…**, in the **⋯** menu beside the form's title, gives it to another ([Its project](#project)).

<a id="niche"></a>
## Niche and themes

- **Niche**: what the channel is about, in a few words (for example *space history*), up to 100 characters. [Research](niche-research.md) scores it, and [video ideas](themes-ranking.md) are written for it.
- **Themes**: the subjects the channel keeps coming back to, one per line. Ideas and scripts lean on them, so a channel about space history can stay with missions, astronauts and discoveries.

<a id="look"></a>
## Aesthetic notes

How the channel's videos should look and feel: the palette, the mood, the period, what to avoid. Ideas and scripts take these notes along, and so do the scene prompts written from the script, so every video keeps the channel's look. With no [visual style](#style) chosen, the notes also say how the pictures are drawn.

<a id="style"></a>
## Visual style

How the channel's pictures are drawn. Pick one of 26 styles: Photorealistic, Cinematic film, Documentary photo, Vintage film, Film noir, 3D animation, 2D cartoon, Anime, Manga, Comic book, Storybook illustration, Watercolor, Oil painting, Pencil sketch, Ink drawing, Flat vector, Paper cut-out, Clay stop motion, Pixel art, Low poly, Isometric, Neon cyberpunk, Synthwave, Dark fantasy, Woodblock print and Chalkboard. The menu filters as you type.

Bardo adds the style's own wording to every scene image, every cast portrait and the thumbnail's background, and tells the text model which style it is, so the scene prompts describe what is seen and leave the drawing to the style. Every image is asked for the same look in the same words, without any prompt having to repeat it. With a style chosen, keep the aesthetic notes to what the style does not decide: the mood, the period, what to avoid.

**From the channel's notes** adds nothing: the look comes from the aesthetic notes as the text model reads them and repeats them in each prompt, as every channel worked before styles. Channels made before styles keep it until you pick one.

Each project follows its channel's style unless it picks its own ([Projects](projects.md#style)). Changing the style draws nothing and changes nothing already drawn; the [Scenes](scenes.md#style) stage says how many scenes are in another style and offers to draw them again. That holds for every video that follows the channel, finished ones included: a video you want to keep as it is needs nothing, and one still being drawn continues in the new style unless you pick the earlier one on the project.

<a id="market"></a>
## Language and country

- **Content language**: the language the channel's scripts, narration and post texts are written in.
- **Target country**: the audience the channel aims at. [Research](niche-research.md#market) reads trends and competition for that country.

Each network account of the channel can still post in another language; see [metadata defaults](network-accounts.md#metadata).

<a id="persona"></a>
## Default narrator

The [narrator](personas.md) of the channel's videos: its voice, tone and script style. A new project starts with it, and a project can pick another narrator. The same one can narrate several channels; **No default narrator** leaves the choice to each project.

<a id="format"></a>
## Video format

- **Short (9:16, under a minute)**: a vertical video of 45 to 60 seconds, which every network takes. New channels start here.
- **Long (16:9, 8 to 10 min)**: a wide video of 8 to 10 minutes, for YouTube. The other networks keep their presets (vertical, except Kick's 16:9), and a cut longer than one of them takes is [blocked](render.md#gates) for that network alone, so a long video is really a YouTube video.

The format decides how long the text model writes the script, the shape the scene images and clips are made in, the shape of a new cut in the editor and which [render preset](render.md#targets) YouTube uses. It also sets the length of the videos [Research](niche-research.md#format) measures. Each project follows its channel's format unless it picks the other ([Projects](projects.md#format)). Changing it applies to what is made next; scripts, images and cuts already made keep their shape.

<a id="production"></a>
## Production mode

How the channel's videos are made: which scenes become AI clips and with which model, from stills with motion only (**Economy**) to every scene animated at 1080p (**All animated, premium**). New channels start with **Animated hook**, the first 10 seconds animated by Kling 3.0 at 1080p; channels made before modes keep **All animated, channel's model**, so nothing changes for them until you pick another. Each project follows its channel's mode unless it picks its own, and shows what the whole video costs in each mode before anything is generated ([Projects](projects.md#mode)).

<a id="defaults"></a>
## Video model, captions, transitions and motion

- **Text model**: the model that writes the channel's videos: scripts, scene plans, prompts, titles and descriptions. Keeping the default follows [who writes in Settings](ai-providers.md#text); only a model whose key is saved, or whose plan is signed in, can be picked, and the menu shows what a script costs with each. Ideas, research and ad angles stay with the one in Settings.
- **AI checks**: the model that checks the channel's scripts, ads and found media ([AI checks](ai-providers.md#checks)). Keeping the default follows Settings; **Same as the writer** has the text model above check its own work, whatever Settings says. The menu shows what checking a script costs with each.
- **Checks that run by themselves**: which [AI checks of your work](ai-reviews.md#by-itself) start when the work they read ends, on every video of the channel. All off until you tick them.
- **Video model**: the model that animates the channel's scene images into short clips, through Higgsfield, Kling or Google, in the [production mode](#production) **All animated, channel's model**; the other modes pick their own model. Keeping the default follows the first provider, in the order Higgsfield, Kling, Google, whose key is saved, and that provider's default model when it changes: with only a Kling or a Gemini key, clips go to Kling or to Gemini Omni Flash, never to a provider you have no key for. A channel saved with a model its provider has since retired shows the model that took its place. Any scene can pick another model at the [Clips](clips.md#model) stage.
- **Picture model**: the model that draws the channel's pictures: scene images, the cast's portraits, world pictures in its look, product backdrops and the thumbnail's background. Keeping the default follows the [picture model in Settings](ai-providers.md#pictures); only a model whose provider's key is saved can be picked.
- A video can pick a text, picture or video model of its own in its [settings](projects.md#models); until it does, it follows these.
- **Scene clips**: **Final clips straight away** (the default) makes each scene's clip at its model's resolution; **A 480p draft first** makes a cheap draft you approve before paying for its final ([Drafts first](#clip-drafts)).
- **Clip length** and **Stretch a clip by up to**: whether a clip a little shorter than its scene is bought and played slowed, and how far ([Clip length](#clip-length)).
- **Dossier research depth**: how far the [dossiers](dossier.md#research) of the channel's videos are researched: **As in Settings** follows [Settings › Dossier](dossier-settings.md#research-depth); **Quick**, **Full** or **Exhaustive** override it. A run can still pick another depth.
- **Take model**: the model that makes the narrator perform each take of a capture, through Higgsfield, BytePlus ModelArk or Kling: Kling 3.0 Motion Control on Higgsfield unless you pick another. Any take can pick another ([Performed clip](capture.md#performed)).
- **Caption style**: how captions look in the channel's new projects. Each project can pick another style in the [editor](editor.md#captions).
- **Spoken word**: the color the word being said lights up in, in the channel's new projects. **Yellow** is the default for a new channel; **Off** is where channels made before this existed start, so their cuts and renders stay as they were. Each project can pick another color in the [editor](editor.md#captions).
- **Default transition** and its **Length**: what the editor puts on a cut when you press **T** or pick a transition for a clip, a crossfade of 0.5 s unless you change it. Every cut can use another one ([Transitions](editor.md#transitions)).
- **Motion on stills** and its **Strength**: how a new cut moves the view over each still, the Ken Burns effect. **Varied** (the default for a new channel, at **Medium**) gives each scene a different zoom or pan from the one before; **None** keeps stills still, and is where channels made before motions existed start, so their cuts and renders stay as they were; or pick one motion for every scene. Cuts already made keep their motions, and every still can use another one ([Motion on stills](editor.md#motion)).
- **Depth**: whether a new cut moves its stills [with depth](editor.md#motion-depth), what is near moving a little more than what is far. On for a new channel, and only on the pictures whose style holds it; off for channels made before depth existed, so their cuts and renders stay as they were. Rendering a still with depth takes about 2 to 3 times as long.
- **Thumbnail look**: how the text of the channel's new YouTube thumbnails looks, Bold unless you change it. Each video can pick another ([Thumbnail](uploading.md#thumbnail)).

<a id="model-picker"></a>
## Picking a model

Both models are picked one step at a time, each its own short menu: **Provider** (Higgsfield, Higgsfield plan, Kling, Gemini, BytePlus ModelArk), **Model** (Kling, Seedance, Wan, Happy Wan, Hailuo, Gemini Omni…), **Version** (4.0, 3.0, 2.6, 2.5 Turbo…) and, where the version comes in more than one, **Variant** (Standard or Pro, 720p or 1080p, Motion Control…). A step with a single choice shows it greyed out. Changing a step keeps the steps after it where the new choice offers them: switching Kling 3.0 from Higgsfield to Kling keeps Kling 3.0. The first entry of **Provider** follows the default, and the button then shows the default's provider with **(default)**. The same picker chooses a scene's model on [Clips](clips.md#model) and a take's on [Capture](capture.md#performed).

<a id="clip-length"></a>
## Clip length

Some video models only make clips of a few fixed lengths, such as 5 or 10 seconds on Kling 2.6. A scene narrated for 6 seconds would take the 10-second clip, and 4 of the seconds you pay for would never be seen.

- **Clip length**: **Shorter clip, slowed to fit** (the default): when a scene is a little longer than one of the model's lengths, Bardo asks for that length and plays it slower, so it ends with the scene. **Always cover the scene** asks for the first length that covers the scene and cuts what is left over.
- **Stretch a clip by up to**: how much longer than it was made a clip may play, from 5% to 100% in steps of 5, and 40% unless you change it. At 40%, a 5-second clip covers a scene of up to 7 seconds, and a longer scene takes the next length. A lower limit keeps the motion closer to what the model made and pays for more seconds; a higher one slows more and pays for fewer. It shows only while clips are slowed to fit.

Models that take any length in a range are not affected: their clips are made as long as the scene. Both choices apply to the clips made next; a clip already made keeps playing the way it was made ([Slowed clips](clips.md#stretch)).

<a id="clip-drafts"></a>
## Drafts first

**Scene clips** chooses how the channel's scene clips are paid for. With **A 480p draft first**, a scene whose video model has a draft tier (Seedance 2.0 and 2.5 on the Higgsfield plan, 2.5 on BytePlus ModelArk) gets a cheap 480p draft first, about a quarter of the 1080p price, and its final only once you approved the draft. The final keeps that draft: Seedance 2.5 finishes it, Seedance 2.0's is upscaled; a new generation happens only when you ask for **Full resolution instead**. Models without a draft tier make their clips as before, and clips already made stay as they are ([Drafts and finals](clips.md#drafts)).

<a id="default-style"></a>
## Default style

A channel being edited shows **Default style** under the form: the [learned style](styles.md#in-use) its videos start with. Pick one of the project's own styles or a global one, or **No default style**; it is optional, and it is not the [visual style](#style) above, which says how pictures are drawn.

**Sections in use** lists Visual, Script, Pacing, Music and Narration, each with the style's text and where it goes. Tick the ones that should act; a section with no text cannot be ticked, nor Visual without a render line. With Visual on, the videos that follow the default are drawn in the style's [learned look](styles.md#learned-look) instead of the channel's visual style. A style just picked starts with every section that has text on.

Before you save, Bardo lists the channel's videos in progress that follow the default: they take the change from their next step on. Posted and archived videos are not listed, and nothing already made changes. **Save** here saves the default style alone, apart from the form's own Save.

With a style in use, its [suggested settings](styles.md#apply) show under the sections, each as the channel has it now and as suggested. **Apply to this channel** saves them to the channel, and the form's format, captions, transition, motion and [graphics](#graphics) show what was saved; its other fields stay as you left them. Nothing is applied until you click it.

Every video can still pick another style, other sections or none ([Style for this video](projects.md#learned-style)). A channel being created gets a default style once it exists.

<a id="finish"></a>
## Finish

**Finish** is how the pictures of the channel's new cuts are graded, drawn and found alike: **None** (the default, each picture as it is), **Neutral**, **Documentary**, **Aged**, **Cinematic** or **Vivid** ([Finish](editor.md#finish) shows each on a test card). A cut already made keeps its own, and each video can pick another in the editor. A settings file carries it with the channel.

<a id="graphics"></a>
## Graphics

**Graphics** ([show me](bardo:show/channels#channel-graphics)) is how Bardo draws the [composed scenes](scenes.md#composed) of the channel's videos: figures, comparisons, lists, timelines and quotes. It costs nothing to change. A sample scene, in the channel's language and format, is drawn again on your computer as you change each field.

- **Start from** fills every field with one of eight ready mixes, from **Night: science, history** to **Slate: business, teaching**. Change anything after that and it reads **Your own mix**. A new channel starts with the first mix no other channel of yours uses.
- **Background**, **Text**, **Accent** and **Secondary text** are colours written as `#` and six digits, like `#f2b134`. With **Background, bottom** filled, the background fades into it towards the bottom; empty, it is a single colour.
- Under a colour that reads poorly on the background, Bardo says so: text under a contrast of 4.5 to 1, the accent or the secondary text under 3 to 1. It is a warning: you can save it anyway.
- **Type** is a pair of fonts, one for titles and big numbers and one for the rest: **Poster**, **Clean**, **Editorial** or **Technical**. **Corners** and **Line weight** shape the bars, boxes and lines.
- **Propose composed scenes** lets the scene planner suggest composed scenes where the narration states a number, a date, a list or a quotation, or where a character who appears can speak to the viewer ([how](scenes.md#composed-proposed)). It is on for new channels and off for the ones you already had, and the scene plan costs a little more with it.
- **Propose custom scenes** lets it ask for [custom scenes](scenes.md#custom) too, where the narration explains something that has to be seen moving. It is off on every channel until you turn it on, because writing one is paid: the line under it says the most one costs with the channel's models. Planning writes none; each waits for you on Scenes.
- **Propose relief maps** lets it propose [relief maps](scenes.md#3d-map) where the narration says where something is. It is off on every channel until you turn it on, and shows once a Blender [passed its test](3d-scene-settings.md#test) on this computer. Planning fetches and draws nothing; each map waits for you on Scenes.

The channel's videos follow its graphics. Before you save a change, the form says how many scenes are composed again; saving composes them in the background, for free.

<a id="graphics-kept"></a>
## Published videos keep their graphics

A video with composed scenes keeps the graphics it had when it is exported, uploaded or linked to its post. A later change on the channel does not touch it, so it renders again as it went out. Its [settings](projects.md#graphics) say **Graphics kept from when this video went out**, and **Follow the channel's again** drops that copy after saying how many scenes are composed again.

<a id="project"></a>
## Its project

A channel being edited shows, under the form's title, the [project](your-projects.md) it belongs to. **Move to another project…**, in the **⋯** menu beside the title, picks the project it goes to, and the channel takes its ideas, videos, network accounts and media along; the channel then leaves this project's screens. Bardo says what stops the move while a post waits for its time, a job for the channel is queued or running, one of its videos has a localized version in another channel of the project, or the channel or one of its videos uses a learned style that belongs to this project: see [Moving a channel](your-projects.md#move).

<a id="accounts"></a>
## Next: network accounts

A channel posts through its accounts, one per network. Add them on [Accounts](bardo:go/accounts): each has the handle it posts as, the metadata every post starts from and the render preset its files use. See [Network accounts](network-accounts.md).
