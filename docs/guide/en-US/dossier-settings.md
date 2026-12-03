---
id: dossier-settings
title: Dossier settings
group: reference
place: settings/dossier
tour: dossier-settings
---

# Dossier settings

[Settings › Dossier](bardo:go/settings/dossier) holds how a video's [dossier](dossier.md) is researched. [Show me the tab](bardo:tour/dossier-settings).

<a id="research-depth"></a>
## Research depth

The depth a [research run](dossier.md#research) starts at: **Quick** (1 pass), **Full** (3 passes, the default) or **Exhaustive** (6 passes). A [channel](channels.md#defaults) can override it for its videos, and the Topic tab of a dossier can pick another depth for one run. More passes find more and cost more; the Topic tab shows the most a run can cost before it starts. The depth travels in the [settings file](backup.md#settings-file).

<a id="channels"></a>
## Channels with their own depth

The channels whose [Dossier research depth](channels.md#defaults) is not **As in Settings**, each with its depth. **Open Channels** goes there to change one.

<a id="sent"></a>
## What a research sends

What each run sends to Anthropic's Claude, with the Claude key (the project's own, when it has one), and what it never sends, as the [privacy policy](privacy.md#shared) says.
