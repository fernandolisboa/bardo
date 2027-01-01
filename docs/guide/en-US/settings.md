---
id: settings
title: Settings
group: reference
place: settings/appearance
tour: appearance
---

# Settings

[Settings](bardo:go/settings/appearance) keeps what Bardo needs from you once, and how it looks. Each setting belongs to your Bardo profile and is saved as soon as you change it. [Show me Appearance](bardo:tour/appearance).

<a id="tabs"></a>
## The places of Settings

Settings is a list of places in five groups at the side of the screen, and the place you pick beside it. ↑ and ↓ move in the list, and Enter or Tab goes into the place.

**General**

- **Appearance**: the interface style, the mode and the themes, the accent, the density, the interface size, the sidebar, the start screen, how scenes are shown and where the scene chat opens, below. The choices tried most often are also one click away on every screen, behind the [Appearance button](#appearance-button) of the title bar.
- **Language and help**: the interface language, the model that answers Ask Bardo and the hints. See [Language and help](language-and-help.md).
- **Storage**: the base folder, where new projects get their folder. See [Storage](storage.md).
- **Backup**: backing up your work, the weekly automatic backups and restoring. See [Backup and restore](backup.md).
- **About**: Bardo's version, updates, the FFmpeg it ships, the third-party notices, the diagnostics export and the test jobs. See [About Bardo](about.md).

**AI**

- **Keys and plans**: one key per AI provider, kept in Windows Credential Manager, and the plans you sign in to instead of a key. See [Your API keys](api-keys.md).
- **Who does the work**: who writes, checks, researches, draws, transcribes and ranks, and whether a key or a plan pays. See [Choose who does the AI work](ai-providers.md).
- **Checks**: when Bardo says something about reused material, excerpts, variety and pace. See [Checks settings](checks-settings.md).

**Production**

- **Dossier**: how a dossier is researched, and the licenses its found media may have. See [Dossier settings](dossier-settings.md).
- **Media banks**: where a dossier's media is searched. See [Media banks](media-banks.md).
- **Motion guides**: which renderers draw motion guides and which one draws by default. See [Motion guides](motion-guide-settings.md).
- **Custom scenes**: which browser films custom scenes, and its test. See [Custom scenes](custom-scene-settings.md).
- **3D scenes**: the Blender that draws [3D scenes](scenes.md#3d), its test, and the card that draws. See [3D scenes](3d-scene-settings.md).

**Publishing**

- **Networks**: the apps Bardo signs in to YouTube, Instagram and TikTok with. See [Network app credentials](app-credentials.md).
- **Publishing**: whether scheduled Reels go out while Bardo is closed. See [Publishing while Bardo is closed](background-agent.md).
- **Metrics**: when your posts' numbers sync by themselves. See [Syncing metrics](metrics-sync.md).

**This project**

- **This project**: the open project's own keys and budgets. See [A project's own keys](project-keys.md).

<a id="search"></a>
## Search settings

The field over the list searches every option by its name, not only the places: type *density*, *voices* or *claude route*. A word finds an option by what it is called, by its place, or by what it is for; accents and capitals do not count. Pick a result, or press ↓ and Enter, and its place opens at that option, with a ring around it for a moment; a key's row opens too. Esc clears the search and brings the list back.

<a id="narrow"></a>
## In a narrow window

Where a place would be left with too little room beside the list, the list is a page of its own: a place opens over it, and the arrow before the place's name in the header goes back to the list, as Esc does. A link to a setting opens its place directly.

<a id="forms"></a>
## Inside a place

Each place has its own tour: **Tour this screen** in the help menu (the **?** in the header), or Shift+F1, starts the one of the place you are in.

A place is a form in groups: a group's name in small capitals, then its fields, side by side in two columns when there is room and one under the other when there is not. **More in the guide**, beside a group's name, opens the section about it. The line under a field says what the choice you made does; where a setting needs more words than its name, point at the name to read them. A number is typed: Enter, or leaving the field, saves the nearest one the setting takes. When a change could not be saved, a notice over its field says why. What the provider keys, the plans, the networks' apps and the interface style are is in the help button's menu, at the top of the screen. An info mark stays where a choice sets what a later click costs. In Appearance, **Theme** holds the mode, the themes and the accent; **Room on screen** the density, the interface size and the sidebar; and **As you work** the scenes view, the start screen and the scene chat.

<a id="interface-style"></a>
## Interface style

The interface style decides where every screen places its parts and the shape they take; the screens do the same things in every interface style, and the [theme](#theme) colors them.

- **Bancada**: a studio tool for long sessions. A sidebar with the project's places and the global library, and the details beside what you pick.
- **Palco**: the picture in front, in the open project's color. The navigation and the details are cards that float over a ground lightly tinted with the [accent](#accent), buttons are round, a stage's actions sit at the end of the row of stages, and a video's scenes show as a gallery. Videos and the Overview show cards with each video's picture. Where the row gets short, the stages other than the one on screen show as their marks; point at one to read its name.
- **Caderno**: the video as a document read from top to bottom. No panels and no cards: rules and white space, in Instrument Sans. The navigation is a column of names with no icons, with a dot before the place you are in; in a narrow window it folds into a menu button at the window's top left, which opens it over the screen until you pick a place, press Esc or click beside it. Tab and ↑, ↓ move among its places, and Enter opens one. A page's text keeps to a column that reads well (680 px), and tables such as Costs take the room there is. A video's scenes show in the [reading view](scenes.md#view): the scene you pick opens where it is. Videos and the Overview show each video as text beside its picture.

The same video's scenes in each interface style, in the Paper theme:

![Bancada: the scenes as a table, with the picked scene's details beside it](../images/style-bancada-en.jpg)

![Palco: the scenes as a gallery of cards on a ground tinted with the project's color](../images/style-palco-en.jpg)

![Caderno: the scenes as reading, a column of text with each scene's picture at its right](../images/style-caderno-en.jpg)

More interface styles will join them here. Switching keeps the screen and the selection you are on, and a tour running at the time goes on in the new style.

Bancada takes the place of the two earlier layouts, Workspace and Studio. A profile that used either opens in Bancada with its theme, and one that used Studio keeps its scenes as a table ([Scenes view](#scenes-view)). What Studio's status bar showed stays in sight: the jobs running, as a line at the right of the title bar, and the month's spending, at **Costs** in the sidebar, with the budgets in its tooltip ([Finding your way](overview.md#navigation)).

Bardo's window goes down to 640 × 600, half of a laptop screen at 150 % scale, so it fits beside another window. A narrower window makes room rather than cut anything. Under 1200 px wide, the summaries beside a screen go under it and the details beside what you pick narrow. Under 960 px, the sidebar becomes a column of icons (point at one for its name), the jobs line leaves the title bar for the **Jobs** icon's tooltip, the Jobs panel opens over the screen rather than beside it, and the details no longer stand beside the list: a place opens on its list, and they lie over its right side once you open them with their button in the bar above it (**Suggest ideas…** on Ideas, **Research…** on Research, **Scene details** on Scenes and Clips) or pick a scene. **Close the details** or Esc puts them away. Each place stays as you left it until you close Bardo. The editor works at any width: in a narrow window its bin tabs, tools and transport go onto more lines, but its picture has the most room in a wide window.

From 1200 px wide, the Overview, Videos, Costs, Performance and a channel's network accounts fill the window, and so do a video's scenes in the reading view. From 1600 px, World's list and the highlights of a video fill it too, and Videos shows cards in every style. A form with several groups (a character, a product, a channel, a narrator, most places of Settings) puts them in two columns from there. What you read, as a script or this guide, keeps its width and stands in the middle.

<a id="follow"></a>
## Mode

**Mode** says which of your two themes shows: **Light**, **Dark**, or **Windows**, which switches between them when Windows switches between its light and dark mode (the line under the choice says which one Windows is in now). You pick one theme for the light mode and one for the dark mode, under it; changing the mode never changes either.

A profile from before the mode existed keeps what it had: one that always showed the same theme opens in that theme, in its mode, and one that followed Windows still does, with the same two themes.

<a id="theme"></a>
## Theme

Ten interface themes, each checked for text contrast (the card says which WCAG level it meets):

| Kind | Themes |
| --- | --- |
| Light | Paper, Sand |
| Dark | Graphite, Slate |
| High contrast | High contrast light, High contrast dark |
| Terminal | Black Gold, Brass, Phosphor (dark), Phosphor Light |

A light or a dark theme is colors only: its font and the shape of its corners come from the [interface style](#interface-style) (Bancada draws in Geist, with figures of one width so they line up; Palco in Barlow, with titles in a condensed cut of it; Caderno in Instrument Sans). The terminal themes draw everything in a monospace font with square corners, and the high contrast themes keep the Windows font and thicker outlines, in every interface style. The themes are cards under **Light** and **Dark**, five to a row or, in less room, three and two ([show me](bardo:show/settings/appearance#appearance-theme)): a click makes a theme the one of its mode, and it shows at once when that mode is the one showing. The arrow keys move among the cards, and Enter or Space picks one.

<a id="accent"></a>
## Accent

The accent is the color of a screen's main button, the selected row and tab, the links and the switches that are on. Three ways to choose it ([show me](bardo:show/settings/appearance#appearance-accent)):

- **Automatic** (the default): the theme's own accent in Bancada; the open project's color in Palco, which also tints its ground with it; the theme's own in Caderno.
- **The open project's**: the color of the open project, so each project looks like itself. With no project open, the theme's own accent shows.
- one of the **eight colors** a project can have, each named when you point at it or reach it with the keyboard.

Every color is drawn for the theme it is shown in, so text on it and beside it keeps its contrast, and it never looks like a warning or an error. The focus outline, the warnings and the errors keep their own colors. The high contrast and terminal themes bring their own accent: under one of them the control shows that accent alone and says so, and your choice is kept for the other themes.

<a id="density"></a>
## Density

How much room rows, fields, buttons and the space between them take ([show me](bardo:show/settings/appearance#appearance-density)): **Compact** fits more on the screen, **Comfortable** is the default, **Spacious** gives each thing more air. Text keeps its size in all three, and so do pictures and the editor.

<a id="interface-size"></a>
## Interface size

How large text and spacing are drawn, together ([show me](bardo:show/settings/appearance#appearance-size)): **90%**, **100%** (the default), **110%** or **125%**. Everything follows: text, rows, fields, buttons, the sidebar and the miniatures in lists. Two things keep their size: a picture shown for you to review (a scene in the gallery, a preview) and the editor, which stays at 100% under a title bar that follows your choice. No text is ever drawn under 11 px, so at 90% the smallest captions stay as they are while the rest shrinks.

A larger size needs a larger window, since each thing takes more room: Bardo places a screen by the room the window has at your size, so at 125% a window 1200 px wide is arranged like one 960 px wide at 100%. In a window too small for a size above 100% (under 704 × 616 px for 110%, under 800 × 700 px for 125%) Bardo shows the largest size that fits, says so under the choice, and goes back to yours when the window grows. Your choice stays saved meanwhile. [Search or go to](what-bardo-is.md#search) offers each size by name, and the [settings file](backup.md#settings-file) carries the choice.

<a id="sidebar"></a>
## Sidebar

Whether the sidebar shows its places by name or as a column of icons ([show me](bardo:show/settings/appearance#appearance-sidebar)):

- **Automatic** (the default): whole from 960 px of window, icons only in a narrower one.
- **Always whole**: by name in any window. In a narrow window the screen beside it gets what is left.
- **Always collapsed**: icons only in any window, so the screen gets the room. Point at an icon for its name.

In Caderno, a collapsed sidebar is a menu at the top in place of the icons.

<a id="scenes-view"></a>
## Scenes view

How the Scenes and Clips stages show a video's scenes, in every video:

- **The interface style's**: the view the interface style brings with it. In Bancada, the table; in Palco, the gallery; in Caderno, reading.
- **Table**: one row per scene, with its picture, time, narration and image prompt, and the image, clip, model and cost in columns.
- **Gallery**: one picture per scene, in the video's shape, with its number, time and narration under it. In the narrowest window it gives way to the table.
- **Reading**: one row per scene, with its time, its narration over its prompt and a small picture. The scene you pick opens where it is, with its details, and no panel shows beside the scenes. From 1200 px wide the scenes take the width of the page. In the narrowest window it gives way to the table.

Both stages have the same choice above the scenes ([Scenes](scenes.md#view)). In the table and the gallery the picked scene opens beside the scenes, in reading where it is, and ↑, ↓ and Enter work the same in all three ([Keyboard shortcuts](shortcuts.md#lists)).

<a id="start-screen"></a>
## Start screen

Where Bardo opens ([show me](bardo:show/settings/appearance#appearance-start-screen)): on the **Overview** (the default), or on the **last video open**, at the stage it is at. If that video is gone (deleted, archived, or in a project that is not the open one), Bardo opens on the Overview. After a backup is restored Bardo opens on what the restore needs from you, whatever is chosen here.

<a id="chat-placement"></a>
## Scene chat

Where **Adjust with AI** opens the [scene chat](scenes.md#chat), on the Scenes and Clips stages:

- **Beside the scene** (the default): in the scene's details, under its image or clip, so what is being changed stays in sight.
- **At the bottom**: a dock under the scenes, as wide as the screen, with a picture of the scene on its left. Drag its top edge to make it taller or shorter; **Back to the scene** closes it.
- **Floating**: a box over the screen next to the scene you picked, which moves with your pick. Drag its top bar to put it anywhere: then it stays there while you pick other scenes, until you close it.

At the bottom and floating, the chat follows the scene you pick, so picking another scene shows that scene's chat. The chat's header has the same choice, in the menu beside **Back to the scene**, and either place saves the choice for your profile. In a small window (under 960 pixels wide or 700 tall) the dock and the box would cover the scenes, so the chat shows beside the scene and says so; making the window bigger puts it back where you chose.

<a id="appearance-button"></a>
## The Appearance button

In the title bar of every screen, and over the editor, the **Appearance** button ([show me](bardo:show/settings/appearance#appearance-button)) opens a small panel with the choices tried most often: the interface style, the mode, the theme of the mode showing, the accent and the density. Each choice applies at once and is saved; the panel stays open so you can try another, and the screen under it keeps its place, its selection and whatever you were typing. Its last line, **All options in Settings › Appearance**, opens this place. [Search or go to](what-bardo-is.md#search) opens the panel too, and offers each of its choices by name. In a window under 960 px wide the button shows its icon only.

With the keyboard: Tab reaches the button and the groups of the panel, the arrow keys move inside a group, Enter or Space picks, and Esc closes the panel and returns to the button. Over the editor the panel says **The editor keeps its own look**: the editor draws in its own darker colors in every theme.
