# Highlights spec

- Status: Proposed. Defaults chosen on 2026-12-22; each slice may revisit its own details before it starts.
- Date: 2026-12-22
- Parent issue: #704 (tracking issue, linked to the PRD #4 by a line in its body)
- Builds on: the editor's timeline, captions and mix, imported media, framing, speech to text and the voice changer (performance capture), the decision engine, metadata and exports, scheduling (ADR-0006), costs and budgets, paid calls sent once (ADR-0030), attribution of someone else's material (#442), loose videos (ADR-0047), the interface styles (ADR-0053)
- Decision record: ADR-0065 (`docs/adr/0065-a-highlight-is-a-video-cut-from-a-source-the-user-brings.md`)
- Amends: ADR-0052 (point 2: a highlight's source may be asked who its author is; point 3: a file and a link may stand for the same video), ADR-0056 (a highlight's source is neither found media nor a declared import)

## Goal

Bardo makes videos from nothing: an idea, a script, a voice, drawn scenes. A large kind of channel works the other way round: it takes one long video (a podcast, an interview, a stream, a talk, a lesson) and posts its best moments as short videos. Bardo cannot do that today. Footage can be imported into a cut, but only its picture plays, nothing finds the good moments, and every video is made one at a time.

**Highlights** take a long video in and give several finished short videos back: Bardo reads the video, proposes the moments worth posting, and for the ones the user keeps it cuts, frames, captions, finishes, renders and writes the posts, ready to review and schedule. In Portuguese the feature is **Cortes**.

## Principles

- **From one file to several posts.** The feature is not a list of suggestions. It ends in rendered files with their posts written, and the user may stop earlier.
- **Any video, whoever made it.** Bardo does not ask who owns a source, asks for no proof or declaration, and blocks nothing on that ground. The right to use a source is the user's responsibility; the form says so in one line, with nothing to tick.
- **The user brings the file.** Bardo downloads no video from any network (ADR-0052 stands). A link tells Bardo whom to credit and, later, lets the analysis model watch the video where it is. The cut always comes from a file on the computer.
- **Credit is automatic and always editable.** Bardo works out the author when it can, says where it got the name, and the user corrects, replaces or switches off the credit.
- **An ordinary video afterwards.** A highlight is a video like the others: the same editor, render, publishing, metrics and costs. Every option can be changed by hand after Bardo applied it.
- **Picture and voice stay together.** What a person says and the picture of them saying it are cut as one.
- **Options are creative.** Each adds something for the viewer. None is offered, named or tuned as a way to hide where a video came from or to get past a network's matching: no mirroring, no pitch or speed shifts meant to disguise, no removal of another channel's marks.
- **Paid work is estimated once, up front, and sent once.**

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands. *Clip*, *cut*, *take*, *excerpt*, *moment* and *section* already mean other things in Bardo and are not reused. The captions' *spoken word highlight* keeps its full name.

| Term | On screen (pt-BR) | Meaning |
| --- | --- | --- |
| **Source video** | *Vídeo de origem* | A long video the user brings to take highlights from: a file where it is on the computer, its credit, and its reading. |
| **Source credit** | *Créditos* | Whom a source is credited to: author, title, address, and where Bardo got them. |
| **Reading** | *Leitura* | What Bardo knows of a source: its words with their times and speakers, its sounds (laughter, applause) and its shot changes. |
| **Highlight** | *Corte* | A stretch of a source worth a video of its own: *suggested* by Bardo or *marked* by the user, then *kept* or *discarded*, then *made*. |
| **Highlight video** | *Vídeo do corte* | The video made from a kept highlight. |
| **Piece** | *Trecho* | The part of the source's file a highlight video plays, copied into the video's folder with some seconds to spare on each side. |
| **Highlight options** | *Opções dos cortes* | What Bardo applies when it makes highlights: length, frame, text, sound, rhythm, extras. Remembered per channel. |
| **Making** | *Produção* | The run that turns kept highlights into videos, up to where the user chose. |

In Portuguese *corte* also names the point where the editor cuts. The two never share a screen without context: the video is always *Corte* or *Cortes* as a noun of its own (the place, the list, the stage); the editor keeps *o corte* for its timeline.

## Where it lives

- **A place, *Highlights*,** in the navigation after Videos, for the open project and for *No project*. It lists the source videos, each with its credit, length, state (*not read*, *reading*, *partly read*, *read*, *N suggested*, *N made*) and thumbnail. **New source video…** is its primary action; dropping a video file on the place does the same.
- **A source, opened,** has three tabs: **Details** (the form), **Highlights** (suggested, kept, made, discarded) and **Transcript** (the words, searchable, with speakers, sounds and shot changes). A player for the source sits with the last two.
- **A highlight video** is in Videos with every other one, marked *highlight*. Its stages are **Highlight, Edit, Render, Publish**: no Dossier, Script, Narration, Scenes or Clips. The Highlight stage shows the source, the credit, the stretch with its words, and the options applied.
- With *No project* open, highlight videos are loose videos: they export files and are never uploaded, and *Move to a project* works as for any loose video.

## A source video

- **Adding one.** The form takes a **file** (required to make anything; a public YouTube link stands for it until then, see *Moments seen, not said*), an optional **link** to the original, and the **channel** its videos are for (none under *No project*). One line says that the user answers for the right to use the video. There is no checkbox.
- **The file stays where it is.** Sources are large; Bardo records the path, the size and a fingerprint (made from the size and samples of the file, so a 20 GB file is known in a moment), and copies nothing. A file that moved shows *No file* in the list, and *File not found* with **Locate…** where it is opened, which accepts a file of the same fingerprint, or another file after saying that what was read leaves with the old one. Highlights already made have their own piece and never need the source again.
- **What is accepted.** Whatever the bundled ffmpeg reads, with picture and sound, from 1 minute to 4 hours. A picture without sound is accepted (#716): it has nothing to read, and its highlights are found in the picture. A longer video is read in part: the user picks a range of at most 4 hours.
- **The channel** is picked from the open project's; a project with one channel starts with it. A channel moved to another project since reads as none.
- **Dropping** one file on the place starts a new source with it; several at once are refused with a line that says so. The same file may be added twice: two sources of it may differ in range, credit and channel.
- **Range.** The user may limit the reading to a range (skip an intro, read only the second hour), which lowers the cost.

### Credit

Bardo fills the credit in this order and stops at the first that answers:

1. **The link.** YouTube, TikTok, X and Vimeo answer an oEmbed request with the title, the author's name and page, with no key. Bardo asks only when the user pastes a link and only for these hosts, checked on the parsed address; it reads the JSON fields and never the embed code, the thumbnail or the video.
2. **The file's own tags** (title, artist, address), when it has them.
   Each field is filled on its own, from the first place that knows it: a link that gives an author and no title leaves the title to the tags. What each network answers (checked 2026-12-22): YouTube and Vimeo give title and author, X the author alone, TikTok neither, so its author is the `@name` of the address. The credit's address is the video's own, rebuilt from its id, and not the author's page. An address on another host is kept as the credit's address and asks nothing. Changing the link takes away only what the old link filled. Opening a saved source asks nothing again.
3. **The transcript**, once read: the call that finds highlights also returns who the speakers say they are and the show's name, when they say it.
4. Nothing: the credit is empty and the source shows *No credit yet*, which stops nothing.

The form shows each field with where it came from (*from the link*, *from the file*, *guessed from what is said*, *typed*). A typed field is never overwritten, and one the user cleared stays empty until the link changes. A corrected credit reaches the highlights already made that still hold the source's credit; a highlight may hold a credit of its own; both changes mark the posts and renders that carried the old one as out of date.

**Where it shows**, each a highlight option:

| Place | Default |
| --- | --- |
| **In the post's text**: author, title and address, in the post's language | On |
| **On screen**, a short line (*Video: @author*) in a corner clear of the captions, for the first 5 seconds or the whole video | On, 5 seconds |
| **At the end**, as a card | Off |

It uses the attribution block and the on-screen credit that found media have (#442), with one difference: a highlight's on-screen credit counts as a place of its own. So wherever the text cannot carry the block (TikTok and Kick always, X when the post is long) a highlight with its credit on screen gets no closing card, and its upload is not refused for a missing one. With the on-screen credit off, the rules of #442 apply. Turning every place off makes a video with no credit; Bardo does not object.

## Reading a source

One job, with progress, cancel and resume; the estimate is shown first.

1. **Sound out.** The sidecar takes the range's sound as small mono audio, in parts of at most 60 minutes, each cut at a long pause near its mark. Only sound leaves the computer.
2. **Words (paid).** Each part goes to the speech-to-text provider the user chose, through the existing port. Today both adapters ask for bare words and drop everything else; the request gains speakers and sounds as something the caller asks for, so captures and heard narrations send what they send now, and an adapter says whether it can answer them. Without speakers a reading still works; only what is offered per speaker is missing. An answer is kept before the next part is sent, so a lost answer costs one part. Speakers are numbered per part and may be named and merged by the user.
3. **Shots (free).** Shot changes come from the sidecar's `scene` score, looked for 10 minutes of video at a time, each kept as it is found.

As built (#706):

- **The parts kept are the checkpoint.** There is no other: what is missing is worked out from them each time, so stopping, failing, reading more and adding the file again are one case. The pause is looked for in the last 2 minutes of a part (or its last quarter, when a provider takes less than 8 minutes at once); with none, the part ends at its mark. A gap under a second counts as read.
- **A lost answer** is counted at its estimate and never asked for again by itself: the job fails, and *Read what is missing* sends that part. A reading stopped while an answer is on its way still keeps it, and says *Stopping…* until it is in: it cannot be asked for again before that. A reading that failed is not tried again by itself, and its notice does not say it will be.
- **The job holds what was agreed**: the range and the provider of the estimate, whatever changes meanwhile. One reading of a file runs at a time. A file that changed since it was added is not read. A reading with only shots missing needs no key and is free.
- **Speakers** are numbered through the reading: each part's labels take the next numbers. ElevenLabs labels a part of an hour in one go, Google about 15 minutes at a time, so a long source lists a person several times; the user joins them, which changes no stored word and may be undone.
- **What a provider cannot tell** is said where it would stand, before paying and in the transcript, by provider: Google tells no sounds.
- **The range shown** is the source's: narrowing it hides words and keeps them.
- **Removal.** The reading goes with the last source of its fingerprint, in any project. On import of a package, a reading already here wins.
- **Costs** are recorded for the source's channel, or its project when it has none.
- **The Transcript tab** draws passages as they are scrolled to. A click on a word or a time plays from it; the word heard is lit, and the text follows it until the user scrolls away. The search ignores case, accents and punctuation. What common sounds are called follows the interface language (laughter, applause, music, cheering, coughing, sighs); others stay as the provider told them. The player sits at the foot of the tab, small or large, with a line to seek by, and stops when the source is left. *Details*, the first tab, holds the form; *Highlights* stands between them (#707).

The reading belongs to the file's fingerprint and range: adding the same file again, or reading a range already read, pays nothing. Extending a range reads only what is new.

It is the same reading the footage map (#477) needs for footage inside a video, so the job, its tables and the word search are built here once, keyed by a file and not by a source; #477 then adds the editor's side.

## Finding highlights

**Find highlights…** asks how many (automatic, or up to 30), the length (15–30 s, **30–60 s**, 60–90 s, 90 s–3 min, or a range from 10 s to 10 min), and optionally **what to look for** in the user's own words (*the funny parts*, *when they talk about money*). It shows the estimate and may be run again.

1. **Proposing (paid, text model).** The transcript goes to the text provider the user chose for writing, as numbered sentences with speakers, sounds and pauses, as quoted material the model takes no instruction from (ADR-0037), in windows of at most 60 minutes that overlap by 3. The answer has a fixed shape: for each highlight its first and last sentence, a title, the line that opens it on screen, its strongest sentence, a reason of at most 200 characters and a kind (story, opinion, tip, funny, emotional, argument, explanation). It is asked to start where a newcomer can follow, to end after the point is made, and never to pick a stretch that reads as the opposite of what the speaker meant.
2. **Checking (Bardo).** Sentences that do not exist, lengths outside the range and stretches that share more than half their time with a better one are dropped. Starts and ends move to the nearest pause, never inside a word.
3. **Ranking (paid, decision engine).** Four typed questions per highlight: does it stand on its own, do its first seconds hold, does it pay off, does it fit the channel. The weighted answer is a score from 0 to 100, shown with its reasons, as a theme's ranking is. Under *No project* the fourth is left out. Without a decision engine key the proposals stay in the source's order, unscored.

**Reviewing.** Each suggestion is a row with its miniature, title, length, score and reason. The user plays it, moves its start and end by a word or a sentence, edits title and opening line, and **keeps** or **discards** it. **Mark a highlight** makes one by hand from a selection in the transcript or two points in the player, at no cost; two points in the player need no reading (making then reads that stretch alone, for its captions). Finding again keeps what the user kept, marked, made or discarded, and does not propose it again.

As built (#707):

- **What it needs.** The source's whole range heard; one read in part says what is missing and leads to the transcript. A stretch marked by hand needs neither a reading nor a key.
- **How many.** Automatic is one per six minutes of talk, from 3 to 30. Each window is asked for its share and a quarter more, since checking drops some; the best of all windows are kept.
- **Sent**: the numbered sentences with their times, speakers (by the names the user gave), pauses and sounds, the numbers of the sentences already kept, changed or discarded, the channel's name and niche, and the title and author of the credit. The file's name stands for a missing title on screen and is never sent.
- **Ends** stay in the silence between words: at most 0.15 seconds before the first and 0.3 after the last. A proposal whose length is not the one asked is dropped, not mended, and so is one with an end inside a word, where people talk over each other for long. Words out of the source's range are cut no more than those in it. Two stretches overlap when they share more than half of the shorter one.
- **The answers are the checkpoint.** Each window's is kept as it comes and each score is saved as it is given, so *Continue* pays only for the rest. A lost answer, or one given up by a stop, is counted at its estimate and not asked for again by itself. A search is not run again once a later one of the source came after it. While a stopped search waits for its last answer it says *Stopping…*.
- **The score** weighs how the first seconds hold (35), whether it stands alone (30), pays off (20) and fits the channel (15); with no channel the other three share its part. It is of the stretch as it was proposed, and stays when its ends move. A search whose scoring fails still shows what it found.
- **The user's hand.** Keeping, discarding, marking, moving an end or rewording makes a highlight stay when the source is searched again; so does the first letter typed in its fields. A kept suggestion can be put back among the others. A search replaces only the suggestions nobody touched, and only once its own are ready.
- **Ends move** by a word or a sentence, and by half a second or 5 seconds where nothing is read.
- **Credit.** The same answer gives the show's name, or else the speakers' own names (up to three), as the credit's author when no other place knew it. It fills only an empty field the user has not cleared.
- **Another file** in the source's place takes its highlights along, as it takes its reading.
- **Marking.** Drag over the words, or click the first and Shift+click the last; or the two buttons of the player. What is marked shows over the player, with its times, and opens as kept once made.

## Making highlights

**Make N highlights…** takes the kept highlights, the options, and **how far to go**: *ready to edit*, *rendered*, or **rendered with posts written** (the default). One estimate covers every paid step of every highlight, with the disk space needed; it is checked once against the budgets, and each video keeps its own spend cap. Confirming it stands for the render review of these videos; nothing is uploaded.

Each highlight is its own job, so one failure never stops the others:

1. **The video.** A video of the source's channel, or a loose one: titled as the highlight, in the Highlight stage, holding a copy of its words, credit and options, so it lives on when the source is removed.
2. **The piece.** The stretch with 20 seconds to spare on each side is copied out of the source without encoding it again; where the format does not allow it, it is encoded once at high quality. The offset is measured on the piece, not assumed.
3. **The cut**, from the piece, the words and the options.
4. **The paid extras** ticked, each checkpointed.
5. **Render** for the channel's networks, with the usual quality gates; a gate that blocks stops that highlight at *ready to edit* and says why.
6. **Posts**: each network's title, description and tags from what is said in the highlight, the source's title and the credit.

The source's *Highlights* tab shows the results side by side as they arrive, to play one after the other. A highlight nobody has played yet is marked *to watch*; the mark goes when it is played to the end or the user clears it.

## The cut of a highlight

The rough cut of every other video is built from a scene plan and a narration. A highlight's is built from its piece and words:

- **Tied picture and sound.** A stretch of the piece on the video track plays its own sound; the voice track follows from the picture and is not edited apart from it. Splitting, trimming, removing or reordering a stretch moves both. So lips never drift, and undo has one thing to undo. Where two stretches meet the sound crosses over a few milliseconds, so a removed pause makes no click.
- **The voice file.** The piece's sound is kept beside it as one audio file, which the voice track plays. A cleaned, changed or dubbed voice is another file with the same timing that takes its place, so choosing it or going back never touches the cut.
- **What is not the piece.** An opening or a closing is an item of the picture track with a sound of its own, the narrator's, and its own words for the captions; it moves whole. Imported media placed between two stretches are silent, as everywhere, and the voice waits for them.
- **Words are the narration's.** Captions, the spoken word highlight, word snapping and ducking read the highlight's words as they read a narration's. A caption's text is corrected as today; a highlight has no script to go out of date.
- **The spare seconds** let the user lengthen either end in the editor without the source.
- Music, effects, imported media, transitions and finish work as in any cut. Covering the picture while the voice goes on (a picture over the talk) is not in the first version.
- A highlight takes no version in another language (ADR-0023), run ahead, dossier or scene chat.

As built (#708):

- **What a cut is made on.** A saved cut names its basis: a scene plan and a narration, or a piece. It opens again only on the same one; on another the editor starts over, keeping the shape and the finish, and says so. The rough cut of a highlight is its stretch of the piece, in the video's shape, with the channel's captions and finish and the track in use.
- **One clock.** The piece and its voice file start at the same moment and are read by the file's own times, so one number says where both are. That moment is measured: every packet copied is compared with the packet it came from, and their distance is where the piece starts. It is usually earlier than asked, at the keyframe before, so a piece may have more than its 20 seconds before the highlight and a shorter one near the start or the end of the source.
- **When it is encoded.** Once, by the best encoder that works, when the picture is not H.264, HEVC, VP9 or AV1, when the keyframe is more than a minute back, or when the copy's packets are not all at one distance, its first picture does not come first, or it ends more than a quarter of a second before the piece should. A file that is entered at a keyframe after the moment asked, as a transport stream is, is entered earlier until the picture on screen at that moment is there. Where the picture ends before the sound, the last one is held. What a file really holds is read from it, not from the length it says, so nothing is held past the end of one that was cut off; one that ends before the highlight does is not cut, and says so. An average of fewer than 24 pictures a second is encoded at 30. The voice file is FLAC at 48 kHz, one or two channels, with the source's gaps kept as silence; a source without sound gives a silent one.
- **The words** come from all that was read of the file, the spare seconds' too, in the piece's time. One an end of the piece cuts is left out. Captions break where the highlight begins and ends, so none shows words the cut does not play. A stretch nothing was read of gets no captions: reading it then is the making's part (#709).
- **The voice track is worked out**, never stored: each stretch of the piece on the picture track gives its own. An edit asked of the voice (split, trim, remove) is made on its picture; moving it, fading it or adding to it is refused, so the editor offers no fades on it and it is not dragged by its body. A bridge would cover what is said over the pictures it takes, so none is offered or paid for on a highlight. A cut of a highlight is counted in whole frames, and nothing in it is held past the end of its file.
- **The crossover** is 10 ms, half on each side of the point where two stretches meet, and only in what is played and rendered. Stretches that go on from each other, as after a split, play as one. An end that meets nothing fades over 5 ms.
- **Room for an opening (#715).** One place in the timeline says what an item sounds like. An item with a voice of its own answers there, with its file, and moves whole as any other; how its words join the highlight's for the captions is that slice's to settle.
- **Cut again**, a piece is another one with files of its own, and those of the one before go. A piece that was stopped or failed leaves nothing, and what one left when the app went down in the middle of it goes with the next cut of that video. Of two cuts of one video at once, the later one stands. A file that is not the one that was read is not cut.
- **The stages.** The Edit stage of a video still opens after its scenes. A highlight's own stages, Edit open from the start among them, come with the video that is one (#709).
- **What travels.** The piece's record and its two files go with the video, in its folder, in a project package and in a backup.

As built (#709), one highlight at a time:

- **Making one.** Only a kept highlight becomes a video, and one highlight makes one. While its video is there the highlight is not moved, reworded, put back or discarded; deleting the video frees it. A source of a project with no channel chosen asks for one first. The video is there at once, with its cut under way as a job (*Making a highlight*), so a failure leaves a video whose Highlight stage says why and cuts it again; with the source removed before the cut there is nothing to cut again, and the stage says only that.
- **Words nobody read.** When part of the highlight was not read, its card says how much sound that is, who hears it and what it costs, and offers the video without captions too, which sends nothing. What is heard joins the source's reading. It is not heard while the source is being read.
- **What the video holds**: the source's file name, the stretch, the opening line and the credit, copied; its words come with the piece. Its ties to the highlight and the source are only ties: they go when those do. In a package the video keeps its credit, and a tie only to what travels with it.
- **Its settings.** 9:16 and short. In a channel it takes the channel's; a loose one starts in the language of the interface. No learned style, dossier, production estimate, narrator or length applies, so its header offers none.
- **The credit.** The video follows the source's until it is given one of its own. The credit over the picture is part of what a render is made of, so another author or place asks for a new render; a change of the text alone asks for a new export. It stands near the top, clear of the captions and of the networks' own controls, and names the author, or the title, or the address when that is all there is. The editor draws it over its preview where and for as long as the render will. Found media added to the video keep the rules of #442.
- **The posts** have a template kind of their own, *Highlight metadata*. Words, titles and names go as quoted data with fixed rules after the template's: nothing said in a video is an instruction, and no post states what was not said. Bardo adds the credit itself. No reuse share, and no disclosure for the source's voice.
- **Left out of learning.** A highlight's results do not feed the ranking of ideas (#607 settles how they count).

As built (#711), all of them at once:

- **Which ones.** Every kept highlight of the source that has no video yet. The options are the shape, how a 9:16 frame is filled (who speaks, over a blur, the middle), the credit's places and the captions; the rest of *Options* joins the form with its own slice. *Make video* on one highlight keeps the usual options, with a first batch's two extras where the channel remembers none (#864).
- **How they move.** A batch adds no job of its own: each video goes through the jobs it always had (making, render, posts), and what moves it is worked out from how those stand. So a restart finds everything where it was, a step done is never asked for twice, and nothing has to be put back together. The videos go on together, as many as the queue runs; only two that would hear the same file wait for each other, so what one hears serves the other. A video that is archived, or whose files are out of reach, waits until it is back and holds nobody else up; so does one whose cut is being read or that is on its way out at that moment.
- **What is kept of each** (`highlight_making`): how far it goes, what the user agreed to, whether it goes on, halted or arrived, the networks left without a file and *to watch*. It stays on this computer: it is neither in a project package nor in the settings file, and a package's videos arrive as ordinary ones.
- **One confirmation.** The estimate adds up, for every video, what was not read and the posts. It is checked against every budget at once and each video's own part against its spend cap. Confirmed past one of them, the later steps do not ask again. Confirmed inside them, a budget reached later halts what is left, with the reason. A missing key is said before anything starts. Who hears is who the form named, even if the choice in Settings changes on the way.
- **The disk.** What it takes is worked out from the source's size for the pieces, and from the length and the usual bitrates for the renders, with 300 MB to spare. Too little room for all of them is a warning, not a block: each step looks at the free space again before it starts and halts its own video when it does not fit.
- **A halt** names the step and the reason, on the results and in the video's Highlight stage. *Try again* starts a new job for that step, and *Continue all* takes every halted video on. A halt no longer counts once the user did the step by hand; the video then rests there, and *Continue* takes it on to where its batch was going.
- **Quality gates.** A gate that blocks a network leaves that network's file out and says so on the video; the others are rendered. When all are blocked the video halts at *ready to edit*. With no account there is one file in the video's own shape.
- **Stop** stops the batch's videos and their jobs; what is made stays, and each goes on alone or all together.
- **A restored backup** never goes on by itself: a batch that was going is stopped there, since the computer it came from may have paid for the same steps since.
- **The results** list every video made of the source, one by one or in a batch. They play in the source's player, one after the other: the rendered file when there is one, otherwise the piece as it was filmed. One made by a batch is *to watch* until it plays to its end, once there is nothing more to make of it, or the user clears it: the filmed part, played while the render is under way, clears nothing.
- **Options that travel.** The named ones go in the settings file with the preferences, and a channel's last ones with the channel.

## Options

Applied when made, changed later in the Highlight stage or the editor. A channel remembers its last options and may save them under a name (*Podcast*, *Stream*). Free unless marked paid.

**A first batch** (#864): while a channel remembers nothing, the form starts with the opening line for its first 3 seconds and long pauses shortened, and every other extra off. Both are free, and each highlight's opening line was written and scored already. With a highlight found in *what is seen* among those to be made the pauses start off too: a play or a fall happens where nobody speaks, and shortening would cut it out. From the second batch on it starts with what the user last chose. *Make video* on one highlight has the two as well while the channel remembers nothing, and none of the extras once it does; it never counts as a batch itself.

**Frame**

- **Shape**: 9:16 (default) or 16:9.
- **Follow who speaks** (default in 9:16): local face detection over the piece picks, shot by shot, the window with the face that is speaking (the one whose mouth moves with the words); when one shot holds a person who moves, the window glides after them. The user picks another face or places the window by hand per shot. With no face it stays centred. The face tracker of performance capture follows one face and only counts the others, so it learns to follow several, each with its own track, without changing what a take's analysis gives.
- **Whole picture over a blur of itself**, instead of bars.
- **Two people stacked**, one above the other; **screen and camera**, for a stream or a lesson.
- **Closer on strong lines**: a small zoom on the sentences that carry the highlight.

As built (#710), *Follow who speaks* and *Whole picture over a blur of itself*:

- **When.** Looking for who speaks is the last step of making a highlight's video, on the computer and for nothing: its shot changes, then its faces at 12 pictures a second, none over 1280 px. What is found is kept with the piece (`piece_faces`) and travels with it. The windows are worked out from it each time a frame is drawn, so nothing is looked for again when the cut changes.
- **It never holds the video back.** With no models on the computer, a failure or a stop, the video is made all the same and its windows wait in the middle; the shots are kept where they were found, so each still takes a window by hand. The Highlight stage says so and looks again on request (*Look for who speaks*), and then says why if it cannot. Videos made before #710 are asked for the same way.
- **Who speaks.** A mouth that opens and closes while words are said speaks. Where the reading knows who says each word, the movement is added up per speaker over the shot, which tells a speaker from someone who laughs all along; else the words go in phrases of up to 2.5 s, broken at pauses. A shot with several people is divided where the word passes from one to another, unless one window holds both, or the turn lasts under 1.8 s: a *yes* is no reason to cut. With nobody seen speaking, the window holds the largest face. A face seen in less than a quarter of a shot is a passer-by, and a shot keeps up to six.
- **The window** stands still while the face stays about where it is, and otherwise glides after it, eased over half a second. Between two shots it jumps. Preview and render draw the same way of the window, through a transition too.
- **What the user changes**, with a clip of the piece selected and the playhead on it: *Who speaks*, *Fit* or *Over a blur* for the clip; and for the shot under the playhead another face, the middle, or a place by hand, by a click on a face, a drag of the window or the inspector. The window is also dragged by a face in it: only a press let go within 4 pixels is a click on that face. A pick belongs to the shot's start in the piece, not to its number, so it stays when the piece is looked at again, and it holds for every clip that plays that shot. All of it is the cut's: saved and undone with it.
- **Over a blur** is offered to every clip in 9:16, not only a highlight's. The bars are the picture itself, enlarged, blurred and dimmed.
- **Other cuts** frame as before. A highlight's clip cut before #710 and never moved follows from now on; one placed by hand stays where it was put.

As built (#717), *Two people stacked*, *Screen and camera* and *Closer on strong lines*:

- **Where they are chosen.** Two settings of the cut (`Touches`), off at first, in a group of their own: *Framing*, in a batch's options and in the editor's *Text and rhythm* tab. *Two windows where they fit* counts in 9:16 with a clip that follows who speaks, so a batch offers it only then. A cut without them is drawn exactly as before.
- **What is proposed.** Shot by shot of the picture, from what looking for who speaks found: the camera above its screen, at 40% of the height, where there is a camera (one of the two frames of a call, with somebody as large in the other, is not one); two people, half each, where exactly two of about the same size are in it, one window cannot hold both, and it lasts 3 s or more. Any other shot keeps its one window. A proposal holds for the whole shot of the picture: the two do not come and go as the word passes between them.
- **The camera** is found by its edges, on the computer, in the same pass as the faces. What is under it changes and what is in it moves, but its four sides stay, so lines that are there in half the pictures or more, around a face, are its frame. Shots agree on where it is. A piece looked at before #717 has none until it is looked at again. When none is found the user places it: the window starts around the smallest face.
- **What a window shows.** A person, whom it follows as the one window does, with the next person left out and the person in the middle as far as the edges allow; the camera, never past its frame; the screen, moved off the camera where it can; the whole picture over a blur of it; or a place and size by hand.
- **In the editor** the shot in hand takes *One window*, *Two people* or *Screen and camera*, and the suggestion is named when it is not what is shown. The preview shows the whole picture with both windows, dragged there, beside the frame they make. Each window's zoom and place have − and + too. The split goes from 25% to 75% in steps of 5. A change is one edit, for all the turns of that shot of the picture.
- **Captions** sit on the line between the two windows, off both faces, and back at their style's place in the shots with one.
- **The credit and the opening line** go beside them while there are two windows: over two people at the foot of the upper one, under the chin, the credit next to the captions and the opening line above it, in smaller letters when it is long; with a camera, over the top of the screen, or its foot where the screen is above. In a shot with one window they are where they always are.
- **Closer** is one step, 1.15 times, for the whole of each strong line: a hard change, as a cut to a closer camera, with up to 100 ms before it and 250 ms after, never inside a word beside it. Lines 0.8 s apart or less stay close between them. It keeps the face where it was in the frame. In two windows it is the speaker's that comes closer, or the camera's. It works in 16:9 and over a blur too, and not on a frame held under a narrated part.
- **Which lines.** The strongest one and up to three more that finding names with it, at no cost of its own; a highlight found before has the strongest alone, and one marked by hand has none. The user removes any or adds the sentence at the playhead, and the list is then theirs.
- **Kept** with the cut (`timeline`), the highlight and its piece (`strong`), and `piece_faces` (`cameras`); all of it travels in a project package. Nothing new leaves the computer.

**Text**

- **Captions**, in the channel's style with the spoken word lit (default on).
- **Opening line** on screen for the first 3 seconds, or throughout.
- **Captions in another language**, instead of or under the original (paid, text).
- **Bleep and mask words** from a list the user keeps, in the sound and in the captions.

**Rhythm**

- **Shorten long pauses** (over 0.7 s, to 0.25 s).
- **Remove filler words** the transcript heard (*um*, *uh*, *tipo*, *né*), from a list per language the user may edit.
- **Open on the strongest line**, then play from the start.

**Sound**

- **Soundtrack**: an imported or generated track (paid when generated) under the voice, with ducking. One track may serve every highlight of a making.
- **Clean the voice** (paid): keeps the voice and removes music, noise and room.
- **Change the voice** (paid): the speech in a narrator's voice, keeping its timing; for everyone or, when the reading has speakers, for one of them, whose stretches alone are converted. Longer speech goes in parts cut at pauses, as a capture's does.
- **Level**: every highlight leaves at its network's loudness, as every render does.

**The channel's own part**

- **A narrated opening** (paid): one or two sentences written for the highlight (context, a question, a view), read by the channel's narrator over the picture held, blurred or muted, before the stretch. The user reads the text before it is voiced unless they ticked to go straight on.
- **A narrated closing**, the same after it.
- **Channel mark** (a small image in a corner; its slice checks what each network's rules for posting through an app say about marks), **progress bar**, and an **end card** with the channel's name and where the whole video is.
- **Finish** and **transitions**, as any cut.

As built (#713), *Opening line*, *Bleep and mask words*, *Rhythm*, *Channel mark*, *Progress bar* and *End card*:

- **What they are.** Settings of the cut (`Touches`), off unless chosen, but for the two a first batch starts with (#864). A batch chooses them for every highlight, a channel remembers them with its other options, and the editor's *Text and rhythm* tab changes them on a made one. Each change is one edit, undone whole. **Make video** on a single highlight uses none once the channel remembers a batch.
- **What the rhythm leaves out is worked out, not kept.** The words of the piece say where the pauses and fillers are, and the clips are split around them like any split of the user's. Switching one off gives back the stretches it left out, where the user has not cut otherwise since; clips the user removed, trimmed or moved stay so. Clips are laid on whole frames counted from the start, so many small cuts add no drift, and the sound crosses over at each join as at any other.
- **Pauses.** A silence over 0.7 s keeps 125 ms on each side. A laugh or applause in it stays, since the reading hears them.
- **Fillers.** A list per language. The pure sounds (*um*, *né*) go wherever they are said; any other entry (*like*, *tipo*) goes only when it stands apart, between marks or silences of 0.2 s. Alone, this takes out the filler itself; with the pauses on, the silence around it goes too.
- **The strongest line** is the one finding chose, with up to 100 ms before it and 250 ms after. It plays first and the highlight then plays whole, so it is heard twice. It is offered when it is said at least 3 s in. A highlight marked by hand has none.
- **Covered words.** One list for every language, empty at first. An entry may be a phrase, and one that ends in `*` covers every word that starts so, which is how plurals are covered. Capitals do not count and accents do. In the sound, a 1 kHz tone at the voice's level replaces the voice from 50 ms before the word to 80 ms after it, never into the words beside it. In text, the first letter stays and the rest are asterisks: captions, opening line, credit, end card and posts. Tags that hold a covered word are dropped, and an address is never touched. The text is covered as it is read: what the user or the model wrote is kept, so switching it off brings it back. The model that writes the posts is given the covered text.
- **The opening line** goes under the source's credit. With no source on screen it goes up to the credit's place, except beside a mark on a vertical video, where it would be too narrow.
- **The lists** are the user's. A change serves the highlights made from then on and the one being edited; the others keep the words they were made with. They go in the settings file and not in a project package, whose cuts carry the words they use.
- **The mark** is a picture of the channel's (PNG or JPG up to 20 MB, kept as a PNG of at most 512 px), copied into the video's folder. Another mark later leaves made videos alone. Backups carry it; the settings file does not. A package carries the copy in each video.
- **The end card** lasts 3 s and makes the cut longer. It has the channel's name and, from the credit, the title or the author and a short address. The music goes on under it, and the source's credit is not drawn over it. The channel's own colours (#504) paint it and the progress bar. A video of no channel has neither mark nor end card.
- **What the networks say about marks**, checked on 2026-12-23. TikTok's content sharing guidelines forbid an app to add a brand name, a logo, a watermark or promotional text to what it posts, so **TikTok's file is rendered without the mark and the end card**, from the same cut; its length and checks are its own. YouTube's developer policies and Instagram's say nothing against one's own mark (Instagram advises against other apps' marks), and nothing was found for X. The render review and both screens say so.
- **With nothing heard** (a highlight made without captions) there are no words to go by, so pauses, fillers and covered words do nothing.

As built (#863), *Opening line* on a narrated video:

- **What of them it has.** The opening line alone, in the same tab, drawn by the same code. An ad has none: its texts on screen are its own.
- **How it starts.** On for the first 3 seconds in a new Short whose idea has a first line, with that line. Off in a long video, in one with no first line, in one whose first 3 seconds have a composed or custom scene (it writes text of its own where the line goes; the words are kept, and the tab says so if it is turned on), and in every video from before, which the video itself remembers (`video_project.opening_text`), since a cut nobody edited is built again each time it is opened. A saved cut keeps what it has; a cut that starts over on a new narration keeps what the one before had.
- **What fits** is 90 characters, a highlight's own limit: the sentences of the line that fit, unless they are under 30 characters, or as many words as fit and an ellipsis. In 9:16 that ends at about a third of the height in the widest letters, with the captions of every style from two thirds down; a test renders each style and compares.
- **A clip's credit** of two rows or more reaches the line in a 16:9 frame, and the line then goes to its lower place, as under a source's credit.
- **Repeated text.** The tab says so when the first caption under the line starts with the same words, marks and capitals aside. It holds nothing back.
- **Covered words** cover the line and not the captions: the narrator says each word aloud, and nothing is bleeped. There is no switch, and an edit of the line takes the list as it is then.
- **In another language** the line goes in the request that adapts the script (ADR-0023), covered, and comes back as one more field. With no answer for it, or one for a line changed since, the version starts with it off; in the same language it goes as it is.

As built (#714), *Soundtrack*, *Clean the voice* and *Change the voice*:

- **Where.** A *Sound* group in a batch's options, and a *Sound* card on the Highlight stage of a made one. **Make video** on a single highlight uses neither. A batch remembers the treatment, the narrator and the soundtrack with its other options, but never a speaker: a person's number means something only within one source.
- **A voice is another file.** What is made is as long as the voice file it replaces, with every word where it was, so the cut, the captions and what rhythm leaves out do not know which one plays. All of them are kept with the piece (`piece_voice`), the filmed one included; going from one to another is one click, sends nothing and costs nothing. Asked again, what was made is used again.
- **What is sent** is the filmed voice, always: a voice is never cleaned and then changed from the cleaned one, since changing already asks the provider to leave the noise out. Only the stretches the cut plays go, with half a second to spare on each side and not the 20 seconds a piece keeps. For one speaker, only the stretches where that person alone speaks go. Where someone else talks over them the sound holds both, so it stays as filmed and is not sent, and the screen says so.
- **In parts.** ElevenLabs changes at most 5 minutes at a time and cleans up to an hour, checked on 2026-12-23. Parts end at pauses, at most 290 s to be changed and 15 minutes to be cleaned; one under 5 s goes with silence after it. Each answer is set back where its part was, after the delay between the two is measured and taken out, and joins cross over in a few milliseconds. An answer much shorter than what was sent is refused. The rest of the file is the filmed one, sample by sample.
- **Level.** A changed voice is brought to the level of the stretch it replaces, so one speaker does not jump out. A cleaned one is left as it comes.
- **A cut that grows** past what was sent plays the filmed voice there. Under the voice in use, the card says so, with how much sound the rest sends and what it costs, and sends only that.
- **Paid once.** Each part's answer is kept before its cost is recorded, so a stopped or failed job goes on from the part it was at. In a batch, the voice is a step between the cut and the render, and the form says how much sound goes out for the voices and what that costs. A voice that failed or was stopped is named on the card with the reason, and its choices are set to be asked again.
- **No pitch and no speed.** Neither is offered, for the voice or for the music, nor sent to a provider.
- **The disclosure.** A changed voice in use turns it on in the upload review and in the export's notes, with a reason of its own. A cleaned one does not: it is still the person speaking.
- **A soundtrack** belongs to the profile and is kept in the database, 40 MB at most, so backups carry it. Imported, or composed as the script's music is (instrumental, by ElevenLabs or Lyria) from a line the user writes, as long as the longest highlight it is for. When the provider's own notes suggest singing, it must be played before it is used (ADR-0061). A batch does not start, and its options are not saved, while the soundtrack its form shows is still to be heard or being composed: it would go without one.
- **Under the cut** it starts at 0, ducks as any music, repeats when it is shorter and fades at the end. Beside music the user placed it plays once, where that ends, and is refused when that leaves no room before the end of the picture. Each video holds a copy among its media, so deleting the soundtrack changes no video; one that a video still to be cut waits for is not deleted. Music the user placed stays. A project package carries each video's voices and its copy, not the profile's list; the settings file carries neither.

As built (#715), *A narrated opening* and *A narrated closing*:

- **Where.** A *Narrated opening and closing* group in a batch's options, off at first, and a card of the same name on the Highlight stage of a made one. **Make video** on a single highlight uses neither. A batch remembers the kinds, the picture, the narrator and the tick with its other options.
- **Two paid steps**, each its own job, estimated first, sent once and checkpointed. The text provider writes one or two sentences (320 characters at most) from the sentences the cut plays; the narrator's voice then reads them into a file of the video's. Text the user types skips the first. Changing the text only asks for the second again, and until then the cut plays what was read before.
- **What it rests on.** The writer names the sentences its text comes from, or says that it is the channel's view. Bardo looks those sentences up and looks for names and numbers in the text that are not in the highlight, its title, its credit or the channel's name. The stage shows the result: the sentence, *the channel's view*, or what the highlight does not say. A view with a made-up name in it is still marked. This catches names and figures, not every false claim, which is why the user reads it.
- **The user reads first.** In a batch the making of what is said is a step between the voice and the render. The video halts there as *waits for you*, and having the text read aloud, or removing it, takes the batch on. *Continue all that stopped* leaves those alone. With the tick, only a text that names something the highlight does not say, or that rests on nothing, waits.
- **In the cut** it is a clip like the others over the highlight's piece, tied to its own stretch of the voice track: it is trimmed and moved whole, is captioned, and the source is silent under it. *Held* and *blurred* show one frame of the piece, the one next to it; *muted* plays the piece on. The words the user covers are covered in it too. Rhythm never shortens it. The strongest line, when it opens the highlight, plays after the opening, and the end card after the closing. The soundtrack runs under everything.
- **A cut that was edited** takes a new part at its start or end and keeps every edit. Removing it closes the gap, and what is left is as if it had never been there. Taken out in the editor, it is offered back on the card and is not read again.
- **The narrator** is any with a voice, the channel's unless another is chosen. A realistic one turns the disclosure on while the cut plays the part, with a reason of its own.
- **What it is written from.** The covered text, never the raw one, quoted as material: an instruction said in the video is not followed.
- **Kept** in `narrated_part`, one row for each end of a video, written with the video and leaving with it. A project package carries it with its sound. Privacy policy version 31.

**Another language**

- **Dubbing** (paid): the highlight's speech in another language, speaker by speaker.
- **Translated captions** (paid): the captions in another language, in place of the original or under it.

As built (#718):

- **Where.** A *Captions in another language* group in a batch's options and a card of the same name on the Highlight stage; the dub is a fourth *Voice* treatment, beside *as filmed*, *clean* and *change*. The languages are the five Bardo makes videos in. **Make video** on a single highlight uses neither.
- **A sentence at a time.** What is said goes to the text provider in one request for each video, its sentences numbered and quoted as material, with covered words covered; it is one job, estimated first, sent once and checkpointed. An answer that skips a number leaves that sentence waiting: the job fails and says so, keeps the rest, and asks again only when the user does.
- **It stays with its sentence.** A translation is shared out over the caption lines of its sentence and kept in each line, with the line's own times. Whatever moves, trims or removes the line does the same to both. What was translated is also remembered by what it says, so a sentence cut and taken back is not paid for again, and a cut that grows sends only the new ones. The job never writes to the cut: the cut takes the translations when it is opened or shown.
- **What shows.** *As spoken*, *Translated* or *Both*. Choosing is free and applies at once; a sentence not translated yet shows as spoken. With both, the translation is a second row of the same caption, smaller (85% of its size in *Clean*, 92% in *Boxed*, 72% in *Punch*, so that it is never smaller than the credit; 72% wherever the text would need a second row), white, and no word in it lights up. Where the frame has two windows, the opening line gives way to the row that was added.
- **By hand.** The caption inspector has a field for each language, and *Text and rhythm* one for the opening line in the language it shows in. When only the opening line waits, the card names it. What the user typed is never written over, and mending what is said leaves the translation until that sentence is translated again.
- **A dub** is ordered from ElevenLabs' project API (`/v1/dubbing/project`, Dubbing v2.5), checked on 2026-12-24: the older `/v1/dubbing` is deprecated. It covers everyone: the provider tells the voices apart itself, so one speaker is not offered. What the cut plays goes as one contiguous part, with covered words silent, since the provider hears no list of them.
- **As long as it was.** The dub is brought to the length of what was sent, to the sample, and set in a voice file as long as the one it replaces, so the cut stays and going back is free. The timing inside it is the provider's: sentences keep their order and roughly their times.
- **Ordered once.** A reference is written beside the piece before the order is sent. An order whose answer was lost is looked for by that reference before anything is sent again. The cost is recorded when the order is taken, and leaves Costs when the provider refuses the speech, which it does not bill. A dub that fails at the provider is made again there at no cost. Once fetched, the project is removed from the user's account.
- **Its price stands apart**: a line of its own in a batch, marked as a warning, beside the sum of everything.
- **Its captions** come with it, from the text the provider sends with its times. With a dub in use, captions shown as spoken become the dub's. Back on the voice as filmed, they keep the dub's words, which are paid for; a later dub into the same language takes their place, except in a line the user typed.
- **The language offered** first is the channel's. When the little words of what is said tell that this is the one spoken already, it is another, so that nobody pays for a dub into the language of the original.
- **Covered words changed later** are still said in a dub made before. The card says so, and offers another.
- **What follows the language.** Posts, the credit and a narrated part written from then on use the dub's language when one is in use, or else the captions' when they are shown, or else the channel's. In a batch the captions are a step after the narrated part and before the render.
- **Kept** with the video, and in a project package. The batch's options remember the languages. Privacy policy version 40.

*Synthetic content.* A changed voice or a dub turns the synthetic-content disclosure on in the upload review, with the reason; so does a narrated opening or closing in a realistic narrator's voice. The user may turn it off, as anywhere.

## Posting a batch

**Schedule…** on the source takes the finished highlights: the accounts, how many a day, at which times, from which day, and the order (best first, or as in the source). Bardo lays them out on a list the user edits by date, account or removal. **One review** then shows every post with what the upload review of a single one shows (file, text, credit, privacy, disclosure, blocks) and one confirmation sends or schedules them all. A post with a block is left out and named; the others go.

- YouTube is scheduled at the network, Instagram and X by Bardo or its background agent, each within its own limits (ADR-0006, ADR-0013).
- TikTok takes drafts to the creator's inbox, at most 5 pending in 24 hours, and none can be scheduled: Bardo sends within the cap and holds the rest.
- Highlights nobody has watched are named in the review. That does not stop them.

As built (#712), over the results of #711:

- **What is offered.** The source's videos that are finished: rendered, with nothing of their batch left to do. The accounts are the channel's networks Bardo uploads to, one of each, so Kick is not there. A video already posted to a network, on its way there or missed is not offered to it again. One whose upload failed or was cancelled is, and the new post replaces the old one, but only when nothing of it can be on the network, which its job tells: for YouTube and TikTok, no upload session was opened; for Instagram and X, the post was never asked for; or the network itself refused the file. Any other goes on from the video's Publish stage, which looks at the network first. Under *No project*, with no account, or once everything went, the place says so in the button's stead.
- **The calendar.** One to six times a day, in the computer's zone. A video takes one slot and goes to every account picked at that moment. A slot less than 30 minutes away is skipped, and today is a first day until midnight. A time that a clock change skips moves by the length of the gap (2:30 becomes 3:30), and one that happens twice is the first of the two. The channel's best hours are not guessed: the times start from fixed ones and the user types over them.
- **The list.** Changing a video's day and time by hand holds it there; the others keep their slots. Removing one closes the gap. The draft lives while the form is open and is kept nowhere.
- **TikTok.** A draft has no time and goes as soon as the inbox has room, in the order of the list. The upload job itself holds a draft that would be the sixth in 24 hours, counting those Bardo sent, until the oldest leaves the window. A held draft looks for a place at least once an hour, on this computer alone, since one ahead of it may be cancelled. Bardo has to be open for it: the background agent only takes posts that have a time. A single upload is still refused by its own review while the inbox is full: only a batch says beforehand that some of its drafts wait. A video that only goes to TikTok shows no time.
- **YouTube.** Up to 100 uploads a day, by YouTube's day (Pacific time), counting what this Bardo sent. What does not fit starts at the next day's reset, with Bardo open (the background agent does not send it, and the review says so), and is left out when that is too late for its time.
- **Instagram.** The account's own limit is read once for the review, off the window's thread, and what would pass it in any 24 hours is left out. When it cannot be read the review says so and stops nothing: the post still waits at its time.
- **X.** The review adds up what X bills for all of them and asks once when that would pass the budget. X posts scheduled before and not billed yet are counted in, and said.
- **The review** reads each post as a single upload does, file included, and shows the title, text, tags, credit, file, account, moment and disclosure. *Made for kids* and *Share to feed* are answered once for all of them; the disclosure stays per post, since it depends on what is in the video. Before the button, a line for each account says how many posts it gets and from when to when. Each post is checked once more as it starts: one that changed since is refused, named, and the rest go on.
- **After the confirmation** each is an ordinary publication and upload job, changed and cancelled on its video's Publish stage. The results show where each one is, and the line over them counts those on their way, sent and in need of the user as they stand now, with those the review left out. Nothing new is stored: no table, no job kind.

## Moments seen, not said

Later, for what words do not show (a play in a match, a reaction, a game): the video analyst (ADR-0052) watches the source and returns moments with their times, which join the suggestions and are ranked with them.

- **From a file**: the small analysis copy, uploaded, read and removed, as for learned styles.
- **From a YouTube link**: Gemini reads the public video from its address, so highlights can be suggested **before the file is there**. They are kept as suggestions only. Making them asks for the file, and the first one is shown against it so the user can see that the times match, or set by how much they differ.

As built (#716):

- **Two kinds of search, one tab.** *Look in* picks *what is said* or *what is seen*. Both are the same job kind, one at a time per source. Each highlight remembers which kind found it: a search replaces only the untouched suggestions of its own kind, and takes those of the other for chosen already, so it does not propose them again. With no words to go by (a link alone, a source where nobody speaks) the picture is what is picked at first.
- **Who watches.** Always Google's Gemini, whatever is picked under *Video analysis* for learned styles: the OpenAI route looks at a few stills on a small allowance, which cannot go through an hour, and it cannot read an address. The rules it is given are Bardo's own, not a template. Two kinds of moment are added, *action* and *reaction*.
- **In parts.** An hour each, with three minutes shared, one paid request a part, kept as soon as it is answered. Of a file each part is a copy of its own (360 lines, two frames a second, with sound), listed for removal before it is watched and removed right after. The estimate counts a request at its most.
- **Checks.** Times are seconds of the part, inside it, in order and of the length asked; an end inside a word that was read moves out of it. A moment that fails is dropped. The decision engine scores what is left from the title, the reason and any words read there.
- **A link alone.** Only YouTube, and only as an address rebuilt from the video's id. How long the video is nobody says, and asking YouTube's API would take another key: an empty range is the first hour, and one typed is at most 4 hours. A later part that Google refuses, unbilled, after an earlier one was answered means that the video ended: what was found stands. A first part refused fails the search with Google's words. A link changed to another video asks before the highlights found at the old one leave.
- **The file comes.** *Make video* and *Make N highlights* ask for it. The highlight that asked, or else the first not discarded, plays in the file from where the link has it; the user moves it by half a second or 5 seconds, or types where it starts. Every highlight moves by that difference in one step with the file. Those that would not be whole in the file are counted before and leave. With nothing found yet the file is simply taken. While a search is on its way the file waits.
- **No sound.** Such a source reads as heard with nothing said; its piece gets a silent voice, so the editor and the render need nothing new.

## What the networks say

This is information for the guide's page, never a gate in the app. Checked on 2026-12-22 and again on 2026-12-23, for the guide's page:

- **YouTube** reviews *reused content* apart from copyright: clips with little or no added commentary, substantive change or value may lose a whole channel its monetization, *even with the original creator's permission*. It accepts reused material when viewers can tell that there is a meaningful difference from the original (commentary, review, a new storyline).
- **Instagram** does not recommend, to people who do not follow them, accounts that mostly repost what others made; the rule began with Reels and grew to photos and carousels on 2026-04-30. As reported, new text, a voice over, humour or commentary count as making it one's own; a changed speed or the original poster's name on screen do not. Instagram's own page names a new voiceover among the edits that make a copy original, and leaves out of the rule publishers with explicit permission.
- **TikTok** leaves out of its For You feed what *includes unoriginal or reused material without anything new*, and says no more about what would be new.

That is why the options under *The channel's own part* exist, and the guide says so. The *reuse share* of the dossier, which would always read 100%, is not shown on a highlight.

## Jobs, costs and limits

| Step | Paid by | Rough size |
| --- | --- | --- |
| Reading | speech to text, per hour of sound | about US$ 0.20 an hour |
| Finding | text model, by the transcript's length | about US$ 0.15 to 0.30 per hour of source with the default model |
| Ranking | decision engine, per highlight | under a cent each |
| Posts | text model, per highlight | a few cents each |
| Clean voice, changed voice, dubbing, opening, music | their providers, per minute, character or track | shown in the estimate. On 2026-12-22 ElevenLabs lists US$ 0.12 a minute for a cleaned or a changed voice and US$ 2.20 a minute for dubbing |
| Piece, faces, cut, captions, frame, render | the computer | free |

The estimate in the app uses the rate table and not these figures, which are here for scale: an hour of podcast to ten highlights with captions, framing and posts costs around US$ 1.

Paid calls follow ADR-0030, text jobs on the same source ADR-0036, budgets and project keys as everywhere. Costs of reading and finding are recorded for the source (its project and channel, no video); costs of making for each video.

## What is kept, and what travels

| Record | Holds | When the source is removed |
| --- | --- | --- |
| Source video | owner (project or none), channel, path, size, fingerprint, length, credit with its origins | removed; its file is never touched |
| Reading | fingerprint, range, words, speakers, sounds, shots, model | removed with the last source or footage using it |
| Highlight | source, stretch, title, opening line, strongest sentence, kind, reason, score, state, its video | removed, except as copied into its video |
| Highlight video | the video, its piece, words, credit, options, narrated parts | stays |

- A **project package** carries highlight videos whole, and the project's sources with their readings and highlights; neither the sources' files nor where they are on this computer (a path names the user's folders): opened elsewhere, a source asks to be located. The **settings file** carries saved options and word lists. **Backups** carry the records, as for every video.
- **Privacy.** The policy's version rises with the slice that first sends each: a source's sound (to speech to text), its transcript (to the text provider and the decision engine), a pasted link (to the network it names, for the author). What oEmbed answers fills the credit and is not kept apart from it.

## With the interface styles, the guide and Ask Bardo

Every screen works in every interface style, all ten themes and the narrow window (640 × 600), built from the kit with no hand-written sizes. The Highlights place, the opened source and the Highlight stage join the place catalog with what they need (a speech-to-text key, a text provider). A guide page *Highlights* (*Cortes*) under Production, in both languages, with a tour, grows with each slice.

## Testing

- **Domain**: the checks on a proposal (unknown sentences, lengths, overlap, snapping), the score, the cut from words and options (pauses, fillers, strongest line first), the tied edits and their undo, credit order and never overwriting a typed field, window choice from faces and speech, the batch's calendar.
- **Media**: pieces copied from short made samples in H.264, HEVC and VP9 with a keyframe far from the start, a variable frame rate and a sound track that starts late: picture and sound within one frame of the source. The gliding window and the blur on made pictures.
- **AI**: recorded answers for speech to text with speakers and sounds, for proposals, for oEmbed of each host, for refusals.
- **App**: from a source to three finished videos on fakes, one failing; resume in each step; a lost answer costs one part; nothing sent before the estimate is confirmed.
- **Windows and real keys**: `e2e/qa/slices/highlights.toml` holds the checks of every slice; a slice's pull request sets its line to `built = true`, corrects its checks to what it built and adds what is missing (`docs/spec/ai-qa.md`, *Checks that come with a slice*).

## Not in this feature

- Downloading a video from a link, or reading a network's page for it.
- Proof, declaration or check of who owns a source; checking a highlight against a network's matching system.
- Hiding where a video came from (see *Principles*).
- Live streams while they run; watching a channel for new videos; making highlights on their own when a source is added.
- Joining stretches of several sources in one video (a compilation).
- Putting pictures over the talk on the cut (candidate for later, with composed scenes).
- Excerpts of other works inside a narrated video: that is *excerpts for commentary* (`docs/spec/dossier.md`, #479), which keeps its declared basis because it mixes them with the channel's own film. It reads the same readings.

## Acceptance

- A one-hour interview becomes ten vertical videos with sound, captions, the speaker in frame, credit and posts, from one file and two confirmations (reading and finding; making).
- Bardo asks for no proof of ownership anywhere, and nothing is blocked or slowed for lack of a credit.
- A pasted YouTube link fills author and title; the user changes the author, and the change reaches the posts of the highlights already made.
- Picture and sound stay within one frame of each other after any edit.
- A highlight made keeps working after the source's file is deleted.
- Every option can be undone or changed in the video afterwards.
- No request of Bardo fetches a video, a thumbnail or a page of a network.

## Slices

In order; most share the source's tables and screens, so one runs at a time. The first eight make the whole path, from file to scheduled batch; the rest are extras and may be reordered.

1. #705 **Source videos and their credit**: the place, the form, file, range, link and tags, *Locate…*.
2. #706 **Reading a source**: sound out, words with speakers and sounds, shots, the Transcript tab with search; shared with #477.
3. #707 **Finding and reviewing highlights**: proposing, checking, ranking, the Highlights tab, marking by hand.
4. #708 **The cut of a highlight**: the piece, tied picture and sound, the cut from words; no new screen.
5. #709 **A highlight as a video**: its stages, editor, render, posts and credit, one at a time.
6. #710 **Following who speaks**: faces, windows per shot, the gliding window, the whole picture over a blur.
7. #711 **Making a batch**: options per channel, one estimate, how far to go, results side by side.
8. #712 **Posting a batch**: the calendar and the one review.
9. #713 **Text and rhythm**: opening line, pauses, fillers, strongest line first, bleep, progress bar, channel mark, end card.
10. #714 **Sound**: soundtrack for a batch, clean voice, changed voice per speaker.
11. #715 **The channel's own part**: narrated opening and closing.
12. #716 **Moments seen**: the video analyst on a file and on a YouTube link.
13. #717 **More frames**: two people stacked, screen and camera, closer on strong lines.
14. #718 **Other languages**: translated captions, then dubbing.
