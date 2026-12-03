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

- **API keys**: the decision engine, and one key per AI provider, kept in Windows Credential Manager. See [Your API keys](api-keys.md).
- **Networks**: the apps Bardo signs in to YouTube, Instagram and TikTok with. See [Network app credentials](app-credentials.md).
- **Publishing**: whether scheduled Reels go out while Bardo is closed. See [Publishing while Bardo is closed](background-agent.md).
- **Appearance**: the layout, the theme, the interface language, where the scene chat opens, the guided tours and the model that answers Ask Bardo, below.
- **Metrics**: when your posts' numbers sync by themselves. See [Syncing metrics](metrics-sync.md).
- **Storage**: the base folder, where new projects get their folder. See [Storage](storage.md).
- **Backup**: backing up your work, the weekly automatic backups and restoring. See [Backup and restore](backup.md).
- **About**: Bardo's version, updates, the FFmpeg it ships, the third-party notices and the diagnostics export. See [About Bardo](about.md).

Each tab has its own tour: **Tour this screen** in the header, or Shift+F1, starts the one of the tab you are on.

<a id="layout"></a>
## Layout

The layout decides where every screen places its parts; the screens do the same things in every layout.

- **Workspace**: a sidebar by pillar, and cards with the details beside them.
- **Studio**: denser, with tabs across the top, tables with the details below, and a status bar.

Switching keeps the screen and the selection you are on, and a tour running at the time goes on in the new layout.

Bardo's window goes down to 640 × 600, half of a laptop screen at 150 % scale, so it fits beside another window. In a narrow window the screens make room rather than cut anything: Workspace's sidebar becomes a column of icons (point at one for its name), the columns beside a screen narrow and the summaries beside it go under it, the Jobs panel opens over the screen rather than beside it, and Studio's tabs go onto more lines, a pillar at a time, every tab whole. The editor works at any width: in a narrow window its bin tabs, tools and transport go onto more lines, but its picture has the most room in a wide window.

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

The terminal themes draw everything in a monospace font with square corners. **Always the same theme** ([show me](bardo:show/settings/appearance#appearance-theme)) keeps the one you click.

<a id="language"></a>
## Interface language

The interface language sets Bardo's own words: the screens, the messages and this guide. On a new profile it follows Windows when Windows is in Portuguese, and is English otherwise. It does not change what Claude writes for a channel: that follows the channel's own language, set on [Channels](channels.md#market).

<a id="chat-placement"></a>
## Scene chat

Where **Adjust with AI** opens the [scene chat](scenes.md#chat), on the Scenes and Clips stages:

- **Beside the scene** (the default): in the scene's details, under its image or clip, so what is being changed stays in sight.
- **At the bottom**: a dock under the scenes, as wide as the screen, with a picture of the scene on its left. Drag its top edge to make it taller or shorter; **Back to the scene** closes it.
- **Floating**: a box over the screen next to the scene you picked, which moves with your pick. Drag its top bar to put it anywhere: then it stays there while you pick other scenes, until you close it.

At the bottom and floating, the chat follows the scene you pick, so picking another scene shows that scene's chat. The chat's header has the same choice, in the menu beside **Back to the scene**, and either place saves the choice for your profile. In a small window (under 960 pixels wide or 700 tall) the dock and the box would cover the scenes, so the chat shows beside the scene and says so; making the window bigger puts it back where you chose.

<a id="tours"></a>
## Guided tours

Every screen, stage and Settings tab has a tour of its own, which never starts by itself. **Offer tours on new screens** marks a screen's **Tour this screen** as **New** until you take or skip its tour; turned off, the mark never shows and the button stays. **Reset tours**, in the Guide menu, shows every tour as never seen and offers the welcome tour again. In a narrow window the tour buttons and their marks go under the screen's title rather than cut it short.

<a id="help-model"></a>
## Ask Bardo's model

Which Claude model answers the questions you ask in the Guide ([Ask Bardo](ask-bardo.md)):

- **Quick model** (the default): answers in a few seconds and costs the least. It reads the guide and points, which is enough for most questions.
- **Main model**: the model the rest of Bardo writes with. Slower and many times the price; try it when the quick model gets a question wrong.

The Ask Bardo row in the Guide names the model and shows the most a question can cost before you ask. The choice is saved for your profile and travels in a [settings file](backup.md#settings-file) with your other preferences.
