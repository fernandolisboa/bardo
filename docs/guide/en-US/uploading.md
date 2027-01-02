---
id: uploading
title: Uploading and scheduling
group: publishing
place: videos/publish
tour: publish
---

# Uploading and scheduling

The [Publish](bardo:go/videos/publish) stage turns each rendered file into a post: it writes the post's text for each network, then uploads it to a connected YouTube, Instagram Reels, TikTok or X account, or [exports](exporting.md) it for you to post by hand. Nothing leaves your computer until you confirm a review. [Show me the stage](bardo:tour/publish).

What explains a part of the stage (what Publish prepares, the chapters, the thumbnail, the credits and **Check the pages again**, the post and what a sync reads, **Before this ad goes out**, **Export for ads** and its texts and windows) is a sentence of the help menu, behind the **?** in the header, while that part is on screen, with **More in the guide** under it. A line that always shows says what **As posted** adds to your text, what **Out of date** means beside a render or an export, and what **Also show in Feed** does; what to type as a Reel's **Cover** or an ad's **Brand accounts (optional)** shows while you are in the field. An ⓘ stays where a click costs money (writing the metadata, the thumbnail's text, the chapters, checking the post texts, a post on X), where a network's rule applies (**Made for kids**, sending the thumbnail, the synthetic-content label, the commercial disclosure) and beside the upload review, since a sent file cannot be taken back.

<a id="networks"></a>
## One post per network

Each [network account](network-accounts.md) of the channel is a row, with its handle, the post's title or caption, its state and its last export. Pick a row to see its post in the inspector, [what to do next](#next) with it first. The line over the list counts the networks rendered, exported and posted, and says whether the texts are written or edited and what writing them cost. Tick the networks to export there; the inspector's heading says **Included** for one that is ticked.

Its texts start with what people see first: the thumbnail (a scene of the video until you save one, and for every network that takes no thumbnail), the title or caption cut about where a phone cuts it, and the account. It follows what you type. No network publishes where it cuts, and it changes with the screen, so take it as a guide: put what matters in the first words.

A long video whose YouTube post goes without a [thumbnail](#thumbnail), none saved or changed since it was, or without [chapters](#chapters) in its description, says so with YouTube's [next step](#next), on the line under the stages while another network is picked, and in the upload review, each with a button that goes to its card. Nothing waits for them, and the notice goes once the video is posted.

A network needs its file from the [Render](render.md) stage first; until then its row says **Not rendered**. **Ready** means that the file is there, shows the video as it is now, and its post can go. **Out of date** means that the edit or the preset changed after the file was rendered: it can still be [exported](exporting.md#export) as it is, and an upload waits for a new render. **File gone** means that the file was moved or deleted: the network can be neither exported nor uploaded until you render it again, and **Open Render**, on the line under the stages and under the network's name, takes you there. While a render has the file to write, the row says **Rendering**.

<a id="next"></a>
## What to do next

Right under the picked network's name, **Post** says where the post stands and leads with the one thing to do next ([show me](bardo:show/videos/publish#publish-upload)):

| The network | What leads | Beside it |
| --- | --- | --- |
| Has no file, or its file is gone or out of date | **Open Render** | |
| Has no texts yet | **Write metadata**, over the list | |
| Is ready, with its account connected | **Review upload** | **Export** |
| Is ready, with no account connected | **Export** | **Connect the account** |
| Is ready, and Bardo doesn't upload to it (Kick) | **Export** | |
| Is an ad with items to acknowledge, posted by hand | **Go to the ad's items** | **Export**, off until then |
| Was exported and is not posted | the field for the post's link, with **Mark as posted** | **Show in folder**, **Review upload** when it can go, and **Open Render** when the video changed since |
| Has an upload that is scheduled, stopped, failed or missed | **Change time**, **Resume**, **Retry** or **Post now** | what else [its state](#states) offers |
| Is posted | **Open post** | **Change link**, **Unlink** |

An upload whose account is not connected leads with **Connect the account** first; a video already scheduled on YouTube goes public without it, so there it only stands beside. A post that is already up offers **Upload again** in place of **Review upload**. What the network asks you to say about [synthetic content](#disclosure), and the thumbnail or chapters a YouTube post still goes without, are said there too, until the post is sent. The texts come after it, then a long video's chapters and thumbnail, then the file that goes out with its credits.

<a id="video"></a>
## The file that goes out

The rendered file plays under the post's texts, beside its details, its credits and its last export ([show me](bardo:show/videos/publish#publish-video)). Press play to watch and hear exactly what will be posted, in the network's shape, before you confirm anything. **Out of date** beside its title means the edit changed after it was rendered: what plays is still the file that would be posted. **Open the edit** opens the editor at the same moment. If the file was moved or deleted, it says so in the player's place: [render the network again](render.md#last).

<a id="metadata"></a>
## Metadata and its limits

**Write metadata** has the text model write every network's post at once, from what the video says, the channel and each account's [metadata defaults](network-accounts.md#metadata), with the project's metadata template. It runs as a job and its cost goes to [Costs](bardo:go/costs); **Write all again** replaces every network's text, and **Write this one again**, under a network's fields, replaces that network's alone. Either one asks first when it would replace something you wrote, saved or not. With one network there is only **Write again**.

Edit each network's post in the inspector. YouTube's brings [three titles](#titles) to choose from. Each field counts against the network's limit, and a post over a limit can't be exported or uploaded until you fix it:

| Network | Title | Description or caption | Tags |
| --- | --- | --- | --- |
| YouTube | 100 characters | 5,000 characters | 500 characters in all |
| TikTok | none | 2,200 characters | as hashtags in the caption |
| Instagram Reels | none | 2,200 characters | up to 5 hashtags in the caption |
| X | none | 280 characters | as hashtags in the post |
| Kick | 100 characters | none | up to 10 |

YouTube also takes no < or > in the title or description. The account's footer, the [credits](#credits) when they go in the text, and the hashtags are added as the network gets them, and the count includes them; **As posted**, under the fields, shows the result. **Save** keeps your edits and **Revert** goes back to what was saved. Edits you leave without saving [stay with their network](projects.md#unsaved); **Export** and the upload review's confirm button wait until you save or revert them. The row of a network that holds such edits says **Not saved**. The thumbnail's texts and a chapter's name are part of YouTube's post, so edits of those wait too. An upload review that is open shows the post as you saved it.

<a id="titles"></a>
## Three titles for YouTube

For YouTube, the text model writes three titles, each taking a road of its own: what is at stake, the question the video answers, and its strongest fact said plainly. It is told whether the video is a Short or a long one, since a Short's title is read over a video that is already playing and a long video's has to make someone choose it.

The [decision engine](ai-providers.md#decision-engine) reads the script and picks the one your audience is most likely to choose among those the video pays off. That one goes in the **Title** field, which stays yours to type in. The others are under it, in **Other titles**: **Use** puts one in the field, and **Save** keeps it. Picking a title or typing your own never loses the three; writing the texts again replaces them. A [run ahead](run-ahead.md) uses the title the engine picked.

Without a TypeSafe key, or when the engine does not answer, the first title written goes in the field and nothing stops. The pick is part of the price in the **Write metadata** button, and costs well under a cent. [Ads](brief.md) and [highlights](highlights.md) get one title, and so does a video written before this existed.

**Testing them.** YouTube Studio, on a computer, can show up to three titles of a long video to different viewers and keep the one that brings the most watch time. Copy each title with the button beside it, then open the video in YouTube Studio and select **A/B Testing** beside the title. YouTube asks for its advanced features to be on, and does not test Shorts, premieres, scheduled live streams, private videos, or videos made for kids or for mature audiences; a test takes up to two weeks, and changing the title meanwhile stops it. See [YouTube's help](https://support.google.com/youtube/answer/16391400). Bardo cannot start the test for you: YouTube gives apps no way to.

<a id="thumbnail"></a>
## Thumbnail

A long video's YouTube post has a **Thumbnail** ([show me](bardo:show/videos/publish#publish-thumbnail)) card in the inspector: the picture YouTube shows before the video plays, 1280 × 720. A Short has none, because YouTube takes a Short's thumbnail from the video; one line says so, and that it has no [chapters](#chapters) either.

- **Write with Claude** (the button names who writes the video) writes the thumbnail's text (a short hook that adds to the title) and a prompt for its background, from the script and the Thumbnail [template](templates.md). It looks for the strongest concrete image or fact in the script and keeps the ending to itself. A [highlight](highlights.md) has no script, so its thumbnail is written from its title. The button shows what the call costs, the script included.
- **Text** is drawn in big letters, up to 40 characters; leave it empty for the picture alone. Pick its **Text position** (top or bottom, left, middle or right) and its **Look**: Bold (white with a black outline), Yellow (yellow with a black outline) or Banner (white on a dark band). Each channel has a default look in its [form](channels.md#defaults).
- **Background** is a strip of pictures: the project's scene images, free, and every background drawn so far. **Draw a background** has the channel's image model draw one from the **Background prompt**, in the video's [visual style](projects.md#style), after showing its cost. It takes the prompt as you typed it, applied or not. Drawing again adds to the strip and never replaces the picture in use. A background prompt written before the style changed may still name the earlier look: write it again first. A [highlight](highlights.md) has no scene images, so its backgrounds are the ones you draw.
- **Save thumbnail** makes the picture, off to the side so Bardo stays responsive, and shows it. It waits while the text or the prompt is [not saved](projects.md#unsaved): **Apply** saves both, **Revert** goes back. Changes after that mark it **Changed since it was saved** until you save again.

When a button cannot do its work, for a missing key or an empty prompt, it says why right under it.

The saved picture goes with the YouTube upload (see [the review](#review)) and into the YouTube folder of an [export](exporting.md#folder).

A thumbnail made while the video [ran ahead](run-ahead.md#extras) is marked **Unseen** beside the title, with **Mark seen**. Changing it marks it seen too.

<a id="chapters"></a>
## Chapters

The YouTube card of a long video also has **Chapters**: named parts of YouTube's progress bar, from timestamps Bardo adds to the description. **Write chapters** has the text model split the narration into chapters from the Chapters template, each starting at a sentence, with a short title.

Each chapter shows its time in the cut as it is now (`m:ss`, or `h:mm:ss` from an hour). Rename one, remove it, or start it a sentence earlier or later; the first always starts at 0:00. A name you leave without saving [stays with its chapter](projects.md#unsaved). Chapters follow the narration, so trimming the cut in the editor moves their times with it.

**Add chapters to the description**, on unless you turn it off, puts them between the description and the account's footer, and they count toward YouTube's 5,000 characters; when they would push the description past that, or a title holds a < or >, they stay out with a warning. Credits in the text take their room first: chapters that no longer fit after them are left out of the post. YouTube shows chapters only when there are at least three, each at least 10 seconds long, the first at 0:00. Chapters that break a rule, or start in a part the cut removed, are left out of the description with a warning that says why, so they never stop an upload or export. A narration made after the chapters were written asks you to write them again.

A [highlight](highlights.md) has no narrated script, so Bardo writes no chapters for it. To have them, [write the metadata](#metadata), then type the times in YouTube's description, one per line, such as `0:00 Opening`, by the same rules. Bardo does not check them, so read them again after changing the cut, and writing YouTube's texts again replaces them.

<a id="texts-check"></a>
## A second opinion on the texts

**Check the post texts**, under each network's fields ([show me](bardo:show/videos/publish#publish-texts-check)), has the model of your [AI checks](ai-providers.md#checks) read every network's texts, the thumbnail and the chapters beside what is said in the video. It leaves notes on what does not work: a promise the video does not keep, a wasted first line, tags about something else, a misnamed chapter. The button says the price. Notes change nothing, and no export or upload waits for them. See [The post texts check](ai-reviews.md#post-texts).

<a id="disclosure"></a>
## Synthetic content

When the narrator's voice is flagged as a clone or a realistic synthetic voice, or the cut uses a performed clip of a realistic look ([Using a performed clip](capture.md#use)), or a highlight's voice was [changed into a narrator's](highlights.md#sound) or [dubbed](highlights.md#languages), or such a narrator speaks [before or after a highlight](highlights.md#narrated), each network asks you to say so, and Bardo reminds you on every network's post, beside its [next step](#next):

- **YouTube**: "Altered or synthetic content", which the upload review ticks for you.
- **Instagram**: the AI info label, which the review ticks for you.
- **TikTok**: the AI-generated content label, which you turn on in the TikTok app; the review's reminder brings it up when the draft arrives.
- **X**: the Made with AI label, which the upload review ticks for you. Posting an export by hand, say it in the post's text.
- **Kick** has no label: say it in the title.

An export's metadata file says where to set the label on each network.

In a video whose [dossier](dossier.md#marks) uses *Real facts*, the disclosure is also on, with the reason listed beside it, when the cut shows a [reconstruction](scenes.md#found) (a drawn scene of a real event or person), drawn scenes in a look that reads as a photograph (a photographic catalog style, a learned look, or a look from the channel's notes), a clip a video model made from found media, a [3D model](scenes.md#3d-model), or a [written 3D scene](scenes.md#3d-written). You may turn it off; the review still says why it was on. The upload and export reviews also show [someone else's material](editor.md#reuse) in the cut.

<a id="variety"></a>
## Variety notice

YouTube's channel monetization policies refuse channels whose videos feel interchangeable. The upload and export reviews compare the video with the last videos its channel made (rendered or posted, the newest five unless you change it) and show a notice when it repeats most of what they do. The [Overview](overview.md#variety) shows the same for a video in progress.

Bardo compares what it already holds, on this computer, at no cost and with no AI:

| What | The same when |
| --- | --- |
| Script template | the script was written with the same version of the same [template](templates.md) |
| Script length, number of scenes | they differ by 10% or less, or by one scene |
| Visual style | most scenes were drawn in the same look |
| First words of the script, of the title | the first three words match; case, punctuation and which number it is do not count |
| Thumbnail look | the saved [thumbnail](#thumbnail) uses the same look, with its text in the same place |
| Mix of scene kinds | composed, drawn, found and animated scenes come in the same shares, give or take 10% |
| Music prompt | at least half of its longer words are the same |

Something counts as repeated when more than half of those last videos are the same as this one in it. What the video does not have yet is left out, and with fewer than four things to compare there is no notice. The notice names each one that repeats, with how many of the last videos share it, and each name opens the place to change it; a change to the template reaches the next scripts.

The limit (75% of what was compared) and how many videos are compared are Bardo's rule of thumb, not a network's number; change both in [Settings › Checks](checks-settings.md#variety). A channel keeping one format on purpose stays under the limit as long as what it says is new. The notice never blocks, and nothing is sent anywhere. Ads, [highlights](highlights.md) and loose videos are not compared, and a channel with fewer videos than the comparison asks for shows nothing.

<a id="credits"></a>
## Credits

Whatever a render shows that is not your own (found footage, a clip adapted from it, a declared import other than My own, the ground of a [relief map](scenes.md#3d-map)) is credited in every post. The picked network's **Credits** shows the block and where it goes:

- **At the end of the post's text**, after the footer, when it fits within the network's limit.
- **On a credits card** the video ends on, when the text has no room for it: black pages of white text, at least 3 seconds each, counted in the network's length limit, and the text says where the credits are when it has room for that line. Kick and TikTok always get the card; YouTube, Instagram and X get it when the block would take more than half of their text limit, or did not fit the text written when the video was rendered.

A credit names the title and the author, the license and its address, that it was changed (Bardo crops and scales every file), what a clip made from found media was adapted from, and the page it came from. Then come the conditions (such as a notice, for NASA, Pexels and Pixabay, that the people, brands or agencies shown do not endorse the video), the declared imports' notices, the dramatization notice when the video mixes facts and fiction, and the ShareAlike note when a credit asks for it. The block is in the video's language, and the export's `metadata.txt` carries it too.

A file from a [custom bank](media-banks.md#custom) also lists, under **Licenses a custom bank's description claims**, the value the bank gave and the license its description read it as, with the description's name and version, so a wrong mapping is caught before the post; the upload review lists the same.

If the text grew after the render so that neither the text nor the card carries the credits, the network reads **Credits don't fit**, and the upload review and the export refuse it: shorten the text, or render again so the video ends on a card.

A video that shows [excerpts](editor.md#excerpts) of works you comment on also has **Save the record…** here: a text file, for you, of every excerpt the network's file shows. When the file you posted is not the last one rendered, it asks which.

<a id="page-recheck"></a>
## Checking the pages again

**Check the pages again** asks each media bank, for free, whether it still offers each found file the renders show under the license Bardo recorded. Each file reads unchanged, no longer offered, now under another license (with **Open the page**), or not checked now (no key, the bank's limit, no connection). A file from a [custom bank](media-banks.md#custom) is not checked: a description has no way to look one result up. It never blocks publishing: the license record keeps what the page said when you approved the file, and the decision is yours.

<a id="review"></a>
## The upload review

A connected account offers **Review upload**, right under the network's name, once its post can go. Until then the line there says what comes first: the account to connect, a render that is running, missing or out of date, texts that are missing or break the network's limits, or a file that doesn't meet the network's specs. The review opens in the same place and shows exactly what goes:

- the file, the account, and the title, description and tags (or the caption) as the network gets them;
- on YouTube, the saved [thumbnail](#thumbnail) with **Send this thumbnail**, ticked;
- your choices: visibility and made for kids on YouTube, the cover and Also show in Feed on Instagram, the synthetic-content label;
- on X, what X bills for the post, and a question first when it would reach X's budget;
- where the [credits](#credits) go: at the end of the text, or on the card the video ends on;
- when it goes (see [below](#schedule));
- if the project already has a post on that network, a box to replace it in Bardo (the post itself stays on the network);
- how many things a [run ahead](run-ahead.md#unseen) made that you have not looked at, with a way to the list. It keeps nothing from going.

Confirming starts the upload as a job, with its progress here and in Jobs. YouTube sets the thumbnail once it has the video; if it refuses, the video stays up and the post says why. Most often the channel is not verified for custom thumbnails: verify it at youtube.com/verify. Either way you can set the picture in YouTube Studio from the exported file. If the render, the cut, the metadata or the thumbnail changes while the review is open, Bardo closes it and asks you to review again. A video you [run ahead](run-ahead.md#post) can be posted without this review, only to the accounts you tick for it. Each network's guide has the details: [YouTube](connect-youtube.md#upload), [Instagram](connect-instagram.md#upload), [TikTok](connect-tiktok.md#draft), [X](connect-x.md#upload).

<a id="commercial"></a>
## Commercial disclosure

A post that promotes something says so, apart from the [synthetic-content](#disclosure) label. An ad's upload review has **Commercial disclosure**: **None**, **Your brand** (your own brand or business) or **Paid partnership** (someone else's product, promoted for them). It starts from whose the product is on its [product page](products.md): your own product starts at Your brand, a client's at Paid partnership. You decide; a change applies to that upload and is kept with the post. Each network takes it in its own way:

| Network | Your brand | Paid partnership |
| --- | --- | --- |
| YouTube | nothing to set | Bardo declares the paid promotion with the upload, which YouTube shows as **Includes paid promotion**; once the video is up, **Open in YouTube Studio** lets you check it |
| Instagram | nothing to set | Bardo sends the **Paid partnership** label with the Reel, with up to two brand accounts (their Instagram account ids); if Instagram refuses the label, Bardo shows why and never posts without it |
| TikTok | turn on **Disclose post content** and pick **Your brand** in the app, before posting the draft | the same, picking **Branded content**; TikTok does not allow branded content on a private post |
| X | nothing to set | Bardo sends X's paid partnership label with the post |
| Kick | no label: a reminder in `metadata.txt` | no label: a reminder in `metadata.txt` to say so in the post |

An export is posted by hand, so it carries no label: each network's `metadata.txt` names the disclosure and what to turn on when you post ([Exporting](exporting.md#folder)).

<a id="ad-review"></a>
## Before an ad goes out

An ad's Publish stage has a **Before this ad goes out** card under the networks:

- **Claims in the post texts.** Writing the metadata of an ad uses the Ad metadata [template](templates.md), and the model of your [AI checks](ai-providers.md#checks) then reads every network's title and text and ties each statement about the product to a claim of the [Brief](brief.md) stage, as the [claims check](script.md#claims) does for the script. The card lists what no claim backs. After you edit the texts, or the brief changes, it says so: **Check the post texts** checks them again, showing its cost first.
- **The items to acknowledge**: each sensitive claim the script or the texts use, each statement no claim backs, a script or texts not checked as they read now, a claim the product no longer confirms, a product in a category the networks have their own ad rules for, and a product that is only an idea. Tick each one, or **Acknowledge all**.

**Export** and the upload review's confirm button stay off until each item is acknowledged; the upload review lists the same items, ticked together. A changed item (a claim edited, a new statement) needs a new tick. What you acknowledged is kept with the upload or the export. Bardo reminds and sets defaults; each decision is yours.

<a id="states"></a>
## Upload states

| State | Means |
| --- | --- |
| Waiting to upload | Reviewed; the job hasn't started yet |
| Uploading | Sending the file; **Stop** keeps what the network has, **Resume** sends the rest |
| Retrying | A try failed on the way; Bardo tries again shortly |
| Processing | The network has the file and is working on it |
| Still processing | Bardo stopped waiting for the network; **Check again** later |
| Scheduled | On YouTube, private until its publish time |
| Scheduled in Bardo | Instagram and X: Bardo posts it at its time, with Bardo open or the [background agent](background-agent.md) on |
| Missed its time | Bardo was closed at that time; see [Missed posts](missed-posts.md) |
| Over the publishing limit | Queued until the network takes more posts |
| Uploaded | On the network, with its link |
| Kept private | YouTube kept it private although you asked for more: see [the possible causes](platform-audits.md#youtube-private) |
| Draft in TikTok | In the TikTok inbox, for you to finish in the app |
| Upload stopped, Upload failed | Stopped by you, or refused; **Resume** or **Retry** when it can go on |

<a id="schedule"></a>
## Scheduling

Each network schedules in its own way:

- **YouTube** takes a publish time. In the review, choose **Schedule** and type the date and time, read in your computer's time zone: Bardo uploads the video as private and YouTube makes it public at that time by itself, even with Bardo and your computer off. Until then, **Change time** and **Cancel schedule** change it on YouTube. More in [Scheduling on YouTube](connect-youtube.md#schedule).
- **Instagram** takes no publish time from apps. With **Schedule**, Bardo sends the file ahead and publishes the Reel itself at that time, so keep Bardo open then and the computer on, or turn on the [background agent](background-agent.md), which sends it with Bardo closed. Until then, **Change time** gives it another time. If neither runs, nothing is posted and Bardo asks what to do when it opens: see [Missed posts](missed-posts.md).
- **X** takes no publish time from apps either: it schedules like Instagram, with Bardo making the post at its time. See [Scheduling a post](connect-x.md#schedule).
- **TikTok** gets a draft in your inbox, never a post. You paste the caption, choose who can watch, and post or schedule it in the TikTok app. Bardo doesn't schedule drafts.

A time that has already passed is refused when you confirm.

<a id="export"></a>
## Export

**Export** writes one folder per chosen network with the rendered file and a metadata file to copy from, for posting by hand on any of the five networks. It is the way to post on Kick, and works for the others too. **Export**, under a network's name, exports that one alone; **Export (n)**, over the list, exports every ticked one. See [Exporting](exporting.md).

<a id="post"></a>
## The post

The **Post** section, under the network's name, follows the network's post once it is up:

- An upload links its post by itself.
- For a post you made by hand, paste its link and select **Mark as posted**: once the network is exported, the field for the link is the first thing under its name. With no link in it, or one that is not a post on that network, the button puts the keyboard in the field and says why under it; Enter in the field does what the button does. **Change link** and **Unlink** fix a wrong one; unlinking drops its numbers in Bardo, and the post stays on the network. With the keyboard, unlinking goes on from the field for the next link.
- A TikTok draft shows its caption with **Copy caption**; once you post it in the app, mark it as posted with its link.

Linked posts get their numbers on [Performance](performance-metrics.md): YouTube's public numbers with a YouTube Data API key, and each connected account's own numbers.
