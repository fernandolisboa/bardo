# ADR-0059: The regression pass runs on Windows CI and is judged from its evidence

- Status: Accepted (2026-12-16), amended 2026-12-22 (points 2, 9, 10; the cost; when the old issues close)
- Date: 2026-12-12
- Spec: `docs/spec/ai-qa.md`
- Audit: `docs/qa/regression-audit-2026-12.md`
- Replaces: the manual regression pass (#226, sessions #227 to #240) and the plan on #166 to compare a manual run with CI item by item
- Builds on: the Windows end-to-end workflow and `bardo-e2e` (#166), the showcase walk, the recorded fixtures, the HTTP `Transport` trait

## Context

Every slice since October added its Windows and real-key checks to one manual pass: 1,455 checks in fourteen session issues, none ticked. Running it needs days of a person's time, keys for nine providers, accounts on five networks and a graphics card, and its text has aged: the interface redesign retired two layouts, the header tour buttons and most info marks, so 28 checks describe screens or a provider that are gone and 166 need rewriting.

The Windows workflow already installs Bardo on a clean runner, drives its state, photographs every place and renders. What it does not do is act on the window as a user does, answer providers on the installed app, or have anyone look at what it photographed. Most provider fixtures were written from documentation, not recorded from live calls.

A person's own computer is not an option for automated tests.

## Decision

1. **The pass runs on Windows CI runners only.** Journeys drive the installed app from outside, through UI Automation (GPUI's AccessKit tree) with real mouse and keyboard input, on `windows-latest`. Nothing runs on a person's computer.
2. **Checks become data.** One catalog in the repository (`e2e/qa/checks.toml`) holds every check with a unique id, its route and its journey. New checks go there in the slice's own pull request, not in issue comments; until the catalog exists they go to `e2e/qa/slices/`, one file per line of work, with ids made from the issue's number.
3. **Providers are answered from recordings in a QA build.** A `qa-replay` feature, never in a release, replays cassettes through one transport chooser that every outgoing path is first routed through (today about 35 places build their own HTTP transport, and the media banks and the updater use their own); an unmatched request fails the journey and never reaches the network.
4. **Real calls happen in an approved capture run.** Keys live in a GitHub environment that only a manually started run on `main` can use, after a person approves it. The run records each kind of call once, replaces keys and signed links with placeholders, uploads nothing a secret gate finds a key in, and doubles as a contract check against the written fixtures. Checks about how a provider really behaves are judged from this run's evidence.
5. **Reviewers judge evidence, not code.** Two reviewers who see only the check, its pictures and video (and a file the user could open, where the check is about one) and the guide page decide pass, fail or can't tell; the harness's readings and verdict are kept from them and compared afterwards. Reviewers must catch planted defects before their verdicts close checks.
6. **Only failure evidence is kept.** A run's evidence expires after 14 days; failures are kept 90 days, linked from their bug. The verdict table is the lasting record.
7. **Computer use complements the driver; it does not replace it.** A computer-use agent drives the places the accessibility tree cannot reach and explores after the pass; its provider (Claude or OpenAI) is chosen by a pilot on Bardo's own journeys and planted defects in the spike. Running it on every check would cost about US$ 150–300 per pass, give different paths on each run and could not run on every pull request.
8. **Every capture run makes the golden video.** One fixed brief (a 45-second Short) is made end to end with real providers, judged like a live-judgment check and kept, with every video Bardo renders or exports in the pass, for 90 days.
9. **What needs a person is one guided list.** `e2e/qa/manual.toml` holds it, printed on #226: 35 items with steps, what is right and why a person. An item is there because the pass cannot do it (a graphics card, display scaling, consoles, plans, live networks, sleep), or, marked as a **double check**, because a second human look is worth its time where taste or money is at stake. A test fails when a check left to a person is on no item. Measurements on the graphics card are one kit the person starts, not steps to follow.
10. **The pass grows with the app.** Everything open is built before the pass, then the whole app is reviewed for its look and its flow (#726), what that review files is built, and the checks are read again against it; each slice brings its checks, its recordings, its share of the capture run and, if any, its manual item. Highlights' are written before its slices.

## Consequences

- The manual pass shrinks from 1,455 checks (about 1,900 with what came since) to 35 items, and a full pass can run again for each release at no runner or storage cost (public repository).
- Provider spend for testing becomes one capture run of about US$ 37–66 (with the golden video, the golden highlights and every provider added since), instead of a manual pass with keys; a recapture is needed only when a provider changes.
- Journeys depend on the accessibility tree: controls without an id, role or name must get one, which also serves screen reader users. The spike measured it: a third of the controls on eight busy places can be found by name (`docs/spikes/ui-automation.md`).
- A QA build exists beside the showcase build; both are kept out of releases by tests.
- Screens that change after a journey is written break that journey; the journeys are written once, after the full review of the app (#726) and the issues it files are built, and once the pass has run the journeys run on every pull request, so a slice that changes a place fixes its journeys in the same pull request.
- Recordings age with the providers; a recapture is needed when a provider changes its answers.
- The session issues #227 to #240 and #166 close as soon as their checks are data in the repository (2026-12-22); they keep the full text. #226 becomes the manual list and closes when a person has gone through it. At the end two kinds of issue are open: the pass's and #226.
