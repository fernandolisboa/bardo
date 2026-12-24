---
id: ai-reviews
title: AI checks of your work
group: production
---

# AI checks of your work

Bardo can have a model read what was made for a video and say what would make it better. It is one more opinion, from the model of your [AI checks](ai-providers.md#checks): it changes nothing, holds nothing back and starts nothing paid. You read each note and decide.

Today it reads the **script**, on the [Script](bardo:go/videos/script) stage, and the **pictures** of the scenes, on the [Scenes](bardo:go/videos/scenes) stage. The checks against facts are others: the [dossier check](script.md#dossier-check) and an ad's [claims check](script.md#claims).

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

<a id="pictures"></a>
## The picture check

**Check the pictures**, on the **Picture check** line over the scenes ([show me](bardo:show/videos/scenes#picture-check)), sends the drawn pictures, six at a time and made smaller (1,024 pixels on the long side), each with what its scene says, the prompt it was drawn from, its place and who appears, and the portraits it was drawn with. A picture in use and a new one waiting for you are read alike. The model looks for:

- a picture that does not show what the scene says;
- the wrong number of people, limbs, fingers or things;
- a deformed face, hand or object;
- garbled or stray text;
- a watermark or a logo;
- a character unlike the portrait;
- something out of the time or the place of the story.

Composed scenes, found media and what you import are not sent. Nothing is said of how an ad's product looks: [that check is yours](scenes.md#product-check).

**The notes stand with their scene.** Its row and its card say **To look at**, with how many notes and how many are serious, and the line over the scenes counts them. Pick the scene to read the notes under its picture. A new picture that waits for you still says **Review**: that choice is yours. A note on the picture in use has **Change this picture**, which opens the [scene's chat](scenes.md#chat) with the note written in it: change the words, and send it if you agree. Press it on a second note to ask for both in one change. [Draw again](scenes.md#redraw) is where it always was. Neither starts by itself.

**Each picture is paid for once.** The notes belong to that picture: one drawn again starts with none, and is the only one **Check the new pictures** sends. A check that stops midway keeps the notes it made, and running it again reads only what is left. **Check them all again**, once every picture was read, sends all of them.

On [Clips](clips.md#animate), the scenes whose picture has a serious note open are named beside the price of animating them. You can animate them anyway.

**Who checks the pictures**, in [Settings › API keys](bardo:show/settings/keys#picture-check-model), picks the **main model** of your AI checks (the default) or the **quick model** of the same provider, cheaper, which misses more. The [Google AI plan](google-plan.md) takes no pictures: the check goes to the Gemini key when you let it, or stops before anything is sent.

<a id="notes"></a>
## The notes

A note on a script quotes the sentence it is about, and one on a picture stands under it. Each says what is wrong, why it matters and what would fix it, and is **Serious** or **Minor**. One about the whole script, or whose sentence the model got wrong, stands under **On the whole script**. **Nothing to point out** means the model had no note.

With more than five open, the minor notes fold behind one line under the serious ones; select it to read them.

- **Dismiss** puts a note aside. The line with how many are dismissed, under the list, opens them, and **Bring back** undoes it.
- **Write again with these notes** sends the script and the notes still open, the folded ones too, to the model that writes, which writes the whole script again. It follows the same rules as any writing of the script: the dossier, or the brief of an ad. The new script waits [for your review](script.md#review) beside the current one, and the price is under the button.

The check belongs to the text it read. Change the script and the card says **Out of date**: the notes stay for you to read, nothing is sent by itself, and **Check again** reads the script as it is now. Changing who does your AI checks puts none out of date; the card says which model made it and when.

A new script waiting for review has its own check inside its card. Accepting the script brings the check along.

<a id="by-itself"></a>
## Checks that run by themselves

Every check is off until you ask for it. Tick **Check each new script** or **Check each new picture** under **Checks that run by themselves**, in a [channel's](channels.md#defaults) production defaults, and each script written for its videos is checked when the writing ends, and each picture when the drawing does. In a video's settings, the same group follows the channel or answers for that video alone; a loose video answers there too.

- Its price joins the estimate of the script or of the pictures, so you see both before you start.
- It starts only when the writing or the drawing ends well, and only if it still fits the video's [spend cap](projects.md#mode) and the budget of the provider that checks. When it does not fit, or that provider has no key, it does not start, and the place of its notes says why. Nothing is asked in the middle of your work, and nothing is held.
- Editing or accepting a script, or choosing between two pictures, starts nothing.
- A video that [runs ahead](run-ahead.md) is checked too. The run does not wait for it or stop at its notes: the list of what you have not seen says how many are open.

The switches go with the channel in the [settings file](backup.md#settings-file), and the checks of a video with its backup and its package. A version in another language starts with none.
