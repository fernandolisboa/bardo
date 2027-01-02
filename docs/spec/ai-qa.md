# AI QA spec: the regression pass on Windows CI, judged from its evidence

- Status: Accepted on 2026-12-16. Defaults chosen on 2026-12-12, revised on 2026-12-16 (computer use beside the driver, the golden video, Bardo's own videos kept); each ticket may revisit its own details before it starts. Reviewed on 2026-12-22 against what `main` had by then: the gaps it found, Highlights and the manual regression are in. The same day a full review of the app (#726) was put before the journeys and the pass; it and its issues (#851) are done, and the checks were read again on 2026-12-31 (*Read again after the full review*, below).
- Date: 2026-12-12
- Replaces: the manual regression pass #226 (sessions #227 to #240) and the classification on #166, once its own pass has run
- Builds on: the Windows end-to-end workflow (`.github/workflows/windows-e2e.yml`, `e2e/README.md`), the `bardo-e2e` harness, the showcase walk and `check-shots`, the recorded fixtures of `crates/ai`, `crates/publish` and `crates/banks`, the HTTP `Transport` seam (`bardo_ai::http`), GPUI's AccessKit tree
- Audit: `docs/qa/regression-audit-2026-12.md` (per check: `docs/qa/regression-audit-2026-12.csv`, and `docs/qa/regression-audit-2026-12-22.csv` for the checks filed after it)
- Data: `e2e/qa/checks.toml` (the check catalog), `e2e/qa/manual.toml` (what a person does)
- Decision record: ADR-0059 (`docs/adr/0059-the-regression-pass-runs-on-windows-ci-and-is-judged-from-its-evidence.md`)

## Goal

The regression pass #226 has grown to 1,455 checks in fourteen session issues. None has been ticked. A person running it would need days, real keys for nine providers, accounts on five networks and a graphics card, and every slice since October has added to it. The checks have also aged: the interface redesign (#393) retired the two layouts, the header tour buttons and most info marks, so part of the list describes screens that are gone.

This plan turns the pass into work agents do on Windows CI runners. A scripted run drives the installed app the way a user does, answers every provider from recorded responses, and keeps evidence of what the screen showed for each check. Reviewers that never see the code or the test's own verdict judge that evidence and say pass, fail or can't tell. What only a person or real hardware can do shrinks to a short list.

## Constraints

- **Windows CI only.** Every automated run is on a GitHub Actions Windows runner (`windows-latest`). Nothing runs on a person's own computer.
- **The pass waits for the feature work and for the full review of the app (#726).** The pass itself runs once the open feature issues, and those the review files, are done, so it tests the app as it will ship; tooling may be built before that.
- **Evidence over code.** Reviewers judge what the user sees (screenshots, short videos, the state Bardo shows), not source, unit tests or end-to-end assertions.
- **Keep only what matters.** Evidence of a passing check lives only until its review is done; evidence of a failure is kept with its bug.
- **Modest spend.** Providers are answered from recordings. Real calls happen once per missing or doubtful recording, in a run a person approves, with a published estimate.
- **Self-contained.** Everything the pass needs is in the repository and its workflows; real keys live only in a protected GitHub environment.

## What exists today

- `windows-e2e.yml` builds the installer and runs five jobs on every pull request: **Installer (fresh)**, **Installer (upgrade)**, **App** (drives `app` state through `bardo-e2e`), **Look** (the showcase build walks every place in every style, theme, language and size, and `check-shots` flags blank, cut, off-theme and look-alike shots) and **Media** (proxies, renders, cancel and resume, export, imports with the bundled ffmpeg). `e2e/README.md` maps about 50 steps of the old script to them.
- Provider and network adapters are tested against recorded responses: about 480 `.http` files in `crates/ai` and `crates/publish`, and JSON answers in `crates/banks`. Most were **written from the documented shapes**, not recorded from live calls (each fixture folder's README says which). They prove the adapters parse what the docs promise, not what the services send.
- GPUI (`gpui-pre`) exposes an accessibility tree through AccessKit, which Windows presents as UI Automation. Elements with an id and a role are in it; the kit gives its controls accessible names (`kit::stock_button` and the families). A test in `crates/ui` keeps every control of every place there, with a name (#529); before it, a third of those on eight busy places could be found (`docs/spikes/ui-automation.md`).
- The repository is public: GitHub-hosted runners and artifact storage cost nothing, and artifacts can be kept from 1 to 90 days.

## The audit

`docs/qa/regression-audit-2026-12.md` reads every checkbox of #227 to #240:

| | Checks |
| --- | ---: |
| Valid | 1,261 |
| To rewrite (names a retired screen or control, pinned to 0.1.x or 0.2.0, no id, or an id two checks share) | 166 |
| Obsolete (the screen is gone and a newer check covers the rest) | 28 |
| **All** | **1,455** |

By route (obsolete left out):

| Route | Checks | How the pass gets its evidence |
| --- | ---: | --- |
| journey | 862 | A journey on recorded answers |
| capture | 236 | A provider's real answer recorded once, then a journey on it |
| live-judgment | 58 | A **Decides** step about how a provider really behaves: judged from the capture run's own evidence |
| real-account | 151 | The app's side as a journey on recorded network answers; the network's side in the live list |
| console | 28 | A provider's or network's own console, dashboard or billing page: a person |
| person-hardware | 86 | A graphics card, Windows display scaling, monitors, sound, sleep, the taskbar: a person |
| ci | 6 | Already checked in full by the Windows workflow |

### What came after the audit

Ten days later (2026-12-22) the plan was read against `main` again:

- **368 more checks** had been filed on #233 and #239 by the slices merged since. They are in `docs/qa/regression-audit-2026-12-22.csv` with their full text, class and route: 353 valid, 6 to rewrite, 9 obsolete; of the 359 living ones 255 are journeys, 33 capture, 14 live judgment, 47 real account, 6 console, 3 hardware, 1 already in CI. With the audit's 1,427 living checks, the 38 of the providers added after it and the 857 of the slices (all built, on 2026-12-31), the pass holds about 2,680.
- **Two routes of the audit were wrong.** It sent the Higgsfield plan to the capture run, where nobody can sign in to a plan, and BytePlus too, which the capture run leaves out. Both are corrected in the catalog; `docs/qa/regression-audit-2026-12.md` lists every route corrected since, with the reason.
- **What no check covered**, and now one does:

| Gap | Where it is now |
| --- | --- |
| The three interface styles and the interface size: journeys named only themes and languages | `across-the-app`, G01 |
| Each provider and network refusing in its own words, and answers in an unknown shape | G02 |
| Every kind of job closed, killed or cut off, not only a clip and a script | G03 |
| An update over a profile really used on each release since 0.6.0 | G04 |
| The first day: no key, no project, no connection | G05 |
| A year of data, a very long video, a full disk | G06 |
| Every address and body Bardo sends, compared with its privacy policy | G07 |
| The rate table read again on the providers' pages, and estimate against cost | G08 |
| The Portuguese read as a whole, and each guide page against its screen | G09 |
| Sound measured in the files, which had been left to a person | G10 |
| A whole path without the mouse, and names for screen readers | G11 |
| Clock changes, time zones, a Windows user and folders with accents | G12 |
| Seventeen faults of the two visual reviews and seven fixes merged with tests only | `since-the-audit`, N01 to N03 |
| Highlights (#704) | `highlights`, and *Highlights* below |
| What the capture run pays for the calls added since | `since-the-audit`, and the cost table below |

### Read again after the full review

On 2026-12-31, with every issue of the review built (#851), the names every check quotes were compared with the app's own texts, and the places the review moved with the app's code:

- **150 checks that were valid must be rewritten** (112 of the first audit, 38 of the second), and 35 that already had to be got one more reason. Their rows say `rewrite`, and `reason` says what the thing is called or where it stands today. No check became obsolete: what each asks still exists, under another name or in another place.
- What moved most: keys and plans are rows of **Settings › Keys and plans**, choices of provider are in **Settings › Who does the work**, language and hints in **Language and help**, the reuse notice in **Checks**; Themes are **Ideas**, personas are **narrators**, the amount is in the button that spends it, and notices are one attention line.
- The slices' checks needed one correction: each slice of the review had already corrected its own. In `manual.toml` nine steps or results did.
- The comparison is of names and places, not of behavior: the ticket that writes a journey still reads its checks against `main` first. #531 wrote the new texts into the catalog from `reason`.

## How the pass works

```
              check catalog (e2e/qa/checks.toml)
                         │
        journeys (e2e/qa/journeys/*.toml) ──► QA build (showcase + qa-replay)
                         │                            │
                         ▼                            ▼
      Windows runner: install, drive through UI Automation, replay cassettes
                         │
               evidence packs (per check)
                         │
       ┌─────────────────┴──────────────────┐
       ▼                                    ▼
 harness verdict (assertions)    two blind reviewers (evidence only)
       └─────────────────┬──────────────────┘
                         ▼
          verdict table on the tracking issue; a bug issue per failure
```

### The check catalog

Every check is in one data file, `e2e/qa/checks.toml`, that the journeys and the reviewers both read. Its header says what each field is and how to add a check.

- **A check** has an id (`S12.682`, ids kept), the text as a user would read it, the place, the route, the ticket whose journeys or run cover it and the evidence it needs (`screen`, `video`, `state`, `file`). Which journey records it is said once, in the journey's step (`e2e/qa/journeys/*.toml`), not here too.
- **Where it belongs.** A check of the old pass is in a `[[group]]`: the issue it was written on and what its checks need. A check of a slice is under the slice's `[[line]]`.
- **Ids stay unique.** The 12 ids that 24 checks shared and the 43 checks without one got new ones: S7.412 to S7.476, S12.993 and S12.994. The obsolete checks (28 of the first audit, 9 of the later one) and the 12 shared ids are under `retired`, with what covers them now, and are never used again. S12.444 to S12.451 are the exception: later slices had taken the numbers of retired checks before the catalog.
- **The guard**, the tests of `crates/e2e/src/catalog.rs`, fails when two entries share an id, a check has no route, ticket or evidence, a journey names a check the catalog lacks, a check of either audit is neither live nor retired, or a check left to a person is on no item of the manual regression.
- **When journeys are written.** The pull request that finishes a ticket's journeys sets `written = true` on its `[[ticket]]`. From then on the guard also fails when a check of that ticket is recorded by no journey, or without the video or file it asks for: every `journey`, `capture` and `live-judgment` check, and the app's side of a `real-account` one unless it is marked `network_only`. A check of a line still to be built, or one that waits on an issue, is not asked for. Until a ticket is marked, a check without a journey is work to do, not a fault.
- A slice with checks adds them in its own pull request, never to an issue comment (*Checks that come with a slice*, below). The session issues are closed and stay as the record of the old pass, with the full text of its checks.
- After the pass, `qa.yml` runs every journey on pull requests to `main`, in shards, beside `windows-e2e.yml`: a slice that changes a place sees the journeys it broke and fixes them in the same pull request.

### Checks that come with a slice

Everything still open that changes the app is built before the pass, so the plan must grow with each merge without anyone reviewing it again. The rule, for every slice from 2026-12-22 on:

1. **One section per line of work** in `e2e/qa/checks.toml` (`# ==== highlights`, `# ==== run-ahead`), so slices that run side by side do not edit the same place. A line (`[[line]]`) is named after its issue (`Q705`), its checks after the line (`Q705.01`): no two slices can take the same number.
2. The slice's pull request sets `built = true`, writes its checks as a user would read them (what to do, what is right), and gives each a **route**, the **ticket** whose journeys cover it, and the **evidence** a reviewer needs. It covers at least: the path that works, one refusal, one interruption when it starts a job, and its look in the three styles.
3. **A new kind of paid call** is named in `calls` and gets a capture row (`[[capture]]`) with its account and price range; its written fixtures seed the cassettes.
4. **What only a person can check** gets an item in `e2e/qa/manual.toml`, with the reason; #226 is printed again from it (`cargo run -p bardo-e2e -- manual`).
5. Checks the slice makes false are corrected in the catalog, wherever they came from: their text, their route (then the manual regression, if a person had them), or, when nothing of one holds, moved to `retired` with what covers it. The audits are a record: past the new ids they were given with the catalog, they are not edited. No test holds a slice's check in place, so a review looks at every one a pull request removes.

The guard fails when an id repeats, a line has no check, a new call has no capture row, or a check left to a person is on no list.

What each line of work brought (all built on 2027-01-01 but #736):

| Line of work | Issues | What it adds to the pass |
| --- | --- | --- |
| Highlights | #705 to #718 | `highlights`, written ahead of the slices |
| Clips: cancel, reuse, extend | #291, #297, #494, #751, #763 | Journeys on Clips with the money checks of G03; one real extension in the capture run (up to US$ 2) |
| Composed scenes | #504, #474 | Journeys on Scenes and Edit; one judged plan with proposals on per text provider |
| Product cutout | #300 | Journeys on Products; M07 stays the person's judgment on their own photos |
| Models per video | #607 | `models-per-video`: a journey per kind of model, chosen for a video and for its channel, on recordings; no new call and nothing for a person |
| AI checks by another model | #787, #788 | `ai-checks`: journeys on recordings with every pair of who writes and who checks, a missing key, a full budget and a job closed between the script and its check; the same for motion guides, judged by one model and corrected by the other, with a job closed at each call; one real check of two scripts with planted errors by each provider, and one of three contact sheets (each under US$ 1), are rows of their own, off unless approved by name |
| Script check and what the AI reviews share | #790 | `ai-checks`: journeys on recordings with the check asked for and by itself, notes dismissed and sent to the writer, a cap reached between the script and its check, a version beside its source and Bardo closed in the middle; one real reading of three scripts by four models (under US$ 1) is a row of its own, off unless approved by name |
| Picture check | #791 | `ai-checks`: journeys on recordings with the check asked for and by itself, a run closed between two requests, a picture drawn again, a note taken to the scene's chat, serious notes named before the clips, an ad's product left alone and the Google AI plan refusing pictures; one real reading of thirty pictures by seven models (under US$ 2) is a row of its own, off unless approved by name |
| Scene plan check | #793 | `ai-checks`: journeys on recordings with the check asked for and by itself, a plan of ninety scenes closed between two requests, a scene edited after it, a note that compares two scenes, a new plan and a plan read during a run ahead; one real reading of two plans with planted faults by four models (under US$ 1) is a row of its own, off unless approved by name |
| Clip check | #792 | `ai-checks`: journeys on recordings with the check asked for and by itself, a run closed between two requests, a draft and its final, a stretched clip, an edit and a bridge, a note taken to the scene's chat; one real reading of twenty clips by seven models (under US$ 3) is a row of its own, off unless approved by name |
| The check of a dossier's entries | #794 | `ai-checks`: journeys on recordings with the check asked for and by itself, notes on the rows and *Confirm all waiting* passing over the serious ones, a research read in two requests with the second refused, a package and a version whose notes are not there; one real reading of a research with ten entries altered by hand, by four models (under US$ 1), is a row of its own, off unless approved by name |
| Narration check | #795 | `ai-checks`: journeys on recordings with a Google voice that sends nothing, a long import heard in parts and closed between two of them, the check by itself, a changed script and a changed narration, and the card in both languages and every style; one real hearing of two narrations with planted faults by both transcribers (under US$ 0.50) is a row of its own, off unless approved by name |
| Post texts check | #796 | `ai-checks`: journeys on recordings with only what exists read, one network's edit, a batch of highlights as one job, the Google AI plan without the picture and Bardo closed in the middle; one real reading of six videos' texts by four models (under US$ 1) is a row of its own, off unless approved by name |
| Current models | #729 | `models`: old choices read as the new models, and the first calls of each new model in the capture run |
| Seedance 2.6 | #730 | `models`: both models offered, asked for and priced on recordings on BytePlus and the Higgsfield plan; the real clips are the person's (M12, M15), as both accounts are |
| Kling 4.0 | #731 | `models`: both models offered, asked for and priced on recordings on the three routes; real clips on Kling and the Higgsfield API in the capture run, one on the plan is the person's (M12) |
| Narration on Eleven v4 | #732 | `models`: the choice, what each preset still does, a narration closed half-way; two parts and a clone in the capture run |
| Pacing | #475 | `pacing`: journeys in the editor, the render review and Settings; local, no call and nothing for a person. The golden video judges the limits |
| A Short's first ten seconds | #862 | `short-opening`: journeys on recordings of the faster plan, the hook on Kling 3.0 in new videos and on Kling 2.6 in those from before; the capture run makes the golden video's hook on both, and Kling 2.6 comes back as the default if they look the same |
| Opening text on narrated Shorts | #863 | `opening-text`: journeys on a new Short, on a video from before and on a version in another language, with the file in each caption style |
| Three titles for YouTube | #861 | `titles`: journeys on recordings of the pick, the swap, an engine that fails and a template of the user's own; in the capture run, the three titles of a Short and of a long video, each judged against its script |
| Script for its format | #852 | `script`: journeys on recordings of what each format is asked for, the openings of the last videos, and templates untouched, edited and put back; the golden video's script is judged against its shape in the capture run, at no cost of its own |
| Script written again with a note | #854 | `script`: journeys on recordings of what the writer is sent, a writing that stops, an ad, a dossier and a version |
| Music prompt and thumbnail from the script | #855 | `script`: journeys on recordings of what both requests carry and of templates untouched and edited; in the capture run, a music prompt and a thumbnail of a long video, each judged against its script |
| Script as a page | #903 | `script`: journeys on a script opened and left, edited, checked and corrected on its page; local but for a check on recordings |
| Variety notice | #476 | `variety`: journeys on a channel of made videos; local, no call and nothing for a person |
| Run ahead | #506 | `run-ahead`: journeys through the script on recordings, with its refusals, a halt of each kind and Bardo closed in the middle; no new call and nothing for a person |
| Run ahead | #507 | `run-ahead`: on from the script to the clips on the same recordings the stages use, with scenes declined, clips that waited, drafts and finals, and Bardo closed in the middle; no new call and nothing for a person |
| Run ahead | #508 | `run-ahead`: on from the clips to the render, on the real ffmpeg: networks left out, missing media, a render stopped and continued, and Bardo closed in the middle; no new call and nothing for a person |
| Run ahead | #509 | `run-ahead`: on from the render to the export on the recordings of the post texts: a text over a limit, an ad's review, an export stopped and continued, and the counts before an upload; nothing is posted and nothing is for a person |
| Run ahead | #510 | `run-ahead`: on from the export to the posts, against stand-ins of the networks: the two ticks, each account left out on its own, times, a Stop and Bardo closed in the middle; one real Short to a private YouTube upload is a real-account row |
| Run ahead | #865 | `run-ahead`: the music and the thumbnail on the way, on the recordings the Script and Publish stages use: both choices off, on and impossible, a refused track and a refused background continued, and Bardo closed in the middle; no new call and nothing for a person |
| Depth motion | #480 | A journey on the processor; its speed on the graphics card is a step of the hardware kit (M03) |
| Research per format | #857 | `research`: journeys on recordings and on a database from before the slice; nothing paid |
| Ideas per format, with a first line | #859 | `ideas`: journeys on recordings and on a database from before the slice; nothing paid. Whether real first lines are good ones is read on the ideas the paid runs already ask for |
| Ideas that learn from the channel's results | #860 | `ideas`: journeys on recordings, on channels with and without numbers; nothing paid |
| Performance chart and list | #872 | `performance`: journeys on synced channels with 1, 2, 5 and 60 readings, by pointer and by keyboard; nothing paid |
| Footage map and excerpts | #477, #479, #752 | Journeys in the editor on the readings of Highlights; no new call |
| Posed characters | #482 and its slices | `posed-characters`: journeys on World and Scenes on recordings; one real sheet judged for the same face and two real plans (up to US$ 1); the comparison of OpenAI's two models (#828), on the five characters of the spike, in a step of the capture run (about US$ 3), judged by the pass and by a person (M39) |
| Captions of a vertical video | #783 | `captions`: where each style sits in every shape, in the preview and in the file; nothing paid |
| Run ahead | #506 to #512 | A whole video run ahead on recordings, stopped at each gate, over its budget, and closed half-way; the golden video is then made by a run ahead |
| Composed scenes | #504 | `composed-scenes`: a channel's graphics, what they compose again, what a published video keeps and what a style suggests; nothing paid |
| Composed scenes | #474 | `composed-scenes`: plans that propose composed scenes, what falls back to a drawn one and what planning again asks, on recordings; six real plans in the capture run |
| Custom scenes | #740 to #742 | `custom-scenes`: journeys film with the runner's Edge and write on recordings; one writing on each text provider in the capture run (about US$ 1); the spike's twenty briefs on all three (about US$ 20) are a row of their own, off unless approved by name |
| 3D scenes through Blender | #734 to #736 | `3d-scenes`: journeys on Settings and Scenes with a real Blender on the runner's processor, the hostile script among them; its time on the graphics card was measured on 2026-12-22 (`docs/spikes/blender-scenes.md`) and is not in the hardware kit; no paid call before #736, whose texts are captured; its twelve subjects on all three providers (about US$ 20) are a row of their own, off unless approved by name |

### Highlights

Fourteen slices take a long video to a scheduled batch of short ones (`docs/spec/highlights.md`). They were written into the plan before they were built, under `highlights` in the catalog; all are built.

- **The made source.** Journeys use a video built by the bundled ffmpeg, 12 minutes long, with two voices taking turns, a clap at every second in one stretch (picture and sound are compared to the frame), and its reading as a written cassette. A second one is over 2 hours and mostly silence, for parts and lost answers.
- **The golden highlights.** Beside the golden video the capture run makes three highlights from a real interview, up to *rendered with posts written*: two people on camera, 10 to 15 minutes, in the public domain (a work of a US government agency), named with its address, license and fingerprint in `e2e/qa/golden-highlights.toml`. Reviewers judge moment, start, end, framing, captions, sound, credit and text (Q711.09), and a person watches them once more (M18), because one poor choice repeats in a whole batch.
- **What a user pays for twice is never skipped**: closing in the middle of a reading, a batch and a schedule (Q706.04, Q711.03, Q712.05).
- **What it promises not to do is checked too**: no video, page or thumbnail fetched (Q705.05), no question about who owns the source (Q705.03), no control that disguises (Q714.03).
- **With a person**: a batch of their own (M21), its posts leaving over several days on real networks (M31).

### The driver

A user's way in is the screen, so the pass drives the installed window from outside, with real input. Tools weighed:

| Tool | For a GPUI window on a Windows runner | Verdict |
| --- | --- | --- |
| Playwright, Selenium | Web pages and Electron only; no native window | No |
| WinAppDriver, Appium Windows Driver | WinAppDriver unmaintained for years, needs Developer Mode, lags the WebDriver spec | No |
| Appium with NovaWindows | Maintained, UI Automation under a WebDriver API, but adds Node, Appium and a PowerShell back-end to every run | Not first |
| pywinauto (UIA back-end) | Works, but adds Python to a Rust and PowerShell toolchain | Fallback |
| **FlaUI (UIA3) from a small .NET 8 runner** | Thin, typed wrapper over UI Automation; the e2e scripts already drive the installer's wizard through UI Automation from PowerShell | **Chosen**; the spike confirmed it, once the controls have names (ticket 2) |
| In-process driver (the showcase handshake) | Exact and fast, but skips hit-testing and real input | For setting state and waiting, not for acting |

The runner's screen starts at 1024 × 768 and 100%, and the spike (`docs/spikes/ui-automation.md`) set it to 1920 × 1080, the largest it takes. The showcase walk already works at 1000 × 700 and 640 × 600; checks that ask for 1260 or 1700 px run on the larger screen. The scale of the display changes there without signing out (`DisplayConfigSetDeviceInfo`), up to 175%: the scaling checks of M05 up to that become journeys, and the person keeps 200%, two monitors and one look at sharpness. M05 shrinks in `manual.toml` in the pull request that writes those journeys, not before.

The **runner** (`crates/e2e/qa-runner`, a .NET 8 console app, built and run only by the QA workflow) reads a journey, finds elements in the UI Automation tree by role and name, and acts with real mouse and keyboard input (`SendInput`). GPUI's element id is not in the tree, and an automation id can be given only to elements Bardo draws itself, so names carry the journeys. What has no name of its own (a trim handle, a crop frame) is a place on an element that has one. Reaching a place goes through the navigation or Ctrl+K, as a user would: `bardo:go/...` links work only inside Bardo. State the journey needs before it starts comes from `bardo-e2e` seeds, as the look and media jobs do today.

The first ticket was a **spike** that settled this on `windows-latest`. Real input works under WARP and a thirty-step journey takes well under a minute, but on the eight busiest places the tree holds only a third of the visible controls with a name. The fix is in Bardo (roles and names on the kit's controls, ticket 2), which also serves screen reader users; the report lists what is missing.

**As built (#532).**

- `e2e/qa/journeys/README.md` is the format. `crates/e2e/src/journeys` reads it, translates names to pt-BR, turns the looks over with the pass and shares the runs among jobs of about 12 minutes (longer ones when a pass would need over 256), the longest started first (`bardo-e2e journeys plan`); `crates/e2e/qa-runner` plays one job's share; `bardo-e2e journeys report` makes the run's summary and `verdicts.json`.
- A step names the result it waits for. The runner stops when all of it already held before the step, when a name fits two elements, and when nothing changed on screen where only the picture can tell. `e2e/qa/runner/` proves it on every pull request that touches the runner: journeys in every look, the whole app on recordings alone (keys, an image, a clip, a question, a render), and journeys that must stop, break a check or ask for what nobody recorded.
- `qa.yml` runs on pushes to `qa/**` (`qa/pass-N` is pass N), by hand, and on pull requests that change the runner, the recordings or the journeys, where it plays the runner's proof and the changed journeys only, and in later pushes, of those, what was not green yet on the same inputs. The QA build is cached by its sources and its recipe (`e2e/windows/qa-build.ps1`), so a change to a journey or to the workflow alone builds no Bardo.
- A run that stopped is played once more in its job; when it then holds it is green and reported as unstable. A broken check, a Bardo that failed or a request with no recording is never played again. *Rounds of a pull request* and *Played twice* in the README have the rules.
- `bardo.exe` and `bardo-e2e.exe` are behind a firewall rule, proved in each job by a blocked copy of `curl`.
- The bounds the QA build was to report for controls outside the tree were not needed: since #529 every control has a name, and `at` reaches a part of one.

**As built (#533).**

- `e2e/qa/local/` plays the same plan on Linux, for writing journeys: it reads Bardo's tree over AT-SPI and acts with `xdotool`. It gives no evidence. For it, and only on systems other than Windows, the QA build keeps its stand-in keys in a file of the run.
- A journey may be kept to some looks (`only_in`, `not_in`), and the four looks that exist for pictures alone (pt-BR, 90%, 125%, 640 px) play only the journeys with such a picture.
- An action that has to do nothing (a shortcut that is off, a click the tour keeps) says `nothing_happens`, and the runner compares the whole tree before and after it.
- The title bar and the borders are Windows' own, so a journey reaches them by their place on the window and reads the window itself: maximized, minimized, half of the screen, moved, or its size.
- Where what matters is outside the window (its place on the screen, Explorer, Bardo closed), the evidence says `screen = true` and is a picture of the whole screen.
- Every option of an open select has its name in the tree, so a journey picks one as a user does.

**As built (#534).**

- The ideas, the research, the dossier and the performance are played on recordings written for them: `e2e/qa/cassettes/answers/topics.py` holds what the models say, `numbers.toml` what the networks count. A recording is played once or a number of times (`id:n`), then the next one that fits answers, so a journey passes from a first answer to a second.
- A journey that would spend keeps `every_look = false`: it runs in one look, which moves on with the pass.
- New lines in a text typed into a field press Enter, as a person would.
- A journey may change the database between two openings of Bardo (`harness = ["change", …]`), for what only time or an older version leaves behind: a result of any length, a month gone by.
- What a `real-account` check asks of Bardo itself is a journey as well: a post linked by hand, a channel outside the Partner Program, the curve over the cut. What only the network's own page can say stays with a person.
- `harness = ["start-over"]` takes Bardo's data away, as on a computer it was never on, so that a package or a settings file is brought into an empty Bardo.

**As built (#537).**

- The QA build has a clock of its own, which a journey moves ahead (`["clock", "+3d2h"]`): every place that asks for the time asks `bardo_domain::now`, and the background agent reads the same one. Only a time that SQLite itself writes (`created_at`, `updated_at`) is the computer's, so after the clock moves ahead its age on screen is larger than the journey took. Scheduled and missed posts, a renewal of a token and a month that turns take seconds.
- A sign-in to a network opens no browser there. A journey answers the page (`["consent", "allow"]`), by the address Bardo would have opened.
- An export can be made to wait part-way (`["hold-export", "2"]`, after two networks), so a journey cancels it half-way on any disk. Cancelling ends the wait.
- `bardo-e2e connect` leaves the accounts connected, and `render` leaves files for each network, so that a journey starts where a post is ready.
- What only the request tells (the post checks read no credits, the thumbnail got the script) is proved by what the recording asks for: a recording that holds the text must be used, and one that holds what should not be sent must not. Where the reviewer has to read the request itself, `bardo-e2e list-requests` lists what was asked and answered, in order.
- The agent writes in its log when a post is up and when the connections are renewed, which is how a journey tells that it was the agent, and not the window, that did it.
- What the networks themselves do with a post stays with `real-account` checks.

**As built (#539), the capture journeys.**

- `e2e/qa/recordings` holds what a journey puts in front of the analysis: real people, cut from films NASA publishes. Its README says where each comes from, and `make.py` makes them again with the ElevenLabs answers that fit them.
- `bardo-e2e seed-capture` adds the channels and videos these journeys start from; `capture-scenes`, `expire-staged` and `large-picture` change what a journey cannot reach between two starts of Bardo.
- The runner has no graphics card, so every analysis runs on the processor, with the real models. The journeys wait for it; its speed on a graphics card is for the manual checks.
- A condition `no_file` tells that a file is gone.
- The answers of BytePlus and of the Higgsfield plan are written from their documentation: the journeys prove what Bardo sends, shows, counts and deletes, not what the real provider accepts, draws or charges.

**As built (#535).**

- A **state** (`e2e/qa/states/`) is where a journey starts when getting there by hand would take many steps or a provider: one file of SQL, put on the showcase with Bardo closed (`bardo-e2e put`). What the journey is there to prove is never put.
- What a model says in a journey is written by a script, one recording for each thing it says (`e2e/qa/cassettes/answers/`), so that the plan, the notes and the chat of a video read as one story.
- A custom scene is filmed for real, by the browser of the computer that plays the journey; a journey waits until Bardo has tried it.
- After a restore Bardo starts itself again, and `bardo = "again"` takes up that one.
- A file window of Windows cannot be read from the tree: the step before `choose_file` names what its picture shows.
- **Play** on a scene opens the computer's own player, which no journey sees, so a clip is seen moving in the cut.

**As built (#1036).** Clips and Highlights: `e2e/qa/journeys/clips*.toml` and `highlights*.toml`.

- **Long sources are made, not kept.** `bardo-e2e source-file <name>` writes a file of a kind a check asks for (two hours, five hours, several gigabytes, no sound, not a video) in seconds, and `add-source` lists one. Neither is in the repository.
- **A wait is part of the recording.** An answer that takes 15 to 40 seconds is how a journey stops, closes or cancels while something is on its way; two readings of 40 seconds keep the queue full, so a job can be cancelled before it starts.
- **An answer lost to a close is not sent again by itself.** Journeys that close Bardo in the middle of a paid call expect the job to fail, its estimate in Costs, and *Retry* to send that call alone.
- **An account is connected without its network.** `bardo-e2e connect <network>` leaves what a sign-in leaves.

**As built (#1037).** Styles, Products and the Brief are in `styles*.toml`, `products*.toml`, `brief*.toml` and `rows-*.toml`. What they added to the harness: the condition `no_file`; the harness commands that write the showcase's keys and take a backup and restore it, so that one journey can play two copies of Bardo; the cutout model, which the workflow fetches, checks by its hash and keeps in a cache, and which recordings serve from `.models/` (a checkout without it still loads the recordings, and only the journeys that cut a picture stop). Four checks on what a learned style's text says (S7.455, S7.457, S7.458, S7.476) need a real answer and went to the capture run (#540).

**As built (#1073), what was left of Capture.**

- Ten journey files: `capture-player`, `capture-steps`, `capture-narrow`, `capture-removed`, `capture-google`, `capture-stop-waiting`, `capture-stop-bridge`, `video-settings`, `footage-basis` and `tour-offer`.
- `bardo-e2e recording-away` renames the recording of a capture where Bardo keeps it, and puts its name back; `long-recording` plays one over and over into a file of some minutes, whose light copy takes long enough to be caught being made.
- The runner has no sound device. What is heard is not proved here: only which video plays and which one stops.
- A cancel that reaches the provider too late is an answer that waits: the recording of it holds the question before the cancel for 40 s.

**As built (#1054).** Running ahead to the post, a batch of highlights and the loose ad are in `ahead*.toml`, `batch-*.toml` and `loose-ad*.toml`. Each post of a batch has recordings of its own, with its own ids and its own moment, so a journey tells a post made twice from two posts; `cassettes/answers/runs.py`, `batch.py` and `loose_ad.py` write them. The three days with Bardo closed (Q712.05) move the clock and put the computer in the zone of New York, so on one machine nothing else plays beside that file. What was posted to each account is read from the database and from the count of requests, and a picture shows what the screen says of it.

**As built (#536).**

- The journeys of the editor and of Render start from stages (`bardo-e2e stage <name>`), which make in Rust what takes days of use: forty minutes in 180 scenes, an ad with its cut, videos ready to be run ahead, films to import.
- What is proved in a file Bardo made is measured: `bardo-e2e measure` writes frames, a picture, the loudness and the silences of each file, which go to the reviewers in place of a film they would have to hear.
- A full disk, a file out of reach, a model that is missing and Windows' own light and dark mode are commands a journey runs beside an open Bardo.
- A check about a file of the version before starts from data that version made (`e2e/qa/profiles/0.9.0`), never from a copy written by hand.
- Ten checks no journey can answer moved: five are proved by CI's tests, four need a person's hardware and one a paid account.

### Computer use beside the driver

A computer-use agent (a model that looks at screenshots and answers with mouse and keyboard actions) needs no accessibility tree, which is the driver's main risk. It does not replace the scripted driver for the whole pass:

| | Scripted driver (FlaUI) | Computer use for every check |
| --- | --- | --- |
| Cost per full pass | Nothing (public repository runners) | About US$ 150–300 with Claude Sonnet 5.5 or GPT-6.2 Sol, US$ 300–600 with Claude Opus 5.5 |
| Same journey, same result | Yes | No: an agent may take another path or stop elsewhere |
| Runs on every pull request after the pass | Yes | No: the cost repeats on each run |
| Runner time | Minutes per session | About 12 hours, in shards (about 9,000 steps of a few seconds) |
| Depends on the accessibility tree | Yes | No |

The estimate assumes about 1,250 checks with an app side, about six actions each plus a fifth more for retries, and per step a 1024 × 768 screenshot (about 1,050 input tokens), the toolset (about 4,500 tokens, cached), the last three screenshots and the journey's brief, at the providers' list prices on 2026-12-15 (Claude Sonnet 5.5 and GPT-6.2 Sol US$ 2 / 10 per million tokens, Claude Opus 5.5 US$ 4 / 20). Running two providers on every check doubles it.

So computer use has three jobs beside the driver:

1. **Pilot in the spike (ticket 1).** The same three journeys and ten planted defects are run by Claude's computer use and by OpenAI's, at about US$ 5–10 in all. The spike reports, per provider, steps that reached their goal, defects noticed, time and cost; the better one becomes the pass's computer-use provider. Public benchmarks (OSWorld-Verified) put the two within a few points of each other and their sources disagree, so the choice is measured on Bardo, not read from a table.
2. **Fallback where the tree is thin.** A place the spike finds unreachable through UI Automation is driven by the chosen agent; its steps are recorded and kept as evidence like any journey's.
3. **The exploratory agent** (below), after the first pass.

Claude's computer use can draw on the monthly API credits a Claude Max or Ultra plan includes, through the linked Console organization's key in the `qa-capture` environment; OpenAI's is paid from OpenAI credits.

### Journeys

A **journey** is a TOML file of steps: go to a place, act (click, type, press, drag, pick), wait for a state, and **record evidence for a check** (`evidence = [{ check = "S12.682" }]`). Journeys are grouped by session and place, start from a seed, and run in a fixed order inside one job so a later journey can use what an earlier one made, the way the manual sessions did.

- Agents write the journeys from the catalog. Each journey ticket first reads the checks it covers against `main` (the audit's *valid* means only that nothing known contradicts it), rewrites what changed, and confirms each check's route.
- A journey asserts what a machine can read (a file exists, a state field, a control's name and enabled state) and records evidence for what a person would look at. Assertions give the **harness verdict**; reviewers never see it.
- Each journey runs in one light, one dark, one terminal and one high contrast theme, in en-US, and its look checks again in pt-BR, as data on the journey, not copies. The three interface styles (Bancada, Palco, Caderno) are turned over those four runs, each style at least once, and the pairs move on at each pass; the look checks also run at an interface size of 90% and 125% and at 640 × 600.
- A job runs one session's journeys and is split into shards that each stay under an hour; the spike measured about 0.8 s a step, evidence included, to size them. GitHub's 6-hour job limit is never approached, and shards run side by side.
- Windows display scaling changes on the runner without signing out at 125%, 150% and 175%, so those checks are journeys; 200% is not offered there and stays in the manual list. Bardo's own interface size (#408) is a setting of its own and runs as said above.

### Providers answered from recordings

A **QA build** adds a cargo feature, `qa-replay`: a `ReplayTransport` beside `UreqTransport`, chosen at start when `BARDO_QA_CASSETTES` names a folder. Like `showcase`, the feature is built only by the QA workflow and never in a release; a test checks the release build lacks it.

Bardo does not reach the network through one door today: about 35 places build a `UreqTransport` themselves (27 in `crates/ai`, 7 in `crates/publish`, 1 in `crates/app`), `crates/banks` has its own `Wire` with JSON answers, and the updater reads the release feed. The ticket's first step lists every outgoing path and routes each through one chooser, so that replay covers them all; a path left out would fail every journey that touches it once the firewall rule is on.

- A **cassette** is a recording keyed by method, host, path and the request fields that decide the answer (model, kind of call), with the existing `.http` format for each answer. A sequence (submit, poll, poll, download) is one cassette played in order.
- An unmatched request **fails the journey** with the request's shape in the evidence. It never falls through to the network: the runner has no keys, and the QA job blocks outbound traffic from `bardo.exe` with a Windows firewall rule.
- Media a provider would send (pictures, clips, audio) is made by the bundled ffmpeg and stored small, as `seed-showcase` does.
- The existing fixtures seed the cassettes. Each cassette records whether it was **captured** from a live call or **written** from the docs; the pass report shows the split.

**As built (#530).**

- `crates/replay` holds the format, the player and the log. Bardo reaches the network at two places only, `bardo_ai::http` (every provider, the networks, the updater and the model downloads) and the banks' fetcher; each now makes one choice, `Outgoing` and `outgoing()`, between the network and the player. `cargo xtask lint-deps` fails on an HTTP client anywhere else.
- `qa-replay` is a feature of `bardo-ai`, `bardo-banks`, `bardo-app` and `bardo-ui` (and of `bardo-publish`, for its own tests); the QA build is `--features showcase,qa-replay`. `BARDO_QA_CASSETTES` names the folder of recordings; the capture run sets it to `network`, the only value that reaches the network. Without it, or with a folder that cannot be read, every request is refused, so the background agent, which Task Scheduler starts outside Bardo's environment, never posts for real. The runner sets it for the Windows user.
- The release build test is in two places: `lint-deps` fails when any default or other feature could turn `qa-replay` on, and `cargo xtask package` refuses a `bardo.exe` that holds the player, on every pull request that packages.
- The library is `e2e/qa/cassettes/`, one file per provider, with its README for the format, the matching and what a recording cannot do. `bardo-e2e cassettes pack` makes a run's folder and `cassettes check` fails a run with an unmatched request. The cassettes of the providers added after the audit moved there.

### The capture run

Some answers must come from the providers themselves: the 236 *capture* checks need a real answer to replay, the 58 *live-judgment* checks are about the real answer itself (does the cast vary, does the script avoid what the brief forbids), and every written fixture of a call the pass depends on is a guess until a live call confirms it. A separate workflow, `qa-capture.yml`, runs the QA build with real keys on a Windows runner.

"One call per provider" is not enough: a provider has several kinds of call with different answers (Claude alone is asked for research, themes, scripts, plans, checks and chat), and each kind needs one real answer to replay. So the run makes **one call per kind of call that has no captured recording**, with the cheapest model and the shortest length the call accepts (a 5-second clip at 720p, 30 seconds of music, a 300-word script), and the *live-judgment* checks on top, each once.

Its keys are real and the repository is public, so:

- The workflow runs only on `workflow_dispatch`, never on a pull request or push, and its environment (`qa-capture`) accepts only `main` and has a required reviewer: every run waits for a person to approve it. Each provider's own spending limit is set where it has one.
- The capture job uploads nothing but what passed a **secret gate**: every file it would upload (cassettes, evidence packs, logs, state, UI Automation dumps) is searched for each key's value, raw, URL-encoded and base64-encoded, and for the provider's token shapes; a hit fails the job and uploads nothing. Pictures and video cannot be searched as text, so the gate also reads every capture picture with Windows' own OCR (`Windows.Media.Ocr`) and looks for the same values; Bardo itself shows only a key's last four characters, so a hit there is a bug in Bardo as well. The Actions log is masked by GitHub for every secret the job reads, and the job prints no answer bodies. Before the gate, keys in query strings (Gemini's `?key=`), signed URLs in answers (storage buckets, CDN links, file URIs), request ids and account handles are replaced by fixed placeholders.
- A second job, with no secrets, takes the gated cassettes and evidence as an artifact. The coordinator opens the pull request with the cassettes (a pull request opened by the workflow's own token would not start the checks).
- The same run is a **contract check**: where a live answer differs in shape from its written fixture, a bug issue names the field.
- The *live-judgment* checks get their evidence packs from this run and go to the reviewers like any other; the *capture* checks then run as journeys on the new recordings.
- Networks are not captured: their recordings stay written from the docs, the pass report marks the *real-account* checks as resting on written recordings, and the live list covers the network side.

It reads its keys from the **environment secrets** of `qa-capture`, never from repository secrets, which any workflow could read. The workflow (#540) and the pilot of #528 use these names:

| Secret | Whose key | Needed |
| --- | --- | --- |
| `QA_ANTHROPIC_API_KEY` | Claude | Yes |
| `QA_OPENAI_API_KEY` | OpenAI | Yes |
| `QA_GEMINI_API_KEY` | Google AI Studio | Yes |
| `QA_ELEVENLABS_API_KEY` | ElevenLabs | Yes |
| `QA_HIGGSFIELD_KEY_ID`, `QA_HIGGSFIELD_KEY_SECRET` | Higgsfield API, whose key has two parts | Yes |
| `QA_KLING_API_KEY` | Kling | Yes |
| `QA_TYPESAFE_API_KEY` | TypeSafe (JEV) | Yes |
| `QA_YOUTUBE_API_KEY` | YouTube Data API v3 | Yes, free |
| `QA_PEXELS_API_KEY`, `QA_PIXABAY_API_KEY` | The two media banks that ask for a key | No: the workflow does not read them, and their answers stay written |

A missing key that is needed stops the run before its first call. The keys are made for the pass alone and revoked after it.

Estimated cost of one capture run, from `crates/app/data/rates.toml` (each provider's page to be read again before the run):

| Provider | What it captures | Estimate |
| --- | --- | ---: |
| Anthropic Claude (Opus 5.6, US$ 4 / 20 per million tokens) | About 30 call kinds: research with web search, themes, script, scene plan, dossier passes, checks, ad steps, learned styles, Ask Bardo, scene chat | US$ 3–5 |
| Google Gemini | Pictures (about 10), video reading of a reference, Omni clips at 720p (clip, edit, follow-on, bridge) | US$ 3–4 |
| ElevenLabs | Narration, alignment, speech to text, a sample voice, 30 s of music, a voice change and isolation on a 30 s capture | About US$ 1, on a plan that allows music (Starter or above) |
| Higgsfield (API) | One Kling clip, one performed take, one Seedance edit at 480p | US$ 2–3 |
| Kling (direct) | One clip and one motion control take at 720p | About US$ 0.60 (trial package) |
| TypeSafe (JEV) | Theme ranking, cut suggestions | Under US$ 0.10 |
| YouTube Data and Analytics, media banks, GitHub releases | Search, stats, bank search and downloads, release feed | Free |
| BytePlus ModelArk | One 4-second take and one 4-second clip on Seedance 2.6 Flash 1080p (US$ 0.82) | About US$ 5, but needs a US$ 30 credit top-up; **left out** unless credit is already there (its fixtures stay written) |
| Live-judgment extras | The calls the *live-judgment* checks make on top: a full 10-minute plan and narration, 5 minutes of music, a few more clips to judge cast and look variety | US$ 5–10 |
| The golden video | A 45-second Short end to end, plus its pt-BR narration | US$ 5–8 |
| **The calls the audit counted** | | **About US$ 20–33** |

What came later adds to it:

| Added since | Its `row` in the catalog | Estimate |
| --- | --- | ---: |
| OpenAI and Google as providers | *Providers added after the audit*, below | US$ 4–7 |
| References, drafts and finals, shot fixes, motion guides, OpenAI's video analysis | `since-the-audit` | US$ 5.30–9.30 |
| Highlights, with the golden highlights | `highlights` | US$ 3.50–6.70 |
| The current models of each provider (#729), Eleven v4 narration (#732), Kling 4.0 clips (#731) | `models` | US$ 2.50–3.70 |
| Clips: a cancelled request, and a clip that extends another | `clips` | US$ 0.60–1.40 |
| Scene plans that propose composed scenes (#474) | `composed-scenes` | US$ 1.00–2.50 |
| A pose sheet of ten pictures and one more first pose (#823), four scene plans that may stand a character (#827), five characters on each of OpenAI's two models (#828) | `posed-characters` | US$ 3.50–6.00 |
| AI checks by another model (#787, #788), the script check (#790), the picture check (#791), the clip check (#792), the scene plan check (#793), the check of a dossier's entries (#794), the narration check (#795) and the post texts check (#796), rows off unless approved by name and not in the total below | `ai-checks` | US$ 4.25–9.45 |
| Twenty custom scenes on each of three models (#741), a row off unless approved by name and not in the total below | `custom-scenes` | US$ 9.00–24.00 |
| Twelve written 3D scenes on each of three models (#736), a row off unless approved by name and not in the total below | `3d-scenes` | US$ 9.00–24.00 |
| The music prompt and the thumbnail of a long video, written from its script (#855) | `script` | US$ 0.04–0.10 |
| The post texts of a Short and of a long video, with three titles each, and the title picked (#861) | `titles` | US$ 0.04–0.10 |
| The golden video's hook made once more with Kling 2.6, to judge it beside Kling 3.0 (#862) | `short-opening` | US$ 0.60–0.85 |
| **One capture run, with nothing optional** | | **About US$ 41–70** |

Clips and takes, not text, make most of it. Every amount is the rate table's of 2026-12-22. The text, picture, speech, music and Kling prices were read again on their providers' pages on 2026-12-31 and had not changed, nor had BytePlus's. Higgsfield's page names its models' lowest prices only: Seedance 2.5's edit starts at US$ 0.139 a second there, where the rate table estimates 0.123 at 480p. G08.01 reads them all once more before the run, inside Higgsfield's console too. Kling 4.0 is paid from a package of its own (**Flagship**): the packages for every other Kling model (**Advanced**) do not cover it, so the run needs one trial package of each. The optional comparison of research with and without index leads (S7.394, US$ 8–15) is a row of its own, off unless it is approved by name.

The run also writes down, per account, what its usage page should show for the day (G08.03), with the cases that are easy to be billed wrongly for (a cancelled request, one in flight when Bardo closed, a refused clip), so that a person compares one table with a few pages instead of repeating each case (M14).

A recapture runs only when a provider changes or a cassette is missing. A **release smoke** (one call per provider a release touched, about US$ 2–4) is possible later; it is not part of this plan.

**As built (#540).** The workflow is `.github/workflows/qa-capture.yml`; how to start it and what to do after it is in `docs/qa/capture-run.md`. It has not run for real yet.

- **What it does is data.** `e2e/qa/capture.toml` lists the steps. Each names the requests it may pay for, by address and number, the most it may cost, the recordings it makes, the checks it gives evidence for, and what no step does with the reason. All steps together may cost up to about US$ 59, under a ceiling of US$ 67, which holds whatever the estimates add up to. Tests hold the file against the cassettes, the capture rows and the *live-judgment* checks.
- **The stop is in the program, not in the accounts.** `bardo_replay::Capture` sits where the player does, in Bardo's two doors to the network. A request that is not known to be free leaves only when the step at work has it on its list, is written and synced to a ledger before it leaves, and never leaves twice; only one that was one too many (429) or never left is sent again, twelve times at most, or three when the provider's own error says it was unavailable. What Higgsfield makes is priced by Higgsfield first, and not asked for when that price does not fit the step. A step is booked at the most it may cost as soon as its first paid request leaves. `BARDO_QA_CASSETTES=network` alone no longer reaches the network: the program must also have the guard in place.
- **Two kinds of step.** The short ones call Bardo's adapters, one per kind of call, and each makes a cassette. The others open a Bardo of their own, with its database in the run's folder and its keys in memory, and make videos through the same functions the window calls: the golden video by a run ahead, a ten-minute video, plans by each text provider, characters, ads and the golden highlights. What those ask is kept as evidence and as drafts of cassettes.
- **The window does not open**, so there is no picture of it to read with Windows' OCR, and the gate searches bytes alone: each key as it is, in a URL, in JSON, in UTF-16 and in base64, and the shapes of the providers' keys. One of the run's own keys stops everything. A file with only the shape of a key, or a zip, a gzip or a PDF, which would hide one, is set aside and the rest is uploaded.
- **The keys** come in by standard input and are in no environment variable while the capture runs, so the ffmpeg it starts is not given them. What the log says of a failure is its kind, never the provider's words.
- **A run knows the ones before it.** It reads every earlier run's ledger, leaves out what was paid for, and counts it under the same ceiling. A run that asked something and left no ledger stops the next until a person accounts for it. A re-run of the same run does nothing, whichever of its jobs is run again.
- **What it makes is public**, so every video is narrated by a stock voice. The one sentence on a cloned voice leaves the times of its words, not its sound.
- **It is rehearsed on every pull request**, whole, with recorded answers and no key (`bardo-e2e capture rehearse`), under the same guard.

### The golden video

The journeys render and export with stand-in media, so they show that Bardo makes a video, not what a real one looks like. The capture run therefore also makes one **golden video**: the same fixed brief every time, end to end with real providers, so successive runs can be watched side by side.

- **Brief** (`e2e/qa/golden-video.toml`): a 45-second Short, 9:16, en-US, about the 1943 copper penny, the one-cent coin worth up to US$ 1 million (money and collectibles, a high-CPM, evergreen niche; facts and myths for the dossier; public-domain mint and coin pictures from the media banks mixed with generated scenes). It uses a narrator from the persona library, a learned style, music and the render and export of the release. The same project's narration is also made in pt-BR (narration only, about US$ 0.20) to hear the second language.
- **Defaults on the first run:** the providers Bardo picks by default for each stage; a later run may set the brief to another provider to compare.
- **Cost:** about US$ 5–8 (script, plan and dossier on Claude; about 8 pictures; 45 seconds of clips at 720p with up to one retake each; narration and 45 seconds of music).
- **Kept:** the final MP4, its export package and the project's cost breakdown, for 90 days as a workflow artifact, then handed to the project's owner; reviewers judge it like a *live-judgment* check (does it follow its brief, its style and the guide's promises).

### Evidence

For each check a journey records an **evidence pack**:

- the window's picture at that moment (PNG, the inner area of the window, as the look job takes it);
- for the checks the catalog marks as needing it, what the user could also open: a file Bardo wrote (an export's `metadata.txt`, a rendered file's details as the Windows player would show them), or a list Bardo shows elsewhere (the jobs list, Costs);
- the UI Automation subtree and the state Bardo holds, as JSON, for the harness and for debugging; **reviewers do not get these**, since they are the harness's own readings;
- for checks about movement (a tour's ring, a drag, a dock resizing, a job's progress) a short video: the window is recorded at 8 frames a second for the whole journey (by the bundled ffmpeg's `gdigrab`, as the spike settled), and the pack keeps the seconds around the check as an MP4 and a GIF.

What is kept, and where:

| Evidence | Kept | Where |
| --- | --- | --- |
| Every pack of a run, under a neutral name (no harness verdict in names or folders) | 14 days | Workflow artifact, retention 14 days |
| Packs of failed or disputed checks, after the review | 90 days | Re-uploaded by a small job the coordinator starts with the run and the checks (`qa-keep.yml`); linked from the bug issue |
| Every video Bardo itself renders or exports during the pass (stand-in media), and the golden video | 90 days | Workflow artifact `bardo-videos`, apart from the evidence; the golden video is also handed to the project's owner |
| Whole-journey videos | Until the review ends | Inside the 14-day artifact; the coordinator deletes the run's artifact once the failures are re-uploaded |
| Verdict table (check, verdicts, reviewers' one-line reasons, links) | For good | A comment on the tracking issue and `docs/qa/pass-YYYY-MM.md` |

A bug issue links its 90-day artifact and quotes the reviewers' reasons; the GitHub API cannot attach pictures to an issue, so the picture stays in the artifact.

Nothing is stored on a person's computer or in the project's shared files. The repository being public, artifact storage costs nothing; the limits above keep it small anyway (a few hundred MB of pictures for a full pass before the cut, tens of MB after).

### Reviewers judge the evidence

Every check whose harness run finished goes to **two reviewers** who work apart:

- A reviewer gets the check's text, the pictures and video of its pack (and the file or list the catalog marks it as needing), and the place's guide page (what the user was promised). It does **not** get the code, the unit tests, the journey, the harness's readings or verdict, or the other reviewer's answer.
- It answers **pass**, **fail** or **can't tell**, with one line saying what in the picture decides it (*"the help button's menu lists four items; the check asks for five"*).
- Two passes close the check. A fail from either opens a third review; two fails file a bug with the pack. *Can't tell* sends the check back to its journey: the evidence was not enough.
- A reviewer's verdict that differs from the harness verdict is recorded. Many such checks mean a weak journey or a weak reviewer; both are looked at.
- Reviewers are Claude sessions run by the pass coordinator, reading the packs through the GitHub API. They need no API key and add no API spend. They run on Claude Opus 5.6: Anthropic reports it ahead of Fable 5.2 on reading technical drawings (BenchCAD 2.1, 91.4% against 83.5%) and stronger at front-end work than the Opus before it, at half Fable's price. No published figure compares the two on judging an interface, so the calibration below decides: if it misses the bar, Fable 5.2 takes the same planted set. Their brief and the coordinator's are in the repository (`docs/qa/reviewer.md`, `docs/qa/coordinator.md`), so a pass can be run again from the repository alone.

**Calibration first.** Before the pass counts, a `qa-plant` build plants known defects (a label cut in pt-BR, a button that draws in the wrong rank, a missing menu item, a wrong total, a theme colour off, a tour ring off its control, a dock that covers the title bar): about 30 of them. Reviewers must catch at least 90% of them with no more than 5% false failures on an unplanted run before their verdicts close checks. The planted set stays as a test of the reviewers for later passes.

**As built (#541).** The briefs are `docs/qa/reviewer.md` and `docs/qa/coordinator.md`; `bardo-e2e review` makes batches of a run's evidence (`deal`, `again`), reads the verdict files, closes checks by the rule above (`tally`) and scores a calibration (`score`). Where it departs from the plan:

- **One QA build, not two.** `qa-plant` is a feature of the same build and does nothing until the runner names a file of defects (`e2e/qa/calibration/README.md`). Right and planted pictures come from the same program, and a defect is a line of data, not a build of an hour. `cargo xtask package` refuses it as it refuses the recordings.
- **Checks of its own.** The 34 planted checks are written like the catalog's and are not in it, so the set can be played with no journey of the pass written yet.
- **Every look of a check is one item**, and a batch holds a place's checks up to 60 pictures, with no check's id in it: the ids lead to the catalog and its journeys.
- **No reviewer sees a check both right and planted.** The set is dealt in two hands, half of each planted, with two reviewers for each.
- The score counts each reviewer's own verdicts, so the rule of two, which catches more, comes on top of it.

Its runs are in `docs/qa/calibration.md`.

### The coordinator

One coordinator session runs a pass: it starts the QA workflow (a workflow dispatch, or a push to a `qa/pass-N` branch where a dispatch is refused), watches the jobs, downloads the packs, hands them to reviewers in batches by place, tallies verdicts, files bugs, writes the verdict table and, at the end, closes the regression issues it settled with a link to the table. It never retries a capture run, never changes a check's text to make it pass, and stops after two failed runs of the same journey to report.

### What stays with a person

One guided list replaces the fourteen sessions: `e2e/qa/manual.toml`, printed on **#226**. It holds 40 items in six sittings, about eight and a half hours in all, each with its steps, what is right, and why it is a person's:

| Sitting | Items | Why a person |
| --- | ---: | --- |
| A. This computer | 10 | A graphics card, Windows display scaling, a second monitor, SmartScreen on a downloaded file |
| B. Keys, plans and bills | 8 | Consoles, plans and invoices behind the owner's sign-in |
| C. Watch and listen | 4 | Second looks at what the capture run made |
| D. A video of your own | 5 | A person's own face, photos, voice and taste |
| E. The networks, day one | 9 | Real accounts, real posts, a computer that sleeps |
| F. The networks, three days later | 4 | Numbers and time |

- **Only what the pass cannot do**: 33 items. The audits left 324 checks to a person; 114 of those turned out to be the pass's after all (an ABNT2 keyboard can be loaded, the runner has no sound device, a replay counts requests and sees which key each carries, an analysis runs on the processor) and are listed in `docs/qa/regression-audit-2026-12.md` with the reason. The rest are named by the item that covers them.
- **Double checks**: 7 items the pass covers too, marked as such, where a second human look is worth its time: the golden video, the golden highlights, narration and music by ear, one real video end to end, one batch of highlights, one paid clip closed half-way, and the picture models of the characters.
- **The hardware kit** (ticket 16, `e2e/kit/`) turns about twenty measurements into one double-click: `.github/workflows/hardware-kit.yml` builds a zip with the probes, their models and test files, tries it on a runner and publishes it as the release `hardware-kit-<n>`, so its link does not expire. `run.cmd` (M03) measures on the graphics card and leaves a `report.zip` on the desktop; `take.cmd` (M22) and `portrait.cmd` (M23) do it with the person's own recording and look, and leave `report-take.zip` and `report-portrait.zip`, with numbers and none of their pictures. It runs by the person's hand; nothing drives their computer, and it sends nothing. A step that fails is written down and the next one runs. The cutout is measured at 768 × 768 alone, the size the app came to use, so the 512 × 512 half of `S2.18` is dropped.
- Nothing leaves the list unseen: the catalog's guard fails when a check whose route is a person's is on no item.

### An optional exploratory agent

Beside the scripted journeys, an agent can explore: the computer-use provider the spike chose, in a loop on the runner, given a place and its guide page, trying for about 25 steps to find something wrong a script would not look for, with every screenshot kept as evidence for the same reviewers. It needs an Anthropic key in the `qa-capture` environment and costs per step (about 1,000 tokens a screenshot at 1024 × 768, plus the context; Anthropic's published prices, US$ 2 / 10 per million tokens for Claude Sonnet 5.5 and US$ 4 / 20 for Claude Opus 5.5): **about US$ 15 per full round of 40 places with Claude Sonnet 5.5, about US$ 30 with Claude Opus 5.5**. It is not part of the first pass; it can follow it.

### Providers added after the audit

The audit counted the providers Bardo called on 2026-12-12. Work that adds a provider, or a new kind of call to one, before the pass runs brings its checks with it, so the pass covers the app that ships. The Claude plan (ADR-0060) and OpenAI and Google as chosen providers (ADR-0061, `docs/spec/openai-and-google.md`) are the first two; the rule is the same for any later one.

- **Catalog.** The slice that adds a choice adds its checks to `e2e/qa/checks.toml` with a route, like any slice (ticket 4's rule). A choice between providers is checked once per provider: the same journey steps, the other recordings.
- **Cassettes** (ticket 3). Every new kind of call gets one, *written* from the fixtures its slice recorded from the provider's pages (by that slice when this ticket is already merged, by the coverage ticket of its work otherwise): OpenAI text (prose, JSON, pictures in, a streamed answer stopped half-way), OpenAI research, OpenAI pictures with and without references, Gemini text (Google is not offered for research: no cap of its own holds its limits, #567), Gemini Transcribe, Lyria, Gemini speech, the ChatGPT plan's requests and its limit answer, and the Google AI plan's runs (played by a stand-in program, as the Claude plan's are). Signing in to the ChatGPT plan is not replayed: its answer is a token signed for that one sign-in, which no recording can hold. Journeys start from a seeded plan sign-in, and no real token is ever in a cassette.
- **Journeys.** The setup journey (ticket 11) chooses each provider and each route and shows what is missing for the ones that cannot answer. The creation journeys (ticket 8) run a script, a scene plan and a dossier research once per text provider, a picture once per picture provider, and transcription, music and narration once by Google. Costs and Jobs are checked for the provider and route that answered, and for a plan request at US$ 0 with its *API value*.
- **Capture run** (ticket 13). Its environment gains an OpenAI key. It makes one call per new kind of call, at the shortest length each accepts and with the model the choice defaults to, and the plan cassettes stay *written* (a runner signs in to nobody's plan):

  | Provider | What it captures | Estimate |
  | --- | --- | ---: |
  | OpenAI (GPT-6.2 Sol at US$ 2 / 10 per million tokens; GPT Image 2.6) | Text: the call kinds a text provider is asked for, at the shortest lengths; one research with web search; two pictures on GPT Image 2.6 Sunburst · Standard, one with a reference; the key check | US$ 2–3 |
  | Google Gemini, new calls | The same text call kinds on Gemini 4 (no research: Google is not offered for it); one Nano Banana 3 picture; one minute of transcription; one Lyria track; one narration part with its transcription | US$ 1–2 |
  | Live-judgment extras | A full script and scene plan, and a dossier check, by each of the two new text providers | US$ 1–2 |
  | **Added to one capture run** | | **About US$ 4–7** |

- **Live judgment.** Bardo's templates were tuned on Claude. For each other text provider the reviewers judge, from the capture run's evidence, the tasks a video is built on: the script against its template and brief, the scene plan against its narration, the dossier check against its entries. A provider that fails one gets a bug issue naming the template.
- **What stays with a person.** Signing in to a plan on its provider's own page and one real plan request each (Claude plan through Claude Code, ChatGPT plan through *Sign in with ChatGPT*, Google AI plan through the Antigravity command line): one short item each on the manual list (M09 to M11).
- **Secret gate.** The shapes of an OpenAI key and of the ChatGPT plan's ID token (a signed JWT, whose signature Bardo verifies) join the values and shapes it searches for. Bardo knows no shape for the plan's access and refresh tokens (its sign-in treats them as opaque), so the gate finds them by value only; the capture runner never holds one. OpenAI's request, response and call ids, its organization and project ids, and Gemini's file names and upload sessions are replaced by placeholders first.
- **Index leads (#672, ADR-0063).** Firecrawl's two index lookups and its key check are free calls on a key the capture run does not hold, so their cassettes stay *written* from the fixtures of #671 and #672 (a lookup in each index, the key check, and the refusals for payment, too many requests and an outage) and add nothing to the estimate. The setup journey seeds a Firecrawl key and walks the card, its *Test* and the two switches; the creation journey's dossier research shows the lookup line, nothing in Costs and a run that finishes when an index refuses. The with and without comparison on a real key is an optional row of the capture run.
- **As built (#576, #531).** The coverage above is data in the catalog. Every choice the code offers past the audit (each text provider and route, research by OpenAI, each picture provider, transcription, music and narration by Google) is a `[[choice]]` that names its checks (new ones from S7.347 and S12.941, and the real-key, real-plan and Windows checks its slices filed on #233 and #239) and its cassettes. The guard fails when the code offers a choice the catalog lacks, when a captured cassette is in no capture row or in two, when the rows do not add up to the table above, and when a secret shape does not match its sample. Video analysis by OpenAI, offered since #588, has no choice of its own: its checks are S7.384 to S7.388 and S12.949 to S12.952, its price is under `since-the-audit`. The ChatGPT plan's journey and manual item run since #590 turned its route on.

## When it runs

The order, from 2026-12-22:

1. **The build queue ends**: Highlights, run ahead, the video styles and the rest. *Done.*
2. **The full review of the app (#726)**, on Claude Opus 5.6: how every place looks and handles, and how the work flows from the idea to the published post. Its findings become issues. *Done.*
3. **Those issues are built.** Screens and steps may change, some of them a lot. *Done (#851).*
4. **The checks are read again** (*done on 2026-12-31*) against what was built: each audit row, slices' file and manual item whose screen or step changed is corrected, retired or added to. A slice of the review does it for what it changes, by the rule of *Checks that come with a slice*; one sweep before the journeys takes the rest, #726's list as its start. The capture rows and their estimate are read again too, since the review may change a prompt, a model or a default.
5. **The journeys, the capture run, calibration and the pass**, then the manual regression (#226).

| Phase | When |
| --- | --- |
| Spike (driver and tree), replay transport, catalog, runner, hardware kit | Now: they touch `crates/e2e`, the network seam and the workflows, not the screens the feature slices change, and they spend nothing |
| Journeys | Once the runner and the replay transport exist: they are written once, against the screens that ship |
| Capture run | With the pass, when the journeys are written, only test issues are left and the accounts are funded (credits expire, some within 30 days, so they are bought then and not before): it is the first real-key spend, and it should record the providers as the shipped app calls them |
| Calibration and the pass | When only test issues are left in the queue |

## Not in this plan

- Driving a person's own computer, in any form.
- Real posts from CI to the networks.
- GPU checks on CI (the runner has none), and Windows display scaling at 200% or across two monitors.
- Performance numbers beyond what the look job already measures (idle processor).
- Translating checks: they are written in English, as the issues are.

## Acceptance

- The catalog holds every non-obsolete check with a unique id and a route; the test that guards it is green.
- Every `journey` and `capture` check has a journey; every journey runs green on recordings on `windows-latest`; every `live-judgment` check has a verdict from the capture run's evidence.
- Reviewers pass calibration (at least 90% of planted defects caught, at most 5% false failures).
- One full pass ran: every check routed to a journey, the capture run or live judgment has a verdict, and every check left to a person is on the live or hardware list; every failure has a bug issue with its pictures; the verdict table is on the tracking issue and in `docs/qa/`.
- The golden video was made from its brief, judged, and kept with Bardo's own videos for 90 days.
- Every `[[line]]` of the catalog is built or dropped, every check in it has a verdict, and the three gaps that need their own tooling (sound in files, moved clocks, folders with accents) ran.
- The golden highlights were made and judged.
- The full review (#726) is closed, its issues are built, and the checks were read again after them, before the first journey.
- What is left to a person is `e2e/qa/manual.toml` and nothing else; #226 shows the same list.
- When this holds, two kinds of issue are open: this plan's (#527 and its tickets, closing) and the manual regression (#226).

## Tickets

In order; each is one pull request unless it says otherwise.

1. **Spike: drive the GPUI window through UI Automation on a Windows runner.** FlaUI from .NET 8 against the showcase build: tree coverage on eight busy places, `SendInput` under WARP, a 30-step journey's time (to size shards), screen recording, whether the runner's desktop can be made larger than 1024 × 768, whether a display's scale can be changed without signing out, whether an ABNT2 layout can be loaded and typed on; and the computer-use pilot (Claude and OpenAI on the same three journeys and ten planted defects, about US$ 5–10, needing both keys in the `qa-capture` environment). Report in `docs/spikes/ui-automation.md`: all but the pilot is answered; the pilot waits until it is approved and the accounts are funded.
2. **Accessible names and roles for every kit control** (done, #529; needed because the spike found 261 of 387 controls missing or without a name): roles and names where the tree lacks them, from the report's list; a `ui` test that walks the tree of each place and fails on an unnamed interactive node, and on a control that is not in the tree.
3. **Replay transport and cassettes:** list every outgoing path (the `UreqTransport` call sites, the banks' `Wire`, the updater) and route them through one chooser; `qa-replay` feature, cassette format, matching, unmatched-request failure, seeded from the existing fixtures with *captured* or *written* marked; the release build test.
4. **Check catalog** (done, #531): `e2e/qa/checks.toml` from the audits, their 322 rewrites and new ids, the guard test, and the new rule for slices (checks go to the catalog). It took in both audits, the file of the providers added after them and the slices' files, with their guards.
5. **QA runner and workflow:** the .NET runner, the journey format, evidence packs, a step that waits for a result it names and not only for a still picture, `qa.yml` on `qa/**` pushes, retention as above, the run's summary.
6. **Journeys: shell, look, tours, guide and Ask Bardo** (session 12, the biggest).
7. **Journeys: ideas, research, themes, performance and metrics** (sessions 3 and 11, app side).
8. **Journeys: creation** (sessions 3 and 7: narrators, world, styles, dossier, script, narration, scenes, clips, music, ads; Highlights from the source to the batch; every provider failing, every job interrupted).
9. **Journeys: editing, render and export** (sessions 4, 8 and 9; sound measured in files; long videos and a full disk). The cut of a highlight went to item 29.
10. **Journeys: publishing, app side** (sessions 5, 6 and 10 on recorded network answers; a batch of highlights; a clock the QA build can move).
11. **Journeys: setup, update, backup and close-out** (sessions 1 and 13, joining the installer and app jobs; profiles of each release since 0.6.0; the first day; addresses against the privacy policy; an account with accents).
12. **Journeys: performance capture without a graphics card** (session 14's processor parts).
13. **Capture run:** `qa-capture.yml`, the golden video and its brief, the golden highlights and their source, the rates read again, the table of what each account should have billed, the environment, placeholders and the secret gate, the cassette pull request, contract-check issues, evidence for the *live-judgment* checks. Built early, run with the pass; needs the keys.
14. **Reviewer protocol and calibration:** the pack format reviewers read, `docs/qa/reviewer.md` and `docs/qa/coordinator.md`, the verdict file, the `qa-plant` build and its planted defects, the calibration run.
15. **The pass:** run, review, file bugs, write the verdict table, close the regression issues.
16. **The manual regression's kit:** `bardo-hardware-kit.zip` and its workflow (`e2e/kit/`), and #226 printed again from `manual.toml` just before the pass.
17. *(Optional, after the pass)* **Exploratory agent** on the runner.
18. **Journeys: clips and Highlights** (#1036), **19. styles, products and the brief** (#1037), **20. world, narrators, script and narration** (#1038), **21. settings, Jobs, Costs and the shared places** (#1039), **22. characters, objects, sheets and motion guides in Scenes** (#1048), **23. styles, models and help across a video's stages** (#1049), **24. what is left of Capture** (#1073), **25. 3D scenes** (#1072), **26. what the last fixes added** (#1079), **27. channels** (#1053), **28. run ahead to the post, a batch of highlights and the loose ad** (#1054), **29. a highlight's cut, framing, text, voice and languages** (#1056).

Items 6 and 8 had two thirds of the checks between them, over every screen. Item 6 keeps what its line names; the rest went by place to the journey items above and to items 18 to 24, so that two groups never write journeys for the same screen. The dossier went to item 7, item 8 keeps the scenes. Items 27 and 28 came out of item 10 the same way. Item 9 gave its checks of highlights to item 29. The `ticket` of each check in the catalog is what counts.
