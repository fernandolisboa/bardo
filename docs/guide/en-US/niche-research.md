---
id: niche-research
title: Niche research
group: strategy
place: research
tour: research
---

# Niche research

[Research](bardo:go/research) tells you how crowded a niche is on YouTube and how fast its recent videos gather views, so you pick niches with room left. It reads public YouTube data with your YouTube Data API key ([Your API keys](api-keys.md#providers)). [Show me the screen](bardo:tour/research).

<a id="market"></a>
## Channel and market

Research runs for one channel at a time. The channel's **target country** and **content language** set the market: every search asks YouTube for uploads in that country and language, so the same niche can score differently for a channel in English for the US and one in Portuguese for Brazil. Change them on [Channels](bardo:go/channels); the results of each market are kept apart. In a narrow window the channel, the niches and the buttons are behind **Research…**, over the results.

<a id="format"></a>
## Short or long videos

A niche full of Shorts says little about how a 10-minute video would do there, so research measures videos about as long as yours. **Length of the videos** ([show me](bardo:show/research#research-format)) starts on the [format of the channel](channels.md#format):

- **Short** reads uploads under 4 minutes, YouTube's own filter for short videos, which takes in every Short.
- **Long** reads uploads of 4 to 20 minutes.

Pick the other to see its results and research it, at the same cost. A niche keeps one result for each, and neither replaces the other. [Ideas](themes-ranking.md#pick) starts on the channel's format, and reads the one of the format picked there.

<a id="seeds"></a>
## Niches or keywords

Type one niche or keyword per line, up to 20 per run and 100 characters each. Each line becomes a YouTube search, so write it the way viewers search ("cold war mysteries", not "history content"). Lines that differ only in capital letters or spaces count once. The list from your last run stays with the channel for next time, and what you typed and did not research yet stays with it too, while Bardo is open: pick another channel or open another project, and it is there when you come back. While you are in the field, a hint under it says the same in short, with **More in the guide**; what the scores of a result mean is in the help button's menu, at the top of the screen.

<a id="run"></a>
## Run, refresh and daily searches

**Run research** starts a job that looks up the niches. Each niche takes one of the 100 searches a day YouTube gives your Google Cloud project by default, and the ⓘ next to the buttons says how many this run will use before you start it. YouTube counts searches apart from every other call, so testing the key or reading your posts' numbers takes none of them. Bardo does not know how many the project already used today; they start over at midnight Pacific time.

Each result is kept for **7 days** per niche, country, language and length of video. Running again within a week reuses it and uses no search; a result older than that says so on its card and is fetched again on the next run. **Refresh all** fetches every niche again now, whatever its age, and says on the button how many searches it uses. When every niche is less than a week old, **Run research** measures nothing: a line under the buttons says that Bardo kept the numbers and when the oldest was fetched.

YouTube's rules let Bardo keep what it reads for 30 days, so a result is deleted 30 days after it was fetched; the next run fetches it again ([Privacy policy](privacy.md#kept)).

The job runs in the background: keep working, and follow or cancel it in [Jobs](bardo:go/jobs).

<a id="results"></a>
## Reading the results

Niches are listed by **opportunity**, highest first. Each card shows three scores from 0 to 100 and the numbers behind them, all from uploads of the last **30 days** in the market, of the length the card names:

- **Uploads, 30 days**: how many videos YouTube estimates were posted for the search.
- **Median views** and **views per day**: how much the most relevant recent uploads (up to 50) were watched, and how fast.
- **Median subscribers** and **small channels**: how big the channels behind those uploads are, and how many have fewer than 10,000 subscribers.
- **Fetched**: when the numbers were read. A result older than 7 days says so; refresh it for current numbers.

A result from a version of Bardo that did not tell lengths apart says it is of **videos of any length**. It shows under both formats until you research each one: **Run research** fetches it even when it is less than a week old.

A niche with no uploads in the window has no scores, since there is nothing to judge it by.

<a id="scores"></a>
## How the scores are computed

Each number goes through a scale that grows with orders of magnitude (going from 1,000 to 10,000 uploads counts as much as from 10,000 to 100,000), so huge niches do not flatten the rest.

- **Competition** (higher is harder): 40% from how many uploads there are, 40% from how big the uploading channels are and how few small channels get seen, and 20% from how few views a video gets.
- **Trend** (higher is hotter): how many views per day recent uploads gather.
- **Opportunity**: the average of the trend and the room competition leaves (100 minus competition).

The scores compare niches in the same market and of the same length of video. They do not predict views; your own videos' numbers do that over time, on [Performance](performance-metrics.md).

<a id="next"></a>
## Next step

**Suggest ideas**, on a niche's card, opens [Ideas](bardo:go/themes) with the channel and that niche picked. It starts nothing: there, **Suggest ideas** asks the text model for video ideas and the decision engine ranks them for your channel. See [Ideas and ranking](themes-ranking.md). Once every niche of the list has numbers less than a week old, it is highlighted on the best one, since running the research again would bring nothing new.
