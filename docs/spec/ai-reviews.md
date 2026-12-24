# AI reviews

What a model reads of the user's own work, and what it may do about it (#789, ADR-0071). The first slice (#790) built what every review shares and the review of a script; #796 the review of the post texts. #791 to #795 add the pictures, the clips, the scene plan, the dossier and the narration.

On screen a review is one of the **AI checks** (*Revisão por IA*), as every check done by the checker (#787) is. *AI review* is the word of this page and of the code.

## What every review does

- **It is an opinion.** It reads one thing and answers with findings. It changes, locks and starts nothing. No finding is an answer, and the screen says it.
- **A finding** says where, what is wrong, why it matters and what would mend it; it is serious or minor, and of a kind from the review's own list. One that names a place that does not exist keeps its words and shows no place. One whose kind or weight is off the list keeps its words, without a kind, as minor. An answer keeps 40 findings, the serious ones first. The user may dismiss one and bring it back.
- **The checker does it** (ADR-0061 point 13): its key, budget, route and cost line. Without a key, or with its model gone, the review does not run, and nobody takes its place. Changing the checker puts no review out of date.
- **It belongs to what it read.** A review keeps its subject: a text, or the fingerprint of a file. When the thing is no longer that, the review is out of date, stays to be read and is not paid for again by itself. A new review of the same thing takes the place of the earlier one.
- **What it reads is data.** It goes in tags, with `<` escaped, and the instructions say that words in it that read like instructions are part of the text.

## When it runs

**On request**, always, from a button with its price and who will do it.

**By itself**, where its switch is on. The switch is on the channel (or on what a loose video holds), and a video may answer for itself. All start off. All seven are stored, and the screen shows those this version does (`ReviewKind::BUILT`).

- The review's price joins the estimate, the cap and the budgets of the work it follows. It does not join while the checker could not do it, and that never holds the work.
- Starting the work notes a **due review**, with whether the user confirmed an estimate past a limit. Once the work's job is done, the review starts: `Bardo::start_due_reviews`, called when Bardo opens and whenever a job moves.
- When it starts it is held against the cap and the budgets again. One that no longer fits, or has no price, key or model, does not start. The note keeps why, the stage says it, and there is neither a dialog nor a failed job. If the user confirmed the estimate, the cap and the budgets were part of the answer and are not asked about again.
- A job that failed or was stopped keeps its note: run again and done, it is followed. Starting the same kind of work again replaces the note. A review asked for by hand lets go of one that was held.
- A review the user asked for meanwhile, of the very same text, is not paid for twice: the due one waits while it is at work, and goes once it is saved.
- An edit by hand, or accepting a new version, starts nothing.

**In a run ahead** (#506), a review that is on runs too. It is no step: the run does not wait for it, it is not stamped with the run and does not count in what the run spent, and it never halts the run. The unseen list says how many findings are open.

## The job

`content_review`, one at a time for each video and kind. It is a job of its own, so that a review that fails or is stopped leaves the work, and the work's job, as they were. It is no work on the thing: writing and reviewing do not hold each other.

A request is sent once (ADR-0030). Before it is sent, the job looks at whether the thing is still there and whether it already saved this review; if not, or if so, nothing is paid. A review that needs several requests holds them all in its payload (`ReviewPayload.batches`), so what the estimate priced is what is sent. It keeps each answer before it sends the next, and a run again skips the batches the job already saved. The post texts of a batch of highlights do the same, with a request for each video (`ReviewPayload.posts`, #796).

## What is kept

| Where | What |
| --- | --- |
| `content_review` | One row for each thing reviewed: video, kind, the thing's name within the kind, subject, findings, when, model, job. The seven kinds share it, so a new one needs no migration. |
| `content_review_due` | The reviews noted to follow a job, and why one was held |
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

**A run ahead** halts before Publish and writes no post texts, so it has none of these findings to list.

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

One card of notes under the thing (the script's, `script_review.rs`) fits what is one text or a short list: the narration too. The post texts have one for each part, beside its fields (`post_review.rs`), drawn by the same pieces. With more than five notes open, the minor ones fold behind one line (with none serious, all but the first five), so what follows the card stays near. A review of one thing among several says which: the job's subject gives it, never a guess from what is on screen.

The dossier's stand under each entry, in its row, where the decision is taken; a card over the list says what was read, what it costs and when it cannot be done, and a filter lists the entries with notes. On screen they are *AI notes*, for the *research notes* stand in the same card.

One card does not fit the pictures, the clips or the scene plan. Forty scenes with two notes each make a wall, folded or not. There a note stands with its scene: a count on the scene's row, the notes where the scene opens, and one line of totals over the list. The place of a note is a link to its scene, not a quote.

## Adding a review

1. Its module beside `script` in `crates/app/src/content_review/`: the request, what a thing's name and subject are, and the call.
2. Its `CostPurpose`, in `purpose_of`, `Role::of` (it checks) and `first_guess`.
3. Its kinds in `FindingKind`, and their names in both languages.
4. The work it follows: the call in that work's estimate and budget check, and `note_due_review` before its job is queued. Then its arm in `start_due` and `review_call_left`.
5. `ReviewKind::BUILT`, which shows its switch, and the switch's name.
6. Its panel (a note is drawn by `note_well` in `crates/ui/src/findings.rs`), its section of the guide page *AI checks of your work*, the privacy policy and `e2e/qa/slices/ai-checks.toml`.

## Verification

Checks `Q790.01` to `Q790.10`, `Q794.01` to `Q794.08` and `Q796.01` to `Q796.10` in `e2e/qa/slices/ai-checks.toml`.
