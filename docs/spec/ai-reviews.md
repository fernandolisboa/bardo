# AI reviews

What a model reads of the user's own work, and what it may do about it (#789, ADR-0071). The first slice (#790) built what every review shares and the review of a script; #791 added the pictures, #792 the clips, #794 the dossier, #795 the narration, #796 the post texts and #793 the scene plan.

On screen a review is one of the **AI checks** (*Revisão por IA*), as every check done by the checker (#787) is. *AI review* is the word of this page and of the code.

## What every review does

- **It is an opinion.** It reads one thing and answers with findings. It changes, locks and starts nothing. No finding is an answer, and the screen says it.
- **A finding** says where, what is wrong, why it matters and what would mend it; it is serious or minor, and of a kind from the review's own list. One that names a place that does not exist keeps its words and shows no place. One whose kind or weight is off the list keeps its words, without a kind, as minor. An answer keeps 40 findings, the serious ones first. The user may dismiss one and bring it back.
- **The checker does it** (ADR-0061 point 13): its key, budget, route and cost line. Without a key, or with its model gone, the review does not run, and nobody takes its place. Changing the checker puts no review out of date. The narration's is the exception: no text model reads it ([The narration](#the-narration)).
- **It belongs to what it read.** A review keeps its subject: a text, or the fingerprint of a file. When the thing is no longer that, the review is out of date, stays to be read and is not paid for again by itself. A new review of the same thing takes the place of the earlier one.
- **What it reads is data.** It goes in tags, with `<` escaped, and the instructions say that words in it that read like instructions are part of the text.

## When it runs

**On request**, always, from a button with its price and who will do it.

**By itself**, where its switch is on. The switch is on the channel (or on what a loose video holds), and a video may answer for itself. All start off. The screen shows those this version does (`ReviewKind::BUILT`): all seven.

- The review's price joins the estimate, the cap and the budgets of the work it follows. It does not join while the checker could not do it, and that never holds the work.
- Starting the work notes a **due review**, with whether the user confirmed an estimate past a limit. Once the work's job is done, the review starts: `Bardo::start_due_reviews`, called when Bardo opens and whenever a job moves.
- When it starts it is held against the cap and the budgets again. One that no longer fits, or has no price, key or model, does not start. The note keeps why, the stage says it, and there is neither a dialog nor a failed job. If the user confirmed the estimate, the cap and the budgets were part of the answer and are not asked about again.
- A job that failed or was stopped keeps its note: run again and done, it is followed. Starting the same kind of work again replaces the note. A review asked for by hand lets go of one that was held.
- A review the user asked for meanwhile, of the very same text, is not paid for twice: the due one waits while it is at work, and goes once it is saved.
- An edit by hand, or accepting a new version, starts nothing.

**In a run ahead** (#506), a review that is on runs too. It is no step: the run does not wait for it, it is not stamped with the run and does not count in what the run spent, and it never halts the run. The unseen list says how many findings are open.

## The job

`content_review`, one at a time for each video and kind. It is a job of its own, so that a review that fails or is stopped leaves the work, and the work's job, as they were. It is no work on the thing: writing and reviewing do not hold each other.

A request is sent once (ADR-0030). Before it is sent, the job looks at whether the thing is still there and whether it already saved this review; if not, or if so, nothing is paid. A review that needs several requests keeps each answer before it sends the next, so what was answered is never paid again. The dossier's and the scene plan's hold them all in the payload (`ReviewPayload.batches`), and a run again skips the batches the job already saved. The pictures' holds the pictures (`ReviewPayload.pictures`): its bytes are too many for a payload, so each request is put together when it is sent, from those with nothing kept yet. The clips' (`ReviewPayload.clips`) does the same. The narration's keeps each part it hears in the heard file instead. The post texts of a batch of highlights hold what each video was asked with, a request for each (`ReviewPayload.posts`, #796).

## What is kept

| Where | What |
| --- | --- |
| `content_review` | One row for each thing reviewed: video, kind, the thing's name within the kind, subject, findings, when, model, job. The kinds share it, so a new one needs no migration. |
| `content_review_due` | The reviews noted to follow a job, and why one was held |
| `<audio>.heard.json`, beside a narration's audio | The words heard in it, part by part, with where each part ends and the model that heard it |
| `channel.reviews`, `video_settings.reviews` | The switches, by their codes |
| `video_project.own_reviews` | A video's own answers |

A video's package and a backup carry its reviews and its answers. The due ones stay out of a package, since jobs do. The settings file carries a channel's switches, those of reviews this copy does not know dropped. A version in another language starts with no review and no answer of its own.

## The script

It reads the script as numbered sentences, with the video's title, angle, target length, language and country, and whether it is an ad. The kinds: opening, order, repetition, drags, hard to say, broken promise, ending, machine-made. The instructions are fixed: this is not a template.

**It does not judge facts.** The dossier check and the claims check do. The panel says so, and says when neither can: no ad, and no confirmed entry in the dossier.

**A version in another language** is read beside the script it was adapted from. Three kinds come first: meaning changed, idiom, left as it was.

**Two scripts.** The current one and a new one waiting each have a review. A review follows the text it read: accepting the new script brings its review along, and the old one, of a text that is gone, goes. Putting the new script aside drops its review.

**Write again with these notes** is an ordinary writing of the script (or adaptation of the version) whose prompt ends with the script as it was and the open findings, both as data. The rules of the writing come first and win, so an ad still states only its claims and the checks that follow a writing still follow. The new script waits for the user. It needs a review of the script as it reads now, with at least one finding open.

**Cost.** Guessed at 3,500 tokens in and 3,000 out for ten minutes of narration, until past reviews say better. By the providers' pages of 2026-12-24:

| Model | One script |
| --- | ---: |
| Gemini Helium | US$ 0.03 |
| GPT-6.2 Sol | US$ 0.04 |
| Gemini 4 Neon | US$ 0.06 |
| Claude Opus 5.6 | US$ 0.07 |
| GPT-6.3 Astra | US$ 0.15 |

## The scene plan

It reads the image prompts of a plan before they are drawn, each beside what is said while its picture is on screen and for how long, with its place, who and what comes back in it, its camera and whether it continues the shot before. With them go the video's title and angle, the line of its style, the descriptions of the cast and of the places, and up to 80 names the dossier confirmed. The kinds: not the scene, looks alike, two ways, hard to draw, long still. The notes are in the language of the interface.

**Which scenes.** Those a model draws, an ad's product in use among them (nothing is said of how its prompt describes the product, ADR-0042). Composed scenes, found media, product photos and the end card have no prompt to judge: they go along only beside their neighbours.

**The thing is the scene in its plan**: the plan's id and the scene's place, for scenes are never split nor put in another order. Its subject is a line of all that was read of it: the narration, the prompt, the camera, the place and the cast with their descriptions. So

- an edited scene loses its notes, and no other scene loses its own;
- a description of the cast or of a place, changed, clears the notes of the scenes that show it;
- a scene whose time alone moved keeps its notes;
- a new plan has another id and starts with none.

There is no *out of date* here, as with the dossier: a note on words that are gone helps nobody. A finding that compares two scenes is kept once, on the scene that was read, with the other scene's line in the subject: it lapses when either changes, and links to the other.

**Batches.** A plan is made in one answer, so the review does not follow parts of it: up to 40 scenes go in a request, each kept before the next is sent. The scene before and the one after a batch go beside it, unless a later request reads them, so two scenes in a row are compared once. Beyond that, a request knows the rest of the plan only by the cast and the places: a thing described two ways in scenes far apart, that is neither, is not seen. An answer that cannot be read, or is refused, fails the job after the other requests went.

Asked for, it reads the scenes not read as they are now and, once all were, all of them again.

**Before the drawing.** *Edit prompt* on a note opens the scene's prompt field, in view and with the cursor in it; nothing is rewritten. The scenes to draw whose prompt has a serious finding open are named under the estimate of the drawing, as before animating, and nothing is held back. The estimate of *Generate images* is what it was: the check's price is its own, or the plan's when it follows it. Once every scene is drawn a plan never read is no longer offered, since the notes would come after what they save.

**One picture for long.** The pacing check (#475) finds long stretches of the cut by a local rule. Where it lists a stretch over a scene, the review's *long still* on that scene is not shown and does not count; it comes back if the stretch goes. Where it lists none, as before the pictures are drawn, the review's stands alone.

**By itself** it follows the planning of the scenes. Its price joins the estimate of *Plan scenes*, the budget and the cap, and a run ahead's. In a run ahead the pictures are drawn without waiting for it, and its open notes are listed under Scenes while the plan is unseen.

**Cost.** Forty scenes, guessed at 8,500 tokens in and 3,000 out until past reviews say better. By the providers' pages of 2026-12-24:

| Model | Forty scenes |
| --- | ---: |
| Gemini Helium | US$ 0.04 |
| GPT-6.2 Sol | US$ 0.05 |
| Gemini 4 Neon | US$ 0.07 |
| Claude Opus 5.6 | US$ 0.09 |
| GPT-6.3 Astra | US$ 0.19 |

## The pictures

It reads every drawn picture of a plan, the one in use and one waiting for the user alike. Composed scenes, found media and imports are not read. Six pictures go in a request, encoded again as JPEG with 1,024 pixels at most on the longer side, each after its number. With them go the video's title and angle and, for each picture, the narration, the prompt it was drawn from, the place, and the name and description of who and what appears. The kinds: not the scene, wrong count, deformed, broken text, watermark, unlike the portrait, out of place. The notes are in the language of the interface, not of the video: they are for the user.

**The thing is the picture.** The review's name is the picture's generation id, so there is one row for each picture and no subject to go out of date: another picture in its place has another id and starts with none. Accepting or rejecting a picture drops the review of the one that went. The review of a picture keeps the answer's findings on it; one that names no picture of the request is dropped, unless the request had a single picture.

**Paid once.** Asked for, it reads the pictures no review was kept of and, once all were read, all of them again. After a drawing it reads those that job drew. Each request's findings are saved before the next is sent, and before each request the job looks at the plan and at what was saved, so a run stopped halfway, or a picture replaced meanwhile, costs nothing twice. An answer that cannot be read, or is refused, fails the job after the other requests went; so does a picture whose file is gone. A project folder that is away waits for it.

**Portraits** go beside the pictures drawn with them, once for each request, and only when the portrait is still the member's: a portrait drawn again since is another likeness, and the picture already says so. **A picture edited in the scene's chat** and waiting for the user is held against the prompt with the edit in it. **An ad's product in use** is drawn from a photo, and its likeness is the user's to check (ADR-0042): the request says to say nothing of it, and the product's photo is not sent.

**By itself**, it follows every job that draws scenes: drawing what is missing, drawing again, and an edit in the chat. A drawing that failed on some scenes is not done, so its check waits until it is run again; the button reads what there is meanwhile. Pictures of two jobs are two due reviews, one after the other.

**Main or quick.** `user_profile.picture_review_model`, the main model until changed, in Settings › Who does the work under *AI checks*.

**The Google AI plan** takes no pictures. The rule of any request with pictures applies before the first is sent: the job moves to the Gemini key where the user let it, or stops (ADR-0062).

**Before animating**, the scenes to animate whose picture in use has a serious finding open are named beside the estimate of the clips and by the scene's own *Animate*. Nothing is blocked.

**Cost.** The size of a picture gives its tokens, by the providers' pages of 2026-12-24, for a width and a height in pixels:

| Provider | Tokens of a picture | 1,024 × 576 |
| --- | --- | ---: |
| Claude | ⌈w/28⌉ × ⌈h/28⌉ | 777 |
| OpenAI | 1.2 × ⌈w/32⌉ × ⌈h/32⌉ | 692 |
| Gemini | 258 for each tile, whose side is the shorter one over 1.5, from 256 to 768; one tile up to 384 × 384 | 1,548 |

Forty pictures, guessed at 52,000 tokens in and 10,000 out: Gemini Helium US$ 0.15, GPT-6.2 Sol 0.20, Gemini 4 Neon 0.31, Claude Opus 5.6 0.41, GPT-6.3 Astra 0.82.

## The clips

It reads frames of every clip a video model made for the plan, the one in use and one waiting for the user alike, and of every bridge (#192) that is made and waits on the timeline. A bridge whose cut changed since can only be discarded, so it is not read nor counted. A clip edit, a follow-on and a clip with one shot made again are clips. Composed scenes, found media, imports and performed takes are not read.

**Five frames a clip**, spread over what plays of it, from its first to a tenth of a second before its end. The media sidecar takes them, as for the scene's chat, as a request is about to be sent, into a folder of the job's own that goes with it: none is kept, and the clip never leaves the computer. A clip that gives fewer than two is not sent. A stretched clip (#260) is read as it plays: the moments are told in the video's time and taken at the file's. Up to four clips go in a request, 28 pictures at most, each of 1,024 pixels at most on the longer side.

**Beside them** go what the clip was made from and what it was asked for: the scene's picture, while the scene still has that one; for a follow-on the frame it started from, and the scene's picture where it was to end on it; for a bridge its first and last frames. With them go the video's title and angle and the motion as it was sent. An edit has the scene's motion and the change asked for, a shot made again its shot's. The kinds: changes on the way, comes and goes, wrong motion, leaves the picture, broken text. An ad's product is the user's to check, as in the pictures.

**It reads frames, not the video.** A fault between two frames, a jerk or a wrong speed is not seen. The request forbids judging them, and the line over the scenes says it.

**The thing is the clip**: the review's name is its generation id, or the bridge's. Taking or dropping a clip, or laying or discarding a bridge, drops the review of the one that went.

**A draft and its final are the same clip** (#604). The draft is read once; its final shows the draft's review, says so, and is not read again by itself. Asked for with everything read, the check reads the final too. A draft that became its final before the job reached it is read as the final.

**Paid once**, as the pictures: each request's findings are saved before the next is sent, and before each request the job looks at the plan, the bridges and what was saved.

**By itself**, it follows every job that makes a clip: animating, an edit or a new clip from the chat, a shot made again, a bridge. A final starts none. Its price is in the estimate of *Animate scenes without a clip*, in the chat's options and in every budget and cap check. The price of one scene and of a bridge stays the clip's, and a line under it says what the check adds.

**The model** is the pictures' choice, main or quick: one field for both, *Who checks pictures and clips*. The Google AI plan refuses frames as it does pictures.

**Where the notes stand.** With their scene on Clips, by the pictures' rules, under the scene's picture: with a new clip waiting, its decision (*Play*, *Use new clip*, *Discard*) leads and its notes follow, then those of the clip in use, with a *Play* of its own. *Change this clip* opens the scene's chat on its clip side with the finding, unsent. A bridge has no scene: its notes stand under it in the editor's inspector, folded by the same rule, its band over the cut shows how many they are, and the line over the scenes counts them, in the scenes' tone.

**Cost.** Forty clips, with one picture beside each, guessed at 205,000 tokens in for Claude, 185,000 for OpenAI and 390,000 for Gemini by the table of *The pictures*, and 12,000 out: GPT-6.2 Sol US$ 0.49, Gemini Helium 0.68, Claude Opus 5.6 1.06, Gemini 4 Neon 1.35, GPT-6.3 Astra 1.96.

## The dossier

It reads the entries a research wrote, beside the notes of the passes they came from, and says of each: the notes hold it; they say less, or something else; no note holds it; a number, a date, a place or a name differs; two entries contradict each other; a myth is marked as fact. The instructions are fixed.

**It reads the notes, not the pages.** A note that misread its page passes, and the card says so.

**Which entries.** Those that wait for the user, and those a run ahead confirmed that nobody has seen. Never one the user typed or edited, nor fiction: neither has a note. The entries a research wrote that the user already keeps go along to be compared with, and are not judged. So a contradiction with an entry the user typed is not looked for.

**The notes** are in the research's job, and an entry's are those of the passes that read its sources. Where the job is not on this computer (a package, a version in another language, a job no longer kept) the entries are counted, the reason is said, and with none left to read there is no button.

**Batches.** Up to 40 entries, those that need the same passes together, with only the notes of those passes. Each batch is compared with the ones before it, so a pair of entries is seen once. Asking again reads what was not read yet; with nothing left, everything.

**One row for each entry**, named by its id, with no finding where the notes hold it. The subject is the entry's own line, so an entry that is edited loses what was said of it. There is no *out of date* here: a finding about words that are gone helps nobody. A contradiction is kept once, with the other entry and its line in the subject, and shown on both; it lapses when either changes, is rejected or is deleted.

**What it changes.** Nothing. *Confirm all waiting* passes over an entry with a serious open finding, as it does over one with a number, and says how many. *Confirm* on the row works as before.

**By itself** it follows a research, not a story bible, and reads only what that run wrote. In a run ahead the entries are confirmed without waiting for it, and its open notes are counted on the unseen list.

**Cost.** Guessed at 30,000 tokens in and 4,000 out until past reviews say better. By the providers' pages of 2026-12-24:

| Model | One research |
| --- | ---: |
| Gemini Helium | US$ 0.07 |
| GPT-6.2 Sol | US$ 0.10 |
| Gemini 4 Neon | US$ 0.15 |
| Claude Opus 5.6 | US$ 0.20 |
| GPT-6.3 Astra | US$ 0.40 |

## The narration

What is heard in the narration is compared with the text it read, word by word, on the computer. **No text model reads it**, so the checker has no part: the *transcription provider* of Settings hears it, with its key, budget and cost line, and the card names it. No other takes over: without its key the review does not run.

**What is heard is kept** in the heard file beside the audio. It goes when the audio goes, and travels with the video's folder.

- A narration by a Google voice was heard as it was made, to time its words (#575): those words are kept with it, and its review **sends nothing**.
- Any other (an ElevenLabs voice, an import, a capture), and a Google one made before #795, is heard once. The timing of an import and an ElevenLabs reading start from the script, so neither says what was really spoken. It goes in parts, each kept before the next is sent, with the model that heard it. A review that stopped goes on from the first part missing. A part whose answer was lost is not sent again by itself (ADR-0030). When the provider was changed half way, the card names both.
- The estimate is the length still to be heard at the transcriber's rate.

**The findings**, each with its time and what was heard there:

| Kind | When | Weight |
| --- | --- | --- |
| Skipped | Words of the script not heard | Serious; minor for one word that is neither a figure nor a "not" |
| Sentence cut | A sentence whose end is not heard | Serious |
| Repeated | Words heard twice, once in the script | Serious from three words |
| Said otherwise | Other words heard in the place of the script's | Serious; minor for a name, a form of the same word or a small word |
| Added | Words heard that the script does not have | Serious from three words, or with a figure or a "not" |
| Silence | Two seconds or more inside a sentence | Minor; serious from four |

**What reads the same aloud is no finding.** Both sides are turned into what is said before they are compared (`spoken_form.rs`): numbers, years, ordinals, money, percentages, abbreviations and hyphenated words, by a table for each language. In a language with no table, only case, accents and punctuation are set aside. A name is minor however it was written, since a transcriber spells by ear.

**What it belongs to.** The narration: when it was made, its length and its text. Another narration puts the review out of date, and its times are then not offered to be played. A script changed since does not: the narration is still compared with the text it read, and the card says so.

**To mend it**, the narration stage's own ways: make it again or import another. Bardo reads no single part again.

**By itself**, it follows a narration generated, imported or taken from a capture. Its price joins that work's estimate; for a Google voice there is none to join, and neither the key nor the budget is asked about.

**Cost.** By the providers' pages of 2026-12-24, ten minutes of narration, with the providers' rates by the hour: ElevenLabs Scribe v3 US$ 0.20, about US$ 0.03; Gemini Transcribe about US$ 0.19, about US$ 0.03.

## The post texts

It reads, in one request, each network's title, description and tags, the thumbnail's text with its picture, and the chapters, beside what is said in the video as numbered sentences. The kinds: broken promise, same thing, wasted line, off topic, wrong chapter, network tone, language slip, hard to read.

**What it leaves to others.** Length and count (local rules), an ad's claims (the claims check, #282), policy and law. The credits, the footer and the disclosure are Bardo's and are not sent. The texts of an ad manager's campaign are not read.

**What is said** is the narration's text, else the script's. For a highlight it is its own words, as captioned, with the narrated parts written for it.

**Only what exists is read.** A network with no text is not mentioned. The thumbnail and the chapters are read for a long video with a YouTube account; the chapters while *Add chapters to the description* is ticked, are not empty and are not older than the narration.

**One answer, a review for each part.** A part (`PostPart`) is a network, the thumbnail, the chapters, or all the texts together; the last is always kept, so that an answer with no finding still counts as a review. They are saved together. Each part's subject is its own texts and a fingerprint of what is said:

| Edited | Out of date |
| --- | --- |
| One network's texts | That network's notes, and those on all the texts |
| YouTube's title | The same, and the thumbnail's, which is read against that title |
| The thumbnail | The thumbnail's, and those on all the texts |
| The chapters | The chapters', and those on all the texts |
| What is said | All |

A new review reads all the texts again: one request costs little, and the notes that compare texts need the others.

**Where.** *Post texts check* under each network's fields, with the button; the thumbnail's notes in its card and the chapters' under them. *Edit* puts the cursor in the field. There is no *Write again with these notes*: these texts are short, and *Write again* replaces every network's. Notes on all the texts together stand under a heading of their own, with their own chip, since an edit to any one network puts them out of date. The export notice names each part with its open notes, each once; the upload review counts all that goes to its network. Neither waits, and there is nothing to tick.

**By itself** it follows the writing of the metadata alone. Writing the thumbnail or the chapters does not start it, or the same texts would be paid for three times.

**A run ahead** through Publish (#509) counts it in its estimate with the writing it follows, does not wait for it, and lists how many notes are open under Publish while a post text is unseen.

**A batch of highlights** (#712) is one job with one estimate and one request a video, each priced and paid by that video's checker. Videos reviewed as they read now are left out. Each answer is kept before the next request, and a run again pays for the rest, less any checked on its own meanwhile. The whole is held against the budgets, and each video against its own cap. A video's own review and the batch do not run at once: the same texts would be paid for twice.

**No picture on the Google AI plan.** It takes none. When it checks, and the request would not move to a saved Gemini key, the thumbnail's text goes alone, the model is told not to judge how it reads small, and the screen says so. The review does not stop for it.

**Cost.** Guessed at 2,000 tokens in and 1,100 out, and up to 1,600 more in for the picture, until past reviews say better. By the providers' pages of 2026-12-24:

| Model | One video | With a thumbnail, at most |
| --- | ---: | ---: |
| Gemini Helium | US$ 0.01 | US$ 0.01 |
| GPT-6.2 Sol | US$ 0.02 | US$ 0.02 |
| Gemini 4 Neon | US$ 0.02 | US$ 0.03 |
| Claude Opus 5.6 | US$ 0.03 | US$ 0.04 |
| GPT-6.3 Astra | US$ 0.06 | US$ 0.07 |

A 1280 × 720 picture is 1,196 tokens to Claude, about 1,100 to OpenAI's models and 1,548 at most to Gemini.

## Where the notes stand

One card of notes under the thing (the script's, `script_review.rs`) fits what is one text or a short list: the narration's too (`narration_check.rs`). The post texts have one for each part, beside its fields (`post_review.rs`), drawn by the same pieces. With more than five notes open, the minor ones fold behind one line (with none serious, all but the first five), so what follows the card stays near. A review of one thing among several says which: the job's subject gives it, never a guess from what is on screen.

The dossier's stand under each entry, in its row, where the decision is taken; a card over the list, opened by the *AI* button of the stage's bar (#969), says what was read, what it costs and when it cannot be done, and a filter lists the entries with notes. On screen they are *AI notes*, for the *research notes* stand in the same card.

One card does not fit the pictures, the clips or the scene plan. Forty scenes with two notes each make a wall, folded or not. There a note stands with its scene: a count on the scene's row, the notes where the scene opens, and one line of totals over the list. The place of a note is a link to its scene, not a quote. The three are so (`made_review.rs`), with the note itself shared (`note_well` in `findings.rs`). The count says which are serious, in words and in its tone. *To look at* is the state of a scene with nothing else left to do; a picture that waits for the user keeps *Review*, with the count under it. The row speaks of the picture it shows, the one waiting when there is one; the inspector has the notes of both, each under its name. The notes on a prompt stand right over it, and the row counts them with the picture's.

A stage with a second check (the scene plan's on Scenes) gets no second card: one card over the list, with a line for each check: its name, its totals, its button and its price. Two cards would leave the list no room in a small window.

## Adding a review

1. Its module beside `script` in `crates/app/src/content_review/`: the request, what a thing's name and subject are, and the call.
2. Its `CostPurpose`, in `purpose_of`, `Role::of` (it checks) and `first_guess`.
3. Its kinds in `FindingKind`, and their names in both languages.
4. The work it follows: the call in that work's estimate and budget check, and `note_due_review` before its job is queued. Then its arm in `start_due` and `review_call_left`.
5. `ReviewKind::BUILT`, which shows its switch, and the switch's name.
6. Its panel (a note is drawn by `note_well` in `crates/ui/src/findings.rs`), its section of the guide page *AI checks of your work*, the privacy policy and `e2e/qa/slices/ai-checks.toml`.

## Verification

Checks `Q790.01` to `Q790.10`, `Q791.01` to `Q791.10`, `Q792.01` to `Q792.10`, `Q793.01` to `Q793.10`, `Q794.01` to `Q794.08`, `Q795.01` to `Q795.08` and `Q796.01` to `Q796.10` in `e2e/qa/slices/ai-checks.toml`.
