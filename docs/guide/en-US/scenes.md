---
id: scenes
title: Scenes and images
group: production
place: videos/scenes
tour: scenes
---

# Scenes and images

Scenes cut the narration into the shots the video shows, each with an image. They live at the [Scenes](bardo:go/videos/scenes) stage of a project, and the [Clips](clips.md) stage animates them. [Show me the stage](bardo:tour/scenes).

<a id="who-appears"></a>
## Who appears

Before planning, **Who appears** picks the characters, places and objects of the [world](world.md) this video shows, from the project's World and the global library: up to three characters, three places and six objects, each with an **instruction for this video** (only in the last scenes, for instance), which [stays with the video](projects.md#unsaved) until you save it. Picking a character offers its [belongings](world.md#belongings) first. The plan gets the characters as the **fixed cast** (with their belongings), the places as **fixed places** and the objects as **fixed objects**: their name, their appearance as written and their notes, and the text model may add extras and places of the video but never another item of the world. Scenes are drawn with the [reference pictures](world.md#pictures) for the video's look of the characters they show, the place they happen in and the objects they show (up to three a scene), each drawn first if there is none yet; an object or place whose picture could not be drawn is drawn from its description. With nothing picked, the plan is asked exactly as before. A character with a [pose sheet](world.md#poses) can also be [proposed standing in a composed scene](#composed-proposed).

Who the video shows is a fact beside its title: the first name picked and how many more. Where it does not fit, it waits behind the **+N** there. Press either, or open the [video's settings](projects.md#settings), to choose. Change the choice after the scenes were planned and the fact takes the warning color, with the reason in the video's [attention line](projects.md#attention), until you plan again.

It also shows on [Ideas](themes-ranking.md) right under **Video started**, so you can pick when you create the video. Changing who appears after the scenes were planned marks the plan for review: the stage says so until you plan again.

<a id="plan"></a>
## Planning and drawing

**Plan scenes** has the text model turn the narration into a storyboard, from the **image prompt template** ([Templates](templates.md)), the channel's aesthetic notes and the video's [visual style](#style). It first writes down the story the images tell from the first to the last, then splits the narration into scenes on its sentences, so that each scene follows from the one before it, and writes an image prompt and a [motion prompt](clips.md#motion) for each one. It also lists the [people who come back](#cast) and the [places the video returns to](#same-place).

Bardo's template asks for a new scene about every 4 to 8 seconds, when the subject, the place or the moment changes. A Short, and any video with a [length](projects.md#length) of its own, opens faster: until second 10 the picture changes about every 2 to 4 seconds, nearly at every sentence, and the first scene shows what the first words say. A scene always starts at a sentence, so a long sentence keeps one scene; the [script](script.md#shape) of a Short is asked for short sentences there. The scenes of an opening like this are a picture or two more to draw.

The plan grows with the narration: a one-minute video has about ten to twelve scenes, a ten-minute one about a hundred, and that plan takes the text model a few minutes to write. Bardo reads the answer while it is being written, so a long plan is not given up on while it is still arriving, and the price in **Plan scenes** follows the narration's length. A narration that could take more than about 245 scenes (a little over 16 minutes of short sentences, more when they are long) is not planned: its plan might not fit in one answer, and an answer that is cut is paid for and lost. The stage says so in place of the button; use a shorter narration or split the video into more than one.

Cancelling the plan in [Jobs](jobs.md#cancel) stops it within moments: Bardo closes the request instead of waiting for the end of the answer, and [Costs](costs.md#spent) counts an estimate of what the text model may have charged. When the whole answer arrives just as you cancel, it is paid and kept: **Plan scenes** then makes the plan from it without asking the text model again. The same goes for an answer that arrived and whose plan Bardo could not save. While a cancelled plan or image job lets go of what it had already sent, the stage says **Cancelled. Finishing what was already sent…** and starts nothing new, so the same work is not paid twice; for an image being drawn this can take as long as that one image.

Before you pay for the pictures, the [scene plan check](ai-reviews.md#scene-plan) can have the model of your AI checks read the image prompts and leave notes over them. It rewrites none.

**Generate N images** then draws every scene still without an image, in one job, in order: each image is drawn with [earlier images of the video](#same-place) beside its prompt, so the scenes look like one video. The picture model (Nano Banana by default) draws each at 2K in the shape of the video's [format](projects.md#format), 9:16 for a Short and 16:9 for a long video, and its provider bills each one; a scene the provider declines does not stop the others, and retrying the job draws only the scenes it has not drawn yet: one whose image the job already delivered is not drawn again, even if you have rejected or replaced that image since, and neither is one you drew on its own after the job was started. The button says what the run costs. Planning needs a key for the text model, and drawing one for the picture model ([Your API keys](api-keys.md#providers)).

<a id="list"></a>
## The scenes

The scenes appear in order, each with its number, its picture in the video's shape, its time and where it stands: **To draw**, **Review**, **Failed** or **Ready**. A scene that waits for you, is being made or failed carries a dot before its word, in the table, in the gallery and on the stage's name in the stage strip, which also says how many wait. Pick a scene to see it in full; ↑ and ↓ move through them, and Enter uses the new image of a scene under review.

The bar above the scenes holds, from its start, [All or pending](#filter), [Table, gallery or reading](#view) and the stage's actions: **Plan again**, and the stage's next step (**Generate N images**, for instance), each with its [price](costs.md#cost-line). In a narrow window **Plan again** shows as its icon and its price, and what stands beside a price goes into the button's tooltip; before that, the filter, the views and **AI** take less room so that the actions keep their names. The AI's check of what the stage made is the **AI** button of the same bar ([AI checks](ai-reviews.md)). What the stage has to tell you (the scenes are out of date, some are in another style) is in the video's [attention line](projects.md#attention), above the bar.

When Bardo planned or drew the scenes while the video [ran ahead](run-ahead.md#unseen), an eye marks each scene whose picture you have not looked at, and the picked scene and each portrait say **Unseen**. The [attention line](projects.md#attention) says the plan itself is unseen until you mark it seen or change a scene.

<a id="view"></a>
## Table, gallery or reading

Above the scenes, **Table**, **Gallery** and **Reading** choose how they are shown, here and on the [Clips](clips.md) stage, in every video:

- **Table**: one row per scene, with its number, its picture, the narration over the image prompt, its time, and its image, clip, model and cost in columns, then its state. The picked row is raised. The rows scroll under the column names, and the help menu (the **?** in the header) says what the keys do. A window too narrow for every column gives them up from the right: cost first, then model, clip and image, and never leaves one of them alone; then the time, and last the state. What gave way is in the picked scene, beside the table.
- **Gallery**: one picture per scene, in the video's shape, with its number, its time (or its state, when it waits for something) and its narration under it. The pictures wrap to the window's width. In the narrowest window the gallery gives way to the table, and its button says so.
- **Reading**: one row per scene between thin rules, read from top to bottom: its number over its time, the narration (two lines of it) over the image prompt, its state, and a small picture in the video's shape. The scene you pick is not a row: it opens where its row was, on a lighter ground, and holds everything the details hold beside the other views: the pictures and their buttons, the prompt, the place, the clip, **Adjust with AI** and the generation details. An upright video's pictures stand beside the rest. In a window from 1200 px wide the rows take the width of the page, any video's pictures stand beside the rest, and the wider the window, the more stands side by side: the prompt beside the narration, and the open scene's details in two columns. Picking another scene closes it and opens that one; no panel shows beside the scenes. With **Pending** on, a picked scene that has nothing left stays open under the rows. In the narrowest window (under 720 px) reading gives way to the table, and its button says so.

In the table and the gallery the picked scene opens beside the scenes; in every view ↑, ↓ and Enter do the same. In a window under 960 px wide the stage opens on the scenes alone: pick one, or press **Scene details** in the bar above them, and its details lie over the right side of the table or the gallery until you close them. When the open scene has a new picture or clip to decide on, that button is highlighted and says **Review scene N**. Bancada shows the table, Palco the gallery and Caderno reading, unless you choose otherwise. The choice is also in [Settings › Appearance](settings.md#scenes-view), where **The interface style's** leaves it to the interface style.

<a id="scene"></a>
## A scene

The picked scene opens in sections, under its number and time: its picture (the current and the new one side by side while one waits for review, with **Use new image** and **Keep current** under them), the **narration** it covers, its **image prompt**, its place, its people and objects, and **Adjust with AI**. On Scenes, a scene that can have a clip says where it stands in a line with **Open in Clips**; on Clips, the image has **Open in Scenes**. **Edit prompt** changes what the next drawing shows (up to 4,000 characters); a scene whose prompt you changed is marked **Edited**. An edit you leave without saving [stays with its scene](projects.md#unsaved), and since a picture is drawn from the saved prompt, the buttons that draw it wait until you save or cancel the edit. **Generation details** says which model drew the image, with how many tokens and which template version.

<a id="found"></a>
## Found media in the plan

When a video's [dossier](dossier.md#media-pool) has approved pictures or footage, or [declared imports](dossier.md#declared-imports), **Plan scenes** sends the text model a numbered list of them (up to 60: what each shows as the media review wrote it, its title at the bank before a review, or a declared import's file name; a picture or footage, its length and size; and the entries it illustrates) and asks it to show a piece where it shows what the scene's words tell, and to draw the rest. Without such media, and without a confirmed fact in the dossier (see **Reconstruction** below), the plan is asked exactly as before. A scene of found media shows that file as it is: it is never drawn, never [animated](clips.md#animate), never a reference for drawing another scene, and it costs nothing, so the [estimate](projects.md#mode) counts it as free.

**What it shows**, in a picked scene of a video that is no ad, switches it between **Drawn** and **Found media**. **Pick the media it shows** lists the video's found media and declared imports; switching keeps what each had, so a scene drawn again shows its drawing, and found media again shows its media. A declared import a found scene shows cannot be removed from the dossier until that scene is drawn or shows other media; a scene whose media is gone anyway reads as drawn until you pick another piece.

- **Footage** plays without its sound for the scene's length, from its in point: **Plays from** is a scrubber over the footage. When the footage left after the in point is shorter than the scene, the cut slows it within the channel's [stretch limit](clips.md#stretch) (as it was when the footage was placed) and, past that limit or when the channel's clips do not stretch, holds its last frame; the scene says which. Move its start earlier, or pick longer footage.
- **Match the look of the neighbouring found media**, on a drawn scene next to found media whose review wrote a look line, tells its next drawing how that media looks (the line the [media review](dossier.md#media-review) wrote of it), so the cut does not jump. The video's style still applies, and such a drawing is never used as a look reference for other scenes.
- **Reconstruction**, in a video whose dossier uses *Real facts*, marks a drawn scene that shows a real event or a real person as it happened. Once the dossier has a confirmed fact, the plan marks such scenes itself; you can change the mark. It turns the [synthetic-content disclosure](uploading.md#disclosure) on, with the reason.

A found scene has no [chat](#chat) and no clip on the [Clips](clips.md) stage. An [AI bridge](editor.md#bridge) next to it is offered only from found media whose licence allows changes and that the media review read with no warning of an identifiable person or a minor, never from a declared import that is not your own; the bridge is then credited as an adapted work of that media.

<a id="composed"></a>
## Composed scenes

A **composed scene** is one Bardo draws itself, on your computer, from what its form holds: a title, a key number, a comparison of bars, a ranked list, a timeline, a quotation or [a character of your World](#composed-character), in the channel's graphics. Composing costs nothing, needs no key, and what you type never goes to a model. The scene plan can [propose some](#composed-proposed) as well. Such a scene is never drawn by the image model, never [animated](clips.md#animate) ("Made by Bardo, never animated"), has no [chat](#chat), and the [estimate](projects.md#mode) counts it as free.

**What it shows** offers **Composed** next to **Drawn** and **Found media** ([show me](bardo:show/videos/scenes#scene-composed)); in an ad, **Composed** is among the scene's [kinds](#ad), and the scene reads "The claims check does not read this scene": a number on screen in an ad can be a claim, so check it yourself. Turning a scene composed and back is free and keeps everything: the drawing it had and the composition it had both come back.

The form starts with **Design**. Each design asks for its own fields, and switching designs keeps what you typed in the fields they share:

| Design | What you type |
| --- | --- |
| **Title** | A title, and a subtitle if you want one |
| **Key number** | The number as digits (Bardo never rounds it, and groups it as the video's language writes numbers), what goes before it, its unit, a line under it, and whether it counts up from 0 |
| **Comparison** | Two to six bars, each a label and a number, in one unit |
| **Ranked list** | One to seven lines, numbered or not, counting down to 1 if you want |
| **Timeline** | Two to eight events, each a date and what happened |
| **Quotation** | The quotation, who said it and who they were |
| **Character** | Who it is, its poses and, if you want, a title and up to three lines ([more](#composed-character)) |

A footnote (a date, a source, an estimate) fits under every design. A field that cannot be kept says why under it (too long, a character the graphics cannot draw, more than one line, a number with a thousands separator), and **Save** keeps nothing until every field reads well: the form never saves what the scene could not compose.

What you did in the form and did not save [stays with its scene](projects.md#unsaved), fields that do not read well included: look at another scene or another video, or close Bardo, and the form is as you left it, marked **Not saved**. What you typed for a design you left again is kept as well, and a line under the form says which design has it. The scene's clip, the render and the checks go by what you last saved. While a scene that is not composed yet holds such a form, the buttons that would draw, animate or write that scene wait until you save or cancel it. Pick another kind for the scene and the form waits, in a notice, until you pick **Composed** again.

**Enters on** makes an element enter on a word of the narration: **Pick a word**, then click the word in the scene's narration. Cues never go back, so the words before an earlier element's cue are not offered. **With the scene** clears the cue; the elements without one enter with the scene, a moment apart. When the narration changes and the word moves, the element follows it; a cue whose word is gone reads **Pick the word again**. When an element would still be moving at the end of the scene, it enters earlier, and in a scene too short for that it is in place from the first frame: a number on screen is never cut while counting.

**Source in the dossier** names the entry a value comes from; the entries that hold a number are listed first. Bardo's own check of each number, date and quotation against the [dossier](dossier.md)'s confirmed entries is free, reads what the scene keeps once saved, and locks nothing: a value no confirmed entry backs, one whose entry is a myth shown as fact, or one its entry does not say is flagged on the form, as **Values flagged** on the stage, and as a [warning](render.md#gates) in the render review.

The preview shows the scene's last frame, with every element in place, as the form changes; **Play** opens the scene's clip once Bardo has made it. That last frame is also the scene's picture wherever scenes are listed, here, at [Clips](clips.md) and in the [editor](editor.md). Bardo makes that clip by itself, for free, whenever the scene changes; the stage counts the scenes **To compose**, and **Compose now** makes those that wait or were stopped ([show me](bardo:show/videos/scenes#compose-now)).

A [version](#place) in another language copies the composed scenes with their texts as written, marked **Text in the source language** until you write them in the version's language and save the form; a version's narration moves each cue to the word at the same place, and where that is another word the scene is marked **Check the cues** until the form is saved. A composition made by a newer Bardo plays as it was made and offers nothing to edit.

<a id="composed-character"></a>
## A character in a composed scene

The **Character** design shows a character of your [World](world.md#poses) standing in the scene: its poses change on the words you pick, and its mouth follows the narration. It needs a character whose [pose sheet](world.md#poses) has its first pose in use; more poses, and mouths, can come later. With none ready, the form says so and a button opens the World where one is drawn. Showing it is free: only drawing the sheet is paid, once.

- **Who** lists the characters with a pose in use, from the project and the [Global library](global-library.md), those in [Who appears](#who-appears) first. **Its pose sheet** shows when a character has more than one, each with its look. **Drawn in another style** means that the sheet is not in this video's style: use the one that is, or draw it in the World. Changing the video's style never changes a scene by itself.
- **Poses**: the first shows from the start, and **Add a pose** puts up to five more, each on a word. A pose stays on screen for half a second at least, so one with no time left is not shown, and the form says so. A pose that the sheet does not have shows the first one in its place.
- **How it stands**: on the left or on the right of the text. In a vertical video, or with no text, it stands in the middle. **Face the other way** mirrors the drawing. **Mouth follows the voice** opens and closes the mouth with the narration; turn it off when somebody else is speaking. A pose marked **No mouth** keeps it closed.
- **Behind it**: the channel's graphics, or the kept picture of a place of your World. When the place gets a newer picture, the scene keeps the one it has until you change it.
- **Title and lines**: a title and up to three lines beside it, all optional, each on a word of its own.

Keeping a new pose or mouth in the World composes the scenes that show it again, for free; the World says how many before you keep it. A video that was published or exported keeps the pictures it went out with. When a picture is gone or its file cannot be read, the scene keeps the clip it has and says what is missing; if it needs a new clip, the video cannot be rendered until the picture is back, you pick another, or the scene shows something else.

The mouth is drawn for the words the scene has. If you move the clip or the narration apart from each other in the [editor](editor.md), the inspector and the [render review](render.md#gates) say **The mouth does not follow the voice here**.

<a id="composed-proposed"></a>
## Composed scenes the plan proposes

With **Propose composed scenes** on in the [channel's graphics](channels.md#graphics), or in a [loose video's settings](projects.md#graphics), **Plan scenes** may come back with some scenes already composed: where the narration states a number, a date, a ranked list or a quotation, or opens a chapter. The plan is asked for at most one in three and never two in a row. An ad's plan never proposes them.

Bardo checks each one before it keeps it. A number has to be one the scene's narration, or the confirmed [dossier](dossier.md) entry it names, writes in digits, and a quotation has to be there word for word. A number that is said in words, one that is in neither, a text too long for its design: such a scene comes back **Drawn**, with its image prompt, and you can still make it composed by hand. Bardo never rounds, shortens or rewrites what the plan wrote.

It cannot tell whether a number is used for the right thing, or a quotation given to the right person, so read each one. The scenes are composed for free as soon as the plan is saved, open in the same form as the ones you make, and turn back to **Drawn** in one click: each keeps the image prompt the plan wrote for it.

The plan can also stand [a character of yours](#composed-character) in a scene that speaks to the viewer: an opening, a turn in the story, a question, an aside. Picking the character in [Who appears](#who-appears) is what offers it, once its [pose sheet](world.md#poses) in the video's style has two poses or more in use; otherwise nothing changes in the plan. Such a scene counts among the one in three. The plan picks the poses, the words they change on and, if it wants, a title and up to three lines, checked like any other text. Bardo puts behind it the kept picture of the place the scene happens in, when that is a place picked from your World with a picture in the video's style. The plan never mirrors the character, and always has its mouth follow the voice: turn that off in the form where somebody else is speaking. A pose the sheet does not have makes the scene come back **Drawn**; a later pose whose words the narration does not say is left out.

With a dossier, up to 60 of its confirmed entries go with the request, numbered, so a value can name its own; the plan already read them. The plan costs a little more, and its estimate counts it. A long narration is planned without composed scenes, so that the answer still fits: past about 165 scenes (some 11 minutes of short sentences) with Claude or OpenAI, and about 80 scenes (over 5 minutes) with Google, whose answers are shorter.

<a id="custom"></a>
## Custom scenes

A **custom scene** is a drawing that moves, made for one scene alone: a crank that turns a piston, lines that cross where they should, a queue that grows as you speak. It is for what no design of a [composed scene](#composed) draws. A text model writes it, a browser on this computer films it, and the clip plays in the cut. It is never drawn by the image model, never [animated](clips.md#animate) ("Written for this scene, never animated"), and has no [chat](#chat). Writing one is paid; filming it is free.

**Custom** ([show me](bardo:show/videos/scenes#scene-custom)) stands beside **Composed** in **What it shows**, in every video but an ad. It takes a [browser that passes a test](custom-scene-settings.md); while none does, it cannot be picked and says what to do. Turning a scene custom and back keeps everything it had.

1. Write **What it must show**: one to three sentences on what is seen and what each part does while the scene is narrated. It cannot draw maps, flags, logos or real people.
2. Read what it costs: what it usually comes to and the most it can. The most counts two corrections. When [AI checks](ai-providers.md#checks) names another model, the line says who checks, and both are counted.
3. **Write it** starts. **Save for later** keeps it as **To write**: **Write custom scenes (n)**, at the top, then writes every one that waits, one after the other.

The model gets what the scene must show, its narration word by word, the typefaces and the confirmed entries of the [dossier](dossier.md), and writes a page. Bardo reads the page, takes six frames of it and sends them to be checked: is what is drawn true, is everything in place, readable and on time? What is wrong is corrected, at most twice. The scene then shows **who wrote it**, who checked its frames when that is another model, and with how many corrections. The first version is used at once; every later one waits for you.

**Nothing but that check and your own eyes says whether a drawing is true.** A wheel may turn the wrong way and look right. Play every custom scene before you publish it.

| State | What it waits for |
| --- | --- |
| **To write** | **Write it** |
| **Writing** | Nothing: the panel says the step, and **Stop** ends it |
| **Stopped** | The writing ended before its verdict. **Go on** pays only what is left, which it shows first. When an answer was lost, it says that the provider may charge for it twice. When you changed what the scene must show since, a line says which words **Go on** still goes by; **Write from scratch** uses the new ones |
| **To film** | Nothing: Bardo films it by itself, for free. **Film now** starts it again after a stop |
| **Not filmed** | Its clip could not be made: the scene says why, and **Keep this clip** keeps the one it has |
| **Words changed** | The narration changed. **Film it with the new words** is free; if the scene shows a text or number that changed, ask for a change |
| **Review** | A new version waits: **Use new** or **Keep current** |

**Ask for a change** says in your own words what should be different, at an estimate shown first. The new version waits beside the one in use. **Write from scratch** starts over from what the scene must show.

What you type and do not send [stays with its scene](projects.md#unsaved), marked **Not saved**: what a scene must show, and a change you are asking for. A change belongs to the version you typed it for. It follows that version when **Use new** puts it in the scene, and a notice keeps the words, to copy or discard, when the version is gone. While what a scene must show has edits, **Write custom scenes**, **Go on** and **Write the change** wait for you to save, write or cancel them, and so do drawing, animating and the chat for a scene you just picked **Custom** for. **Write custom scenes** also waits for a change you did not send on a scene it would write. A change you sent comes back to its field if its job stops before the writing starts. Pick another kind over a new custom scene and the text waits, in a notice, until you pick **Custom** again.

**When it does not come out right** after the second correction, or the model says it cannot draw it, nothing more is paid. A scene written for the first time goes back to what it was before, and the attempt stays on it with its frames and what was wrong: **Use it anyway**, **Ask for a change** or **Discard**.

New timings of the same words, or new colours in the channel's [graphics](channels.md#graphics), film the clip again for free. A page made by a newer Bardo plays and cannot be edited.

<a id="custom-checks"></a>
## What to check in a custom scene

- **Check this scene** lists what Bardo's own free checks found in the version in use: text outside the area kept free, text over text, text too small for a phone, something still moving as the scene ends, an empty first half second, a number with no origin. Nothing is blocked.
- **Numbers on screen** lists each number with where the writer says it comes from: the narration, an entry of the dossier, or **Not from the script** for the mark of an axis or a count. In a video whose dossier uses *Real facts*, a number that no confirmed entry backs is flagged here, in the stage's count and in the [render review](render.md#gates), as in a composed scene. Nobody checks that a bar is as tall as its number but the frame check and you.
- **The page's text** is what the model wrote, to read and copy. It cannot be edited here.

A [version](#place) in another language takes the scene with its texts in the source's language, and says so: ask for a change to have them written in the version's.

With **Propose custom scenes** on in the [channel's graphics](channels.md#graphics) or in a [loose video's settings](projects.md#graphics), **Plan scenes** may ask for some, at most one scene in five and never two in a row. It is off until you turn it on. The plan writes none of them: each arrives **To write**, with what it must show for you to read and change, and turns back to **Drawn** in one click.

<a id="3d"></a>
## 3D scenes

A **3D scene** is drawn by [Blender](3d-scene-settings.md) on this computer, for free: a **relief map** of a real place, a **3D model** you bring in, or a [written scene](#3d-written), whose writing is paid. Its clip plays in the cut. It is never drawn by the image model, never [animated](clips.md#animate) ("Drawn on this computer, never animated"), and has no [chat](#chat). No picture of a map or of your 3D model goes to an AI model; three frames of a written scene do, to be checked.

**3D** ([show me](bardo:show/videos/scenes#scene-three-d)) stands beside **Custom** in **What it shows**, in every video but an ad, once a Blender [passed its test](3d-scene-settings.md#test). Turning a scene to 3D and back keeps everything it had. Fill in the form, **Save**, and draw:

- **Draw it** makes the clip at full size. The time is said before: minutes on a graphics card, often hours on the processor.
- **Quick version** is half the size and much faster, to judge the movement. It plays in the cut, and the [render review](render.md#gates) lists it until you draw the scene in full.
- **Draw 3D scenes (n)**, in the bar, draws every one that waits, one after the other.

Nothing that takes minutes starts until you ask, or until a [run ahead](run-ahead.md) you started gets to it. While Blender draws, the scene says the frame and the time left. Cancelled, or cut short by closing Bardo, a drawing goes on from its last good frame.

| State | What it waits for |
| --- | --- |
| **To set up** | A place and its ground, or a 3D model Blender looked at |
| **To draw** | **Draw it** or **Quick version** |
| **Not drawn** | Blender stopped: the scene says whether the scene or Blender is at fault |
| **Writing names** | Nothing: Bardo writes them in seconds, without Blender |
| **Words changed** | The narration changed, and a word the scene waits for is another one. **Use these words**, or pick them again |
| **To write**, **Writing**, **Stopped**, **Review** | Only in a [written scene](#3d-written) |
| **Quick** | It plays. Draw it in full before you publish |

A clip is out of date when something it draws changes. **Keep this clip** keeps the one it has all the same. Words that move by up to 0.2 seconds in a new narration change nothing. Names, their words and their typeface are written over the drawing, so changing them never draws it again.

What you type and do not save [stays with its scene](projects.md#unsaved), marked **Not saved**. A [version](#place) in another language takes the scene with its names as they were, marked **Text in the source language**.

<a id="3d-map"></a>
## Relief maps

**Relief map** draws the real ground of a place, with its mountains and its sea.

1. **Center**: a city, mountain, river, sea or country. The list is inside Bardo, and nothing typed there is sent. A latitude and longitude, such as `36.1, -112.1`, work too.
2. **Width, in km**, from 5 to 1,500: about 30 shows a city, 60 a mountain, 400 a region.
3. **Fetch the ground** ([show me](bardo:show/videos/scenes#scene-three-d-ground)) downloads the heights of that area once, 1 to 8 MB, from the public Terrain Tiles on Amazon. [Amazon sees your address and the area](privacy.md#shared). From then on the map draws with no internet, and the ground travels with the video's package.

The map then shows **from above**, drawn by Bardo itself, before any Blender. On it go:

- **Names**, up to 6, and a **route** of 2 to 12 points: type a place, or select **Mark on the map** and click it. Each enters on a word of the narration, or with the scene. The map from above shows more ground than the video does: a place that is out of the picture when it is due says so.
- **Water**, raised 1 to 1,000 m above today's sea. It fills all ground below that level, connected to the sea or not: it is a picture of height, **not a forecast of flooding**.
- **Height drawn**, from as it is to 10 times. Above the real height the scene says so: say it in the video too when the height matters.
- **Camera**: fly in, orbit, follow the route, or look down and then across.

Borders, streets and satellite pictures are not drawn. In a video whose dossier uses *Real facts*, a name or a level with a number that no confirmed entry backs is flagged, as in a [composed scene](#composed). The credit of each survey the ground came from goes into the [post's credits](uploading.md#credits) by itself. Check a map as you would a fact: Bardo knows the heights, not whether this is the place your story means.

With **Propose relief maps** on in the [channel's graphics](channels.md#graphics) or in a [loose video's settings](projects.md#graphics), **Plan scenes** may propose some, at most one scene in five and never two in a row. It names the place and the width; Bardo finds the coordinates in its own list. Each arrives **To set up**, with nothing fetched or drawn.

<a id="3d-model"></a>
## 3D models

**3D model** shows an object from a file of yours: **GLB** or **USDZ**, up to 200 MB. Bardo reads the file before Blender opens it, and refuses `.blend`, OBJ, FBX, STL and PLY with the reason: export it as GLB, with everything embedded.

1. **Choose a 3D model…**, and declare [on what basis](dossier.md#declared-imports) you may show it. Its credit line and notice go with the post. One that is not your own counts as reused material.
2. Blender looks at it for some seconds, and the scene shows how it looks, with its triangles and real size. Under 1 cm or over 100 m it was mostly made in another unit; Bardo frames it by its own bounds, so it draws the same.
3. Pick the **movement** (the camera turns around it, or approaches), where it **starts**, the **light**, and whether it stands on a ground in the channel's colors.
4. Add up to 4 **names**: **Mark on the picture**, then click what each points at. It follows that place as the camera moves.

The model stands still: its own animation, lights and cameras are left out. In a video whose dossier uses *Real facts*, it turns the [synthetic-content disclosure](uploading.md#disclosure) on; a relief map does not.

<a id="3d-written"></a>
## Written 3D scenes

**Written scene** ([show me](bardo:show/videos/scenes#scene-three-d-written)) is for what you have no file of: two gears that hold each other, a lock that opens, a planet and its moons. A text model writes a small program for this scene alone, and Blender draws it. Writing is paid; drawing is free. It is the 3D sister of a [custom scene](#custom), and is written, checked and changed in the same way.

1. Write **What it must show**: one to three sentences on the objects that are seen, and what each part does while the scene is narrated. Simple shapes come out best. It shows no written words, maps, people, animals or logos: a [composed](#composed) or a custom scene shows text.
2. Read what it costs: what it usually comes to and the most it can. The most counts two corrections.
3. **Write it** starts. **Save for later** keeps it as **To write**, and **Write 3D scenes (n)**, at the top, writes every one that waits.

Blender draws **three frames**, which are sent to be checked: is it what you asked for, whole in the picture, and lit? What is wrong is corrected, at most twice. Then the scene is **To draw**, with the three frames in the panel: look at them, and **Draw it** or make a **Quick version** when you agree. The clip is never drawn without you, or a [run ahead](run-ahead.md) you started. While Blender draws one scene, no other is written: both need the computer.

**Nothing but that check and your own eyes says whether what is drawn is true.** A gear may turn the wrong way and look right. Play the clip before you publish it. In a video whose dossier uses *Real facts*, a written scene turns the [synthetic-content disclosure](uploading.md#disclosure) on.

- **Ask for a change** and **Write from scratch** make a new version, which waits in **Review** with its three frames while the one in use plays. **Use new** puts it in, still to be drawn. Until its clip is drawn, **Go back** returns to the version before, with the clip it had.
- **Stopped**: the writing ended before its verdict. **Go on** pays only what is left. When it was Blender that could not run, nothing was charged for that, and what was paid for is kept.
- **When it does not come out right** after the second correction, nothing more is paid, and the attempt stays with its frames and what was wrong: **Use it anyway**, **Ask for a change** or **Discard**.
- **Check this scene** lists what Bardo's free checks found: a picture almost of one color, nothing that moves, so many triangles that the clip takes long, a scene slow to build. Nothing is blocked.
- **The program's text** is what the model wrote, to read and copy. It cannot be edited here.

The program runs [cut off from your files and the internet](3d-scene-settings.md#isolation), and never where the clip is drawn. One that came in a project package or a backup runs for the first time only when you draw that scene yourself: **Draw 3D scenes** and a run ahead pass over it until then. When the video changes shape, the clip plays with bars; **Write from scratch** makes one in the new shape.

<a id="ad"></a>
## The scenes of an ad

The scenes of an [ad](brief.md) are planned from the **Ad scene plan** template ([Templates](templates.md)) instead: a scene for every sentence, of about 2 to 4 seconds each, the first one showing the hook and the last one being the end card, over the call to action. Each scene of an ad has a **kind**:

| Kind | What it shows | Who makes it |
| --- | --- | --- |
| **Drawn** | A picture from the scene's prompt, like the scenes of any video | The image model |
| **Product in use** | The product being used, from the scene's prompt and the product's photo, [checked by you](#product-check) | The image model |
| **Product shot** | One of the product's own images, as it is | Bardo, for free |
| **Composed** | A title, a number, bars, a list, a timeline or a quotation you type, or a character of your World ([Composed scenes](#composed)) | Bardo, for free |
| **End card** | The ad's [last picture](#end-card), from the call to action to after the last word | Bardo, for free, from a product image, its logo and your lines; a card of text when the product has no image |

Which kinds a plan may use follows the product's [images](products.md#pictures): a product shot needs an image, and the product in use needs a **Photo**, since a **Screen** is only ever shown as it is. A product with no image gets drawn scenes and an [end card](#end-card) of text. The text model is told which kinds it may use and, by number, which images the product has; a kind the product does not allow comes back as a drawn scene, and a product shot that names an image the product does not have shows its first one. When the product has an image, the plan is asked to have the product on screen by the time the narration names it, with at least one product shot.

Bardo composes a product shot itself, on your computer, as soon as the plan is saved: the product's image, whole, over a plain backdrop in a color taken from the image ([how it looks](#shot-look) is yours to change), 1080 × 1920 for a vertical video and 1920 × 1080 for a wide one. The image is scaled to fit and never stretched, cut or redrawn, and it sits where neither the cut's motion nor a caption covers it. Composing costs nothing and needs no key, and the product's image never goes to an image or video model from a product shot. A composed picture is never animated ([Clips](clips.md#animate)), is never a reference for drawing another scene, is not offered as the set of a performed take, and in the editor it [only zooms](editor.md#motion).

**Scene kind** in the picked scene changes what it is, among the kinds the product allows; **End card** is offered on the last scene only. A scene made a product shot is composed at once, and **Product image** picks which of the product's images it shows, numbered as on the product. When that image is small for the frame, the scene says so: enlarged, it may look soft. A scene made **Drawn** again goes back to the drawing it had; when it never had one, nothing is drawn until you ask with **Generate N images**, which shows the cost first. When the video changes shape, the composed pictures no longer fit and read **To compose**: **Compose product shots** (or **Compose picture** on the scene) makes them again, for free, and **Generate N images** makes them along with the drawings. A scene whose image was removed from the product says so and keeps the picture it has; when that picture has to be made again, the scene fails until you pick another image or kind for it. A render in the other shape (a long ad posted to a 9:16 network, or the other way round) shows a composed picture whole, with bars.

The video's [estimate](projects.md#mode) counts composed scenes as free. Before an ad has a plan, it is estimated with a scene about every 3 seconds, of which the end card is free, and two product shots more when the product has an image.

<a id="product-check"></a>
## The product in use

A **Product in use** scene is drawn with the product's first **Photo** as a reference, right after the portraits of the people in it and before the other shots of the video, together with how the product looks (from its sheet) and a fixed sentence: keep the product's shape, colors, label and proportions exactly as in the photo. A **Screen** is never sent to a model: a product whose images are all screens has no such scene, and its drawn scenes show screens unreadable. A scene made **Product in use** whose drawing was made without the photo reads **To draw**, and **Generate N images** draws it again with the photo, after showing the cost.

Every picture of the product in use waits for your check: the scene reads **Check product**, and its inspector shows it beside **The real product**. Compare shape, colors, label and proportions:

- **It matches** checks it. Only then is the scene animated on [Clips](clips.md#product-check), and only then may the video [render](render.md#gates).
- **Draw again** draws a new picture, paid, with its estimate; the new one waits for review, then for its own check.
- **Use the real image instead** makes the scene a [product shot](#ad), composed from the product's own image, for free.

Bardo does not judge likeness: the check is yours, by eye. A picture drawn again and used loses the check. A scene waiting for its check holds back only its own clip and the render, never the scenes around it. For a product of kind *idea*, the reference is its kept [concept image](products.md#concept), a drawing: the inspector names it **Concept image**, asks whether the product matches it, and offers **Use the concept image instead**.

<a id="shot-look"></a>
## How a product shot looks

A product shot (and the [end card](#end-card)) has its own controls under **Scene kind**. On the end card, the image sits in the room its text leaves, so **Position** is not offered, and a card of text has only its backdrop. Choosing a layout, a position or a backdrop composes the picture again, on your computer, for free; only drawing a new backdrop is paid.

- **Layout**, when the image offers more than one:
  - **Card**: the image with rounded corners. Every image may be a card.
  - **Cut out**: a **Photo** whose background is see-through (a PNG with transparency, or a photo whose [cutout](products.md#cutout) you kept) stands on the backdrop with a soft shadow. It is what such a photo gets first. Any other photo is shown as a card: **Cut out**, right above **Layout**, cuts the product out of it on your computer, for free, and shows the cutout beside the card for you to choose.
  - **Device**: a **Screen** inside a plain outline Bardo draws: a phone for a tall screen, a browser window for a wide or square one, with no maker's marks. It is what a screen gets first.
- **Position**: **Left**, **Center** or **Right** within the room the frame leaves. The margins and the caption band stay clear, and the product stays on screen under the strongest zoom.
- **Backdrop**:
  - **From the image**: a deep or pale tone of the image's own color, as at first.
  - **Color**: one of the image's tones, white or black. Pick a second one under **Gradient to** for a gradient between the two, and its direction: top to bottom, left to right or diagonal. Picking the first color again under **Gradient to** makes it one color.
  - **Draw a backdrop** has the image generator draw an empty surface or set in the video's [style](#style) and shape, with no product, text or logo. It sees none of the product's images, and is told only what kind of product it is. It costs one scene image: the button says what that costs, it counts toward the video's [cap](projects.md#mode), and it shows in Costs as **Product shot backdrop**. The new backdrop waits for you under **New backdrop to review**: **Keep and use** puts it behind this scene, **Discard** deletes it. While one waits, **Draw a backdrop** waits too. Kept backdrops are listed under **Drawn backdrops** for every product shot of the project and cost nothing more; pick one to show it. **Discard** under a kept backdrop deletes it, unless a product shot still shows it.

Whatever the look, the product's image is only scaled: never stretched, cut or redrawn. A picture composed before looks existed reads **To compose** and is made again, for free, with **Compose product shots**.

<a id="end-card"></a>
## The end card

The last scene of an ad is its end card, made like a [thumbnail](uploading.md#thumbnail) and never by a model: the backdrop, the product image the scene shows (whole, only scaled), the product's [logo](products.md#pictures) when it has one, and up to three lines drawn in Bardo's fonts. A product with no image gets a card of text, with its logo if it has one. Composing it costs nothing and needs no key, and none of it is sent anywhere. Its editor sits in the scene's inspector, under **Scene kind**:

- **Headline**: starts as the brief's call to action; type your own, up to 40 characters.
- **Second line**: starts as the brief's link or handle, kept as you type it; up to 60 characters, and it may be empty. A longer link starts without its query, then without its last path parts, so it still works. **Save card** saves both lines, and **Discard changes** goes back to the saved ones; the other choices save at once and keep lines you have not saved yet in their fields.
- **Show the offer**: the offer line only ever shows the [brief's offer](brief.md), so while it is on, a new offer there shows on the card at once. With no offer in the brief there is no offer line, and an offer longer than 60 characters is left out whole rather than cut. What you type on the card is yours: the [claims check](script.md#claims) does not read it.
- **Look**: **Bold**, **Yellow** or **Banner**, the thumbnail looks.
- **Text**: **Above the image** or **Below the image**; a card of text sets its lines in the middle. The lines shrink to fit their place. **Logo**: **In the corner** or **With the text**. Every place keeps clear of the networks' buttons and captions, in 9:16 and in 16:9.

What the end card is shows as a sentence of the help menu, behind the **?** in the header, while the card is the picked scene; what the second line takes shows under it while you are in the field, with **More in the guide**. Every change composes the card again, for free. Until it is, the inspector says **The picture shows an older design** and the scene reads **To compose**: the video does not [render](render.md#gates) with an older card. The card is composed for the shape the video is cut in, and again when that changes.

In the cut, the card shows from the first word of the call to action until 1.5 seconds after the last word, and for at least 2.5 seconds; the music runs under it, no caption shows over it, and it [holds still](editor.md#motion). To turn it off, make the last scene another kind under **Scene kind**: the cut then ends with the narration. Making it **End card** again brings the card back with the design you saved.

<a id="redraw"></a>
## Drawing again

**Draw again** makes a new image from the scene's prompt, its place, its people and the other images of the video as they are now. The new image waits beside the current one: **Use new image** replaces it, **Keep current** throws the new one away. Until you choose, the scene reads **Review** and the stage says how many wait.

The [picture check](ai-reviews.md#pictures) has the model of your AI checks look over the drawn pictures. A scene with a note reads **To look at**, and the notes stand under its picture. It is one more opinion: it draws nothing and changes nothing.

<a id="chat"></a>
## Adjusting with AI

**Adjust with AI**, under the scene's image, opens the scene's chat: beside the scene in the inspector, or where you chose in [Settings › Appearance](settings.md#chat-placement) (a dock at the bottom, or a floating box next to the scene). Write what should change, in your own words: *make the cup on the table white*, *close her eyes*, *warmer light*. The text model looks at the image and the scene and answers with what it understood, in the language of the app:

- When the request is clear, it proposes **Edit this image**, with the price of the edit and the English instruction the image model gets. **Apply** edits the current image and keeps everything else: the image goes to the model as a reference, with only the change asked for.
- When it is not (which of two cups?), it asks, and you answer in the chat.

Sending pays only for the text model's reply, at the price on **Send**; nothing is drawn until you apply an option, and past a budget Bardo asks first, as for **Draw again**. The edited image waits beside the current one like any [new image](#redraw): **Use new image** replaces it and makes the edit part of the scene's prompt, so drawing the scene again keeps it; **Keep current** leaves the scene as it was, and the option can be applied again. An option proposed for an image the scene no longer shows does not apply: send the request again. While a new image waits for review, no option applies: use it or keep the current one first. Like the price of **Draw again**, the price on **Apply** includes the portraits the scene does not have yet, which are drawn first.

On the [Clips](clips.md#chat) stage the same chat adjusts the scene's clip: an edit of the clip itself, a new clip with a different motion, or an edit of the image and a new clip from it. The chat stays with the scene while the plan does, also after [fitting it](#fit) to a new narration; planning the scenes again takes it away. A request you typed and did not send [is kept](projects.md#unsaved): close the chat or open another video, and a notice on the stage brings you back to it. At the bottom and floating, the chat follows the scene you pick in the grid or the table, so it always speaks of the scene in the inspector. Replies follow the **Scene chat** [template](templates.md). A scene Bardo composes from the product's own image (an [ad's product shot](#ad)) has no chat: no model changes it.

<a id="cast"></a>
## People who come back

When the same person appears in more than one scene (the chef, the detective), the plan lists them once with a fixed look: sex, age, skin tone, hair, build and clothes. Before the first scene that shows them is drawn, the picture model draws their **reference portrait**, and every scene with them is drawn with that portrait and their look, so they keep the same face from scene to scene. The portrait is billed like a scene image, and the estimate counts it.

A scene that shows someone who comes back lists them under **People in this scene** ([show me](bardo:show/videos/scenes#who-appears)), with the portrait. **Edit look** changes the description; the portrait no longer matches it, so it goes, and the next scene drawn with that person draws a new one first. **Draw portrait again** makes a new portrait from the same look. Scenes already drawn keep their image either way, and Bardo marks them: a scene whose image was drawn with an older portrait of someone in it, or without their portrait, reads **Older reference** and says so when you pick it, and the stage counts them under **Scenes showing an older face or object**, on the Clips stage too, so you see it before paying to animate one. **Draw them again** there draws all of them in one job, after showing what it costs; each new image waits for review beside the current one. While an image shows an older face, the next scenes are not drawn from it: only images that match the portraits hold the others together. They are not counted as missing images, so **Generate N images** leaves them alone.

Bardo does not draw a scene without the portrait of everyone in it who comes back: the image would be paid for and show another face. When a portrait cannot be drawn (the provider declines it, for instance), the person says why, the scenes that show them are left undrawn and say they wait for the portrait, and the other scenes are drawn as usual; the job's failure lists the scenes that wait. A portrait whose file can no longer be read is let go the same way: the person has none again, and it is drawn like any missing portrait the next time. Once one portrait a scene needs has failed, Bardo does not buy the other portraits that scene needs in the same job. Draw the portrait again, after editing the look if the provider declined it, then draw the scenes, or retry the job, which does both. If you would rather go without a portrait for a person, **Draw without a portrait**, offered for everyone, has their scenes drawn from the description alone: the person reads **No portrait**, no portrait is drawn, sent or billed for them, their face may change from scene to scene, and the scenes that waited for their portrait no longer do. **Use a portrait** takes that choice back, and the images drawn without one then read **Older reference**.

**Save to World** and **Save to global library**, under a person who comes back, keep them as a [character](world.md#save) with the portrait, for other videos to pick. A person who is a character reads **From the world**.

<a id="sheet"></a>
## Three-view sheet

A portrait shows a person from the front only, so a video model that turns them around has to guess the rest. **Draw sheet**, under **Three-view sheet** on a person who has a portrait, draws them once more from that portrait: the whole body from the front, the whole body from the back and a close view of the face, side by side in one wide picture. It is one picture of your picture model, billed like a scene image: the button says its price, past a budget Bardo asks first, and no other job ever draws one.

The sheet changes nothing in the scene images, which keep being drawn with the portrait. It goes with the [clips](clips.md#references) of the scenes drawn with that portrait, in the portrait's place, and only to the video models whose providers document reference pictures; every other model gets what it always got. A person with a sheet shows it there, under the portrait's buttons. **Draw sheet again** makes a new one in its place, and **Remove sheet** lets it go for free, so the next clips go with the portrait again.

A sheet belongs to the portrait it was drawn from: when the portrait is drawn again or the look is edited, the sheet goes with it, and a new one is drawn only when you ask. A person drawn without a portrait has no sheet, and neither has an object that comes back, whose picture already shows it alone. A language version of the video starts without sheets.

<a id="props"></a>
## Objects that come back

When the same object is shown in more than one scene (a cup, a lantern, a notebook), the plan lists it once, at most four per video, with a fixed description: what it is, its shape and size, its materials, its colors and any markings. Before the first scene that shows it is drawn, the picture model draws its **reference picture**: the object alone and whole, against a plain background, in the video's visual style. Every scene that shows it is drawn with that picture and that description, so the cup in the last scene is the cup of the first one. A scene is drawn with at most three of these pictures. The picture is billed like a scene image, and the estimate counts it. An object that belongs to a place and never moves (a counter, a wall clock) is part of the place's description instead.

A scene that shows an object that comes back lists it under **Objects in this scene**, with its picture, and everything said above for people holds for it: **Edit description** drops the picture, **Draw picture again** makes a new one, the scenes drawn with an older picture read **Older reference**, a scene is not drawn without the picture of an object it shows, and **Draw without a picture** has the object drawn from the description alone, so it may change from scene to scene (**Use a picture** takes that back). **Save to World** and **Save to global library** keep it as a World [object](world.md#save) with its picture, for other videos to pick.

An object you created in the [World](world.md) and picked under **Who appears** is not listed again here: it already goes with its own picture. Plans made before objects came back have none; **Plan again** finds them.

<a id="same-place"></a>
## The same place from scene to scene

When more than one scene happens in the same place (the kitchen, the control room), the plan lists the place once with one fixed description: what it is, its period, its main objects, the time of day, the light and the colors. A scene that happens there shows it under **Place**. A scene somewhere no other scene happens has none, and describes its place in its own prompt.

Every image is drawn with other images of the video, which the picture model receives as references next to the prompt:

- **A scene in a place already drawn** gets the place's description, the first image drawn there and, when the scene right before it is in the same place, that image too, so it continues from it: the same room, light and time of day, seen from another angle.
- **The first scene of a place** gets the place's description and the video's first image, only to match how it is rendered (the medium, the line, the level of detail). **A scene in a place of its own** gets that image too.

The very first image has nothing to follow, so it sets the look of the video. A scene drawn again follows the images the video has at that moment, the first scene included, so drawing one scene again keeps the look of the others. An image waiting for your review is not a reference yet: accept it, and the scenes drawn after it follow it. References cost nothing extra to speak of: an image costs the same with or without them. A large image goes as a smaller copy (a JPEG of the same size), which Bardo keeps beside it in the project folder.

**Edit place** changes the description for every scene of the place; a place you changed is marked **Edited**. Scenes already drawn keep their image: draw them again to use the new description. The images drawn from the old description stop holding the place together, so draw the place's first scene again, accept the new image, and the scenes drawn after it follow it. A place cannot be edited while images are being drawn. If you rewrite a scene's prompt so that it no longer names its place (the name as whole words, with or without "the"), the scene leaves the place and is drawn without it.

A plan keeps at most eight places, the ones with the most scenes; a scene in any other carries the description in its own prompt. Scenes planned before places existed have none; they still get the video's first image for its look. **Plan again** gives them places. A scene plan [template](templates.md) you edited yourself gets places too, but not the default template's storyboard rules (one story in order, staying in a place for several scenes).

<a id="style"></a>
## One style for the whole video

The video's [visual style](projects.md#style) is added by Bardo to every scene image and every portrait, in the same words each time, after the scene's people and place. With **From the channel's notes**, nothing is added and the look is whatever the scene prompts say. A learned style with Visual on adds its render line instead: its [learned look](styles.md#learned-look) works the same way, and a changed render line counts as another style here.

Changing the style, on the project or on its channel, leaves the images as they are. The [attention line](projects.md#attention) then says how many there are, and **See all** opens **Scenes in another style**:

- **Draw them again** draws every one of them in the current style, after showing what it costs. A person's portrait in the old style is drawn again first, once, and counted in the estimate; it takes the place of the old one, so going back to the earlier style draws it once more and the person can come out a little different from the scenes already drawn. Each new image waits for review beside the current one, like any scene drawn again.
- An image in another style is never sent as a reference, so it cannot pull the next images back to the old look. The first scene drawn in the new style is drawn from its prompt, its place and its people alone; the ones after it go by the new images, even while those wait for review.
- Drawing a single scene again does the same for that scene. The scenes drawn after it follow its new image.

The scene prompts themselves were written for the style the video had when it was planned. If they name another look (a plan made from the notes often does), **Plan again** rewrites them for the new style; that discards the images, so do it before drawing.

<a id="filter"></a>
## All or pending

Above the scenes, **All** shows every one and **Pending** only those with something left: an image to draw or to review (at the Clips stage, a clip to make or to review). Each tab says how many it holds.

<a id="fit"></a>
## After a new narration

When the narration is made again, the scenes' times no longer match and the stage reads **Out of date**. Until the scenes match the narration again, Bardo makes no image or clip for them, since it would be timed for a narration that is gone: the buttons that pay for one are off and say why, and a job run again from the Jobs panel stops without sending anything new. A clip that was already sent to the provider is still collected and kept.

If the new narration reads the same text the scenes were planned on (the script did not change), the stage's bar offers **Fit to the narration** first. It keeps every scene with its prompts, people, places, images and clips, and reads when each one starts and ends again from the new narration. It costs nothing. A scene that now runs longer than its clip holds the clip's last frame (a clip made [slowed to fit](clips.md#stretch) first slows further, as far as its limit goes), and the cut in the [editor](editor.md) starts over from the rough cut on the new times, as after any new narration.

The two wait for each other: while a narration is being made, scenes cannot be planned, drawn or animated, and while scenes, images or clips are being made, a new narration waits for them.

<a id="replan"></a>
## Planning again

When the script changed too, the new narration reads other text and the scenes cannot be fitted to it: **Plan again** replaces them with new ones. If they already have images or clips, Bardo asks first, since planning again discards those files; it also asks, and says how many, when there are composed scenes you made or edited by hand. A prompt you were editing and did not save goes to no new scene: a notice keeps it, to copy or discard. So does a composed scene's form with edits you did not save; **Copy** takes its texts, one to a line. What you typed on a custom scene is kept in a notice too. **Plan again** is also there whenever you want a new storyboard for the same narration.

<a id="place"></a>
## Placing the scenes on a version

A [version in another language](script.md#versions) starts with the original's scenes, still on the original's times. Once its own narration is made (generated or imported), the stage reads **Scenes to place** and its bar offers **Place scenes on this narration** first. Each scene keeps its image, clip and prompts and moves to the new time of the sentence it started at; its text becomes the new narration's words. Sentences are found by matching the words of the adaptation with what was narrated, so editing the script first is fine.

Placing also builds the version's cut from the original's: each scene's framing, motion and transition, the scenes it left out, the caption style and highlight, the mix and the frame shape. Music and SFX move to the same point of the narration (music keeps its start and end on the words, an SFX its length). Captions come from the new narration. Splits and trims inside a scene, imported footage placed by hand and edited caption text are not carried; redo them in the [editor](editor.md).

Scenes stretch or shrink with their sentences. **Worth a look**, in the [attention line](projects.md#attention), lists the scenes that now run past their clip (the clip holds its last frame), those that grew by more than half or shrank by more than a third, and those the version does not narrate, which are left out of the cut. After a new narration, placing is offered again, and until the scenes are placed no image or clip is made for them; **Plan again** replaces the scenes as in any project.
