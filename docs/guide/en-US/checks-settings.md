---
id: checks-settings
title: Checks settings
group: reference
place: settings/checks
tour: checks-settings
---

# Checks settings

[Settings › Checks](bardo:go/settings/checks) holds when Bardo says something about a video before it goes out: reused material, the excerpts you comment on, videos too much alike and a picture that stays the same for too long. [Show me the tab](bardo:tour/checks-settings).

The numbers are Bardo's rules of thumb, not a network's or a law's, and passing one never blocks anything. Type a number and press Enter, or leave the field: a number between two steps, or outside the limits below, becomes the nearest one that fits. They apply to every channel and travel in the [settings file](backup.md#settings-file).

<a id="reuse-threshold"></a>
## Reuse notice

**Notice above** is the share of someone else's material in a cut (found media, clips made from it, and declared imports that are not your own) above which Edit and the render, upload and export reviews show a [notice](editor.md#reuse). It starts at 40%, and goes from 10% to 90% in steps of 5.

<a id="excerpts"></a>
## Excerpts

What the [excerpts for commentary](editor.md#excerpts) on a cut are compared with, in the editor and in the reviews:

- **Say when one is longer than**: 15 seconds at first, from 5 to 120 in steps of 5.
- **Say when a file is shown for more than**: 10% of it at first, from 5% to 50% in steps of 5. All the excerpts of a file count together.
- **Say when commentary is under this share of the excerpts' time**: 100% at first, from 50% to 300% in steps of 50. It is how long your narration speaks over them or within 10 seconds of them.

Leave one blank for **No limit**.

<a id="variety"></a>
## Variety notice

The [variety notice](uploading.md#variety) says when a video repeats most of what its channel's last videos do. Two numbers decide it:

- **Notice above**: the share of the things compared that must repeat, from 50% to 90% in steps of 5. It starts at 75%.
- **Compared with**: how many of the channel's last videos it looks back on, from 3 to 10. It starts at 5. A channel with fewer made videos shows no notice.

<a id="pacing"></a>
## Pacing check

The [pacing check](editor.md#pacing) lists, in the editor and in the render review, where the picture stays the same for longer than a limit. Each format has its own, from 2 to 30 seconds:

- **In a Short, list above**: it starts at 5 seconds.
- **In a long video, list above**: it starts at 10 seconds.

A video that uses a [learned style](styles.md) with measured reference files goes by the median shot of those files instead.
