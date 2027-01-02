---
id: projects
title: Videos and stages
group: production
place: videos
tour: projects
---

# Videos and stages

A video project is one video on its way from an approved idea to a published post. [Videos](bardo:go/videos) starts on the list of the open project's videos; an open video shows who narrates it, its stages from the script to publishing, and what it has cost. Approving an idea on [Ideas](themes-ranking.md#review) starts a project, and approving an [ad angle](products.md#angle-review) on Products starts an ad project. [Show me the screen](bardo:tour/projects).

<a id="list"></a>
## The list of videos

Videos starts on the list ([show me](bardo:show/videos#listed-videos)): every video of the open project, across its channels, newest first. Each row has the video's [miniature](overview.md#miniatures), its title, channel and format (an ad and a concept say so with a mark), a line of its stages with a few words on the one that waits, and its next step. A click on a row opens the video where you left it; the button on the row, **Continue** or **Open**, goes straight to the stage of its next step, with what a paid step would cost beside it. In a window from 1600 px wide the rows are cards, as they always are in the Palco [style](settings.md#interface-style).

What is published stands apart, under **Published**: a smaller card for each video, with its picture, the day its first post went up and its views, once they are [synced](metrics-sync.md). A video with a post still on its way or waiting for its time stays with the others.

**New video** ([show me](bardo:show/videos#new-video)), at the top, opens Ideas, where a video starts: approve an idea, or type your own. With one channel picked over the list, it opens on that channel's ideas. When more than one channel has videos here, the choice over the list shows **All channels** or one of them.

The rows show at once, and each row's stages and miniature fill in as Bardo reads them, so a long list scrolls while they arrive. **Show archived**, in the **⋯** menu, lists the archived videos instead.

From an open video, the arrow before its name ([show me](bardo:show/videos#video-list)) brings the list back, and so does **Videos** in the navigation while the screen is on it. Coming from another screen, Videos shows what you left: the list, or the video that was open.

<a id="switch"></a>
## Picking a project

The project's name heads the screen, with a menu beside it that lists the channel's other projects; pick one to switch. An ad project is marked **Ad** in that menu, and the facts beside its name say **Ad for** and the product it advertises, right after the channel. An ad whose product was an *idea* when the project started is a concept: it is marked **Concept** in that menu and beside its name, and keeps that mark even if the product changes kind later ([A concept image for an idea](products.md#concept)). Under the channel's projects, the menu has a row for each other channel, **Videos of** and its name, which opens the newest video there. **Show folder**, in the **⋯** menu on the right, opens the video's folder in Explorer, where its narration, images, clips and renders are ([A project's folder](storage.md#project-folder)).

<a id="archive"></a>
## Archive or delete a video

In the **⋯** menu on the right, **Archive…** puts the open video away: it leaves the list and becomes read-only, so no job of it runs and nothing of it publishes, while its published posts go on syncing their metrics ([Metrics sync](metrics-sync.md)). **Show archived**, in the same menu, lists the channel's archived videos instead, each marked **Archived**; **Unarchive**, in the same menu, brings the open one back.

**Delete…**, also in the **⋯** menu, asks you to type the video's name. Its records leave Bardo and its folder goes to the Recycle Bin, unless the dialog says it will be deleted permanently: a folder on a removable or network drive, or larger than that drive's Recycle Bin holds, skips the bin. **Delete permanently** skips it on purpose. Its idea goes back to approved on [Ideas](themes-ranking.md#restart), and may start another video. Nothing is deleted on the networks, its first week leaves the channel's past performance, and [Costs](costs.md#deleted) keeps its name.

Neither is possible while something is pending, and the dialog lists what to clear first:

- a post waiting in Bardo for its time ([schedule](uploading.md)),
- a post waiting on its network to go public later,
- a job for the video, queued or running ([Jobs](jobs.md)).

<a id="settings"></a>
## The video's settings

Beside the project's name, the header's facts sum up what the video is and how it is made: its channel, who narrates it, [who appears](scenes.md#who-appears), its format, what the whole video will cost against its cap (with a warning mark and color when it goes over), then its mode, length and visual style. Point at a fact to see which setting it is. The facts that do not fit wait behind **+N**: point at it to read them. Each value is the video's own or, when it chose none, its channel's.

**Edit**, the pencil after the facts, opens the settings in a popup over the screen, and so does a click on any fact. **Video** says which channel the video is in, whose settings it follows where you choose none (a video stays in its channel), and has the [narrator](#narrator), the [format](#format), the [length](#length) and the [visual style](#style), then come its [models](#models) and [Style for this video](#learned-style); **Production and spend** has the [mode](#mode), the [cap](#mode) and what the whole video will cost. Each setting has its label above it; what explains the narrator, the format, the length or the visual style shows under the four of them while you are in that field, with **More in the guide**, and the mode keeps its ⓘ, since it sets what the video costs. The facts follow every change; **Close** or Esc closes the popup, and so does switching videos, going to another screen or starting a tour.

What the cap has to say that needs you (the default cap offered to an older video, a video over its cap) shows as a notice over the stage, whatever stage is open.

<a id="narrator"></a>
## The narrator

The narrator reads the video's narration, and its tone and script style shape the script the text model writes. A project uses its channel's default narrator until you pick another one in **Narrator**, for this video only. Change the channel's default on [Channels](bardo:go/channels); create and tune narrators on [Narrators](personas.md).

<a id="format"></a>
## Short or long

**Format**, in the video's settings, says whether this video is a Short (vertical, under a minute) or a long video (16:9, 8 to 10 minutes). **Channel's** follows the channel's [video format](channels.md#format); pick **Short** or **Long** to make this one video the other kind.

The format applies to what is made next: the next script's length and [how it is built](script.md#shape), the shape of the next scene images and clips, a new cut in the editor and YouTube's [render preset](render.md#targets). What was already made keeps its shape, so after switching, write the script again and draw the scenes again for a video that matches.

<a id="length"></a>
## How long it runs

**Length**, beside the format, says how long this video's script runs. **Format's** keeps the format's length: 45 to 60 seconds for a Short, 8 to 10 minutes for a long video. Pick **15 seconds**, **30 seconds**, **1 minute** or **3 minutes** for this video alone. Fifteen seconds is about 30 to 38 words, and every network takes it. Every length stays under 3:00, the longest YouTube Shorts and Instagram Reels take, so a 3-minute Short still posts as a Short (its script aims at about 2:40 to leave room); X takes only 2:20, so a 3-minute video is blocked for X; a long video of 3 minutes is a short 16:9 upload for YouTube.

The length sets only how long the next script runs, that it is [built as a Short](script.md#shape), and the [whole-video estimate](#mode) before a script exists; the format still sets the shape of the pictures, the cut and the [render preset](render.md#targets). A script already written keeps its length: write it again after switching. An [ad](brief.md)'s script aims 2 seconds under its length, so the video ends on time. The narration runs as long as the script reads, so check its length on the Narration stage before moving on.

<a id="style"></a>
## How it is drawn

**Visual style**, beside the length, says how this video's pictures are drawn, unless its learned style has [Visual](styles.md#learned-look) on: the summary then names the learned look. **Channel's** follows the channel's [visual style](channels.md#style); pick any of the 26 styles, or **From the channel's notes**, for this video alone. The menu filters as you type.

The style applies to what is drawn next: the next scene plan, scene images, cast portraits and thumbnail background. Nothing already drawn changes and nothing is paid for by switching. When the video has images in another style, the [Scenes](scenes.md#style) stage says how many and offers to draw them again. A [version](script.md#versions) in another language starts in the style of the video it was made from, whatever its channel's is, so the images it carries still belong together.

<a id="models"></a>
## Models

**AI models**, in the video's settings, says what this video is made with:

- **Text**: the model that writes its script, scene plan, prompts, titles and descriptions and answers its scene chat.
- **AI checks**: the model that checks its script, its ad's claims and its found media ([AI checks](ai-providers.md#checks)). **Same as the writer** is a choice of its own here.
- **Pictures**: the model that draws its scenes, cast and thumbnail background.
- **Clips**: the model that animates its scenes, a step at a time as on [Channels](channels.md#model-picker).
- **Motion guides**: the renderer that draws its [motion guides](motion-guide-settings.md#default).

Each one starts on **(default)**: the video follows its [channel](channels.md#defaults), and the channel follows [Settings](ai-providers.md). Pick another and it is this video's alone; the first entry of the menu goes back to following. Every choice shows its price: a script, a check of a script, a picture, a clip of 5 seconds. Only a model whose key is saved, or whose plan is signed in, can be picked. The models a video picked for itself join the facts beside its name.

A video's own clip model comes before the one its [mode](#mode) names, and the mode still says which scenes are animated; a scene that picked its own model on [Clips](clips.md#model) keeps it. What the whole video will cost, in every mode, is worked out with the models picked here.

A change applies to what the video makes from then on. What is already made stays, and so do the pictures and clips already in the queue; a text task reads the choice when it starts. Bardo never changes a model by itself: if the key of the model picked is gone, the task stops and says which one to save.

To make every video with its channel's models, set **AI models of each video** to **Always the channel's** in [Settings › Who does the work](ai-providers.md#per-video). [Highlights](highlights.md) made into videos follow their channel.

Under the models, **Checks that run by themselves** says which [AI checks of your work](ai-reviews.md#by-itself) follow what is made for this video: each follows the channel, or is on or off for this video alone.

<a id="learned-style"></a>
## Style for this video

**Style for this video**, in the settings, is the [learned style](styles.md#in-use) the video is made with. One line says what is in use; **Change** opens the choice:

- **Follow the channel** takes the channel's [default style](channels.md#default-style) as it is at each step. Every video starts this way.
- A learned style of your pick makes it the video's own, whatever the channel holds.
- **No style** uses none, whatever the channel holds.

**Sections in use** lists Visual, Script, Pacing, Music and Narration with the style's text and where each goes. **Visual** shows the render line and the framing notes: on, the video's pictures are drawn in the style's [learned look](styles.md#learned-look) instead of the visual style above, which stays saved for when it is off. Before you save a change of the look, a note says how many videos have images in it. Touch a switch on a video that follows its channel and the video gets its own style, starting from the channel's. **Save** keeps the choice; **Cancel** drops a choice not saved.

Under the sections, the style's [suggested settings](styles.md#apply) show as the video has them now and as suggested. **Apply to this video** sets the video's format and gives it captions, a spoken-word colour, a transition and motion of its own, which its next rough cut starts with; its channel and the channel's other videos do not change. A cut already built is not changed, and a note says so. While the video holds settings of its own, **Follow the channel's again** gives them back to the channel.

Changing it costs nothing and changes nothing already made: the next script, scene plan and music prompt follow it. A [loose video](#loose-videos) picks among the global styles or none, and keeps its choice when it moves into a project. A [version](script.md#versions) in another language starts with the style its source used as its own; its script is adapted from the source's, so Script and Narration do not act on it. An [ad](brief.md) takes no learned style yet.

<a id="graphics"></a>
## Graphics

**Graphics**, in the settings, is how the video's [composed scenes](scenes.md#composed) are drawn. A channel's video follows its [channel's graphics](channels.md#graphics), and says so. A [loose video](#loose-videos) holds its own, with the same fields and sample as a channel's: **Save graphics** keeps them and composes its scenes again, for free, after saying how many. **Propose custom scenes** is there too, off until you turn it on, with what a [custom scene](scenes.md#custom) costs at most, and so is **Propose relief maps** ([Relief maps](scenes.md#3d-map)). A video keeps its own when it moves into a project.

Once a video with composed scenes is exported, uploaded or linked to its post, it keeps the graphics it went out with: **Graphics kept from when this video went out**. **Follow the channel's again** (**Use the video's settings again** when the video holds its own) drops that copy; the line beside it says how many scenes are composed again.

<a id="mode"></a>
## How it is produced, and what it will cost

**Mode**, under **Production and spend**, says how this video is made: which scenes become AI clips and with which model. The other scenes stay still pictures, moved by the channel's [motion on stills](channels.md#defaults).

- **Economy**: stills with motion, no AI clips. The cheapest.
- **Animated hook**: stills with motion, and the scenes that start in the first 10 seconds animated by Kling 3.0 at 1080p, to hold the viewer. New channels start here. A video started before Kling 3.0 took over the hook [keeps Kling 2.6](#hook-before).
- **All animated**: every scene animated by Kling 2.6 at 720p.
- **All animated, premium**: every scene animated by Kling 3.0 at 1080p.
- **All animated, channel's model**: every scene animated by the channel's [video model](channels.md#defaults), as channels made before modes do.

A clip model picked for this video under [Models](#models) animates those scenes instead of the mode's.

**Channel's** follows the channel's [production mode](channels.md#production). Each choice in the menu shows what the whole video would cost in that mode, and the line under it shows the total for the mode picked, what was spent so far and, when the mode needs one you have not saved, the key that is missing. The estimate counts what is left to make (script, narration, scene plan, images and portraits, and the clips the mode makes) from the [rate table](bardo:go/costs), so it drops as the video gets made. Before a script exists it assumes the video's [length](#length), or a minute for a Short and eight for a long video; once a script exists, how long it reads. With the rate table as Bardo ships it, a whole Short costs about US$ 1.25 in Economy, US$ 2.60 with the hook animated, US$ 3.80 all animated and US$ 8 premium; a long video about US$ 6, US$ 7, US$ 23 and US$ 60. A 30-second video costs about US$ 0.90 in Economy and US$ 2.25 with the hook animated; a 3-minute one about US$ 2.60 and US$ 3.95. The animated hook is about US$ 1.10 to 1.40 of that: Kling 3.0 makes clips of any whole number of seconds from 3 to 15, so each scene pays for its own length, and a scene under 3 seconds pays for 3. Kling 2.6 makes clips of 5 or 10 seconds, so a 6-second scene pays for 5, [slowed to fit](clips.md#stretch), and an 8-second one for 10. In a video of 15 seconds the hook is most of it, and can cost more than all animated, whose model is cheaper. When the channel makes [drafts first](channels.md#clip-drafts), each clip left to make counts as its 480p draft plus its final, and a draft already made counts the final it still owes while its model can make one.

A mode whose clips need a key you have not saved says so in the menu: Kling's modes need a Kling key under [Settings › Keys and plans](bardo:go/settings/keys). Changing the mode applies to what is animated next: on the Clips stage, **Animate scenes without a clip** (or **Animate the hook**) animates only the scenes the mode animates, clips made already stay, and any scene can still be animated by hand with any model.

**Cap** is what this video may cost before Bardo asks. A new video starts with the default for its format, US$ 5 for a Short and US$ 20 for a long video, marked **Default**; a video on the default follows its format, so one that becomes a Short gets the Short's default. Type another amount and **Save** for a cap of your own, or empty the field and save for no cap; **Use the default** brings the default back. A video started before default caps has none, and is offered the default once: **Use** it, or **Keep no cap**. A paid step of the video (a script, a narration, images, clips, takes) that would take its spend past the cap asks first, with what the step adds and, besides it, what is left of the video would cost in its mode; on Scenes and Clips the question names its step and its scene. **Continue anyway** goes on. A step that adds nothing, such as one written on [your Claude plan](claude-plan.md), does not ask because of the cap. A step whose price is not known asks, cap or no cap, and names the model that has no [rate](costs.md#rates). A clip counts toward the cap as soon as its provider accepts it; anything else a running job makes counts once the job has finished, so starting several jobs at once can pass it.

<a id="hook-before"></a>
## A video from before Kling 3.0

A video started when **Animated hook** still used Kling 2.6 at 720p keeps it: the mode's description and its price say so, and a note under the mode says what the whole video would cost with the new model. **Use Kling 3.0 at 1080p** moves the video to it. Clips already made stay as they are. To go back, pick Kling 2.6 at 720p under [Models](#models).

<a id="stages"></a>
## The stages

The stages run across the top on one strip, in order: [Script](script.md), [Narration](narration.md), [Scenes](scenes.md), [Clips](clips.md), [Edit](editor.md), [Render](render.md) and Publish. Pick one to open it; Edit opens the editor. Before them all, a narrated or loose video has [Dossier](dossier.md), what is known about its topic: it is optional, shows **Optional** until you start one, and the video still opens on Script. An ad project has [Brief](brief.md) there instead: what this video says about its product. Each stage has a mark before its name, and the fact after the name says where it stands. A check is a finished stage, a turning ring one that is generating, a dot one that needs you (a version to review, something out of date), a half-filled circle one that is partly made, an empty circle one that is open and not started, a lock one that waits for an earlier stage, and a dash an optional one not started. In a narrow window the stages far from the open one keep the mark alone, then the mark and the name; point at one to read the rest:

- Once done, what it holds: the script's words, the narration's length, the images or clips made.
- **Generating…** while one of its jobs runs. Follow it in [Jobs](bardo:go/jobs).
- **… to review** when a new version waits beside the current one.
- **Out of date** when an earlier stage changed after it was made.
- **After the …** when it is locked (below).
- **not saved**, in place of the above, while it holds text you typed and did not save ([below](#unsaved)). Where a narrow window has no room for the words, the stage shows a pencil.

**Run ahead…**, in the header, takes the next steps by itself up to a stage you choose, and says under the stages how far it is ([Run ahead](run-ahead.md)). What it made and you have not looked at counts after a stage's state as **Unseen**.

<a id="unlock"></a>
## How a stage opens

Each stage works on what the one before gave it, so a stage is locked until then and its line says what it waits for:

- In an ad project, **Script** opens once the [brief is confirmed](brief.md#confirm), since the script may state only what the brief holds.
- **Narration** opens once there is a script, since the narrator reads it.
- **Scenes** opens once there is a narration, since scenes are timed on its words.
- **Clips** opens once a scene has an image, since a clip animates it.
- **Edit** opens once the scenes are planned: the editor lays out a rough cut from them and the narration.
- **Render** and **Publish** open after the edit and the render.

Nothing is thrown away when an earlier stage changes. What was made from it shows as **Out of date**, so you know what to make again: a narration after the script changed, scenes after the narration was made again. An ad's script written before its brief changed shows **The brief changed** until you [keep it or write it again](brief.md#changes).

<a id="unsaved"></a>
## Text you have not saved

Text you typed on a stage and did not save stays with its video: the [script](script.md#unsaved), a [brief](brief.md#words)'s words, what you typed on the [Dossier](dossier.md#unsaved), what is particular to someone who [appears](scenes.md#who-appears) in the video, a scene's [prompts](scenes.md#scene) and [motion](clips.md#motion), a composed scene's [form](scenes.md#composed), what a [custom scene](scenes.md#custom) must show and a change you ask for on it, a [3D scene](scenes.md#3d)'s form, the same two texts on a [written one](scenes.md#3d-written), a [take's prompt](capture.md#take-prompt), the lines of an ad's [end card](scenes.md#end-card), and on Publish each network's [post](uploading.md#metadata), the [thumbnail](uploading.md#thumbnail)'s text and prompt, a [chapter](uploading.md#chapters)'s name and an ad's [texts for the ad manager](exporting.md#ads). Open another video or another project, or close Bardo: it is in its field when you come back, marked **Not saved**, and the stage says **not saved** on the strip. **Save** keeps it, and the button beside it (**Discard changes**, **Revert** or **Cancel**) goes back to what was saved.

What is sent and never saved is kept too, without a mark: a request in a scene's [chat](scenes.md#chat), and what you ask of one run of the [research](dossier.md#research) or of the [story bible](dossier.md#story-bible).

Until you save, everything else goes by the text as saved: what is drawn, animated, checked, rendered, exported and posted. A project you [export](your-projects.md) takes the saved texts only.

Sometimes the text is not in sight or has nowhere to go, and a [notice](#attention) says so:

- **Not saved: …** when it is somewhere you are not looking at, such as another scene, another network or a tab of the Dossier. **Show** goes to it.
- **Changed under your edits: …** when the saved text was written again meanwhile. The field keeps your edits and the notice shows the new text. Save to put yours in its place, or discard yours to use the new one.
- **Text not saved and left over: …** when what you typed it for is gone, for example a scene you edited before planning again, or an entry of the dossier that was deleted. It never goes into another scene, take, chapter or entry: **Copy** it, or **Discard changes**.

<a id="attention"></a>
## What needs your attention

Under the stages, one line says what this video wants you to know, in the color of the most serious: how many notices there are, the first two in a few words and, when Bardo [ran ahead](run-ahead.md#unseen), how much of it you have not seen. With a single notice the line is that notice, and with none there is no line.

**See all** opens the full texts, the most serious first, each with its buttons; **Collapse** folds them again. What waits for an answer from you, an error of what you just did and the reason a button is off are not in the line: they stay where you are working.

<a id="cost"></a>
## What it has cost

The last facts in the header are the video's niche, when it was started and, once something was paid for, what the project has cost so far: every call to a provider for this video, from the script to the clips. Each generation shows its estimate before you start it, and a call that would go past a budget or the video's [cap](#mode) asks first. [Costs](bardo:go/costs) breaks the spending down by provider, channel and video; see [Your API keys](api-keys.md#budgets) for budgets.

<a id="loose-videos"></a>
## Loose videos

A loose video has no project and no channel: a quick try at an idea before it earns a place in a project. Pick **No project** at the end of the [project switcher](your-projects.md#no-project) and Videos lists the loose videos, with the **⋯** menu (**Show archived**, **Archive…**, **Delete…**) as for any video.

**New loose video** ([show me](bardo:show/videos#loose-new)), over the list of loose videos, asks for the idea, a title and an optional angle, and for **Settings from**: a channel whose settings the video copies (language, country, narrator, format, style, models and the rest a channel gives its videos), or **A new channel's defaults**. The video keeps those settings as its own; changing the channel later does not change it. Only global items appear in it: a narrator that belongs to a project is left out, and [Who appears](world.md) offers only the global library.

A loose video goes through every stage, from the script to the render, and exports a folder per network on Publish. With no account behind it, each network is listed as **File**, with that network's built-in preset; it is never uploaded or scheduled, and its post cannot be linked. Its folder is in **Global\Loose videos** in the base folder ([A project's folder](storage.md#project-folder)).

<a id="loose-ads"></a>
## Loose ads

**New ad…** ([show me](bardo:show/videos#loose-new-ad)), beside **New loose video** over the list of loose videos (in a narrow window, the first row of the **⋯** menu), lists the global products ready for an ad: not archived, with a confirmed claim on their sheet. Each is a row with its kind and, at its end, how many audiences it has, or **No audience yet**. With none ready the card says why, and **Open Products** goes to the Global library's Products. Picking one opens its **Ad angles** tab in the Global library, on its first [loose audience](products.md#loose-audiences), or on **New audience…** when it has none. Approving an angle there starts a loose ad at its [Brief](brief.md) stage; the list marks it **Ad**.

A loose ad goes through every stage of an ad made in a channel: the ad script and its claims check, the scene plan with product shots and the product in use, the product check, the end card and the render. On Publish it exports a folder for every network, each with that network's reminder of the commercial disclosure, after you acknowledge the ad review, and the placement exports render every shape. It is never uploaded or scheduled, and it gets no version in another language.

<a id="move-to-a-project"></a>
## Move to a project

**Move to a project…**, in a loose video's **⋯** menu, picks a channel among the active projects' channels, listed as **Project › Channel**. When the video's language or country differ from the channel's, Bardo says so before you move it: the video keeps its own. **Move the video** gives it the channel. It takes the channel's network accounts, so it can be uploaded and scheduled like any other video, keeps the settings it had as its own, and its folder moves into the project's folder in a job ([Jobs](jobs.md)). A loose video does not move while one of its jobs is queued or running, nor into an archived project. A loose ad stays an ad, and the form says so: it keeps its product, its brief with its claims, and its angle, and its brief is not opened again. The angle stays with its audience on the product's **Ad angles** tab, marked **Moved to Project › Channel**, and is not among the channel's own angles.
