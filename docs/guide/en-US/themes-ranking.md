---
id: themes-ranking
title: Themes and ranking
group: strategy
place: themes
tour: themes
---

# Themes and ranking

[Themes](bardo:go/themes) turns a niche into video ideas. Claude writes the ideas; the decision engine (TypeSafe) ranks them for your channel with its reasons; you decide which become videos. You need a Claude key to have ideas written and a TypeSafe key to have them ranked ([Your API keys](api-keys.md#providers)). [Show me the screen](bardo:tour/themes).

<a id="pick"></a>
## Channel and niche

Ideas are written for one channel and one niche. The niches to choose from are the ones you last researched for the channel on [Research](niche-research.md); before any research, it is the channel's own niche. When the niche has research results, its opportunity, competition and trend show under the pickers, with the [length of video](niche-research.md#format) they measure: the one of the channel's format, or videos of any length while there is only a result from an earlier version. Ideas and rankings read the same numbers. A line says how the channel's published videos did, once they have numbers.

<a id="suggest"></a>
## Suggest themes and rank again

**Suggest themes** asks Claude for 10 video ideas, each a title and an angle, written for the channel's niche, audience, style and language. The decision engine then ranks every idea of the niche that has no ranking yet. Both run as a job; the estimated cost shows before you start, and a budget you set on [Costs](bardo:go/costs) asks first when the run would pass it.

**Rank again** shows when ideas are waiting: ones you edited, ones whose ranking failed, or ones ranked before your videos had numbers. It ranks only those, without asking for new ideas.

A ranking is made from YouTube data, so it goes with that data 30 days after it was made: the idea stays, waiting to be ranked again ([Privacy policy](privacy.md#kept)).

<a id="in-line"></a>
## Suggest in the line of a style

**Suggest in the line of a style** ([show me](bardo:show/themes#themes-in-line)) shows beside **Suggest themes** when a [learned style](styles.md) of the project, or a global one, has a **Themes** section. Pick the style (the channel's [default style](channels.md#default-style) comes first when it has one) and **Suggest**: Claude proposes 10 new ideas in the style's territory, its subjects, kinds of angle and patterns of title and hook, written for the channel as any suggestion is. The subjects of the style's reference videos go with the request as ones never to retell, with every name the style keeps out of Themes left out ([Names kept out](styles.md#names)). The style's own name is not sent.

The decision engine ranks these ideas as it ranks any, with the same reasons. Each card says **In the line of** and the style's name, as it was named then. Approving one starts a video as any idea does: the style is not set on it, so the video follows its channel's default style or the one you choose for it ([Style for this video](projects.md#learned-style)). A plain **Suggest themes** asks Claude exactly what it asked before, even on a channel with a default style.

When the Themes section holds a name the style keeps out (a newer reference video added it to the list), nothing is asked until you remove it, or allow it in Themes, on [Styles](styles.md#names).

<a id="own-idea"></a>
## Write my own idea

**Write my own idea** ([show me](bardo:show/themes#own-idea)) adds an idea you type, a title and an optional angle, to the niche's ideas. When the project has more than one channel, it asks which channel the idea is for. The idea starts unranked: **Rank again** ranks it like any other, and you approve, edit or discard it the same way ([Approve, edit or discard](#review)). For a quick try with no channel at all, start a [loose video](projects.md#loose-videos) instead.

<a id="ranking"></a>
## Priority and confidence

Ideas are listed by **priority**, from 0 to 100, highest first. Each card leads with the idea's place in a round badge, then its title and angle, its tags, its reasons and its actions: the badge is tinted for a ranked idea, grey for one waiting to be ranked, and green, with a green border around the card, for an approved one. **Confidence** is how sure the decision engine was of its least certain answer: a high priority with low confidence is a good bet to check by hand.

<a id="reasons"></a>
## How an idea is ranked

The engine scores four reasons, each from 0 to 100 with its own confidence:

- **Fit**: how well the idea suits the channel, its niche and its audience.
- **Trend**: how much demand there is for the idea now.
- **Competition**: how crowded the angle is; less is better.
- **Past performance**: how ideas like this one did on your channel, judged from your videos' first week of views.

Priority weighs fit 40%, trend 35% and the room competition leaves 25%. Past performance joins once a published video is two days old and its numbers are synced: it takes 5% per such video, up to 25% from five videos, and the other three share the rest in the same proportions. **Details** shows the numbers the engine read and which model ranked the idea, when.

<a id="review"></a>
## Approve, edit or discard

- **Approve** starts a video project from the idea, under the channel. The idea stays in the list, marked approved.
- **Approve and run ahead…** starts the same video and opens it with the [run ahead form](run-ahead.md#start) over it, to choose how far Bardo takes it by itself. Nothing runs until you press **Start** there. Closing the form keeps the video. To pick [who appears](scenes.md#who-appears) in it first, use **Approve**, pick under **Video started**, and then **Run ahead…** on the video. After this button, stop at Narration, pick on Scenes and run ahead again.
- **Edit** changes the title or the angle. An edited idea loses its ranking, since the reasons were about the old text; use **Rank again**.
- **Discard** takes the idea out of the list. The list counts how many were discarded.

Nothing is approved for you: an idea becomes a video only when you approve it.

<a id="restart"></a>
## When its video was deleted

An approved idea whose video you [deleted](projects.md#archive) stays approved, marked **Its video was deleted**, with **Start a video**: it starts a new video project from the idea, as approving did.

<a id="projects"></a>
## Projects started here

The **Projects** list under the controls shows the projects started from the channel's ideas. Open them on [Videos](bardo:go/videos) to write the script, then narration, scenes and the rest ([Your first video](first-video.md#project)).

<a id="next"></a>
## Next step

After you publish, link each post at the project's Publish stage. Its numbers then show on [Performance](performance-metrics.md) and feed the past performance of the next rankings.
