---
id: privacy
title: Privacy policy
group: reference
---

# Privacy policy

Bardo is a desktop app that runs on your own computer. There is no Bardo server and no Bardo account: Bardo's makers receive nothing about you, your channels or your videos. This policy says what Bardo reads, keeps and sends, and how you remove it. Bardo asks you to accept it before it uses YouTube; [Settings › About](about.md#privacy) shows whether you did and links back here.

<a id="youtube"></a>
## YouTube API Services

Bardo uses the **YouTube API Services** to upload and schedule your videos, show which channel is connected, read your posts' numbers and research niches. By using Bardo's YouTube features you agree to be bound by the [YouTube Terms of Service](https://www.youtube.com/t/terms). What Google does with data it holds is covered by the [Google Privacy Policy](https://www.google.com/policies/privacy).

<a id="read"></a>
## What Bardo reads

From YouTube, with your own API key or your channel's authorization:

- the connected channel's id and title;
- your uploads' processing and privacy status and publish time;
- your posts' public numbers (views, likes, comments) and, for a connected channel, its owner's numbers from YouTube Analytics: engaged views, watch time, average view, the audience retention curve and, for a channel in the YouTube Partner Program, estimated revenue and CPM;
- for niche research: recent public videos in a market (their ids, publish dates and view counts) and their channels' subscriber counts.

From you: what you type into Bardo (channels, scripts, metadata), the media you import or generate, and your API keys and app credentials.

Bardo reads no comments, messages, subscribers' identities or any other channel's private data, and nothing about people who watch your videos beyond the totals above.

<a id="use"></a>
## How Bardo uses it

Only to do what you ask in the app: upload and schedule your videos, show how your posts do on Performance, rank your theme ideas, show niche research and answer the questions you ask Bardo about using it. Bardo has no ads, sells nothing and builds no profile of you.

<a id="kept"></a>
## Where it is kept, and for how long

Everything stays on your computer, under your Windows account ([Where your data and keys live](data-and-keys.md)): API keys, app credentials and sign-in tokens in Windows Credential Manager, and everything else in Bardo's local database.

Data from YouTube is kept no longer than 30 days, with one exception: your connected channel's own numbers stay while Bardo holds that channel's authorization and has confirmed it within the last 30 days. In practice:

- Niche research results and the theme rankings made from them are deleted 30 days after they were read.
- Your posts' numbers read with the API key are deleted 30 days after they were read. A connected channel's posts are read through the channel's authorization instead, so their history stays while it is connected.
- Once a day, Bardo confirms each connected channel's authorization with Google. A connection that cannot be confirmed for 30 days is removed, with everything read through it.
- A post YouTube no longer shows for 30 days loses its numbers.
- Bardo reads your posts' numbers again before they turn 30 days old when it opens, whatever **Sync on start** says, so they are refreshed rather than lost.

Backups leave out the data that expires (research, rankings and numbers read with the key); restored, the 30-day rule applies again at once ([Backup and restore](backup.md)). What is yours stays as long as you keep it: your channels, projects, the link of each post and what Bardo uploaded.

<a id="shared"></a>
## What is sent, and to whom

Bardo sends data only to the services you set up, with your own keys, to do what you ask:

- **YouTube** (Google): your videos and their metadata when you upload, and the requests above.
- **The AI providers you use**: Anthropic's Claude writes theme ideas and scripts, and TypeSafe's JEV ranks ideas. To do that, Bardo sends them your channel's details and a few numbers worked out from YouTube data: a niche's competition and trend scores, median views per day and upload volume, and the first-week views of your channel's earlier videos. No video, title, comment or channel read from YouTube is sent.
- **Who does the AI work** (OpenAI, or Google's Gemini, in place of Anthropic's Claude): when you pick OpenAI or Gemini for text under [Who does the AI work](ai-providers.md), everything this policy says is sent to Claude to write text (ideas, scripts, scene plans, prompts, checks, Ask Bardo's questions) goes to that provider instead, with its own key, and nothing of it goes to Claude. When you pick OpenAI for research on the web, what a dossier's or product sheet's research sends goes to OpenAI, which searches the web and reads pages under its own policy. When you pick one of OpenAI's picture models, for every picture or for a channel's, what is sent to draw a picture (its prompt, and the reference pictures it is drawn from: the video's first image, cast portraits, products' pictures) goes to OpenAI instead of Google's Gemini. Bardo asks OpenAI not to keep its text and research requests (`store: false`); what each provider does with data it receives is covered by its own policy. A choice you change applies from the next request; nothing already sent is sent again elsewhere.
- **Transcription, music and narration by Google** (Google's Gemini API, in place of ElevenLabs): when you pick Google under [Transcription](ai-providers.md#transcription), the sound of a capture you import (the recording's sound only, never its picture) goes to Gemini Transcribe to write down its words and their times, in place of ElevenLabs; a long one is uploaded to Google's Files API for the request and deleted right after. When you compose a video's music with [Lyria](script.md#generated-music), the music prompt goes to Lyria with the length of the narration, in place of ElevenLabs Music. When a narrator's voice is one of Google's Gemini voices ([Narration voices](ai-providers.md#narration-voices)), the text of each part of the script (or a voice sample's sentence), with a short direction on how to read it, goes to Gemini to be read aloud, in place of ElevenLabs; a narration's reading then goes back to Gemini Transcribe to time its words. All of these use your Gemini key; what Google does with what it receives is covered by its own policy. A capture already importing keeps the provider it started with.
- **Your Google AI plan** (Google, through the Antigravity command line you installed): when you tick the box on the [Google AI plan](google-plan.md) card and select **Check** (or choose the program's file, which checks it too), Bardo runs your own Antigravity command line once, and it sends Google one fixed tiny request ("Reply with the single word OK. Use no tools.") with the program's own instructions, under your plan's account. Nothing of Bardo's data is in it: no channel, script, file, key or anything read from YouTube. Whatever you set up in Antigravity's own configuration folder (its rules, skills, plugins, hooks and MCP servers) is the program's, and Bardo neither reads nor changes it; every tool, MCP tools included, is denied for the run. Under Antigravity's terms it is an Interaction: Google may use it to improve its products and its reviewers may read it, unless you changed that in Antigravity's settings, and it stays in the program's saved conversations on your computer. Bardo never reads the program's sign-in and never changes its settings. Before you tick the box, nothing is sent. When you then choose the plan as the [Google route](google-plan.md#route) while Gemini writes text (or turn on its switch for when the Gemini key's credit runs out), what this policy says goes to Gemini to write text (ideas, scripts, scene plans, prompts, checks, Ask Bardo's questions) goes to Google through that program instead, one run per request, each an Interaction under the same terms and kept in the same saved conversations; pictures never go that way. The run's settings deny every tool, so the program reads no file and no web page for it.
- **Other providers** (ElevenLabs, Gemini, Higgsfield, Kling, BytePlus, Instagram, TikTok) get only what you send them for narration, images, clips and posts; none of it comes from YouTube. For performed clips on BytePlus, the take's control video and look go first to an object storage bucket of yours, under random names, and Bardo deletes them once ModelArk no longer needs them ([On BytePlus ModelArk](capture.md#byteplus)).
- **Reference videos** (Google's Gemini API): when you add a video file to a [learned style](styles.md#reference-videos) and confirm it is yours or that you may use it this way, Bardo sends a small copy of the excerpt you chose to Google's Gemini API to be analysed. Nothing is sent before you confirm. Bardo asks for the copy's removal as soon as the analysis ends, and Google removes it within 48 hours in any case. Bardo keeps what was written about the video (descriptions, measures and moments), never the video, its sound or a transcript. The file's name and your label are not sent, and none of it comes from YouTube.
- **Reference videos analysed by OpenAI** (OpenAI's API, only when you pick OpenAI under [Video analysis](ai-providers.md#video-analysis)): the small copy of the excerpt stays on your computer and is never sent as a file. Instead, GPT-6.3 Astra asks for parts of it over a few turns, and Bardo sends what it asks for within a budget it holds: still frames of a stretch (at most 2 a second, no larger than the small copy, sometimes a cropped part of the picture), the sound of a stretch as plain audio, and the copy's length, size and frame rate. Bardo asks OpenAI not to keep these requests (`store: false`); OpenAI's own policy covers what it does with data it receives. As with Gemini, nothing is sent before you confirm, Bardo keeps only what was written about the video, and the file's name and your label are not sent. YouTube links still go to Google as below.
- **YouTube links as reference videos** (Google's Gemini API): when you add a link to a public YouTube video to a [learned style](styles.md#youtube-links), Bardo sends the video's address to Google's Gemini API, which watches the part you chose by itself. The address is rebuilt from the video's id, not sent as you typed it, and it is always one you typed or pasted, never taken from what Bardo reads from YouTube. Bardo itself does not open, download or keep the video, takes no stills, sound or transcript from it and asks YouTube nothing about it. Bardo keeps the video's id and what was written about it (descriptions, the model's estimates and moments). Your label is not sent.
- **Ideas in the line of a style** (Anthropic's Claude): when you select **Suggest** under [Suggest in the line of a style](themes-ranking.md#in-line), Bardo sends, with what any theme suggestion sends, that learned style's Themes section and, for each of its analysed reference videos, the one line its analysis wrote about the video's subject, with every name the style keeps out of Themes left out. The style's name and the videos' files, addresses and labels are not sent.

- **Ask Bardo** (Anthropic's Claude): a question you send with **Ask**, as described [below](#ask-bardo).
- **Dossier research** (Anthropic's Claude, which searches the web and reads pages): when you select **Research** on a video's [dossier](dossier.md#research), each pass sends the video's title and angle, the channel's niche, language and aesthetic notes, the marks the video uses and one focus: the instruction you typed for that run, or an open question of the dossier. The searches it runs and the pages it reads are Anthropic's to make, under its policy. Planning and writing then send the passes' notes and the addresses of the pages they read. Nothing else is sent: no script, file, entry you typed, key or anything read from YouTube. The notes, the planned questions and search terms, and the entries are kept in Bardo's database on your computer.
- **Index leads** (Firecrawl, only while a Firecrawl key is saved and an index is switched on in [Settings › Dossier](dossier-settings.md#index-leads)): before each pass of a dossier research, Bardo looks the pass's focus up in Firecrawl's index of research papers and its index of US government publications. Each lookup sends Firecrawl one line of at most 300 characters with web addresses taken out: the instruction you typed for the run or the dossier's open question, when the pass has one, followed by the video's title and angle. It goes with your Firecrawl key and, as any request does, your computer's IP address, and Firecrawl lists the request in your account's activity log. Nothing else is sent: no niche, notes, script, file, entry or anything read from YouTube. **Test key** on the Firecrawl card sends one lookup of a fixed word, with nothing of yours. The records that come back (titles, excerpts, addresses) are kept with the run in Bardo's database on your computer and quoted to your research provider in that pass's request. Without a Firecrawl key, nothing goes to Firecrawl.
- **Story bible** (Anthropic's Claude, with no web search): when you select **Write the story bible** on a video's [dossier](dossier.md#story-bible), Bardo sends the video's title and angle, the channel's niche, language and aesthetic notes, the marks the video uses, the wish you typed for the story, and the dossier's confirmed entries (facts, myths and fiction, the ones you typed included). Nothing else is sent: no script, file, waiting or rejected entry, source address, key or anything read from YouTube. The entries it writes are kept in Bardo's database on your computer.
- **Dossier check** (Anthropic's Claude, with no web search): when Claude writes the script of a video whose [dossier](dossier.md) has a confirmed entry, and when you select **Check against the dossier** or **Check again** on the [Script stage](script.md#dossier-check), Bardo sends the saved script and the dossier's confirmed entries (facts, myths and fiction, the ones you typed included). Nothing else is sent: no file, waiting or rejected entry, source address, key or anything read from YouTube. What the check finds is kept in Bardo's database on your computer.
- **Media banks** (Wikimedia Commons, Openverse, the NASA Image and Video Library, Pexels and Pixabay, each only while it is switched on in [Settings › Media banks](media-banks.md)): when you select **Search the banks** on a video's [dossier](dossier.md#media-pool), Bardo sends each bank switched on the media terms you search with, as plain search requests with Bardo's name and version (its User-Agent) and, for Pexels and Pixabay, your key. **Test search** sends one fixed word. Bardo then fetches the results' thumbnails, a preview when you select **Preview**, and the file of a candidate you approve. Like any site, each bank and the hosts of its thumbnails and files (such as Flickr, Wikimedia's or NASA's file servers, Vimeo for some Pexels footage) see your computer's IP address. **Check the pages again** at the [Publish stage](uploading.md#page-recheck) sends each bank switched on the ids of its results that the video's renders show (and, for Pexels and Pixabay, your key), to read their pages and licenses again. A **custom bank** you add from a description file (under [Custom banks](media-banks.md#custom)) gets the same while it is switched on: the media terms (or the fixed word of **Test search**) at the search address the file names, with Bardo's name and version and, when the file asks for one, your key for that bank; its thumbnails and files are fetched only from the hosts the file lists. Custom banks are not asked by **Check the pages again**. Nothing of a video, a script, an entry or your files is sent to a bank. Thumbnails are kept on your computer for seven days and travel only to Anthropic for the media review below; approved files are kept in the video's folder with what their bank said about them.
- **Media review** (Anthropic's Claude, with no web search): when you select **Review the candidates** on a video's [dossier](dossier.md#media-review), Bardo sends the thumbnails of the candidates it reviews, as the copies Bardo encoded again (512 pixels on the long side, with no metadata), with the video's media terms and the names of the dossier's confirmed entries. Nothing else is sent: no candidate's title, author or address, no script, file, entry text, key or anything read from YouTube. What the review writes is kept in Bardo's database on your computer.
- **Found media in the scene plan** (Anthropic's Claude, Google's Gemini and the video models): when a video's dossier has approved media or declared imports, [Plan scenes](scenes.md#found) also sends Claude, for up to 60 of them, whether each is a picture or footage, its length and size, what the media review wrote it shows (or its title at its bank before a review, or a declared import's file name as it was on your computer), and the names of the confirmed entries it illustrates. No file, thumbnail, address, author or credit is sent. A drawn scene next to found media may send Gemini the line the media review wrote about how that media looks (as you edited it, if you did). An [AI bridge](editor.md#bridge) whose cut touches found media (a found scene, found footage on the cut, or a clip made from it) sends that media's frame to the video model you pick, only when its licence allows changes and the media review read it with no warning of a person or a minor; a declared import that is not your own is never sent. A clip that [starts from the scene before](clips.md#follow-on) sends the video model the last frame the cut shows of that scene (a frame of its clip, its picture, or a frame of found media under the same rules as a bridge) and, when it ends on the scene's image, that image too.

Each of those services handles what it receives under its own privacy policy. Nothing goes to Bardo's makers or to anyone else. [Export diagnostics](about.md#diagnostics) makes a file only you can choose to share, with every key, token and account name masked.

<a id="ask-bardo"></a>
## Ask Bardo

Nothing is sent while you type in the Guide's field: the guide's search runs on your computer. Only **Ask** sends a question to Anthropic, with the app's Claude key ([Ask Bardo](ask-bardo.md)). It sends:

- what you typed, as typed, with any saved key in it masked, and, for a follow-up, the conversation's earlier questions and answers;
- excerpts of Bardo's own guide, and the list of its pages and sections;
- facts about how the app stands: Bardo's version, the place you asked from, the places an answer may point to and whether they can be used now, the open project and video by name, how many items the project and the global library hold, the video's stages and next step, which providers have a key and which budgets are reached, which networks have an account, how many jobs run, and the kinds of the last jobs that failed.

Bardo never adds a key, a token, a script, a brief, a prompt, a picture, a clip, a recording, a file path, a failed job's details, anything read from YouTube, or any text that came from a provider or a network. Your questions and their answers are kept in Bardo's database on your computer, the last 50 conversations, until you delete them; question text is never written to the log.

<a id="cookies"></a>
## Cookies

Bardo stores no cookies and places nothing on your device to track you. Your browser opens Google's pages only while you connect a channel, under Google's own policies.

<a id="revoke"></a>
## Removing Bardo's access

**Disconnect** on the YouTube account card, in [Accounts](network-accounts.md), revokes Bardo's access at Google and deletes the channel's owner numbers and retention curves at once, with any of its numbers older than the 30-day limit. You can also remove Bardo's access at any time on your Google account's [security settings page](https://security.google.com/settings/security/permissions); Bardo notices within a day and deletes what that access gave as described above.

<a id="delete"></a>
## Deleting your YouTube data

**Delete YouTube data**, in [Settings › About](about.md#privacy), deletes at once every datum Bardo read from YouTube: niche research, theme rankings, and your posts' numbers and retention curves. It does not change anything on YouTube, and it keeps your channels, themes, projects, connections and the link of each post. To remove everything Bardo keeps, uninstall it and delete its folders, as [Where your data and keys live](data-and-keys.md) lists.

<a id="changes"></a>
## Changes to this policy

When Bardo starts using data in a way this policy does not describe, the policy changes first and Bardo asks you to accept it again before using YouTube. Earlier versions are in the history of this page in [Bardo's repository](https://github.com/fernandolisboa/bardo/commits/main/docs/guide/en-US/privacy.md).

<a id="contact"></a>
## Contact

Questions about this policy or a request about your data: open an issue on [GitHub](https://github.com/fernandolisboa/bardo/issues). Since Bardo keeps your data only on your computer, the steps above are how you see, change or delete it.
