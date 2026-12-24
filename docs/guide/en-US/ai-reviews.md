---
id: ai-reviews
title: AI checks of your work
group: production
---

# AI checks of your work

Bardo can have a model read what was made for a video and say what would make it better. It is one more opinion, from the model of your [AI checks](ai-providers.md#checks): it changes nothing, holds nothing back and starts nothing paid. You read each note and decide.

Today it reads two things: the **script**, on the [Script](bardo:go/videos/script) stage, and the **entries a research wrote** in a [dossier](bardo:go/videos/dossier). What the script states is checked elsewhere: the [dossier check](script.md#dossier-check) and an ad's [claims check](script.md#claims).

<a id="script"></a>
## The script check

**Check the script**, in the **Script check** card under the script ([show me](bardo:show/videos/script#script-check)), sends the script as numbered sentences, with the video's title, angle, target length and language. The model looks for:

- an opening that gives no reason to stay;
- parts out of order, or a thread that is lost;
- the same idea said twice;
- stretches that drag;
- sentences hard to say or to follow by ear;
- something the title or the script promises and never gives;
- an ending that stops short or goes on too long;
- wording that sounds made by a machine.

**It does not judge facts.** The card says so, and says when nothing else checks them either: a video with no [dossier](dossier.md), or whose dossier has no confirmed entry yet. A script with no notes is not a script that is true.

A [version in another language](script.md#versions) is read beside the script it was adapted from, and the model also looks for meaning lost or changed, idioms carried over word by word, and units, dates or names left as they were.

The price and the model that will check are under the button. The check reads the script as saved, so save your edits first. It runs as a job of its own ([Jobs](jobs.md)), one at a time for each video: if it fails or you cancel it, the script and its job stay as they were.

<a id="notes"></a>
## The notes

Each note quotes the sentence it is about, says what is wrong, why it matters and what would fix it, and is **Serious** or **Minor**. One about the whole script, or whose sentence the model got wrong, stands under **On the whole script**. **Nothing to point out** means the model had no note.

With more than five open, the minor notes fold behind one line under the serious ones; select it to read them.

- **Dismiss** puts a note aside. The line with how many are dismissed, under the list, opens them, and **Bring back** undoes it.
- **Write again with these notes** sends the script and the notes still open, the folded ones too, to the model that writes, which writes the whole script again. It follows the same rules as any writing of the script: the dossier, or the brief of an ad. The new script waits [for your review](script.md#review) beside the current one, and the price is under the button.

The check belongs to the text it read. Change the script and the card says **Out of date**: the notes stay for you to read, nothing is sent by itself, and **Check again** reads the script as it is now. Changing who does your AI checks puts none out of date; the card says which model made it and when.

A new script waiting for review has its own check inside its card. Accepting the script brings the check along.

<a id="dossier"></a>
## The check of a dossier's entries

A [research run](dossier.md#research) reads web pages, keeps notes, and has the entries written from those notes. **Check the entries**, in the **Check against the research** card over the list of the **Entries** tab ([show me](bardo:show/videos/dossier#dossier-check)), sends each entry that waits for you beside the notes of the passes it came from. The model says of each:

- **Matches the research**: nothing to point out;
- **The research notes say otherwise**: they say less than the entry, or something else;
- **Not in the research notes**: none of them holds what it says;
- **Number, date or name differs**: a number, a date, a place or a name is not the one in the research notes;
- **Contradicts another entry**: two entries cannot both be so. The note stands on both rows and quotes the other entry; dismiss it once;
- **Myth marked as fact**: the notes tell it as a legend, a rumour or a disputed claim.

**It reads the research notes, not the pages.** If the research misread a page, this check does not see it, and the card says so. To check the page itself, open the entry's source.

What it finds is an **AI note**, apart from the research notes. It stands under its entry and can be dismissed and brought back like any other. The **With AI notes** filter lists only those entries. Nothing is confirmed, rejected or changed: **Confirm** works on an entry with a note as on any other. Only [**Confirm all waiting**](dossier.md#review) passes over the entries with a serious AI note still open, and says how many. It confirms those with only minor ones, and says how many before you answer.

- **What it reads.** The entries a research wrote that wait for you, and those a [run ahead](run-ahead.md) confirmed that you have not looked at. An entry you typed or edited came from you, not from a note, so it is not read; one you edit loses its note. Fiction is not read either.
- **A large research** goes in groups of up to 40 entries, each with only the notes those entries need. Each answer is kept before the next is asked for, so running a stopped check again from [Jobs](jobs.md) pays only for what is left.
- **After another research**, the button reads the entries not read yet, and says how many. With none left, **Check them all again** reads them all.
- **The research notes stay on the computer where the research ran.** In a video that came in a package, or in a version in another language, the entries are there and the research notes are not: the card says so and offers no check. What a check had already said comes with the package, and the card still shows when it was made.

<a id="by-itself"></a>
## Checks that run by themselves

Every check is off until you ask for it. Tick **Check each new script** under **Checks that run by themselves**, in a [channel's](channels.md#defaults) production defaults, and each script written for its videos is checked when the writing ends. **Check the entries of each research** does the same for the entries a research run writes. In a video's settings, the same group, with shorter names, follows the channel or answers for that video alone; a loose video answers there too.

- Its price joins the estimate of the script, or of the research, so you see both before you start.
- It starts only when that work ends well, and only if it still fits the video's [spend cap](projects.md#mode) and the budget of the provider that checks. When it does not fit, or that provider has no key, it does not start, and the card says why. Nothing is asked in the middle of your work, and nothing is held.
- Editing or accepting a script, or editing or confirming an entry, starts nothing.
- A video that [runs ahead](run-ahead.md) is checked too. The run does not wait for it or stop at its notes: the list of what you have not seen says how many are open.

The switches go with the channel in the [settings file](backup.md#settings-file), and the checks of a video with its backup and its package. A version in another language starts with none.
