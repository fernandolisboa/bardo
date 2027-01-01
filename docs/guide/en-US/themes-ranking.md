---
id: themes-ranking
title: Ideas and ranking
group: strategy
place: themes
tour: themes
---

# Ideas and ranking

[Ideas](bardo:go/themes) turns a niche into video ideas. The text model writes the ideas; the decision engine (TypeSafe) ranks them for your channel with its reasons; you decide which become videos. You need a key for the text model to have ideas written and a TypeSafe key to have them ranked ([Your API keys](api-keys.md#providers)). [Show me the screen](bardo:tour/themes).

<a id="pick"></a>
## Channel, niche and format

Ideas are written for one channel and one niche. The niches to choose from are the ones you last researched for the channel on [Research](niche-research.md); before any research, it is the channel's own niche. When the niche has research results, its opportunity, competition and trend show under the pickers, with the [length of video](niche-research.md#format) they measure. A line says how the channel's published videos did, once they have numbers. In a narrow window the pickers and the buttons are behind **Suggest ideas…**, over the list ([Interface style](settings.md#interface-style)).

**Format** is what the ideas are for, a **Short** or a **Long** video. It starts on the channel's own [format](channels.md#format); picking the other here changes nothing on the channel. An idea keeps the format it was made for, shown beside its priority, and its video starts in it. The list shows the ideas of both.

The research numbers are those of the picked format, or of videos of any length while there is only a result from an earlier version. Ideas and rankings read the same numbers. A niche you have not researched for the format says so (**Not researched for Short yet**): **Research for Short** opens Research on that length, where you run it, and **Suggest ideas** on its result brings you back.

<a id="suggest"></a>
## Suggest ideas and rank again

**Suggest ideas** asks the text model for 10 ideas for videos of the picked format, written for the channel's niche, audience, style and language: a Short's fit one moment told whole, a long video's hold enough to open one question after another. Each idea has a title, an angle and the **first line** of its video, the words the narrator opens with. The decision engine then ranks every idea of the niche that has no ranking yet. Both run as a job; the estimated cost shows before you start, and a budget you set on [Costs](bardo:go/costs) asks first when the run would pass it.

**Rank again** shows when ideas are waiting: ones you edited, ones whose ranking failed, or ones ranked before your videos had numbers. It ranks only those, without asking for new ideas.

A ranking is made from YouTube data, so it goes with that data 30 days after it was made: the idea stays, waiting to be ranked again ([Privacy policy](privacy.md#kept)).

<a id="learning"></a>
## Ideas that learn from your results

The ideas learn from your channel's own results. Once a published video is two days old and its numbers are synced, the request tells the text model how your last videos did, 40 at most: each one's title, its niche, its views in the first week and where that stands against your channel's usual. The text model looks for what the best ones share and proposes more of that, copying none of them. A line under **Suggest ideas** says how many videos count. **Suggest in the line of a style** learns from them too, within the style's territory. With none, nothing of this is sent and the ideas come from the channel, the niche and its research alone. It is the same list the ranking reads for [past performance](#reasons).

<a id="in-line"></a>
## Suggest in the line of a style

**Suggest in the line of a style** ([show me](bardo:show/themes#themes-in-line)) shows beside **Suggest ideas** when a [learned style](styles.md) of the project, or a global one, has a **Themes** section. Pick the style (the channel's [default style](channels.md#default-style) comes first when it has one) and **Suggest**: the text model proposes 10 new ideas in the style's territory, its subjects, kinds of angle and patterns of title and hook, written for the channel as any suggestion is. The subjects of the style's reference videos go with the request as ones never to retell, with every name the style keeps out of Themes left out ([Names kept out](styles.md#names)). The style's own name is not sent.

The decision engine ranks these ideas as it ranks any, with the same reasons. Each card says **In the line of** and the style's name, as it was named then. Approving one starts a video as any idea does: the style is not set on it, so the video follows its channel's default style or the one you choose for it ([Style for this video](projects.md#learned-style)). A plain **Suggest ideas** sends nothing of any style, even on a channel with a default style.

When the Themes section holds a name the style keeps out (a newer reference video added it to the list), nothing is asked until you remove it, or allow it in Themes, on [Styles](styles.md#names).

<a id="own-idea"></a>
## Write my own idea

**Write my own idea** ([show me](bardo:show/themes#own-idea)) adds an idea you type, a title with an optional angle and an optional first line, to the niche's ideas, for a video of the format picked above. When the project has more than one channel, it asks which channel the idea is for; an idea for another channel takes that channel's format. The idea starts unranked: **Rank again** ranks it like any other (an idea you approve first needs no ranking), and you approve, edit or discard it the same way ([Approve, edit or discard](#review)). For a quick try with no channel at all, start a [loose video](projects.md#loose-videos) instead. Before another channel takes the place of an idea you did not save, or another niche or idea that of one you are editing, Bardo asks: **Save and open**, **Open without saving** or **Keep editing**.

<a id="ranking"></a>
## Priority and confidence

Ideas are listed by **priority**, from 0 to 100, highest first. Each card leads with the idea's place in a round badge, then its title, its angle and the first line of its video, its tags, its reasons and its actions: the badge is tinted for a ranked idea, grey for one waiting to be ranked, and green, with a green border around the card, for an approved one. **Confidence** is how sure the decision engine was of its least certain answer (**Details** has how sure it was of each): a high priority with low confidence is a good bet to check by hand.

<a id="reasons"></a>
## How an idea is ranked

The engine scores up to five reasons, each from 0 to 100:

- **Holds a viewer**: whether the idea's first line, heard in the first seconds, would make a viewer of this channel stay. An idea with no first line is not asked this.
- **Fit**: how well the idea suits the channel, its niche and its audience.
- **Trend**: how much demand there is for the idea now.
- **Competition**: how crowded the angle is; less is better.
- **Past performance**: how ideas like this one did on your channel, judged from your videos' first week of views.

Priority weighs holding a viewer 30%, fit 30%, trend 20% and the room competition leaves 20%. With no first line, the other three weigh in the same proportions, and the card says the line is missing. Past performance joins once a published video is two days old and its numbers are synced: it takes 5% per such video, up to 25% from five videos, and the others share the rest in the same proportions. **Details** shows the numbers the engine read, how sure it was of each reason and which model ranked the idea, when.

Ideas made in an earlier version have no first line and no format, and keep the reasons they had. They rank with the three weights above, become videos in the channel's format, and are judged on their opening once you write one with **Edit** and rank again.

<a id="review"></a>
## Approve, edit or discard

- **Approve** is the main button of the first idea that waits. It starts a video project from the idea, under the channel, and a line over the list says so: **Open video** there takes you to it; with the keyboard, the focus goes to that button. The idea stays in the list, marked approved, with its own **Open video**. Its first line goes to the [script](script.md#write) as the way to open.
- **Approve and run ahead…** starts the same video and opens it with the [run ahead form](run-ahead.md#start) over it, to choose how far Bardo takes it by itself. Nothing runs until you press **Start** there. Closing the form keeps the video. To pick [who appears](scenes.md#who-appears) in it first, use **Approve**, pick under **Video started**, and then **Run ahead…** on the video. After this button, stop at Narration, pick on Scenes and run ahead again.
- **Edit** changes the title, the angle or the first line. An edited idea loses its ranking, since the reasons were about the old text; use **Rank again**.
- **Discard** takes the idea out of the list. The list counts how many were discarded.

Nothing is approved for you: an idea becomes a video only when you approve it.

<a id="restart"></a>
## When its video was deleted

An approved idea whose video you [deleted](projects.md#archive) stays approved, marked **Its video was deleted**, with **Start a video**: it starts a new video project from the idea, as approving did.

<a id="projects"></a>
## Videos started here

The **Videos** list under the controls shows the videos started from the channel's ideas, newest first. Press one, or go to it with Tab and press Enter, to open it on [Videos](bardo:go/videos): write the script, then narration, scenes and the rest ([Your first video](first-video.md#project)).

<a id="next"></a>
## Next step

After you publish, link each post at the project's Publish stage. Its numbers then show on [Performance](performance-metrics.md) and feed the next ideas and the past performance of their ranking.
