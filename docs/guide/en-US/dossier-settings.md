---
id: dossier-settings
title: Dossier settings
group: reference
place: settings/dossier
tour: dossier-settings
---

# Dossier settings

[Settings › Dossier](bardo:go/settings/dossier) holds how a video's [dossier](dossier.md) is researched, which licenses its found media may have and which model reviews its candidates. [Show me the tab](bardo:tour/dossier-settings).

<a id="research-depth"></a>
## Research depth

The depth a [research run](dossier.md#research) starts at: **Quick** (1 pass), **Full** (3 passes, the default) or **Exhaustive** (6 passes). A [channel](channels.md#defaults) can override it for its videos, and the Research tab of a dossier can pick another depth for one run. More passes find more and cost more; the Research tab shows the most a run can cost before it starts. The depth travels in the [settings file](backup.md#settings-file).

<a id="channels"></a>
## Channels with their own depth

The channels whose [Dossier research depth](channels.md#defaults) is not **As in Settings**, each with its depth. **Open Channels** goes there to change one.

<a id="sent"></a>
## What a research sends

What each run sends to Anthropic's Claude, with the Claude key (the project's own, when it has one), and what it never sends, as the [privacy policy](privacy.md#shared) says.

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

- **Quick model** (the default): Claude Haiku 5.5, less than a cent for a call of twelve thumbnails.
- **Main model**: the model Bardo writes everything else with. It reads more closely, for about forty times the price.

Each review shows its price before it starts, and the choice applies from the next review on. It travels in the [settings file](backup.md#settings-file).

<a id="reuse-threshold"></a>
## Reuse notice

**Reuse notice above** sets the share of someone else's material in a cut (found media, clips made from it, and declared imports that are not your own) above which Edit and the render, upload and export reviews show a [notice](editor.md#reuse), from 10% to 90% in steps of 5. 40% is Bardo's rule of thumb, not a network's number, and the notice never blocks. It travels in the [settings file](backup.md#settings-file).
