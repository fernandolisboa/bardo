---
id: performance-metrics
title: Performance and metrics
group: strategy
place: performance
tour: performance
---

# Performance and metrics

[Performance](bardo:go/performance) follows how a channel's published posts do: their views, likes, comments and, where the network gives them, watch time, retention and revenue. Those numbers also teach the [theme ranking](themes-ranking.md#reasons) what works on your channel. [Show me the screen](bardo:tour/performance).

<a id="channel"></a>
## One channel at a time

Pick the channel in the header. Its figures add up the latest numbers of all its linked posts: views, likes and comments (shares too where Instagram or TikTok report them), and the number of posts. When the channel's YouTube account is connected on [Accounts](bardo:go/accounts), **engaged views**, **watch time** and **estimated revenue** lead instead.

<a id="chart"></a>
## The chart of its views

The chart under the channel's figures follows its views from the first sync to the last, as wide as its card, and starts after four syncs; before that the card lists the numbers and how much they changed. It counts from zero, the number at the top of its scale is the highest reading, and the dates under it are those of the first and the last. Over it stand the last reading's views and moment: point at another reading to see its own, or reach the chart with **Tab** and move with **←** and **→** (**Home** and **End** go to the ends). A post read four times or more has the same chart among its own numbers.

<a id="posts"></a>
## Linked posts

The list holds every post linked to one of the channel's projects, with the video's picture, its network, when it went up and its views, over a bar that compares them with the most viewed post's. **Newest** and **Most viewed** order the list. These are the views every network counts; a YouTube post's engaged views are in its own numbers. A post marked **Not found** was missing at the last sync (removed or made private); its numbers stay as they were. A post Bardo uploaded also shows how its upload went (still processing, sent to TikTok as a draft, stopped), and a line under that state says what it means and what to do next, with **More in the guide**. The same line says why a post reads **Not found**.

<a id="numbers"></a>
## A post's numbers

Pick a post, with a click or with ↑ and ↓ on the list, to open it beside the list, under the channel's figures and chart: when it was posted, its link, its numbers, how each moved since the sync before, and its history over the syncs. Where they come from depends on the network:

- **YouTube**: public views, likes and comments, read with your YouTube Data API key. With the channel's YouTube account connected, YouTube Analytics adds engaged views (views past the first seconds), watch time, average view, audience retention and estimated revenue with RPM and CPM. Those arrive 2 to 3 days late.
- **Instagram** and **TikTok**: the post's numbers, once the channel's account on that network is connected; there is no public count to read without it.
- **X** and **Kick**: Bardo keeps the link and reads no numbers.

What a figure means (engaged views, reach, interactions, RPM, CPM and playback-based CPM, **Not monetized**, a number that reads **Hidden** or **—**, the retention curve and its drops) is a sentence of the help menu, behind the **?** in the header, while the post shows that figure; the menu also says what a sync reads. The Publish stage of a video says the same of its linked post.

<a id="drops"></a>
## Where viewers leave

A YouTube post with a retention curve also lists **Where viewers leave**: the curve's steepest drops, where viewers leave at least twice as fast as on average in that video, the five largest at most, and the bars of each drop are tinted on the curve. Each drop gives its time in the video, how many viewers leave there and, while the project's cut still plays as it was rendered, the scene shown and the sentence spoken. **Show in editor** opens the project's [editor](editor.md#retention) with the curve over the cut and the playhead on that drop. When the cut changed since the render, the list says so and keeps the times of the published video. The drops are worked out from the curve each time and never stored.

<a id="sync"></a>
## Syncing

**Sync now** reads the latest numbers of every linked post as a job, and the line beside it says when the last sync ran. YouTube's public numbers cost one quota unit per 50 posts. Bardo also syncs by itself when it opens, if the last check is older than the time set in [Settings › Metrics](bardo:go/settings/metrics) (6 hours unless you change it, or never).

<a id="link"></a>
## Linking and unlinking a post

Posts are linked at a project's [Publish](bardo:go/videos/publish) stage. A video Bardo uploads is linked by itself. For an exported file, post it by hand, then paste the post's link with **Mark as posted**; Bardo checks that the link is a post on that network. **Unlink** removes the post and its numbers from Bardo; the post stays on the network.

<a id="ranking"></a>
## How your numbers rank ideas

Each post's views seven days after it went live, its **first week**, are what the theme ranking compares. Bardo reads them from the syncs around day seven, or projects them from the first days. Once a published video is two days old and synced, past performance joins the ranking of new ideas on [Themes](themes-ranking.md#reasons), and ideas ranked before can be ranked again to include it. New ideas [learn from the same videos](themes-ranking.md#learning): the request says how each did.
