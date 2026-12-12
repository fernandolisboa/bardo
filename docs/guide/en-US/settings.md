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
## The tabs

The tabs run across the top of the screen and go onto another line when the window is narrow, every tab whole.

- **API keys**: the decision engine, and one key per AI provider, kept in Windows Credential Manager. See [Your API keys](api-keys.md).
- **Networks**: the apps Bardo signs in to YouTube, Instagram and TikTok with. See [Network app credentials](app-credentials.md).
- **Publishing**: whether scheduled Reels go out while Bardo is closed. See [Publishing while Bardo is closed](background-agent.md).
- **Appearance**: the interface style, the theme, the interface language, how scenes are shown, where the scene chat opens and the hints, below.
- **Metrics**: when your posts' numbers sync by themselves. See [Syncing metrics](metrics-sync.md).
- **Storage**: the base folder, where new projects get their folder. See [Storage](storage.md).
- **Backup**: backing up your work, the weekly automatic backups and restoring. See [Backup and restore](backup.md).
- **About**: Bardo's version, updates, the FFmpeg it ships, the third-party notices and the diagnostics export. See [About Bardo](about.md).

The tabs are one row under the header; the ones a narrow window has no room for wait in the **⋯** at its end. Each tab has its own tour: **Tour this screen** in the help menu (the **?** in the header), or Shift+F1, starts the one of the tab you are on.

Every tab is a form in groups: a group's name in small capitals, then its fields, side by side in two columns when the window has the room and one under the other when it does not. What explains a group stands under its name, and what explains a field under the field: a field you type in or pick from shows it while you are in it, a switch or a choice of buttons always. Where that line has more to say, it ends with **More in the guide**, which opens the section about it. When a change could not be saved, a notice over its field says why. What the provider keys, the plans, the networks' apps and the interface style are is in the help button's menu, at the top of the screen. An info mark stays where a choice sets what a later click costs. On Appearance, **Scenes and chat** holds the scenes view and the scene chat, and **Language and help** the interface language, the hints and Ask Bardo's model.

<a id="interface-style"></a>
## Interface style

The interface style decides where every screen places its parts and the shape they take; the screens do the same things in every interface style, and the [theme](#theme) colors them.

- **Bancada**: a studio tool for long sessions. A sidebar with the project's places and the global library, and the details beside what you pick.

More interface styles will join it here. Switching keeps the screen and the selection you are on, and a tour running at the time goes on in the new style.

Bancada takes the place of the two earlier layouts, Workspace and Studio. A profile that used either opens in Bancada with its theme, and one that used Studio keeps its scenes as a table ([Scenes view](#scenes-view)). What Studio's status bar showed stays in sight: the jobs running, as a line at the right of the title bar, and the month's spending, at **Costs** in the sidebar, with the budgets in its tooltip ([Finding your way](overview.md#navigation)).

Bardo's window goes down to 640 × 600, half of a laptop screen at 150 % scale, so it fits beside another window. A narrower window makes room rather than cut anything. Under 1200 px wide, the summaries beside a screen go under it and the details beside what you pick narrow. Under 960 px, the sidebar becomes a column of icons (point at one for its name), the jobs line leaves the title bar for the **Jobs** icon's tooltip, the Jobs panel opens over the screen rather than beside it, and the details lie over the right side of the list: they show when you pick an item, and their **Close the details** button, or Esc, puts them away until the next pick or until **Show the details**, the button left at that corner. The editor works at any width: in a narrow window its bin tabs, tools and transport go onto more lines, but its picture has the most room in a wide window.

<a id="follow"></a>
## Following Windows

**Follow Windows** switches between a light and a dark theme of your choice when Windows switches between light and dark mode. Pick both beside it.

<a id="theme"></a>
## Theme

Ten interface themes, each checked for text contrast (the card says which WCAG level it meets):

| Kind | Themes |
| --- | --- |
| Light | Paper, Sand |
| Dark | Graphite, Slate |
| High contrast | High contrast light, High contrast dark |
| Terminal | Black Gold, Brass, Phosphor (dark), Phosphor Light |

A light or a dark theme is colors only: its font and the shape of its corners come from the [interface style](#interface-style) (Bancada draws in Geist, with figures in Geist Mono). The terminal themes draw everything in a monospace font with square corners, and the high contrast themes keep the Windows font and thicker outlines, in every interface style. **Always the same theme** ([show me](bardo:show/settings/appearance#appearance-theme)) keeps the one you click.

<a id="language"></a>
## Interface language

The interface language sets Bardo's own words: the screens, the messages and this guide. On a new profile it follows Windows when Windows is in Portuguese, and is English otherwise. It does not change what Claude writes for a channel: that follows the channel's own language, set on [Channels](channels.md#market).

<a id="scenes-view"></a>
## Scenes view

How the Scenes and Clips stages show a video's scenes, in every video:

- **The interface style's**: the view the interface style brings with it. In Bancada, the table.
- **Table**: one row per scene, with its picture, time, narration and image prompt, and the image, clip, model and cost in columns.
- **Gallery**: one picture per scene, in the video's shape, with its number, time and narration under it. In the narrowest window it gives way to the table.

Both stages have the same choice above the scenes ([Scenes](scenes.md#view)). In either view the picked scene opens beside the scenes, and ↑, ↓ and Enter work the same ([Keyboard shortcuts](shortcuts.md#lists)).

<a id="chat-placement"></a>
## Scene chat

Where **Adjust with AI** opens the [scene chat](scenes.md#chat), on the Scenes and Clips stages:

- **Beside the scene** (the default): in the scene's details, under its image or clip, so what is being changed stays in sight.
- **At the bottom**: a dock under the scenes, as wide as the screen, with a picture of the scene on its left. Drag its top edge to make it taller or shorter; **Back to the scene** closes it.
- **Floating**: a box over the screen next to the scene you picked, which moves with your pick. Drag its top bar to put it anywhere: then it stays there while you pick other scenes, until you close it.

At the bottom and floating, the chat follows the scene you pick, so picking another scene shows that scene's chat. The chat's header has the same choice, in the menu beside **Back to the scene**, and either place saves the choice for your profile. In a small window (under 960 pixels wide or 700 tall) the dock and the box would cover the scenes, so the chat shows beside the scene and says so; making the window bigger puts it back where you chose.

<a id="tours"></a>
## Hints

Every screen, stage and Settings tab has a tour of its own, which never starts by itself. With **Offer tours on new screens** on, the help button of a screen reads **Tour this screen** until you take or skip its tour (in a window from 960 px wide), and the tour is marked **New** in the help menu; turned off, the button is always the **?** alone and the tours stay in its menu. **Reset tours**, in the help menu, shows every tour as never seen and offers the welcome tour again.

<a id="help-model"></a>
## Ask Bardo

Which model answers [Ask Bardo](ask-bardo.md): the **quick model** (the default), which answers in a few seconds for a fraction of a cent a question, or the **main model**, the one Bardo writes everything else with, slower and a few cents a question. Either is paid with the app's Claude key, and each question shows its price before you ask. [Show me](bardo:show/settings/appearance#appearance-help-model).
