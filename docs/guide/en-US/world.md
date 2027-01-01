---
id: world
title: World: characters, places and objects
group: production
place: world
tour: world
---

# World: characters, places and objects

The **World** holds what comes back across your videos: characters (a grandmother who narrates the family stories, a detective, a mascot), places (her kitchen, the detective's office) and objects (a motorbike, a guitar, a pocket watch). Each has a fixed appearance, notes that always or never hold, and a **reference picture** per look, so every video that picks it shows the same face, room or thing. The project's world lives on [World](bardo:go/world); what every project can pick lives on the [global library's World tab](bardo:go/library/world). Writing and editing costs nothing; drawing a picture is paid, and shows its cost first. [Show me the screen](bardo:tour/world).

<a id="kinds"></a>
## Characters, places and objects

The screen has one tab each for **Characters**, **Places** and **Objects**. They share the same form (name, appearance, notes) and the same pictures, with these differences:

- A **character** is always an original person, never a real one. Its pictures are portraits, and it lists its [belongings](#belongings).
- A **place** is where scenes happen. Its appearance is called **Description** (layout, light, materials) and its pictures are wide, in the shape of a landscape frame. A scene set in a picked place is drawn with its picture.
- An **object** is something scenes show. It may [belong to a character](#belongings). A scene that shows a picked object is drawn with its picture when it has one for the video's look, from its description otherwise.

A name is unique per kind: a place and an object may both be called *Rosa's*.

<a id="characters"></a>
## Your characters

The list holds the items of the open tab, of the open project (or of the global library, on its tab). **New character**, **New place** or **New object** opens an empty form; picking an item opens it for editing, under its own name and the number of videos that use it, with its [reference pictures](#pictures) first. Archived items are hidden until you tick **Show archived**, in the **⋯** menu of the header. An item's name is unique among the items of the same kind and the same owner, archived ones included, ignoring case: a project and the global library may each have a Rosa.

<a id="appearance"></a>
## Appearance and notes

- **Name** (required): at most 60 characters. The scene plan calls the character by this name.
- **Appearance** (required): face, hair, build and clothes, at most 1,500 characters. Every reference picture is drawn from this text, and the scene plan copies it as it is into the cast.
- **Always** and **Never**: what always holds (carries a red umbrella) and what never happens (never speaks on screen), at most 1,000 characters each. The scene planner reads them in every video that picks the character.

The same fields hold for places and objects. A new **appearance** drops the item's reference pictures in every look and the portraits of the videos that show it, since they no longer match. Before saving, Bardo says which looks and how many videos: **Save and drop them** confirms. Each picture is drawn again, and paid again, the next time it is needed. A new name or new notes keep the pictures. [Pose sheets](#poses) stay in use whatever changes.

<a id="belongings"></a>
## Belongings

An object can belong to a character: on the object, **Belongs to** names the character, or **Nobody**. It is saved as soon as you choose. A project's object may belong to a character of the project or of the global library; a global object only to a global character. The character's form lists its **Belongings**, and the scene planner reads them with the character.

On [Who appears](scenes.md#who-appears), picking a character offers its belongings first under **Belongings of the picked characters**. A belonging is never picked on its own: you add the ones this video shows.

<a id="pictures"></a>
## Reference pictures

A reference picture is the character's portrait, or the place's or object's picture, in one **look**: a style of the catalog (photo, cartoon, manga and so on), **a channel's notes**, kept by the channel and the text of its aesthetic notes, or a learned style's [learned look](styles.md#learned-look), kept by its render line's text. Each picture has its own record of how it was made (provider, model, prompt, when, and whether a video drew it, you drew it here, you saved it from a video's cast or you imported it), and lives in the project's `World` folder, or in `Global\World` under the base folder for the global library. They come first in a saved item, over its name and appearance, or beside them in a window wide enough for two columns. Over them, one line of pictures shows, with every one that waits for review; **Show all** opens the rest.

- **Before the first scene that needs it**: a video that shows the character in a look with no picture draws one before that scene, as it does for any [person who comes back](scenes.md#cast), paid under that video. The picture is then kept in the world.
- **On demand**: pick a look and press **Draw picture**, which says its price. The new picture waits for review: **Keep** makes it the one videos in that look use, replacing the earlier one, and **Discard** throws it away. It is paid under the character's project; a global character's under no project.

<a id="import"></a>
## Importing a picture

A place's or an object's picture can also be **imported**: pick the look, press **Import picture…**, confirm that you may use the picture in your videos and that it shows no real person, then **Choose picture…** (PNG, JPEG or WebP, within the limits of a [product image](products.md#pictures)). It becomes the kept picture of that look at once, replacing the one there, and keeps your confirmation with its time. Importing costs nothing. A character's portrait cannot be imported.

<a id="reuse"></a>
## Reusing a picture

Every later video in the same look gets the kept picture for free: the estimate does not count it and no paid call is made. Other notes on a channel are another look, so they draw a new picture. Deleting the video that first drew a picture leaves the picture. **Remove** drops a kept picture; the next video in that look draws a new one.

<a id="poses"></a>
## Pose sheet

A character can also have a **pose sheet**: the same person drawn as a few poses on a see-through ground, some of them with the mouth open. It is made for [composed scenes](scenes.md#composed), so a character of yours can stand in them with one face from scene to scene. The **Character** design [shows it](scenes.md#composed-character), changing pose on the words you pick, for free, and the scene plan [can propose it](scenes.md#composed-proposed) once two poses are in use and the character is in **Who appears**. There is one sheet per look, chosen in **Look**, below the form of a saved character, or below its reference pictures in a window wide enough for two columns.

A sheet is drawn in three steps. Each button shows its price first, and each picture waits for you: **Keep** puts it in use, **Discard** throws it away.

1. **First pose**: at rest, from the knees up. It is drawn from the character's appearance, and from the picture kept for that look when there is one. Every other picture copies its face, so it is drawn alone.
2. **Poses**: Bardo offers explaining, pointing, thinking, surprised and doubtful, and ticks the three most useful. **Describe a pose…** adds one of yours, with a name (40 characters) and a gesture (300 characters). A sheet holds up to 12 poses.
3. **Mouths**: a little open, wide open and rounded, for each pose that should speak. The first two are enough. A pose with no mouths stays silent. Mouths were only tried on faces turned to the viewer, and the step says so when a ticked pose may look away.

<a id="poses-review"></a>
## Reviewing and redoing poses

While a pose waits for you, a line under the character's name says so (*1 pose waiting for you*), with a button per pose. The button of the one that has waited longest is the screen's main one: it takes you to the picture, where **Keep** and **Discard** are.

Pick a pose to see it large. It opens on the first mouth that waits for you. Choose another to see it still, or **See it speak** to watch them move.

- **To review**, **In use**: a picture that waits for you, and the one the sheet holds. **Keep all** keeps in one click the waiting pictures that carry no mark and replace nothing.
- **Marks** tell you where to look and lock nothing: a pose of another size than the first one, a pose drawn from an older first pose, and a mouth whose change was not one clear patch.
- **Refused**: the provider would not draw it, which happens at random with harmless requests. **Try again** often passes.
- **No answer**: the picture may have been drawn and charged, but it never arrived. Bardo never sends it again by itself.
- **Keeping it composes n scenes again**: the composed scenes that show the picture in use follow the new one, for free. A video that was published or exported keeps what it went out with.
- **Draw again…** puts another picture beside the one in use, and you choose. A mouth is a patch of its exact pose, so replacing a pose drops its mouths; Bardo says what drawing them again costs before you pay for the pose. After the first pose is replaced the others stay, marked, and **Draw them again** redoes them.
- **Remove…** drops a pose with its mouths, or a mouth alone. The first pose goes only with the whole sheet. While a composed scene of a video that is not archived shows what you would remove, Bardo refuses and names the videos.

If you cancel a step, or it fails midway, what was drawn stays: starting it again draws only what is missing. Everything is paid under the character's project, under **Pose sheet** in [Costs](costs.md).

<a id="poses-model"></a>
## The model of a pose sheet

Poses need a see-through ground, which only some picture models give. **Model** lists those Bardo offers while no first pose is in use; the first pose you keep settles the model for the whole sheet, since another one would draw another face.

- **Nano Banana 3**, Google's, on your [Gemini key](get-api-keys.md#gemini), is where every sheet starts. It was tried with several characters and kept their face, clothes and size from pose to pose.
- **GPT Image 2.6 Sunburst** and **Flare**, OpenAI's, at standard quality, on your [OpenAI key](get-api-keys.md#openai). Both are marked *not compared yet*: nobody has compared them with the first one at keeping a character the same. Look closely at the first pose and at one more before you draw the rest. The mark stays beside **Drawn with** once the pose is in use.

The price by each button follows the model. To change the model of a sheet in use, remove the sheet. The [picture model](ai-providers.md#pictures) that draws everything else stays as you chose it, and the section says so when Bardo does not offer that one for poses. If the model of a sheet stops being offered, the sheet stays in use, and adding to it asks for another first pose.

Editing the **appearance** leaves the sheets in use, marked as drawn from an older description. Copies, project packages and backups carry them; a linked copy shows its original's and draws none. An item file (`.bardo-item`) leaves them out, since their pictures are too large for it.

<a id="archive"></a>
## Duplicate, archive and delete

These wait in the item's **⋯** menu, beside its title; **Save** stays at the foot of the form and lights up while the form has changes. While it is off, the line beside it says why (in a narrow window, the button's tooltip): nothing changed, or the name or the appearance is missing.

- **Duplicate** copies the fields, the kept pictures and the kept [poses](#poses) under a new name.
- **Archive** hides the item from [Who appears](scenes.md#who-appears); videos that already picked it keep it. **Restore** brings it back.
- **Delete** removes the item with its pictures and pose sheets. It is refused while a video in progress uses it, and the message names those videos: archive the item, or archive or delete those videos first. Videos that showed it keep their pictures; their cast member or place becomes one of the video's own, and its objects stop belonging to a deleted character.

<a id="sharing"></a>
## Sharing with other projects

In the item's **⋯** menu, beside its title, the sharing actions mark an item **Shareable** for your other projects, export a copy to one of them, make it global or save it to a file; **Import from another project** and **Open item file…**, in the same menu, bring one in. A linked copy follows every change of its original and its pictures arrive just after. See [Sharing between projects](global-library.md#sharing).

<a id="save"></a>
## Saving a video's person to the world

A person of a video's cast can become a character: on the [Scenes](scenes.md#cast) stage, **Save to World** keeps them in the project's world and **Save to global library** in the global library, with their portrait for the video's look. The video's person then is that character. An [object that comes back](scenes.md#props) is saved the same way, as an object with its picture.

<a id="save-place"></a>
## Saving a video's place to the world

A place of a video's plan can become a place of the world the same way: under the place of a scene, **Save to World** or **Save to global library**. The plan's place then is that place (it reads **From the world**) and is picked for the video. A plan's place has no picture of its own: its first picture is drawn when a video needs it.

<a id="save-dossier"></a>
## Saving a dossier's fiction to the world

A confirmed fiction person or place of a video's [dossier](dossier.md#save-to-the-world), such as one its story bible invented, can become a character or a place: on its entry, **Save to World** or **Save to global library**. Its text becomes the appearance or the description, and the video picks it while there is room for its kind. A real person of a dossier never can, nor a fiction person carrying a real person's name.

<a id="backup"></a>
## Backups and the settings file

[Backups](backup.md) carry the characters, places, objects and their pictures, imported ones included. The [settings file](settings.md) does not: it carries preferences, not your work. Deleting a project deletes its world.
