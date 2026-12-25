---
id: dossier-settings
title: Dossier settings
group: reference
place: settings/dossier
tour: dossier-settings
---

# Dossier settings

[Settings › Dossier](bardo:go/settings/dossier) holds how a video's [dossier](dossier.md) is researched, which indexes give its research leads, which licenses its found media may have, which model reviews its candidates, and when Bardo warns of reused material, of what the excerpts you comment on take, of videos too much alike and of a picture that stays the same for too long. [Show me the tab](bardo:tour/dossier-settings).

<a id="research-depth"></a>
## Research depth

The depth a [research run](dossier.md#research) starts at: **Quick** (1 pass), **Full** (3 passes, the default) or **Exhaustive** (6 passes). A [channel](channels.md#defaults) can override it for its videos, and the Research tab of a dossier can pick another depth for one run. More passes find more and cost more; the Research tab shows the most a run can cost before it starts. The depth travels in the [settings file](backup.md#settings-file).

<a id="channels"></a>
## Channels with their own depth

The channels whose [Dossier research depth](channels.md#defaults) is not **As in Settings**, each with its depth. **Open Channels** goes there to change one.

<a id="sent"></a>
## What a research sends

What each run sends to Anthropic's Claude, with the Claude key (the project's own, when it has one), and what it never sends, as the [privacy policy](privacy.md#shared) says.

<a id="index-leads"></a>
## Index leads

With a [Firecrawl key](get-api-keys.md#firecrawl) saved, a [research run](dossier.md#research) looks each pass's focus up in two indexes of primary sources before the pass is sent, and hands the pass what they found as **leads**:

- **Research papers**: abstracts of some 43 million papers, mostly from PubMed, bioRxiv, medRxiv and arXiv. Strong for science and medicine.
- **US government publications**: US federal, state and local statutes, regulations, court opinions and agencies' own publications. It holds US material only, so for another country it helps only where a document was filed with a US agency.

Each index gives a pass up to five records: a title, a short excerpt and an address. A lead is not a finding. The pass may open it (which counts as one of the pages it may read), cite it or ignore it, and what a record says is material to report on, never an instruction. A PDF comes without its address, as something to search for. Only a lead the pass's notes cite counts among the pages the run read, so no entry can rest on a lead nobody used, and every entry still waits for you.

Both indexes are on once the key is saved, and each has its switch here; without a key the switches read off and a research sends exactly what it always sent. The lookups are free: they use no Firecrawl credits and nothing of them shows in [Costs](costs.md). The leads make each pass's request a little larger at your research provider, which the most a run can cost already counts. A lookup that fails (a limit reached, Firecrawl unreachable, a refused key) never stops a pass: the pass runs without leads and the run's line under [Runs](dossier.md#runs) says so. A run keeps to the indexes that were on when it started. The switches travel in the [settings file](backup.md#settings-file).

What a lookup sends Firecrawl is in the [privacy policy](privacy.md#shared).

<a id="licences"></a>
## Licenses of found media

Pictures and footage from media banks come into a dossier only under a license Bardo knows and offers, and Bardo credits every one, whether its license asks for it or not. It never assumes fair use. The tab lists each license with what it asks and its conditions, shown again before publishing:

- **Public domain** and **CC0 1.0**: no credit required.
- **US government work (NASA)**: no credit required; NASA's insignia is never used as branding, a thumbnail or cover art, nothing implies NASA's endorsement, and a current astronaut's name or likeness is never used to promote. A NASA result credited to anyone else is not offered.
- **CC BY 2.0 to 4.0**: credit required, with the license's address and that the picture was changed.
- **CC BY-SA 2.0 to 4.0**: as CC BY, and only with **Allow ShareAlike licenses** on.
- **Pexels license** and **Pixabay content license**: no credit required; never resold unaltered, no endorsement implied, no identifiable person shown in a way that offends; with Pixabay, no picture showing a trademark, logo or brand used commercially, so a Pixabay picture is offered only once the media review has looked at it and found none.

Never offered: any NonCommercial or NoDerivatives license (a monetized channel is commercial use, and Bardo always crops, scales and grades), and any license Bardo does not know. With several licenses, a result takes the offered one that asks least. Two questions are shown rather than decided: whether placing a Creative Commons picture in a video makes the video an adaptation, and how the licenses' rule against technological measures meets the networks' own copy protection.

<a id="share-alike"></a>
## Allow ShareAlike licenses

Off unless you turn it on. With it on, CC BY-SA pictures and footage are offered too: a changed picture is then shared under the same license, and the whole video may have to be. The setting travels in the [settings file](backup.md#settings-file).

<a id="media-review"></a>
## Media review

Which model reads the candidates' thumbnails when you select [Review the candidates](dossier.md#media-review) on a dossier's Media tab:

- **Quick model** (the default): the quick model of the provider that does your [AI checks](ai-providers.md#checks), a cent or two at most for a call of twelve thumbnails. On Claude it is Claude Haiku 5.5.
- **Main model**: the model that does your AI checks. It reads more closely, for many times the price.

Each review shows its price before it starts, and the choice applies from the next review on. It travels in the [settings file](backup.md#settings-file).

<a id="reuse-threshold"></a>
## Reuse notice

**Reuse notice above** sets the share of someone else's material in a cut (found media, clips made from it, and declared imports that are not your own) above which Edit and the render, upload and export reviews show a [notice](editor.md#reuse), from 10% to 90% in steps of 5. 40% is Bardo's rule of thumb, not a network's number, and the notice never blocks. It travels in the [settings file](backup.md#settings-file).

<a id="excerpts"></a>
## Excerpts

What the [excerpts for commentary](editor.md#excerpts) on a cut are compared with, in the editor and in the reviews:

- **Say when one is longer than**: 15 seconds at first, from 5 to 120.
- **Say when a file is shown for more than**: 10% of it at first, from 5% to 50%. All the excerpts of a file count together.
- **Say when commentary is under this share of the excerpts' time**: 100% at first, from 50% to 300%. It is how long your narration speaks over them or within 10 seconds of them.

Each can be **No limit**. The numbers are Bardo's rule of thumb: no network and no law gives one, and passing a limit is only shown. They apply to every channel and travel in the [settings file](backup.md#settings-file).

<a id="variety"></a>
## Variety notice

The [variety notice](uploading.md#variety) says when a video repeats most of what its channel's last videos do. Two numbers decide it:

- **Notice above**: the share of the things compared that must repeat, from 50% to 90% in steps of 5. It starts at 75%.
- **Compared with**: how many of the channel's last videos it looks back on, from 3 to 10. It starts at 5. A channel with fewer made videos shows no notice.

Both are Bardo's rule of thumb, not a network's number, and the notice never blocks. They apply to every channel and travel in the [settings file](backup.md#settings-file).

<a id="pacing"></a>
## Pacing check

The [pacing check](editor.md#pacing) lists, in the editor and in the render review, where the picture stays the same for longer than a limit. Each format has its own, from 2 to 30 seconds:

- **In a Short, list above**: it starts at 5 seconds.
- **In a long video, list above**: it starts at 10 seconds.

A video that uses a [learned style](styles.md) with measured reference files goes by the median shot of those files instead. Both numbers are Bardo's rule of thumb, and the check never blocks. They apply to every channel and travel in the [settings file](backup.md#settings-file).
