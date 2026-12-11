# ADR-0058: A video runs ahead only as far as the user marks, on accepted risks

- Status: Accepted
- Date: 2026-12-11
- Issue: #485 (tracking issue #468)
- Spec: `docs/spec/run-ahead.md`
- Study: `docs/studies/2026-12-video-styles-and-optional-ai.md`, section *Run ahead*
- Amends: the principle "AI-assisted, never automatic" of `README.md`, `docs/spec/mvp.md` and `docs/spec/dossier.md`; the MVP spec's principle that irreversible actions show a review screen; ADR-0055 point 8 (who confirms an entry); ADR-0056 point 1 (who approves a candidate, for one narrow option, point 9)
- Builds on: the next step of the Overview, production modes and the whole-video estimate (#248), the spend cap (#268), budgets, paid calls sent once (ADR-0030), a stopped job gives up its request (ADR-0034), text jobs at work on the same thing (ADR-0036), no scene without its portraits (ADR-0035), the claims check (ADR-0039), the product check (ADR-0042), the ad review (ADR-0045), the render and upload reviews, scheduling and the background agent (ADR-0006, #87)

## Context

Bardo was built "AI-assisted, never automatic": every model's output waits for review, every paid step is started by hand, and every irreversible one (render, upload) has a review screen the user confirms. That keeps spending and posts under control, and it makes a channel that posts every day a day of clicks, most of them on results the user would have accepted anyway.

The study of December 2026 weighed an automatic mode and first declined it, then took it on review, as an option: the user marks how far Bardo goes alone, Publish included, after a plain warning and a ticked acceptance of the risks, with no lock of Bardo's own on top. What stays is information and the user's own limits, not supervision. That changes a principle stated in the README, two specs and several decision records, so it needs its own decision.

Three things make it safe enough to build without a second path through the app. The Overview already works out each video's **next step** from its stages, in one function. Every stage already starts its paid work through calls that estimate, check the cap and the budgets, and follow ADR-0030. And every review screen already computes what would block it (quality gates, upload blocks, the ad review, attribution).

## Decision

1. **An option per video, started only by the user.** A run ahead starts from the video's run form, on the user's *Start*, with the risks accepted. Nothing starts one by itself: no setting, schedule, template, channel default or other run. A video has at most one going.
2. **The user marks the last stage, Publish included.** A run goes through the marked stage and stops after it. With Publish, it writes the post texts and exports; it uploads or schedules only to the accounts the user ticked for **posting**, with the settings the form holds in place of the upload review's, and only with a second tick.
3. **The risks are accepted in writing.** The form says plainly what may happen (money spent on steps nobody looked at, up to the cap or, with none, up to the budgets; a lost answer may still be charged; models' output used as it comes; with posting, a video nobody watched going out on the user's accounts under the networks' rules). The ticks are kept with the run, with their times and the warning's version.
4. **A run takes the video's next step through the stage's own calls.** It decides, for each next step, to take it, accept it, wait, halt or end (the spec's table), and starts work only through the calls the stages use, with their estimates, checks and job rules. It has no provider path, estimate or check of its own.
5. **It halts where the user would be stopped.** The spend cap, a monthly budget and an unpriced model halt it before the step, where they would ask the user; it never answers those questions. A check that blocks halts it: a render review that blocks every target, an upload or export refused (attribution, specs, drafts cap, connection, the ad review), and, unless the user unticks it, open flags of the dossier check or the claims check on the finished script. A failed job halts it, a lost answer included, and so does a next step that repeats the last one for the same things. Steps that replace work (write, narrate or plan again) and steps that ADR-0039 to ADR-0046 give to the user (confirm a brief, keep or drop changed claims, the product check, the ad review, the commercial disclosure) halt it as the user's to do. A halted run continues on the user's *Continue*, with the same accepted risks.
6. **What a run made or accepted is marked *not reviewed*.** The mark sits on the thing (entries, the script, the narration, the plan, portraits, pictures, clips, the cut, renders, post texts, posts) and in the video's unreviewed list, with what the run went past (open flags, gate warnings, the reuse notice, licence conditions). It clears when the user marks it reviewed, edits it or replaces it, and travels with the thing. A run accepts only what its own jobs made: anything that waited for review before it reached that step halts it.
7. **A run adds and never takes away.** It writes no setting, template, persona, product, World or library item; it never discards, replaces or deletes what the video has, never replaces a publication, never turns the synthetic-content disclosure off, never retries a job and never sends a call again (ADR-0030 unchanged).
8. **It runs in the app only.** A run advances in the runner of Bardo's window; closed, Bardo resumes its jobs on opening as always, and the run with them. The background agent keeps running due posts and nothing else; a restored backup brings a going run back halted.
9. **The principle now reads "AI-assisted; automatic only where the user asked for it".** Within a run, the user's accepted risks stand for the reviews of the steps it takes: a run's confirmation of a dossier entry counts as the user's for ADR-0055 point 8, marked not reviewed; a run's acceptance of a render or an upload stands for the review screen the MVP spec's principle asks for, within its last stage and posting choice. With the user's *Use found media* (a later slice), a run may approve a candidate under ADR-0056 point 1, only one the media review read and warned of nothing, under a licence Bardo offers, at a fit of 70 or more, at most 30 per run, each marked not reviewed; every other rule of ADR-0056 (attribution, what may reach a model, the reuse notice) is unchanged. Everywhere no run is going, every rule stands as written. The scene chat (ADR-0049), learned styles (ADR-0052) and Ask Bardo (ADR-0054) keep "never automatic": a run never uses them.

## Consequences

- A video can go from an approved theme to a post with no click between, and the user's attention moves to the unreviewed list afterwards. Bardo trades the guarantee that every paid result was seen before the next one was paid for, for speed the user chose.
- Money spent in a run is bounded by the cap and the budgets as tightly as by hand, since the same checks run before each step; a video with no cap is bounded only by the budgets, which the warning says. Lost answers and clips billed on acceptance behave as they always did.
- Bad output costs more in a run: a wrong script is narrated, drawn and animated before anyone reads it. The flagged-script halt (on by default) catches what the checks see; nothing catches what they do not, which is why the mark and the list exist. A model that judges pictures before a clip is paid for stays deferred, as the study says.
- A post made by a run is the user's post. The networks' rules apply as to any, and the warning says so; Bardo keeps the tick and its time, and the list keeps the post until the user marks it.
- The next step function becomes the contract between the Overview and the run: a new step kind needs a row in the run's decision table, or it halts as the user's. The domain tests list every kind, so a new one cannot be missed.
- Not-reviewed marks can pile up on a channel that runs ahead every day. They never block anything; the list's *Mark all reviewed* asks once.
- A run that halts while the user is away waits until the user comes back; nothing tells the user outside Bardo. Notifications are not in this decision.

## Alternatives considered

- **Locks of Bardo's own** (never post, always stop before clips, a maximum cap): dropped. How far a run goes is the user's choice; Bardo's job is to say what may happen and keep the user's own limits.
- **Run ahead as a channel setting** that starts on every new video: dropped. Each run is accepted on its own video; starting several at once is left for later.
- **The background agent carrying runs while Bardo is closed**: left for later. The agent runs uploads only, and a run needs the media sidecar and every adapter; the window resumes runs on opening.
- **A second, simplified pipeline** for automatic videos: dropped. It would drift from the stages' estimates and checks; the run takes the same steps through the same calls.
- **Retrying a failed step once inside a run**: dropped. It breaks ADR-0030 for lost answers and doubles the cost of a provider's bad hour; the user decides.
