---
id: highlights
title: Highlights: source videos, credit and transcript
group: production
place: highlights
tour: highlights
---

# Highlights: source videos, credit and transcript

**Highlights** starts from a long video: a podcast, an interview, a talk, a lesson, a stream. Such a video is a **source video**, and [Highlights](bardo:go/highlights) is where you keep them, for the open project and for **No project**. This version of Bardo keeps the sources, works out whom each is credited to and [reads them](#reading): what is said, by whom, and where the shot changes. Finding the best moments comes in a later version. Only reading a source costs money. [Show me the screen](bardo:tour/highlights).

<a id="sources"></a>
## Your source videos

The list holds the sources of the open project, or those added under **No project**, the newest first. Each row shows a frame of the video, its title (the file's name until it has one), whom it is credited to and its length. It also shows its state:

- **Not read**: the file is there, and nothing has been read from it yet.
- **Reading**, with how far it is; **Stopping…**, while the last answer comes in; **Partly read**, when some of it is still missing; and **Read**.
- **No file**: the file is not where it was. See [Find a file again](#locate).
- **No credit yet**: nobody is credited. This is a reminder and stops nothing.

**New source video…** opens an empty form. Dropping a video file on the screen opens it with that file. Drop one video at a time.

<a id="file"></a>
## The file

Press **Choose the file…** and pick a video file on your computer. Bardo reads what the file holds and a few samples of it, so a file of many gigabytes is ready in moments. The file stays where it is: Bardo does not copy it, move it or change it.

A source needs a picture and sound, and lasts 1 minute or more. Highlights are found in what is said, so a video with no sound is not accepted yet.

You answer for the right to use the video. Bardo asks for no proof and holds nothing back because of it.

<a id="range"></a>
## Read only a part

**Read from** and **Read until** limit [what is read](#reading), for example to skip an opening. Write the times as `h:mm:ss`, or leave both empty for the whole video. At most 4 hours are read, so a longer video starts with its first 4 hours chosen; change the times to pick another part. The part is 1 minute long or more.

<a id="channel"></a>
## The channel

The channel whose videos the highlights will be. A project with one channel starts with it chosen. Under **No project** there is no channel to pick.

<a id="link"></a>
## The original's link

The link is optional, and it is for the credit only: the video itself always comes from your file. Paste the address of a video on YouTube, TikTok, X or Vimeo, and Bardo asks that network who made it:

- **YouTube** and **Vimeo** give the title and the author.
- **X** gives the author and no title.
- **TikTok** gives neither at the moment, so the author is the `@name` in the link. A short link, such as one from `vm.tiktok.com`, does not hold the name: open it in your browser and copy the full address.

Bardo asks only when you put a link there, and only that network. It downloads no video, page or picture. An address on another site is kept as the credit's address, and nothing is asked.

When the video is private, the network does not answer or you are offline, the form says so and the fields are yours to type. Nothing waits for it. What is sent is in [Privacy](privacy.md).

<a id="credit"></a>
## The credit

The credit is the **author**, the **title** and the **address** of the original. Bardo fills each field from the first place that knows it:

1. the link;
2. the file's own tags, which many programs write when they save a video.

Under each field you see where it came from: **From the link**, **From the file** or **Typed**. Correct anything that is wrong. What you type is never overwritten, not even when you change the link or the file. A field you clear stays empty, until you give another link. Changing the link replaces only what the old link had filled in. A source with no credit works as any other.

<a id="reading"></a>
## Read the video

A saved source has two tabs: **Details**, with everything above, and **Transcript**. In **Transcript**, press **Read the video** and Bardo:

- writes down what is said, word by word, with who says it;
- notes laughter, applause and other sounds;
- finds where the shot changes. This happens on your computer and is free.

Before you press it, the screen shows how much sound is sent, to whom, and what it should cost. Only the sound of the part you chose leaves your computer, as a small file made for this. The picture never does. The sound goes to the provider picked in [Settings › API keys](bardo:go/settings/keys), under **Transcription**, with your own key. If the cost would pass [a monthly limit you set](costs.md#budgets), Bardo asks first.

The two providers tell different things. **ElevenLabs** tells who speaks and which sounds are heard. **Google** tells who speaks and not the sounds. The transcript says what is missing and why.

Reading is a job: it goes on while you work elsewhere, and [Jobs](bardo:go/jobs) shows it too. A long source is sent in parts of up to an hour, cut at a pause, and each part is kept as soon as it is answered. So:

- **Stop** keeps what was read. A part already sent is still answered and kept, so the state reads **Stopping…** until it is in. **Read what is missing** sends only the rest.
- If an answer is lost on the way, that part alone is sent again, and only when you ask. The provider may charge for both.
- Reading more of the video later sends only what is new. Adding the same file again costs nothing.

<a id="transcript"></a>
## The transcript

The words stand in the order they are said, under the name of who says them and the time. Sounds are in brackets, such as `[laughter]`, and a thin bar marks where the shot changes.

- Press any word, or a time, to play the video from there. The player is at the foot of the screen, with a line to drag to any moment and a button for a larger picture. The word being said is lit.
- Type in **Search what is said** to find a word or a phrase in the whole source, with or without accents. Enter goes to the next place, Shift+Enter to the one before.

<a id="speakers"></a>
## Who speaks

**Who speaks** lists everyone heard, whoever speaks longest first, as **Speaker 1**, **Speaker 2** and so on. Type a name, and the transcript uses it at once.

The provider tells voices apart within one stretch of sound at a time: about an hour with ElevenLabs, about 15 minutes with Google. In a longer source the same person is therefore listed more than once. In the **⋯** menu beside one of them, pick **Same person as…** to join the two. The same menu has **Separate**, which undoes it. Neither costs anything.

<a id="locate"></a>
## Find a file again

When a file was moved, renamed or is on a disk that is not connected, the list shows **No file** and the source says **File not found**, with where the file was last. Press **Locate…** and pick the file where it is now. Bardo recognizes the same file whatever its name and takes it at once.

If you pick another file, Bardo says so and asks before using it, because what was read from the old one leaves with it, unless another source uses that file. The credit you typed stays.

In a [project package](your-projects.md#export), a source travels with its credit and its transcript, and without its file or where the file was. On the other computer it says **File not found**, and **Locate…** joins it with a copy of the file there.

<a id="remove"></a>
## Remove a source

**Remove…**, in the **⋯** menu beside the title, takes the source, its credit and its transcript out of Bardo, after asking. The transcript stays while another source uses the same file. The video file stays where it is.
