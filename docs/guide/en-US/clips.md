---
id: clips
title: Clips
group: production
place: videos/clips
tour: clips
---

# Clips

A clip animates a scene's image into a short video. Clips are optional: a scene without one shows its still image in the video. They live at the [Clips](bardo:go/videos/clips) stage, which opens once a scene has an image ([Scenes and images](scenes.md)). [Show me the stage](bardo:tour/clips).

<a id="animate"></a>
## Animating scenes

**Animate scenes without a clip** sends every scene that has an image and no clip to the video provider in one job; **Animate** on a scene does just that one. The video's [production mode](projects.md#mode) says which scenes the first button sends: with **Animated hook** it reads **Animate the hook** and sends only the scenes that start in the first 10 seconds, and with **Economy** there is none, since every scene stays a still with motion. **Animate** on a scene works in every mode. A scene of an ad that Bardo composed from a product image ([The scenes of an ad](scenes.md#ad)) is never animated, in any mode: the cut shows that picture as it is. Each clip runs as long as its scene is narrated, within the lengths the model allows; with a model of fixed lengths, a scene a little longer than one of them takes that shorter clip, [slowed to fit](#stretch). A scene that fails does not stop the others. When a scene's request fails at the provider, Bardo never sends it again on its own: not when the job waits out an outage and goes again, and not when Bardo is closed and opened again. Retrying the job yourself is what sends them, along with any scene the job had not sent yet. A scene whose clip the job already delivered is left alone, even if you have rejected or replaced that clip since, and a scene you animated on its own after the job was started is not sent again. A job cannot be retried while another job is animating one of its scenes: wait for that one to end. While the scenes are out of date after a new narration, nothing is animated until they are fitted to it or planned again ([Scenes](scenes.md#fit)).

Clips are made through Higgsfield, Kling or Google, with your own key for each ([Your API keys](api-keys.md#providers)), or from the credits of your Higgsfield plan once you sign in to it ([The Higgsfield plan](api-keys.md#higgsfield-plan)). **Cancel** on a clip job, in [Jobs](jobs.md#cancel-clips), asks the provider to cancel the clips it has not started: on Higgsfield's API and BytePlus ModelArk those cost nothing. A clip already being made, or sent to Kling, Google or the Higgsfield plan, still finishes and is billed, and **Retry** picks it up. A clip counts on [Costs](costs.md), and against the video's [cap](projects.md#mode), from the moment its provider accepts it, whether or not Bardo ever downloads it. A clip the provider reports as failed or declined is not billed and leaves no cost; one the provider can no longer account for (a request it has forgotten, say) keeps its cost, since it may have been charged. If a finished clip cannot be downloaded (its link expired, say), retrying the job fetches the same clip again instead of paying for another, and so does **Animate** on the scene ([A clip already paid for](#paid)). Google cannot tell Bardo whether a request whose answer never arrived (the connection dropped, or Bardo closed mid-request) started a clip. Bardo does not send such a request again on its own: the scene fails saying the clip may have been made, its price goes to Costs because Google may have charged for it, and retrying the job asks for a new clip. Check your usage at Google when the amount matters.

<a id="paid"></a>
## A clip already paid for

A clip job that was cancelled, or that could not download a finished clip, may leave behind a clip that is already paid for. While its job is still in [Jobs](jobs.md#cancel-clips) and the scene asks for that same clip, **Animate**, **Animate as a draft**, **Full resolution instead** and **Animate scenes without a clip** ask before doing anything. When it is the clip the scene would get next, a line under its model says so too. The choices:

- **Fetch the paid clip** collects the clip that was made (or waits for it, if it is still being made). Nothing is sent and nothing is added to [Costs](costs.md). When only some of the scenes have a paid clip, the button says how many it fetches and how many it animates (**Fetch 1, animate 2**), with the price of the ones it animates.
- **Pay again for a new clip** sends a new request and pays its price, shown on the button. With several scenes it reads **Pay for all 3 again**, or **Make all 3 new, paying again for 1**. The paid clip stays with its job, where **Retry** can still fetch it.
- **Cancel** does nothing.

It is the same clip only when nothing that went to the provider changed: the image, the motion prompt, the model, the clip's length, the references and the motion guide, the frame a [follow-on](#follow-on) starts from, and whether it is a draft or a full clip. Change any of them and **Animate** makes, and pays for, a new clip as usual. If the provider then says it made no clip, the scene fails and the cost leaves Costs; if it no longer knows the request, the cost stays.

A [follow-on](#follow-on) animated together with the scene before it, or while that scene is being animated, is a new clip, since it starts from the clip that scene is about to get. Right after a cancel, Bardo does not animate the scene until the cancelled job has stopped, since only then is it known whether its clip is paid for: try again in a moment.

An edit or a new clip asked for in the [scene chat](#chat), a draft's final and a fixed shot are not fetched this way: the chat's **New clip** always makes a new one at the price it shows, and **Retry** on the job is what brings the others. A request that Google never answered cannot be fetched either.

<a id="motion"></a>
## Motion

The **motion prompt** says how the image moves: one camera move and at most one simple action of the subject. Claude writes one for each scene when it [plans the scenes](scenes.md#plan); scenes planned before that use their image prompt, marked **Same as the image prompt**. **Edit motion** changes it for the scene's next clip, and saving it empty goes back to Claude's.

Under it, **Camera** says how the scene is shot, in four lines: **Position** (where the camera stands), **Lens**, **Move** and **The viewer learns** (what the shot tells). Claude fills them when it plans the scenes; scenes planned before show **Not set**. **Edit** on a line changes it, in a few words in English, and saving it empty leaves it to the picture. The clip's prompt carries them after the motion, so a change counts from the scene's next clip.

<a id="references"></a>
## What the clip sees

The pictures a scene's image was drawn with (the cast's portraits, the product's photo, the place and the recurring objects) also go to the video model with the scene's clip, on the models whose providers document reference pictures: today Seedance 2.0, Seedance 2.0 Mini, Seedance 2.5 and Happy Wan on the Higgsfield plan, Kling O3 Reference on the Higgsfield API, Kling 3.0 Omni with a Kling key, and Seedance 2.5, 2.5 Flash and 2.0 with a BytePlus ModelArk key. Kling O3 Reference and Kling 3.0 Omni take up to seven pictures, the scene's image and the frame a clip ends on counted among them, and the clip still starts exactly on the scene's image. Each goes with one job in the clip's prompt (who the person is, what the place looks like, the product's exact look), followed by rules on continuity, what not to add and keeping everything the same from frame to frame. People go first, then the product, the place and the objects; past the model's limit (or twelve references) the rest is left out. Every other model gets the scene's image and prompt as before, with the scene's camera line (see Motion) and without references. A person who has a [three-view sheet](scenes.md#sheet) goes as the sheet instead of the portrait, listed as **person, three-view sheet**; a sheet that can no longer be read gives way to the portrait.

Happy Wan and the Seedance models on BytePlus ModelArk take references only without a first frame: with references, the scene's image goes as the first of them, and the clip opens as close to it as the model can rather than exactly on it. A clip that must start or end on an exact frame (one that [starts from the scene before](#follow-on)) keeps its frames and goes without references on them. On ModelArk, Seedance 2.5 takes up to 30 pictures, 2.5 Flash 10 and 2.0 9, the scene's image counted among them; every picture goes inside the request itself, so these clips need nothing of the bucket that performed takes use. ModelArk refuses pictures it takes for real people, as it does for takes: a drawn cast is fine, a photo of a real face is not.

**References**, beside the clip's length and model, lists the references sent with their jobs, and the ones left out with why. Handing them over is free; the clip costs what any clip of its model costs. An image drawn before Bardo kept this list sends the portraits it was drawn with that the cast still has.

<a id="motion-guide"></a>
## Motion guide

A **motion guide** ([show me](bardo:show/videos/clips#clip-motion-guide)) is a short grey animation of simple shapes (boxes, balls, tubes, the ground and the sky) that shows the video model the clip's camera, lens, framing and timing as a picture to follow, not a sentence it may ignore. It is offered on a drawn scene whose video model takes reference videos: today Seedance 2.0, Seedance 2.0 Mini, Seedance 2.5 and Happy Wan on the Higgsfield plan, for a scene as long as the model takes one (2 to 15 seconds on Seedance 2.0 and its Mini).

**Make a motion guide** has the text model write the guide from the scene: what is said, what the picture shows, how it moves and its camera (see Motion), as long as the narration. An answer that is not a valid guide is asked for once more with what was wrong. Bardo then draws it on this computer, for free, with the renderer chosen under [Motion guides](motion-guide-settings.md): one frame of each shot (the **contact sheet**) and the guide itself, at the video's shape. The text model looks at the contact sheet once and may fix the guide; a fix is drawn again in place of the first. Writing and checking cost what two text requests cost, shown beside the button; drawing costs nothing. With **Ask each time** in Settings, the scene asks which renderer draws it. The C++ engine draws 1920 × 1080 only: on a tall video the scene says so and offers the Rust port for that guide, never switching by itself.

The scene then shows the contact sheet, what drew it and what the check said. **Play guide** opens it in your video player. **Approve guide** lets it go with the scene's clips; until then, clips go without it. Changing the scene's camera asks for approval again, and **Make the guide again** replaces it. **Remove guide** deletes it and its files.

An approved guide goes as the clip's first reference video, with one job in the prompt: the camera, the lens, the framing and the timing, never its grey look. The clip's notes name the guide's fingerprint and the renderer that drew it, or why it did not go (not approved, a model that takes no reference videos, a scene longer than the model takes, a clip that must start on an exact frame on Happy Wan). Handing it over is free; the clip costs what any clip of its model costs.

To change a guide, open **Adjust with AI** on the scene's clip and ask for another camera move or timing: *start wider*, *hold the push-in longer*. With a guide, the chat offers **Change the motion guide**, even before the scene has a clip. Applying it has the text model write the guide again from the current one and your request, with the same check and one retry, and draws it with the renderer that drew the first, for the same price as making a guide. The changed guide replaces the old one and waits for your approval before any clip uses it.

A guide of more than one shot lists its **Shots** under it, each with where it starts and ends. Once the guide is approved and the scene has a final clip made with it, **Fix this shot** makes a clip of only that shot's length: it starts on the clip's own frame where the shot begins and goes with that shot of the guide, and its first seconds replace that stretch of the clip, joined on your computer. The joined clip waits for your review as any [new clip](#review), and its notes name the shot and the guide. Its price is a clip of the shot's length. A shot that cannot be fixed on its own says why: the clip is a draft or plays slowed, the guide is not approved, the scene's video model cannot start on an exact frame beside a guide, or the shot is shorter or longer than the model takes.

<a id="model"></a>
## Video model

Each scene uses the video's default model unless you pick another one for it under **Video model**: the [production mode](projects.md#mode)'s model (Kling 2.6 or 3.0), or, in **All animated, channel's model**, the channel's, set on [Channels](bardo:go/channels). Pick it in steps, as on Channels: **Provider**, **Model**, **Version** and **Variant** ([Picking a model](channels.md#model-picker)); the first **Provider** entry goes back to the video's default. Models differ in look, in the lengths they accept and in price. When a provider retires a model, as Google did with Veo 3.1, the channels and scenes saved with it use the model the provider serves in its place, here Gemini Omni Flash at the same resolution; the stage or the scene names both models, and the price under the scene is the new model's. If a scene's model is no longer offered and nothing took its place, the scene says so; pick another one.

<a id="review"></a>
## Reviewing a clip

A new clip waits beside the current one as **New clip to review**. **Play** it first, then **Use new clip** or **Discard**. A scene's clip shows its length and model; **Use the still image** drops the clip and goes back to the image. When the scene's image changes after its clip was made, the clip is marked **Image changed**.

<a id="drafts"></a>
## Drafts and finals

When the channel's **Scene clips** is **A 480p draft first** ([Channels](channels.md#clip-drafts)) and the scene's video model has a draft tier, the scene's clip is made as a cheap 480p draft: the button reads **Animate as a draft**, and the line under the model gives the draft's price, then what its final adds, then the full clip's. The stage's *clips* figure says the drafts' price and what their finals will add, and so does the step on [Overview](overview.md); the video's whole estimate on [Projects](projects.md#mode) counts both too. Today the models with a draft tier are Seedance 2.0 and Seedance 2.5 on the Higgsfield plan, and Seedance 2.5 on BytePlus ModelArk; every other model makes its clips as before.

Review the draft as any new clip and use it: it plays in the cut, marked **Draft**. Then **Make the final**, with its price on the button, pays for the final, which keeps the draft you approved and never generates the clip again:

- **Seedance 2.5** finishes its own draft at 1080p from the draft's own request: the same motion, sharper. It does so within seven days of the draft on the Higgsfield plan, and within 14 days on BytePlus ModelArk; an older draft shows **Too old for its model to finish**.
- **Seedance 2.0** cannot finish its drafts, so the draft is upscaled to 1080p by Topaz: the very same frames. Higgsfield does not price an upscale before it runs, so its price is an estimate until a real upscale is measured.

The final waits for review beside the draft, like any new clip. **Full resolution instead** skips the draft and makes a new clip at the model's own resolution, at its full price: a new generation, so the motion and acting change. Costs lists drafts and finals apart. Clips made before you turned drafts on stay as they are.

<a id="follow-on"></a>
## Starting from the scene before

**Start from the previous scene** ([show me](bardo:show/videos/clips#clip-follow-on)), under a drawn scene's model, makes its next clip start from the last frame the viewer sees of the scene before, instead of from the scene's own image, so the two shots flow into each other with no cut in the picture. That frame is the last one the cut shows of the scene before: its clip's last frame (a new clip waiting for review counts, so a run can chain scenes), its still picture, or the last frame of found footage as the scene plays it. A picture Bardo composed, such as an ad's product shot, is never handed to a model, so a scene after one does not offer the option. Bardo reads it on your computer and hands it to the video model with the motion prompt, which then says where the shot goes. It is off unless you turn it on. Bardo marks **Continues the scene before** on a scene the planner said continues the one before it, in the same place with at least one person of the cast in common; the mark never turns the option on.

With a model that ends on a given frame, **and end on this scene's image** also hands over the scene's image as the clip's last frame, so the clip arrives where the scene was drawn. With other models the option is not shown, and the clip only starts from the scene before.

A clip that starts from the scene before is made after the clip it starts from: in a run of several scenes, a chain is made in order, and a scene whose clip before is being made by a job started earlier waits for that job. If the clip before was not made, in the same run or in that earlier job, the scene fails without being sent. It is sent once and costs what any clip of its model costs. Its clip is tagged **Follow-on**. When the scene before changes so that it no longer ends on that frame (a new clip, its still image, footage trimmed another way), the clip is marked **Scene before changed** and the cut shows the scene's still until you animate it again; a follow-on after it changes with it. When a run made both clips, use the scene before's new clip first: a follow-on used before it reads **Use the new clip of the scene before first**, and plays once you do. The frame comes from the scenes as planned, so trimming the scene before in the editor does not change it.

After a found scene, the option is offered only when that footage or picture may go to a video model: its license allows changes, it is not a declared import other than your own, and the [media review](dossier.md#media-review) read it and found no identifiable person or minor. Otherwise the scene says why. A clip made from a frame of found media is a derived clip: every post that shows it credits that media as adapted, and it counts as [someone else's material](editor.md#reuse).

<a id="chat"></a>
## Adjusting a clip with AI

**Adjust with AI**, under a scene's clip, opens the [scene chat](scenes.md#chat) on the clip; the chat's **Image** and **Clip** buttons switch what your next request is about. Write what should change in the clip: *slower camera*, *she turns to the window*, *make the cup white*. Claude looks at the scene's image and three frames of the clip (its first, middle and last, taken on your computer, at no cost), and answers with what it understood and up to three options, each with its price:

- **Edit this clip** sends the clip itself to Gemini Omni with Claude's instruction in English, and Gemini Omni changes only what was asked: the motion, the timing and the scene's image stay. It fits changes to how things look (a color, an object, the light), and Claude recommends it for those unless the image is one other scenes are drawn from (see the last option). It is offered when you have a Gemini key, the clip is 3 to 15 seconds long and its frame is 16:9 or 9:16. A scene of the [product in use](#product-check) does not offer it, nor does a [draft](#drafts): an edit of a draft would be a low-resolution clip with no final, so use **Make the final** first and edit the final. Its price is the clip's seconds at Gemini Omni's rate, for the scene's resolution when the scene uses Gemini Omni and 720p otherwise, recorded in Costs with the job that made it. Google does not edit uploaded videos in the European Economic Area, Switzerland or the UK; there the edit fails as not allowed, **Details** under it gives Google's reason, and **New clip** is the way to go.
- **New clip** makes a new clip from the same image, moved by the motion prompt rewritten with your change, with the scene's video model. It fits changes to movement and camera, and Claude recommends it for those. Its price is the scene's [next clip](#cost).
- **Edit the image, then a new clip** first edits the scene's image, as **Edit this image** does on Scenes. The new image waits for your review: **Use new image** starts the new clip from it by itself, and **Keep current** ends the option with nothing animated. Its price, shown up front, is the edit plus the clip. Claude recommends it when the change should hold in the still picture too, such as when the image is the one other scenes of the same place are drawn from ([The same place](scenes.md#same-place)). If, by the time you use the new image, the clip would cost more than the price shown or reach a budget, it does not start: the scene keeps the rewritten motion prompt, so animating it again makes the clip asked for. A scene of the [product in use](#product-check) does not offer this option: edit its image in the image chat, check the product, then ask for a new clip.

You can apply any option offered, whichever Claude recommends. Sending pays only for Claude's reply; nothing is made until you apply an option, and past a budget Bardo asks first, once for the edit and the clip together. The new clip waits beside the current one as any [new clip](#review): **Use new clip** also makes the rewritten motion prompt the scene's (unless you changed it since), and **Discard** leaves the scene as it was. While a new image or clip waits for review, no option applies. An option proposed for a clip or image the scene no longer has does not apply: send the request again. If the clip's file is gone, Claude sees the image only. An edit applies only to the clip it was proposed for: if the scene uses another clip before the edit is sent, nothing is sent. Bardo hands the clip to Google with the request, or uploads it first when it is large, and sends the edit once: if Google's answer is lost on the way, the edit may have been made and charged, so it counts in Costs and is not sent again unless you retry.

<a id="product-check"></a>
## The product in use

A scene of the [product in use](scenes.md#product-check) is animated only once you checked the product in its picture; until then it reads **Check product** and **Animate scenes without a clip** leaves it out. Its motion prompt starts with a fixed sentence: the product stays rigid and unchanged, and only the camera or the person moves. Its clip waits for a check of its own: **Play** it and watch the product, then **It stays the same**. Until you check it, the cut plays the checked picture instead of the clip. A new clip used for the scene must be checked again.

<a id="stretch"></a>
## Slowed clips

A model of fixed lengths (Kling 2.6 makes 5 or 10 seconds) rarely has the length of a scene. Instead of paying for the longer clip and cutting the rest away, Bardo asks for the shorter one and plays it slower, so it ends with the scene: by default, a 6.5-second scene pays for 5 seconds, not 10. **Next clip** is then followed by **Plays slowed to fit the scene**, and the clip is tagged **Slowed to fit**; the editor's inspector shows both its length as made and the length it plays.

Bardo blends the frames in between instead of repeating them, so a slowed clip does not stutter. By default a clip stretches by up to 40%, which plays it at about 70% of its speed or faster; a scene too long for that takes the next length and plays at its own speed, and a scene longer than every length takes the longest, slowed as far as the limit goes. **Play** on a scene opens the clip's file as it was made; the editor's preview and the render show it slowed. The channel sets the limit, or turns slowing off, under [Clip length](channels.md#clip-length). A clip keeps the limit it was made under: changing the channel changes the clips made next, never the ones you have. Models that take any length in a range make each clip as long as its scene and are never slowed.

<a id="cost"></a>
## What a clip costs

Under the model, **Next clip** ([show me](bardo:show/videos/clips#clip-cost)) says how long the scene's next clip will run, whether it will play slowed, and what it costs at the provider's rate; the estimate under **Animate scenes without a clip** adds them up for the run. The provider bills each second. A model with no rate in [Costs](bardo:go/costs) says so, and you can add its price there.
