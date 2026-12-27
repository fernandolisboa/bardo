# Learned styles spec

- Status: Proposed. Defaults chosen on 2026-12-02; each slice may revisit its own details before it starts.
- Date: 2026-12-02
- Parent issue: #381 (a sub-issue of the PRD, #4)
- Builds on: visual styles applied by Bardo (#259, ADR-0032), the storyboard plan (#258, ADR-0029), generated music (#169, ADR-0015), narrators (personas), templates and their variables, projects and the library's sharing rules (`docs/spec/projects.md`, ADR-0047, ADR-0048), paid calls sent once (ADR-0030), text jobs at work on the same thing (ADR-0036), a research read as data and reviewed before use (ADR-0037), the media sidecar (ADR-0007), YouTube data retention and the privacy policy (ADR-0012), costs and budgets
- Decision record: ADR-0052 (`docs/adr/0052-a-style-is-learned-as-written-text-from-a-video-bardo-never-keeps.md`)
- Amended by: ADR-0065 (`docs/spec/highlights.md`): outside learned styles, a highlight's source may be a link and a file of the same video

## Goal

A channel's videos work when they share a way of being made: how they look, how fast they cut, how the script opens and closes, what the music does under the voice. Today the user describes all of that by hand, in the channel's notes, the narrator's fields and the templates, usually while watching a video they admire and trying to put it into words.

A **learned style** does that watching. The user points Bardo at one or more **reference videos**, by a YouTube link or by a file on the computer, and Bardo writes down what makes them work: the visual technique, the pacing, how the script is built, the music, how the narration is delivered and which territory of subjects they cover. The user reviews and edits that text, and then uses it, whole or in part, to make new videos from scratch.

It learns a way of making videos. It does not copy one: nothing of a reference video's pictures, sound or words is kept for reuse.

## Principles

- **Learning, not copying.** A learned style is written text about technique. No frame of a reference video is ever given to a model that draws or animates, no sentence of its narration is kept, and the names of who made it and of what it borrows from are kept out of the style's text by a check. A style describes how; what a new video says and shows is new.
- **The platforms' rules are product requirements.** Bardo never downloads, caches or stores a video from a network, and offers nothing that does. A YouTube link is handed to the provider that Google itself lets read it; a file is a video the user has and may use.
- **AI-assisted, never automatic.** Text Bardo writes waits for the user, section by section, before it can reach a prompt. A style never changes a channel's or a video's settings by itself: it suggests, and the user applies.
- **No channel is tied to a style.** A channel may have a default style; it is optional, and every video can pick another style, other sections of it, or none.
- **Nothing paid without an estimate, and nothing paid twice.** Each learning shows its price first and follows ADR-0030; an answer that arrived is kept and never paid for again.
- **The video never stays.** A reference video is read once. What remains is what was written about it.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands.

| Term | Meaning |
| --- | --- |
| **Learned style** | A library item: a name, six **sections** of text, **suggested settings**, and the **reference videos** it was learned from. Owned by a project or global, with the sharing rules of the library (`docs/spec/projects.md`) as written under *What travels*. Can also be written by hand, with no reference video. Its name is the user's and never reaches a prompt. |
| **Section** | One part of a learned style: **Visual**, **Pacing**, **Script**, **Music**, **Narration** or **Themes**. Each is text the user can edit. The first five act on a video and are switched on or off where the style is used; Themes acts on the ideas step. A section may be empty (a silent reference video teaches nothing about narration). |
| **Render line** | The part of the Visual section a model draws from: one English paragraph on medium, line, light, texture and palette. It has no naming words of its own and never holds the style's name. The rest of the Visual section, the **framing notes** (kinds of shot, composition, how the camera sits), goes to the scene planner. |
| **Reference video** | One video a style was learned from: a **YouTube link** or a **file**, with a label, the **excerpt** that was analysed and its **analysis**. Bardo keeps no copy of the video. Always written in full, since *reference shot*, *reference picture* and *voice reference* mean other things. |
| **Excerpt** | The part of a reference video that is analysed: from a start time, for at most the **analysis limit**. |
| **Analysis limit** | The most minutes of one reference video Bardo analyses: 10 by default, from 1 to 60, a profile setting shown where a reference video is added and in Settings. |
| **Analysis model** | The model that reads a reference video and writes its analysis. It reads; it never draws, animates or speaks. |
| **Analysis** | What the analysis model wrote about one reference video, in a fixed shape with a length cap per field: observations per section, the video's own subject in one line, the **names** it met, and its **moments**. Kept with the reference video so a style can be written again from all of them without paying for the videos again. Holds descriptions, never a transcript. |
| **Names** | A style's list of the names its analyses met: creators, channels, shows, studios, brands, franchises, characters, artists, titles of works and songs. Used only to keep them out of the style's text. A name stays on the list when its reference video is removed. |
| **Name floor** | A list of names kept in the domain (studios, franchises and brands whose look is commonly asked for by name), which the visual catalog's texts are already tested against. Every style is checked against it, learned or written by hand. It is a floor, not a complete list. |
| **Measures** | Numbers about a reference video. For a file, **measured** by the media sidecar: shots per minute, average and median shot length, loudness. For a YouTube link, shots per minute and shot length **estimated** by the analysis model, and shown as estimates; no loudness. The share of the video that has music is always the analysis model's estimate. |
| **Moment** | A time in a reference video that shows the style well, with a line on what it shows ("01:23, hard cut to a close-up as the question is asked"). |
| **Board** | What the user can look at to remember a reference video, made only when the user ticks *Make a board* while adding it. A **frame board** for a file: up to 12 small stills taken at its moments. A **moments board** for a YouTube link: its moments as a list, each a link the user can click to watch that moment on YouTube in their browser. For the user's eyes only. |
| **Pending text** | Text Bardo wrote for a section, or that arrived in an item file, and that waits for the user: accepted (it becomes the section's text, still editable) or discarded. Pending text reaches no prompt. Text the user types is the section's text at once. |
| **Suggested settings** | The concrete choices a style points to among the ones Bardo already has: format (short or long), caption style and highlight, transition, motion on stills, each with the line of the analyses it comes from. Applied only by the user, from a channel's *Default style* or a video's *Style for this video*. |
| **Style in use** | What a video is made with: a learned style and the sections switched on, or none. A channel may hold a default; a video follows it, holds its own, or has none. |
| **Learned look** | The look of a video whose style in use has Visual on: known by its render line's text, as a look from a channel's notes is known by the notes' text. |

## Where it lives

A new place, **Styles**, in the project's navigation after World, and a **Styles** tab in the Global library. It has two parts:

- **Visual styles**: the catalog of ADR-0032, shown as it is today in the pickers, now with a place of its own to browse.
- **Learned styles**: the project's own, the global ones it can use, and linked copies, as every library screen lists its items. Each opens to its sections, its suggested settings, its reference videos and where it is used.

A learned style is created in the open project, or in the global library when no project is open or from the Global library's tab.

Deleting a style shows where it is used first, archived projects included, and with Visual in use how many videos and reference pictures are in its look. The channels and videos that used it go to *no style*; everything already written or drawn with it stays. A style, or one of its reference videos, is not deleted while a learning job of that style is queued or running.

Settled with the screen's layout (#461), which changes no rule and nothing stored:

- **New learned style** starts on two ways in, one under the other as two groups of one form: **Learn from videos**, which holds the name, the files and links and *Create and learn* with what the run can cost, and **Write by hand**, which opens the name, the render line and the sections. With no project open on a project's Styles there is nothing to learn into, so it opens the fields. *Import from another project* and *Open item file…* are in the **⋯** menu beside the title. Which of the two shows is decided in `app` (`NewStyleStep`).
- A style opens under its name, with its **⋯** menu beside it (*Delete*, *Bring into the project*, the sharing actions, the imports), and three tabs: **Text** (name, render line, sections, names kept out, suggested settings), **Reference videos** (the list, analyse, add) and **Use and sharing** (where it is used, the sharing panel). A style just created by *Create and learn* opens on Reference videos; a control a tour or a pointer lights opens the tab that holds it (`StyleTab::holding`).
- *Save* is on a bar pinned at the foot of the Text tab, out of the scroll. It is on only while the form differs from what is saved (for a new style, once it has a name); while it is off the bar says why, and after an action it says what happened. A save that changes the render line asks on the bar. What the bar says is decided in `app` (`SaveBar`).
- While pending text waits, the Text tab's label counts it on every tab (*Text · 3 waiting*) and a line at the top of the tab counts it again with one button per waiting field, which scrolls to that field. A pending text keeps its place under its field.
- A disabled *Create and learn* or *Add and learn* says beside itself the first thing missing, in the order the form asks: a name (new style), a video, a video that cannot be used, a cost that cannot be told, the confirmation for files, an open budget question (`LearnBlock`).
- Videos picked under **Learn from videos** are not part of a style created by hand: while any are picked, the fields of **Write by hand** say how many wait there and that *Create style* creates the style without them. Each tab, and each step of a new style, opens at its top.

### What travels

| With | Sections, render line, suggested settings | Names | Reference videos, analyses, measures, moments | Pending text | Board |
| --- | --- | --- | --- | --- | --- |
| A linked copy | yes, following the original | yes | no | no | no |
| An independent copy (copied or brought into a project) | yes | yes | yes | no | no |
| *Make global* (a move) | yes | yes | yes | yes | yes |
| An item file | yes, arriving as pending text | yes | no | no | no |
| A project package | yes, as they are | yes | yes | yes | no |
| A backup | yes | yes | yes | yes | yes |

- A linked copy cannot be edited or learned further. Unlinking makes it the project's own, with no reference videos; *Write again* is offered once it has one.
- An item file never carries research, as no item file does: the text of a style travels, how it was learned does not. Its version rises with the new kind, so an older Bardo says it cannot open the file.
- A frame board's stills are rows and files of their own, left out of project packages by name, and their folder is not packed. A style that arrives without its board says so.
- *Make global* points the channels and videos that used the project's style at the global one.
- A channel whose default style is the project's own, or with a video that uses one, cannot move to another project until that changes, as with the project's own narrators.
- A channel's default style travels in a settings file by its name.

## Learning a style

1. **New learned style** asks for a name and its reference videos. *Write it by hand* skips them and opens the empty sections.
2. **Each reference video** is one of:
   - **A YouTube link.** Bardo reads YouTube addresses only (`youtube.com/watch`, `youtu.be`, `youtube.com/shorts`), checked on the parsed address and its host, never by how the text starts. Bardo keeps the video's id and rebuilds the address from it for everything it sends or shows; the text as typed is not kept. Any other address is refused with "Bardo reads YouTube addresses only". Only public videos can be read (the provider's rule). Bardo asks YouTube nothing about the video and never requests the address itself. An address is only ever typed or pasted by the user: no screen fills one in from research, rankings or metrics.
   - **A file on the computer**, in any format the media sidecar reads. Adding one asks the user to confirm that the video is theirs or that they may use it this way; the time of the confirmation is kept with the reference video, as for an imported picture.

   Each has a label the user types (empty until then; shown as *Reference video 1* and so on; never filled from the file's name or the address, and never sent in a prompt), the start of its excerpt (0:00 unless changed) and *Make a board*, off unless ticked. A style holds at most 8 reference videos. No text of Bardo presents a file as the way to get more out of a video that has a link, or says where a file could come from.
3. **The estimate.** Before anything runs the dialog shows what the learning can cost at most: per reference video, the excerpt's seconds at the analysis model's rate plus the room to write, then the writing that follows. For a link Bardo does not know the video's length, so the estimate is the limit's; the provider cuts the excerpt at the video's end. The providers' budgets are checked once, for the whole learning. For a file the dialog says that the excerpt is sent to Google's Gemini API to be analysed, that Bardo asks for its removal as soon as the analysis ends, and that Google removes it within 48 hours in any case.
4. **One style learning job per run**, with progress, cancel and resume. It names its style as its work (ADR-0036), so two learnings of one style never run side by side, and it carries the style's owner. It analyses the run's reference videos one after another, then writes:
   - *A file*: the media sidecar makes an **analysis copy** of the excerpt (360 lines high, 2 frames a second, mono sound; about 17 MB for 10 minutes and 105 MB for the 60 minute limit) and takes the measures from the file itself. The copy is uploaded in chunks, so the upload shows progress and stops between chunks when cancelled; its name at the provider is kept in the job's checkpoint and on a list of provider files to remove before the analysis is asked for. The job waits for the provider to finish reading the file, asks for the analysis, then removes the file with a call of its own. A removal that fails stays on the list, which Bardo works through when it starts and after every learning job. The analysis copy is removed from the computer when the job ends, however it ends. With *Make a board*, up to 12 stills are taken from the file at the analysis's moments and kept with the style.
   - *A link*: the rebuilt address goes to the analysis model with the excerpt. Nothing is fetched, decoded or stored by Bardo, so there are no measured numbers and no stills.
   - The analysis model answers in a fixed shape. Bardo cuts each field at its cap and drops any quoted passage longer than eight words before the analysis is saved. The answer is kept in the job's checkpoint and on its reference video before the next call, so a job taken up again never pays again for an answer that arrived. A reference video whose analysis fails does not stop the others; it is shown as failed and can be tried again or removed.
   - **Writing**: a text call with no tools reads the style's analyses and measures as quoted material and writes the six sections, the render line and the suggested settings. With several reference videos it writes what they share, and says in each section what only some of them do. Sections are written in the interface language; the render line is English, as every prompt a drawing model reads. When no analysis exists the job ends without writing.
5. **Review.** Every section the job wrote arrives as pending text. The user edits, accepts or discards each one. Nothing pending reaches a prompt.

**Adding a reference video later** runs steps 2 to 4 for the new one and writes again from all analyses. A section's text is never overwritten: new text arrives as pending text **beside** the section's current text, with what changed, and the user accepts or discards it per section. Pending text that was still waiting is replaced by the newer one; the section's text never is. *Write again* is the same job with nothing to analyse. Removing a reference video removes its analysis and board, keeps its names on the style's list, and changes no text.

## What is kept, and what never is

Kept per reference video: how it came in (link or file), the video's id for a link or the file's name and length for a file, the label, the excerpt, the confirmation's time for a file, when and with which model it was analysed, the analysis, the measures, the moments, and a frame board when asked for.

Never kept: the video, its sound, a transcript of it, the analysis copy, or anything fetched from a network about it.

Rules that hold for every style:

- **Names stay out, by a check.** A section's text, pending or typed, and the render line are checked against the style's names and against the name floor. Text that contains one is marked and cannot be accepted or saved until the name is gone. The user can allow a name of the style's list in one section, when it is an ordinary word or a subject the Themes section needs; the name stays refused in the other sections. A name of the floor cannot be allowed anywhere. A render line may not begin with a catalog style's opening words.
- **No quotes.** The analysis is asked for descriptions and patterns; Bardo drops quoted passages longer than eight words before saving it, and the writing call is told never to repeat a line of narration or of on-screen text.
- **No reference pictures.** A board's stills are never a reference shot, a portrait, a place picture or any other input of a model that draws, animates or performs, and are not offered in any picker.
- **A real person is not learned.** The analysis is asked to describe a presenter's delivery (pace, energy, pauses) and nothing about who they are, what they look like or how their voice sounds. Voices are never cloned from a reference video, and characters stay original people, as everywhere in Bardo. This rests on the instructions and on the user's review, not on a check.
- **What a reference video shows or says is data.** Text on screen or in the narration that addresses a model can at most bend a description the user then reads; neither call has tools, and each answers only in its shape (ADR-0037).

## Using a style

**On a channel.** *Default style* in the channel's settings: none (as every channel starts), or a learned style of the project or the global library with its sections switched on. Videos that follow the channel take the default as it is at each step, so changing it lists the videos in progress that follow it before saving.

**On a video.** *Style for this video* in the video's settings opens a dialog with:

- *Follow the channel* (how a video starts), *Its own style*, or *No style*. Touching a switch on a video that follows the channel makes the choice the video's own, starting from the channel's;
- the sections of the chosen style that act on a video, each with a switch and its text to read. A section with no text, or with only pending text, cannot be switched on;
- the suggested settings, with *Apply to this video*.

The three states are stored apart from the style they point at, so a video whose own style is deleted goes to *no style* and does not start following the channel. A loose video has no channel: its style is its own or none, picked from the global styles, and it keeps that choice when it moves into a project. A version in another language starts with its source's style in use as its own, so the images it carries stay in its look; the Script and Narration sections do not act on an adapted script. A video holds one learned style at a time; sections of two styles are combined by learning or writing a third.

What each section does:

| Section | Where it goes |
| --- | --- |
| **Visual** | With Visual on, the video's look is the **learned look**: Bardo adds the same opening sentence as for a catalog style and then the render line to every scene image, cast portrait and thumbnail background, and an image is in the look when its generation prompt holds that exact line. Every rule of ADR-0032 then holds as for a catalog style: one look per video, images of another look are not references and can be drawn again in one job, and an image job carries the line it started with. The framing notes go to the scene planner, which is told a style was chosen and the words Bardo adds for it. The video's stored visual style (a catalog code or the notes) is untouched and applies again when Visual is off; a learned look is never an entry of the visual style picker. For the World's reference pictures a learned look is a look of its own, keyed by the render line's text; those pictures do not travel in item files, as the pictures of a notes look do not. |
| **Pacing** | The scene planner: how long scenes run, how the opening cuts, how shots vary. The fit to the narration and the plan's size rules still hold; the section steers within them. |
| **Script** | The script: how it opens, how it is divided, how it ends, sentence length and rhythm, the kind of hook. The narrator still decides who speaks and in which tone; where the two disagree the narrator's tone wins for wording and the style for structure. |
| **Music** | The music prompt: family of genre, mood, tempo, instruments, how it behaves under the voice. Always instrumental, never an artist or a track (ADR-0015). |
| **Narration** | The script: rhythm written for the voice (pauses, short lines). What it says about delivery is shown beside the narrator's presets as text to read. It never picks a voice and never changes a narrator. |
| **Themes** | The ideas step only: *Suggest in the line of a style* in Ideas asks for the style there (the channel's default when it has one) and proposes new themes in the style's territory (subjects, kinds of angle, patterns of title and hook), never a reference video's own subject retold. Ranking stays with the decision engine. A plain *Suggest themes* is unchanged, and nothing is set on a video made from such a theme. |

**How the text reaches a prompt.** Script, Pacing, Music, Narration and the framing notes each have a template variable (`style_script`, `style_pacing`, `style_music`, `style_narration`, `style_framing`). The default templates do not place them: when a section is on and its template does not place its variable, Bardo adds the section's text after the prompt under a fixed heading, as it adds the fixed cast (#337). A template the user edited to place the variable decides where the text goes. With every section off nothing is added and every request is byte for byte what it is without the feature; no default template is retired for this. The Themes text is not a template variable, since the ideas request is built by Bardo: Bardo adds it to that request and the job carries it.

**An edited render line is another look.** Saving a changed render line first shows how many videos (in every project that uses the style, linked copies included) have images in the look, and how many World reference pictures are kept for it. Those images then count as another look, exactly as when a video changes its catalog style: nothing is drawn again by itself, portraits of the new look are drawn before the next scene and counted in its estimate, and the panel offers *Draw them again*.

Changing any other text of a style, or a video's style in use, changes nothing already made: it applies to the next script, plan, music prompt, images and ideas. A generation keeps the prompt it was made from, as today.

**Suggested settings.** *Apply to this channel* (in the channel's *Default style*) writes the suggested format, caption style and highlight, transition, motion on stills and, since #504, graphics (the ground, ink and accent colours and the type pair of the suggested kind) to the channel. *Apply to this video* writes the format to the video and gives the video its own caption style, highlight, transition and motion, which until now only a channel or a loose video held; a video with none of its own follows its channel. The graphics are offered only to a video that holds settings of its own, a loose one (`docs/spec/composed-scenes.md`). A cut already built is not changed, and the dialog says so. What the style observed about text on screen is part of the suggested captions, not of what the scene planner reads: nothing is written on Bardo's images (ADR-0032).

The first version covers narrated videos. Ad projects keep their own script and scene plan templates (ADR-0039) and do not take a learned style yet.

## Providers, costs and limits

- **A domain port, the video analyst**, in three steps: it stages a file at the provider, analyses a staged file or an address (with the excerpt, instructions and the shape of the answer) and returns the analysis with what the call used, and removes a staged file. It has a ceiling for the estimate, as the web researcher has (ADR-0037). **Gemini implements it**, with the key the user already saves for images and clips: it is the one provider Bardo uses that reads a video's pictures and sound together, and the one Google lets read a public YouTube video by its address. Another provider is another adapter; only Gemini's takes an address. OpenAI's adapter (#588) reads a file's analysis copy without uploading it: OpenAI asks for frames and sound and Bardo serves them within a read budget, which gives its ceiling (`docs/spec/openai-and-google.md`, *Video analysis by OpenAI*); links stay with Google.
- **Claude writes the style** from the analyses, with the text generator Bardo already uses.
- **Rates**: the analysis model is `gemini-helium` since #729 (US$ 1.50 per million tokens read and US$ 7.50 written, checked on 2026-12-22), asked to read one frame a second (`mediaProcessing: STATIC`), the only mode that takes an excerpt's start and end. It was `gemini-3.8-flash` before, billed per token: about 100 tokens per second of video at the default resolution, plus the answer. Its listed price, checked on 2026-12-02, is US$ 0.75 per million tokens read and US$ 3.75 written until 2026-12-31, then US$ 1.50 and US$ 7.50. The slice that adds the adapter adds the rate and checks the model and price again; where sound is billed at another rate than pictures, the ceiling uses the higher. Reading a YouTube link is a preview feature of Gemini, free of charge while it lasts; Bardo estimates it at the token rate all the same, so the estimate stays a ceiling when that changes, and records what the provider reports.
- **First guesses**: a 10 minute excerpt is about 60,000 tokens read and 4,000 written, some US$ 0.15 at the price from 2027-01-01; a writing call 8,000 tokens read and 3,000 written. Real-key checks correct them.
- **Cost purposes**: *Style analysis* (Gemini) and *Style writing* (Claude), recorded under the style's project and no video.
- **Limits**: the analysis limit (10 minutes by default); 8 reference videos per style; 12 stills per frame board. A file longer than its excerpt is cut by the sidecar before upload; a link is cut by the provider.
- **Privacy.** The privacy page (both languages) says that a reference video's excerpt, or a YouTube address, is sent to Google's Gemini API when the user learns a style, and the policy's version rises with it (ADR-0012).
- Using a style needs no network and no extra call: it is text in prompts Bardo already sends.

### Settled with #388 (adding reference videos)

- A field's pending text shows **what it changes** in the field's saved text, sentence by sentence, as one text in the field's place: the sentences that go struck out, the ones that come underlined on a tint, and *Edit* to type in the new text; a field with unsaved changes or an error stays, with the pending text under it. For an empty field it says that all of it is new. Sentences end at `.`, `!`, `?` or `;` followed by a space, or at a line break; they are compared ignoring case and spacing.
- A writing whose text for a field reads as the field's saved text already (ignoring case and spacing) puts no pending text there; an older pending text of that field stays, since nothing newer replaces it and the user may be editing it. Sentences are counted, so one said once more is added. A full stop after an initial or a common abbreviation (*e.g.*, *Dr.*, *aprox.*, *p. ex.*) ends no sentence; closing quotes and brackets stay with theirs.
- *Write again* is a **Style learning** job whose payload names no video (`again`): it pays for one writing, needs a Claude key and no Gemini key, and is offered on the Reference videos tab under the list, with its ceiling, while the style is its own (not a linked copy), not being learned and holds an analysis.
- Removing a reference video changes neither the style's text nor its pending text, and its names stay on the list. Its board goes with it (#389).

### Settled with #389 (boards)

- *Make a board* is a checkbox per reference video on the add form, off unless ticked; the tick is kept on the reference video and travels with it wherever the reference video does. The board itself is made by the learning job once the video is analysed, before the analysis is saved, so an analysed video never reads as one that arrived without its board; a board that could not be saved fails the job, which takes the analysis up again from its checkpoint without paying for it again.
- A frame board's stills are taken from the file itself at the analysis's moments that fall in the excerpt and the file, at most 360 lines high (never scaled up) and 200 KB each, and named `still-<id>.jpg` in the owner's `Boards` folder. A still the sidecar cannot take is left out; a board with none says so. A moments board holds no rows of stills: it shows the analysis's moments that fall in the excerpt, each with *Watch on YouTube*.
- A reference video that was ticked and analysed but has no board arrived without it (an independent copy or a project package; an item file carries no reference videos at all), and **Board** says so. One ticked and not analysed says the board is made once it is.
- *Make global* copies the stills to the global library's `Boards` folder before the style moves, refusing while either folder cannot be reached, and removes them from the project's after. Deleting a style or removing a reference video removes its stills' files first.

## Not in this feature

- Downloading a video from any network, or reading a link of a network other than YouTube.
- Taking stills, sound or a transcript from a YouTube link.
- Filling in a reference video from Bardo's research, rankings or metrics: the user types or pastes it.
- Using a reference video's frames, sound or words in a video.
- Cloning or matching a voice from a reference video.
- Learning from the user's own published videos and their metrics (the performance data of Bardo's own videos is another feature).
- Learned styles on ad projects.
- Sections of two styles on one video.
- A similarity check between a finished video and a reference video.

## Acceptance

- A YouTube link is analysed without Bardo requesting the address, calling YouTube, or writing a byte of the video; an address of any other host is refused, including one that only starts like YouTube's.
- A file's analysis copy exists on the computer only while its job runs; its copy at the provider is asked to be removed when the analysis ends, and a removal that failed is tried again until it succeeds or 48 hours have passed.
- A file is not analysed before the user confirmed they may use it.
- A style learned from two reference videos has an analysis per video, one text per section, and no name of its list or of the floor in any section or in the render line; a style written by hand is held to the floor too. No saved analysis holds a quoted passage longer than eight words.
- Pending text reaches no prompt; a section's text is never replaced by a later learning, only offered pending text beside it.
- A channel with a default style can still make a video with another style, with some sections only, or with none, from *Style for this video*; deleting a video's own style leaves it with no style.
- With Visual on, every image of the video carries the render line and images of another look are not references; editing the render line shows what becomes another look before saving. With every section off the video's requests are byte for byte what they are without the feature.
- An analysis whose answer arrived is never paid for again, and each call sent is estimated at no less than what is recorded for it.
- A frame board's stills appear in no picker and in no request to a model that draws, animates or performs, and are not in an item file or a project package.
- The privacy page describes what learning a style sends to Google, and the policy's version was raised.
- Guide pages and tours updated in the same PR as each screen change (coverage test in `crates/app/src/guide.rs`); both layouts, all ten themes; pt-BR and en-US; new terms in `docs/CONTEXT.md`.

## Slices

In order, one at a time (they share migrations, the shell, templates and i18n). Each is a sub-issue of #381. Each slice that adds a kind of record also extends delete, backup, the settings file, linked copies, item files and the project package for it, as *What travels* says.

1. **#382 Styles: a place for visual styles and learned styles written by hand**: the library item with its six sections and render line, the Styles place in the project and in the Global library with its guide page and tour, the sharing rules and item files, the name floor moved into the domain and checked on every section.
2. **#383 Use a learned style: a channel's default and "Style for this video"** (after 1): the style in use and its three states, the dialog with the Script, Pacing, Music and Narration switches, their text added to the script, the scene plan and the music prompt, loose videos and versions in another language.
3. **#384 Analyse a video file as a reference video** (after 2): the video analyst port and its Gemini adapter (stage in chunks, analyse, remove), the analysis copy and the measures, the confirmation, the learning job up to the analysis, the analysis shown on the style, the analysis limit, estimates and costs, the privacy page.
4. **#385 Write a style from its analyses** (after 3): the writing step of the learning job, pending text and its review, the names list and its check, several reference videos in one run. The answer already holds the render line, the Themes section and the suggested settings, which are kept and shown as text until their slices make them act.
5. **#386 Learn a style from a YouTube link** (after 4): the link as a source, the excerpt cut by the provider, estimated measures, the rules that keep Bardo from fetching anything, the privacy page.
6. **#387 The Visual section as a video's look** (after 2; runs after 5): the Visual switch, the learned look and its render line on every image, the framing notes in the scene plan, World reference pictures per learned look, the warning before a render line changes.
7. **#388 Add reference videos to a style: pending text beside the current text** (after 5; runs after 6): learning again from all analyses, *Write again*, removing a reference video.
8. **#389 Boards: stills from a file, moments from a link** (after 5; runs after 7).
9. **#390 Suggested settings, applied by the user to a channel or a video** (after 4; runs after 8): a video's own captions, transition and motion.
10. **#391 Themes in the line of a style** (after 4; runs after 9).
