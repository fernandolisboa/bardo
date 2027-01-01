# Study: from the idea to the post, reviewed for better content

- Status: Reviewed. The owner chose all seven proposals on 2026-12-26. Fixes and proposals are filed under #851, with their build order.
- Date: 2026-12-26
- Kind: a review of the whole flow, the second half of #726. The first half, how the app looks and handles, has its own study.

## The question

One video of each kind (a Short, a long video, an ad, a batch of highlights) followed through every stage, from the idea to the published post. At each stage: what Bardo asks, what it decides, what it sends to a model, what comes back, and what of that keeps the video from being better.

## Short answer

The flow holds: stages in the right order, a price before every paid step, reviews that say and never block, nothing paid twice. What is weak is the content of the most common kind of video.

**Ads and highlights know what an ordinary video does not.** An ad is planned around its first two seconds: the hook is written with the angle, scored by the decision engine, asked for again in the script and shown in the first scene. A highlight is scored on whether its first seconds hold. A video from an idea is asked for "a hook in the first two sentences" and nothing else, whether it lasts 50 seconds or 10 minutes. Three patterns explain most findings:

1. **One text for every format.** Ideas, script, scenes and post texts are asked for in the same words for a Short and for a long video.
2. **Later stages are written blind.** The music prompt and the thumbnail are written from the title and the angle, never from the script. The channel's own results reach the ranking and never the ideas.
3. **Silence where a word would help.** A 48-word script on a video of 8 to 10 minutes gets a green check. A video with no music, or a long one with no thumbnail, reaches its post without a line about it.

## How it was done

- **Read:** the default templates and fixed prompts, what fills them, the stages, the next step, the estimates, the run ahead, and the specs, ADRs and guide pages that decide them, on `main` at `d35a033`.
- **Run:** the app on its example data (Linux, no keys): Themes, Research, a video of 48 words as a Short and then as a long one through every stage, an ad's brief, a source's highlights and the form that makes them all. Marked *seen* below; everything else is marked *read*.
- **Not done:** no paid call. Whether a new prompt writes a better script only a real call can tell: the golden video of the capture run (#540) is where it shows, and each issue that changes a prompt adds its row to `e2e/qa/checks.toml`.
- **Left out:** the later parts of 3D scenes (#735, #736), which are not built yet.

## Scores

1 to 5. *Asks*: the right question at the right time. *Carries*: uses what earlier stages know. *Guards*: what it says before money is spent. *Starts*: the defaults.

| Stage | Asks | Carries | Guards | Starts | Why |
| --- | --- | --- | --- | --- | --- |
| Research | 4 | 2 | 5 | 3 | Clear and cheap, but Shorts and long videos are measured together, and a result leads nowhere |
| Themes | 3 | 2 | 5 | 3 | Never asks the format, the first words or whether anyone would click; ideas do not know the channel's results |
| Dossier | 5 | 5 | 5 | 4 | The strongest stage: sourced, reviewed, carried into script and scenes |
| Brief (ads) | 5 | 5 | 5 | 5 | Hook, claims, offer and length settled before a word is written |
| Script | 3 | 3 | 2 | 2 | One text for two formats, no way to say what to change, length not compared with the target. An ad's script: 5 in all four |
| Narration | 5 | 4 | 3 | 4 | Good checks after; before, silent about length and about facts nobody checked |
| Scenes | 4 | 4 | 5 | 4 | Story, cast and places carry well; the opening is cut like the rest |
| Clips | 4 | 5 | 5 | 3 | Reuse, drafts and prices are excellent; the default hook uses the oldest model at 720p |
| Music | 2 | 2 | 4 | 4 | Sits under the script though it needs the narration; never suggested; written without reading the script |
| Edit | 4 | 4 | 5 | 4 | Pacing, reuse and cut suggestions work; narrated videos lack the opening text highlights have |
| Render | 5 | 4 | 4 | 5 | Good gates; none for a missing track |
| Post texts | 4 | 3 | 4 | 3 | Reads the script; not told the format; one title |
| Thumbnail, chapters | 3 | 2 | 3 | 4 | Below the export button, easy to miss, written without reading the script |
| Highlights | 5 | 5 | 5 | 3 | The best thought-out flow; the first batch comes out bare |
| Run ahead | 5 | 3 | 5 | 3 | Honest about risk; its finished video has no music and no thumbnail |
| Performance | 4 | 2 | 5 | 4 | Shows where viewers leave; only the ranking learns from it |

## Fixes

Filed as issues, in build order. None costs more per video than a cent or two.

### 1. The script is written for its format (#852)

- **What a user gets** (*read*): the same request for 45 seconds and for 10 minutes: hook in two sentences, tension in the middle, payoff at the end. Only the word count changes.
- **Why it matters:** a Short is decided in its first seconds and has room for one idea. Ten minutes on a single tension with no new question sags in the middle. What makes text sound machine-made is listed in the script check, which runs after the script is paid, and only when asked; the writer is never told.
- **Change:** a variable the script template places, filled by Bardo with the structure of the video's format (Short: open inside the story, one idea, a turn, an ending that lands, no greeting and no summary; long: a promise, parts that each open a question before closing the last, a new turn about every one to two minutes, a payoff). The rules of good speech from the script check move into the instructions. The first words of the channel's last videos go in as openings not to repeat, which the variety notice only says at the end. Untouched templates move to the new default as ADR-0018 point 6 does; edited ones keep their text.
- **Where:** `crates/app/src/templates.rs`, `scripts.rs`, `crates/domain/src/{format,template}.rs`, guide *Templates* and *Script*. Size M. Fix. Judged by the golden video.

### 2. Say how long a script will run, and what nobody checked, before the narration is paid (#853)

- **What a user sees** (*seen*): "48 words" with a green check, on a Short that aims at 45 to 60 seconds, and the same on a long video that aims at 8 to 10 minutes. The Narration stage shows its price and says nothing about length. Without a confirmed dossier entry, nothing on Narration says that no check read the script's facts; only the script check's card does.
- **Why it matters:** the narration, scenes and pictures are all paid on that length.
- **Change:** beside the word count, about how long it will run and what the video aims at; a warning on Script and above the narration's price when it is well outside; one line there when no check read the facts. The run ahead lists both with what is unseen. Nothing blocks.
- **Where:** `scripts.rs`, `narrations.rs`, `run_ahead.rs`, `crates/ui/src/projects.rs`. Size S. Fix.

### 3. Ask for a script again with your own note (#854)

- **What a user sees** (*seen*): **Regenerate** writes a whole new script blind. The notes of the script check can go back to the writer; the user's own words cannot. A scene has a chat for this, the script has nothing.
- **Why it matters:** "open on the night of the silence" is the cheapest way to a better script, and today means editing by hand or the template.
- **Change:** an optional line beside **Regenerate**, *What should change*. With it, the writer gets the current script and the note, as it does with the check's notes; without it, as today. The new script waits for review.
- **Where:** `scripts.rs` (`write_script` already takes the check's notes), `crates/ui/src/projects.rs`. Size S. Fix.

### 4. The music and the thumbnail are written from the script (#855)

- **What a user gets** (*read*): the music prompt is asked "how the energy moves over the track" knowing only the title, the angle and the length. The thumbnail's text must hold "no claim the video does not pay off", without the video's words.
- **Change:** both templates get the script, as data, and the music the narration's times, so that it can say where to lift. Untouched templates move to the new default.
- **Where:** `templates.rs`, `music_prompts.rs`, `thumbnails.rs`, `crates/domain/src/template.rs`. Size S, about one cent more on each call. Fix.

### 5. Say when a video has no music, and a long one no thumbnail or chapters (#856)

- **What a user sees** (*seen*): the music is at the bottom of the Script stage, needs the narration of the next stage, and no later stage mentions it. The next step never offers it. On Publish, **Export** is on while the thumbnail's card, further down, says it is not saved.
- **Why it matters:** ADR-0015 says every video needs music under the narration. A video can go from idea to post without the user learning that it could have had any.
- **Change:** the render review says *No music* with a way to make it, as it says captions are off; the editor's empty music track offers the same; Publish says beside its leading button what a long video still lacks. Each is a warning. Highlights have none: their form asks about a soundtrack.
- **Where:** `crates/domain/src/render.rs`, `crates/app/src/{render,export,uploads}.rs`, `crates/ui/src/{editor.rs,projects/render.rs,projects/export.rs}`. Size M. Fix.

### 6. Research what the channel makes, and go on from it (#857)

- **What a user gets** (*read*): competition and trend come from up to 50 recent uploads of any length, so a niche full of Shorts looks hot for a channel of long videos. The page's own next step is to take the niche to Themes; the card has no button for it (*seen*).
- **Change:** ask YouTube for the lengths of the channel's format (its `videoDuration`: under 4 minutes for Shorts, 4 to 20 for long videos), at the same quota; keep the two results apart; **Suggest ideas** on each result opens Themes on that niche.
- **Where:** `crates/ai/src/market.rs`, `crates/domain/src/research.rs`, `crates/storage` (a migration), `crates/app/src/research.rs`, `crates/ui/src/research.rs`. Size M. Fix.

## Proposals

Each changes a decision, a screen or what a video costs, so each waited for the owner, who chose all seven.

### A. Ideas made for a format, with their first line, ranked by whether anyone would stay (#859)

*Seen and read.* Themes proposes a title and an angle, never knowing if it is for 50 seconds or 10 minutes; a video starts in the channel's format. The ranking asks about fit (40%), demand (35%) and competition (25%), and never whether anyone would click or stay, which ads weigh most (ADR-0038). Proposed: choose the format on Themes (the channel's own by default); each idea comes with the first line of the video, which goes on to the script and can be edited; a fourth question, *would these first words hold a viewer*. Weights: hook 30, fit 30, demand 20, room 20. It changes the weights in `docs/CONTEXT.md`. Size M.

### B. Ideas learn from the channel's own results (#860)

*Read.* The first week of the channel's last videos, against its usual, already goes to the decision engine and not to the writer of ideas. Proposed: send the same lines with **Suggest ideas**, asking for more of what worked and not for copies of it. Titles and view counts of the channel's own posts then go to the text provider, so the privacy policy gets a version. Size S.

### C. Three titles to choose from (#861)

*Seen and read.* The post texts bring one title, and the writer is not told whether it is for a Short. YouTube can test up to three titles or thumbnails of a long video ([Test & compare](https://support.google.com/youtube/answer/13861714)), and Bardo gives one. Proposed: for YouTube, three titles, the decision engine's favorite first, the others a click away; the format goes with the request. Size M, about a cent.

### D. The first ten seconds: shorter shots, and clips at 1080p (#862)

*Read.* *Animated hook*, the default of new channels, makes its clips with Kling 2.6 at 720p, two generations behind, in a 1080p file, beside pictures drawn at 2K. It makes 5 or 10 seconds only, so clips are slowed to fit. The scenes of those seconds last 4 to 8 seconds like the rest (ADR-0018, point 8). Proposed: in a Short the plan changes the picture every 2 to 4 seconds until second ten, the first one showing the hook, and the mode uses Kling 3.0 at 1080p, which makes any length from 3 seconds. Cost: about US$ 1.10 to 1.40 for the hook, against US$ 0.40 to 0.65 today, plus one or two pictures. Changes the mode for new videos; a video's own choice of model stays. Quality: rows Q731 (Kling) and the golden video. Size M.

### E. Opening text on narrated Shorts (#863)

*Seen and read.* Highlights can show their opening line over the first three seconds; a narrated Short cannot. Until the first caption fills, nothing on screen says why to stay. Proposed: the same option on narrated videos, free and drawn by Bardo, on for new Shorts, off for those that exist, with the idea's first line as its text (needs A, or typed by hand). Size M.

### F. The first batch of highlights is not bare (#864)

*Seen.* Every extra starts off, the opening line included, though it was written and scored. Bardo then remembers the channel's last choice, so the bare start is what most channels keep. Proposed: a channel's first batch starts with *Opening line: first 3 seconds* and *Shorten long pauses* on. Both are free and can be undone in the editor. Changes `docs/spec/highlights.md`. Size S.

### G. A run ahead that finishes the video (#865)

*Read.* A run ahead to Publish exports a video with no music, and with a thumbnail only if one was saved before; its spec says it draws none. Proposed: two choices in its form, *Compose the music* and *Make the thumbnail* (long videos), on by default, in the price the form shows and in the list of what is unseen. Cost at ElevenLabs Music's rate: about US$ 0.15 of music for a Short and US$ 1.35 for nine minutes, plus about US$ 0.10 for a drawn thumbnail. Needs fixes 4 and 5. Amends `docs/spec/run-ahead.md`. Size M.

## Left as it is

| What | Why |
| --- | --- |
| Narration stays on Multilingual v2 | Eleven v4 costs the same and may sound better. Only ears can tell: rows Q732.05 and Q732.06 of the capture run settle the default |
| The AI checks stay off until switched on | ADR-0071 decided it, and a check that rewrites was set aside there with good reasons |
| Where viewers leave does not feed the next script | ADR-0022 left it out. A few videos' curves say more about their topics than about writing. Worth another look once a channel has some twenty posts |
| No titles of other channels' videos in the ideas | Bardo keeps no titles, and what YouTube's data may be used for is limited (ADR-0012). The dossier's research already looks at the web for the video chosen |
| No suggested time to post | No network gives apps when a channel's viewers are online; a guessed hour would be an invented number (ADR-0004) |
| No generated sound effects | A nice touch, not what holds a video back. The effects track takes imported files. The dossier and composed scenes specs left sounds out |
| One caption style for every format | A matter of taste; each channel has its default |
| The scene plan, the dossier, the ad's flow, how highlights are found | Read line by line; nothing found worth changing |

## What the checks need after the build

The regression checks to read again as each is built, listed on #527: ideas and ranking (S3.12, S3.13, S11.29 to S11.33), script (S3.16, S3.17, S7.58, S7.59, S7.101), music (S7.24 to S7.31), production mode (S7.83 to S7.90), thumbnail (S10.68 to S10.78), post texts (S12.143), highlights (Q711, Q713), run ahead (Q509 to Q511) and the golden video, whose script, opening and music all change.
