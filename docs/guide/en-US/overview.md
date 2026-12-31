---
id: overview
title: Overview
group: getting-started
place: overview
tour: overview
---

# Overview

**Overview** is where Bardo opens: the open project at a glance. It features the video you opened last with the step that moves it on, lists the project's other videos in progress, the ideas waiting for you, and beside them the project's channels, its spending this month and its narrators. [Show me](bardo:tour/overview).

<a id="navigation"></a>
## Finding your way

The navigation (the sidebar) has two sections:

- **Project**: Overview, Ideas ([Research](niche-research.md) and [Ideas](themes-ranking.md) under two tabs), [Videos](projects.md), [Narrators](personas.md), [Products](products.md), [Templates](templates.md), Channels and accounts ([Channels](channels.md) and [Accounts](network-accounts.md) under two tabs) and [Performance](performance-metrics.md).
- **Global library**: [the characters, places, objects, styles, narrators, products and templates every project can use](global-library.md).

Jobs, Costs, the Guide and Settings stay pinned at the foot of the sidebar.

A number at the right of an entry counts what waits there: on **Ideas**, the ideas waiting for you; on **Videos**, the videos in progress. Both are the ones this screen lists, and an entry with nothing to count shows no number. **Jobs** counts the jobs queued or running, and **Costs** shows what you spent this month; when a budget is nearly spent or reached, a mark stands before the amount. While any idea waits, **Ideas** opens on them rather than on Research, on a channel and niche that has one. Point at a number for what it counts, and at the amount for how much of the month's budgets is used.

The **jobs line**, at the right of the title bar, says in a few words what is running ("2 jobs in progress"); click it to open or close the [Jobs](jobs.md) panel.

In a window under 960 px wide the sidebar becomes a column of icons. Point at an icon for its name, with its count, the jobs line or the month's spending and budgets; the title bar leaves the jobs line out.

<a id="videos"></a>
## Videos in progress

**Resume** features one video of the project that is not posted yet: the one you opened last, or the newest while you have opened none. It shows the video's miniature, its title, its channel and format as plain text (an ad says so with a mark), a line of its stages with the one of its next step in the strongest color, and how that stage stands, as [Videos](projects.md) shows it ("Clips: 7 of 14 clips").

**Also in progress** lists the project's other videos that are not posted yet, newest first, one row each: its miniature, its title, channel and format, its stages, and its next step.

<a id="first-steps"></a>
## From zero to the first video

Until Bardo has its first video, Overview shows three steps in place of the list. Each has its state and one button, and the one to take next has the button in the accent color:

1. **Create the first channel** opens [Channels](channels.md) on the form of a new one. With no project yet, the channel starts one too. Once done, the step shows the channel's name.
2. **Connect the AI that does the work** says what is still missing before Bardo can suggest ideas: who writes them (a [key](api-keys.md) from Claude, OpenAI or Gemini, or a [plan](claude-plan.md) of yours that was checked) and the key of TypeSafe, which ranks them. If what you connected is not what writes the text yet, the button opens **Who does the work**, where you choose it. The keys for voice and pictures can wait until their turn comes.
3. **Choose the first idea** opens [Ideas](themes-ranking.md), to ask for ideas or to write your own, which needs no key. Approving one starts its video, and **Open video** takes you to it.

You can take them in any order, and a step you did on another screen counts here. Under them are the 2-minute tour, bringing your settings [from another copy of Bardo](backup.md#settings-file), and **Skip**, which puts the steps away for good. They also go away by themselves with the first video, and do not show with **No project** open. If you skipped them and have no video yet, [bring the steps back](bardo:show/overview#overview-first-steps).

<a id="empty"></a>
## Places with nothing yet

A place with nothing in it yet says what goes there, why it is empty and, in the accent color, the button that fills it. With no video in progress, and the first steps gone, Overview has **Open Ideas**: a video starts from an idea you approve on [Ideas](themes-ranking.md). In a project with no channel, Overview, Research, Ideas, Videos and Performance have **Create a channel**, which opens [Channels](channels.md) on the form of a new one, ready for its name. With no project open they have **Open a project**, which opens the [switcher](your-projects.md); before you have any project they have **Create a channel** too, and your first channel starts one. A picture not made yet shows a picture's icon in its place.

<a id="miniatures"></a>
## Miniatures

A video's **miniature** is a small copy of the picture of its first scene that has one; a picture still waiting for your review does not count. For a scene that is only a clip ([composed](scenes.md#composed), [custom](scenes.md#custom) or found footage) it is a frame of the clip. It is never cut to fit: a vertical video's picture stands whole in the middle of the slot. A video with no picture yet shows an empty slot in its shape, with the project's color in a corner; where the slot is a picture's size (a card, the video the Overview features), the shape is tinted with the project's color and holds the first letter of the title. Bardo makes the small copies in the background and keeps them apart from your work: they are not part of a [backup](backup.md) or of a project's package, and Bardo makes them again when they are missing.

A video already posted on a network is left out. A video whose post waits to go out is still listed, and says it waits.

<a id="next-steps"></a>
## The next step

The featured video says what moves it on: confirm a brief, write or review the script, record the narration, plan the scenes, draw or review images, animate clips, open the editor to build the cut, render, export, and finally upload it or link its post. Bardo picks the first stage, in order, that waits on you. Images or clips still missing stop counting once the video is rendered: a cut built with stills in their place has moved on.

**Continue** opens the featured video at that stage; building the cut opens the [editor](editor.md). It is the one button of the screen in the accent color: Bardo gives that color to a single action on each screen, the one that moves the work on. When the step calls a paid provider, what it would cost stands beside **Continue** ("about $1.40"), from the same estimate the stage shows before it starts. **Open video** beside it shows the video where you left it.

A video under **Also in progress** has a plain **Continue** of its own, with its cost beside it; opening a video there makes it the featured one the next time you come back.

Some videos wait for nothing you can do:

- while a job of the video runs, it says Bardo is working on that stage;
- once the post waits to go out, scheduled in Bardo or on its network, it says when, and **Open video** (**Open** in the list) shows the video.

The screen then has no button in the accent color: nothing waits on you there.

While a video [runs ahead](run-ahead.md), its next step reads **Running ahead** with what Bardo is doing. When it halts, the reason is there instead. The video under **Resume** also shows what to do about it, with **Continue**; the others open with it on screen. **Unseen**, with a number, counts what it made and you have not looked at.

<a id="variety"></a>
## Much like the last videos

When the newest video in progress of a channel repeats most of what the channel's last videos do, a warning under the featured video says so and names what repeats: its script template, its length, its look, the first words of its title and so on. Click a name to go where it is changed in that video. The title and the thumbnail are changed on **Publish**, so until the video is rendered they are no link. The script template opens [Templates](templates.md): a change there reaches the next scripts, and this one only if you write it again. It is the [variety notice](uploading.md#variety) the reviews show before a post, seen while there is still time to change something, and it blocks nothing. A channel with only a few videos made shows none.

<a id="ideas"></a>
## Ideas waiting for you

The row **Ideas waiting for you** counts the project's ideas still to rank, the ranked ones waiting to be approved or discarded, and approved ideas whose video is gone. **Open Ideas** goes to [Ideas](themes-ranking.md).

<a id="project"></a>
## The project

Beside the videos (under them in a narrower window), Overview shows what the project's work spent this month (the same amount [Costs](costs.md#projects) shows for the project) and the month's [budget](costs.md#budgets) closest to its limit, with **Open Costs** to see them all, then the project's channels with their language and country and the narrators its channels use by default. When the project's folder cannot be found, Overview says so above everything, with **Locate…** and **Make a new folder here…** ([Folder not found](storage.md#not-found)).
