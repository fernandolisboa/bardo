# Regression checks audit, December 2026

- Date: 2026-12-12
- Scope: every checkbox of the regression pass #226, in its session issues #227 to #240, bodies and comments, as they stood on 2026-12-12
- Plan this feeds: `docs/spec/ai-qa.md`
- Later: the checks filed after it are in `docs/qa/regression-audit-2026-12-22.csv` (same columns, full text); every check of both is in the catalog, `e2e/qa/checks.toml`, which is what holds from then on (*Since the audit*, at the end); `e2e/qa/manual.toml` replaces the two lists of what stays with a person
- Read again on 2026-12-31, after the full review of the app (#726): 112 checks here and 38 of the later file went from valid to rewrite, because the app names or places something otherwise today. The tables below count the audit as it was made on 2026-12-12; the CSV holds each check's class and reason as of the second reading (1,149 valid, 278 to rewrite, 28 obsolete here; 315, 44 and 9 in the later file)
- Per-check table: `docs/qa/regression-audit-2026-12.csv` (the `text` column holds the first 220 characters of each check and `group` the first 110 of its heading; the issues hold the full text)

## How the checks were read

Each checkbox was taken from the issue body and from every comment of its session. A check copied from a comment into the body counts once. Then:

- **Obsolete**: the screen or control it checks is gone, and a newer check covers what is left of it. Named one by one below.
- **Rewrite**: still worth checking, but the text names something that changed (the Workspace and Studio layouts, retired by #395; the header tour buttons, the Guide menu and most info marks, replaced by #399 and #402; the Personas and Projects screens, now Narrators and Videos), is pinned to the 0.1.x and 0.2.0 releases, has no step id, or shares its id with a different check.
- **Valid**: nothing known contradicts it. A valid check is still read against `main` again when its journey is written (`docs/spec/ai-qa.md`, *Journeys*).

Each check also has a proposed **route**, the way the AI pass gets evidence for it:

| Route | Meaning |
| --- | --- |
| journey | A scripted journey drives the installed app on a Windows runner, with every provider answered from recorded responses. |
| capture | Needs a provider's real answer once: the capture run records it, then a journey replays it. |
| real-account | Needs a real network account (connect, post, metrics). The app's side runs as a journey on recorded answers; what happens on the network stays in the short live list. |
| live-judgment | A **Decides** step about how a provider really behaves (cast variety, what a script may say, limits). Judged by reviewers from the evidence of the capture run, which makes those calls for real; a replay proves nothing about it. |
| console | Needs a provider's or network's own console, dashboard or billing page. Stays with a person. |
| person-hardware | Needs hardware or a judgment the runner cannot give (a graphics card, Windows display scaling, a second monitor, sound, sleep, the taskbar). Stays in the short manual list. |
| ci | Already checked in full by the Windows end-to-end workflow (`e2e/README.md`); kept in the old pass only as a sample for #166's comparison, which this plan drops. |

The CSV's `ci_partial` column marks the checks `e2e/README.md` says Windows CI already checks in part.

Routes come from the check's wording and session and are a first proposal; each journey ticket confirms them.

## Totals

1455 checks: **1261 valid**, **166 to rewrite**, **28 obsolete**. Not one was ticked yet.

| Session | Issue | Checks | Valid | Rewrite | Obsolete | journey | capture | live-judgment | real-account | console | person-hardware | ci |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| S1 Setup and update | #227 | 14 | 8 | 6 | 0 | 9 | 0 | 0 | 0 | 1 | 3 | 1 |
| S2 Preview and GPU | #228 | 16 | 16 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 16 | 0 |
| S3 Keys and test project | #229 | 40 | 35 | 2 | 3 | 11 | 15 | 4 | 0 | 4 | 2 | 1 |
| S4 Editor first look | #230 | 9 | 9 | 0 | 0 | 7 | 0 | 0 | 0 | 0 | 2 | 0 |
| S5 Network connections | #231 | 36 | 35 | 1 | 0 | 0 | 0 | 0 | 32 | 4 | 0 | 0 |
| S6 Start the clocks | #232 | 1 | 1 | 0 | 0 | 0 | 0 | 0 | 1 | 0 | 0 | 0 |
| S7 Creation in depth | #233 | 305 | 232 | 73 | 0 | 74 | 166 | 52 | 0 | 10 | 3 | 0 |
| S8 Editing in depth | #234 | 50 | 48 | 2 | 0 | 42 | 0 | 1 | 0 | 0 | 7 | 0 |
| S9 Render and export | #235 | 9 | 9 | 0 | 0 | 7 | 0 | 0 | 0 | 0 | 1 | 1 |
| S14 Performance capture | #236 | 90 | 88 | 2 | 0 | 0 | 55 | 1 | 0 | 4 | 30 | 0 |
| S10 Publishing in depth | #237 | 80 | 78 | 2 | 0 | 0 | 0 | 0 | 74 | 1 | 4 | 1 |
| S11 Metrics and ranking | #238 | 43 | 43 | 0 | 0 | 0 | 0 | 0 | 42 | 1 | 0 | 0 |
| S12 Shell, look, tours, guide | #239 | 742 | 641 | 76 | 25 | 697 | 0 | 0 | 0 | 2 | 17 | 1 |
| S13 Close-out | #240 | 20 | 18 | 2 | 0 | 15 | 0 | 0 | 2 | 1 | 1 | 1 |
| **All** | | **1455** | **1261** | **166** | **28** | **862** | **236** | **58** | **151** | **28** | **86** | **6** |

## Obsolete checks

To strike from their session issues once the plan is accepted. Nothing was closed or edited by this audit.

| Check | Issue | Group | Why, and what covers it now |
| --- | --- | --- | --- |
| S3.26 | #229 | Clips: one of each, with the decision checks | Veo models retired by Google (2026-10-22); Google clips are Gemini Omni only (#298), checked by S7.94-S7.95 |
| S3.27 | #229 | Clips: one of each, with the decision checks | Veo models retired by Google (2026-10-22); Gemini Omni only since #298, S7.94-S7.95 |
| S3.28 | #229 | Clips: one of each, with the decision checks | Veo models retired by Google (2026-10-22); Gemini Omni only since #298, S7.94-S7.95 |
| S12.18 | #239 | Workspace (#60) | Workspace layout retired; jobs line and Costs entry now S12.670-S12.671 |
| S12.19 | #239 | Workspace (#60) | Workspace layout retired; sidebar fit now S12.668, S12.677 |
| S12.21 | #239 | Workspace (#60) | Workspace stepper replaced by the stage strip (#399, S12.685, S12.689) |
| S12.23 | #239 | Workspace (#60) | Breadcrumb gone; switcher covered by S12.148-S12.150, S12.672 |
| S12.24 | #239 | Studio (#61) | Studio layout retired (#395); migration covered by S12.641-S12.642 |
| S12.25 | #239 | Studio (#61) | Studio layout retired (#395) |
| S12.28 | #239 | Studio (#61) | Studio top tabs retired; tab row S12.684, S12.689 |
| S12.29 | #239 | Studio (#61) | Studio top tabs retired |
| S12.30 | #239 | Studio (#61) | Studio status bar retired; S12.643, S12.671 |
| S12.32 | #239 | Narrow window and snap (#142, #151, #153). So | Workspace sidebar / Studio two-line tabs retired; narrow shell now S12.672-S12.676 |
| S12.33 | #239 | Narrow window and snap (#142, #151, #153). So | Rail behaviour now S12.673 (Bancada) |
| S12.35 | #239 | Narrow window and snap (#142, #151, #153). So | Studio top bar retired; widening back covered by S12.673, S12.676 |
| S12.36 | #239 | Narrow window and snap (#142, #151, #153). So | Two tour buttons replaced by one help button (#399, S12.682, S12.680) |
| S12.48 | #239 | Screen tours (#107–#111, #129) | Header tour buttons with New replaced by the help menu (#399, S12.682) |
| S12.49 | #239 | Screen tours (#107–#111, #129) | Header tour buttons replaced by the help menu (#399, S12.682) |
| S12.160 | #239 | #334: navigation by project (PR #346) | Studio layout retired (#395) |
| S12.290 | #239 | #366: Video summary, settings popup, collapsi | Studio layout retired (#395); figures now in the one-line header facts (#399) |
| S12.444 | #239 | Learn a style from a YouTube link (#386, PR # | Duplicate numbering: #386 group renumbered as S12.468-S12.475 |
| S12.445 | #239 | Learn a style from a YouTube link (#386, PR # | Duplicate numbering: #386 group renumbered as S12.468-S12.475 |
| S12.446 | #239 | Learn a style from a YouTube link (#386, PR # | Duplicate numbering: #386 group renumbered as S12.468-S12.475 |
| S12.447 | #239 | Learn a style from a YouTube link (#386, PR # | Duplicate numbering: #386 group renumbered as S12.468-S12.475 |
| S12.448 | #239 | Learn a style from a YouTube link (#386, PR # | Duplicate numbering: #386 group renumbered as S12.468-S12.475 |
| S12.449 | #239 | Learn a style from a YouTube link (#386, PR # | Duplicate numbering: #386 group renumbered as S12.468-S12.475 |
| S12.450 | #239 | Learn a style from a YouTube link (#386, PR # | Duplicate numbering: #386 group renumbered as S12.468-S12.475 |
| S12.451 | #239 | Learn a style from a YouTube link (#386, PR # | Duplicate numbering: #386 group renumbered as S12.468-S12.475 |

## Checks to rewrite

A check can have more than one reason, so the sections below overlap: their counts add up to more than the checks to rewrite.

### Changed by the redesign (21)

| Check | Issue | What changed |
| --- | --- | --- |
| S7.118 | #233 | Veo is retired, use a fixed-length model that is still offered (Gemini Omni, Kling) |
| S12.17 | #239 | Workspace layout retired (#395), navigation now S12.668-S12.678 |
| S12.20 | #239 | Workspace stepper replaced by the stage strip (#399, S12.685) |
| S12.22 | #239 | Scene grid replaced by table/gallery (#395, #401: S12.644-S12.647, S12.712-S12.723) |
| S12.26 | #239 | Studio scenes table replaced, keys now S12.645, S12.664 |
| S12.27 | #239 | Studio layout retired, keyboard in fields stays in S12.645/S12.664 |
| S12.34 | #239 | editor at 640 px: the top bar and Jobs placement changed with the title bar jobs line (#398) |
| S12.41 | #239 | welcome tour now has nine steps in Bancada (#399, S12.688), drop the two-layout run |
| S12.46 | #239 | the Guide menu is now the help button menu (#399, S12.682) |
| S12.50 | #239 | place names changed (Ideas, Videos, Narrators, World, Styles) and one interface style |
| S12.51 | #239 | Costs in Workspace no longer exists, Bancada lights the Costs entry |
| S12.56 | #239 | the setting is now called Hints (#399, S12.688), New marks live on the help button |
| S12.59 | #239 | info marks stay only where money, irreversible steps or network rules apply (#402), most are field hints now |
| S12.124 | #239 | the Products info mark changed with the forms in groups (#402) |
| S12.147 | #239 | only one interface style now, drag area checked by S12.672 |
| S12.154 | #239 | Navigation order changed by #398 (S12.668), Jobs moved to the title bar |
| S12.161 | #239 | welcome tour steps renumbered (nine steps, #399) |
| S12.284 | #239 | the one-line header (#399) shows the video facts, the chip summary may differ |
| S12.287 | #239 | the collapse chevron sits in the new header, re-check where it is |
| S12.292 | #239 | one interface style now, header fit at 640 px is S12.680 |
| S12.294 | #239 | tours now start from the help menu |

### Names retired UI (76)

| Names | Checks |
| --- | --- |
| both layouts | S7.90, S14.47, S10.67, S12.01, S12.50, S12.67, S12.95, S12.131, S12.137, S12.147, S12.180, S12.213, S12.223, S12.292, S12.306, S12.379, S12.397, S12.555, S12.564, S12.575, S12.583, S12.601, S12.606, S12.615, S12.618, S12.622, S12.628, S13.05 |
| guide menu | S12.43, S12.46, S12.432, S12.582, S12.678 |
| new persona | S12.204 |
| offer tours on new screens | S12.56 |
| personas | S7.06, S7.37, S14.63 |
| projects | S3.02, S7.09, S7.11, S7.157, S12.17, S12.122, S12.148, S12.396 |
| scene grid | S12.22 |
| studio | S12.69, S12.90, S12.234, S12.272, S12.320 |
| tour this stage | S12.97, S12.454 |
| workspace | S1.03, S5.06, S12.37, S12.66, S12.41, S12.51, S12.72, S12.74, S12.81, S12.92, S12.99, S12.107, S12.113, S12.119, S12.145, S12.191, S12.202, S12.246, S12.257, S12.264, S12.282, S12.353 |

### Pinned to an old release (14)

| Check | Issue | What changed |
| --- | --- | --- |
| S1.01 | #227 | pinned to an old release: v0.1.1 |
| S1.14 | #227 | pinned to an old release: v0.1.1 |
| S1.03 | #227 | pinned to an old release: v0.1.1 |
| S1.04 | #227 | pinned to an old release: 0.2.0 |
| S1.06 | #227 | pinned to an old release: 0.2.0 |
| S1.08 | #227 | pinned to an old release: 0.2.0 |
| S3.09 | #229 | pinned to an old release: v0.1.0 |
| S7.56 | #233 | pinned to an old release: 0.1.1 |
| S8.43 | #234 | pinned to an old release: 0.1.1 |
| S8.50 | #234 | pinned to an old release: 0.1.1 |
| S10.68 | #237 | pinned to an old release: 0.1.1 |
| S12.66 | #239 | pinned to an old release: 0.2.0 |
| S12.67 | #239 | pinned to an old release: 0.2.0 |
| S13.14 | #240 | pinned to an old release: v0.2.0 |

### Id shared with a different check (24)

12 ids are each used by two different checks (24 checks).

| Id | Issue | Groups that use it |
| --- | --- | --- |
| S7.91 | #233 | Clip costs from acceptance (#265), with a Higgsfie / Scenes that follow one another (#258), with real C |
| S7.92 | #233 | Clip costs from acceptance (#265), with a Higgsfie / Scenes that follow one another (#258), with real C |
| S7.93 | #233 | Clip costs from acceptance (#265), with a Higgsfie / Scenes that follow one another (#258), with real C |
| S7.94 | #233 | Retired Google models (#298), with a Gemini key an / Scenes that follow one another (#258), with real C |
| S7.95 | #233 | Retired Google models (#298), with a Gemini key an / Scenes that follow one another (#258), with real C |
| S7.104 | #233 | A paid request that got no answer (#266), with rea / Visual styles (#259) |
| S7.105 | #233 | A paid request that got no answer (#266), with rea / Visual styles (#259) |
| S7.106 | #233 | A paid request that got no answer (#266), with rea / Visual styles (#259) |
| S7.107 | #233 | A paid request that got no answer (#266), with rea / Visual styles (#259) |
| S7.108 | #233 | A paid request that got no answer (#266), with rea / Visual styles (#259) |
| S7.109 | #233 | A paid request that got no answer (#266), with rea / Visual styles (#259) |
| S12.171 | #239 | Archive and delete (#336, PR #349) / Windows checks for #335 (project folders on disk, |

### No step id (43)

| Issue | Group | Checks |
| --- | --- | ---: |
| #233 | Learned style in the prompts (#383) | 4 |
| #233 | Reference video analysis on Gemini (#384, PR #430) | 10 |
| #233 | Ask Bardo: asking Claude (#421, PR #431) | 6 |
| #233 | Writing a learned style from its analyses (#385, PR #447) | 5 |
| #233 | Ask Bardo in the Guide (#422, PR #448) | 11 |
| #233 | Learn a style from a YouTube link (#386, PR #450) | 7 |

## What stays with a person: the candidates

The checks below are the raw material of the two manual lists (`docs/spec/ai-qa.md`, *What stays with a person*). Ticket 16 groups them; every grouped item names the ids it covers.

### Hardware and Windows (person-hardware)

- **Graphics card, encoders, vision models** (23): S1.13, S2.01, S2.02, S2.07, S2.11, S2.12, S2.13, S2.14, S2.15, S2.16, S2.17, S4.08, S4.09, S9.02, S14.15, S14.16, S14.25, S14.27, S14.49, S14.72, S14.73, S12.651, S13.03
- **Display scaling, monitors, sharpness** (17): S2.06, S8.25, S8.33, S10.51, S12.05, S12.08, S12.10, S12.38, S12.42, S12.65, S12.69, S12.74, S12.81, S12.99, S12.113, S12.119, S12.689
- **Sound** (6): S7.02, S7.03, S8.26, S8.35, S14.26, S14.32
- **Taskbar, Alt+Tab, Explorer, SmartScreen, Remote Desktop** (4): S1.01, S1.09, S12.04, S12.07
- **Sleep, sign-out, screen reader and the rest** (36): S2.03, S2.04, S2.18, S2.19, S2.20, S3.20, S3.41, S7.26, S8.03, S8.21, S8.28, S14.12, S14.13, S14.14, S14.17, S14.18, S14.19, S14.20, S14.21, S14.22, S14.23, S14.24, S14.28, S14.29, S14.30, S14.31, S14.33, S14.74, S14.75, S14.76, S14.78, S14.89, S10.31, S10.38, S10.44, S12.685

### Provider and network consoles (console)

S1.12, S3.02, S3.18, S3.31, S3.38, S5.02, S5.04, S5.28, S5.33, S7.51, S7.53, S7.25, S7.93, S7.106, S7.113, S7.135, S7.142, S7.154, S7.225, S14.60, S14.67, S14.83, S14.84, S10.58, S11.02, S12.249, S12.251, S13.15

### Live networks (real-account), by session

- **S5 Network connections** (32): S5.01, S5.03, S5.05, S5.06, S5.07, S5.08, S5.10, S5.11, S5.12, S5.13, S5.14, S5.16, S5.17, S5.18, S5.19, S5.20, S5.21, S5.23, S5.24, S5.25, S5.26, S5.27, S5.30, S5.31, S5.32, S5.35, S5.36, S5.37, S5.38, S5.39, S5.40, S5.41
- **S6 Start the clocks** (1): S6.01
- **S10 Publishing in depth** (74): S10.01, S10.02, S10.03, S10.04, S10.05, S10.06, S10.07, S10.08, S10.09, S10.10, S10.11, S10.12, S10.13, S10.14, S10.15, S10.68, S10.69, S10.70, S10.71, S10.72, S10.73, S10.74, S10.75, S10.76, S10.77, S10.78, S10.79, S10.80, S10.16, S10.17, S10.18, S10.19, S10.20, S10.21, S10.22, S10.23, S10.24, S10.25, S10.26, S10.27, S10.28, S10.29, S10.30, S10.32, S10.33, S10.34, S10.35, S10.39, S10.40, S10.41, S10.42, S10.45, S10.46, S10.47, S10.48, S10.49, S10.50, S10.52, S10.53, S10.54, S10.55, S10.56, S10.57, S10.59, S10.60, S10.61, S10.62, S10.63, S10.64, S10.65, S10.66, S10.67, S10.81, S10.82
- **S11 Metrics and ranking** (42): S11.01, S11.03, S11.04, S11.05, S11.06, S11.07, S11.08, S11.09, S11.10, S11.11, S11.12, S11.13, S11.14, S11.15, S11.16, S11.17, S11.18, S11.19, S11.20, S11.21, S11.22, S11.23, S11.24, S11.25, S11.26, S11.27, S11.28, S11.29, S11.30, S11.31, S11.32, S11.33, S11.34, S11.35, S11.36, S11.37, S11.38, S11.39, S11.40, S11.41, S11.42, S11.43
- **S13 Close-out** (2): S13.06, S13.18

The app's side of each of these runs as a journey on recorded network answers. Most of those recordings were written from the networks' documentation (`crates/publish/tests/fixtures`), not captured, so the pass report flags these checks as resting on written recordings; only the live list proves the network side.

## Other open test issues

- **#166** (Windows-only checks in CI): its classification of the old 377-step script is superseded by this audit and the plan; the CI it built (installer, app, look, media jobs) is the base the plan extends. It closes when the plan's tracking issue takes its place.
- **#207** (Project screen at 640 × 600, Format runs off the edge in Workspace, scene list collapses in Studio): both layouts are gone since #395; the narrow window is now covered by S12.672 to S12.676 and S12.646. It can close as not planned once a Bancada journey at 640 × 600 passes.

## Since the audit

This page and the two CSV files are the record of what was read. The catalog (`e2e/qa/checks.toml`, #531) took every living check in, those to rewrite with their new text, and lists the obsolete ones under `retired`. The tables above keep the ids of the day; where one was shared, the table below has the new ones (S7.94-S7.95 of the retired Google models are S7.415-S7.416).

### New ids

The 12 ids that two checks shared are retired and each check has its own; the 43 checks without an id took S7.434 to S7.476. The CSV's `check` column holds the new ids.

| Shared id | Now |
| --- | --- |
| S7.91 | S7.412, S7.417 |
| S7.92 | S7.413, S7.418 |
| S7.93 | S7.414, S7.419 |
| S7.94 | S7.415, S7.420 |
| S7.95 | S7.416, S7.421 |
| S7.104 | S7.422, S7.428 |
| S7.105 | S7.423, S7.429 |
| S7.106 | S7.424, S7.430 |
| S7.107 | S7.425, S7.431 |
| S7.108 | S7.426, S7.432 |
| S7.109 | S7.427, S7.433 |
| S12.171 | S12.993, S12.994 |

### Routes corrected

The catalog holds the route that is right; the CSV files keep the one each audit gave.

| Checks | Route now | Ticket | Why |
| --- | --- | --- | --- |
| S3.35-S3.37, S3.39, S3.40, S3.42, S7.224 | real-account | #538 | The audit sent the Higgsfield plan to the capture run, but a runner signs in to nobody's plan. The app's side is a journey on written answers; the plan itself is M12. |
| S14.61-S14.66, S14.68-S14.71 | journey | #539 | The audit sent BytePlus to the capture run, which leaves BytePlus out: written answers, and M15 if it is ever funded. |
| S3.20, S7.02, S7.26 | live-judgment | #540 | The capture run makes the file; joins, words, loudness and vocals are measured in it. M17 listens again. |
| S3.31, S7.53, S7.225 | journey | #535 | The replay counts the requests a closed and reopened Bardo sends. M20 looks once at a real provider's list. |
| S2.04 | journey | #536 | The runner has Media Foundation, and the QA build can hide it, so both answers are seen. |
| S8.03, S8.21, S8.28 | journey | #536 | The runner loads the Brazilian ABNT2 layout and sends its scan codes, dead keys included. |
| S8.35 | journey | #536 | The runner has no sound device, which is the case the check asks for. |
| S9.02 | journey | #536 | The QA build makes the chosen encoder fail half-way. |
| S12.04, S12.07, S12.685 | journey | #533 | Edges, corners, the taskbar button and the stage strip are on the runner's desktop; its picture takes the taskbar in. The part about monitors is M06. |
| S14.12-S14.14, S14.17, S14.18, S14.20-S14.26, S14.28-S14.32, S14.89 | journey | #539 | The analysis and the control video run on the processor, on a recording with a free license; the card changes how long they take, not what they show. |
| S7.03 | journey | #535 | A sample played again is free: the replay sees no request. |
| S12.249, S12.251 | journey | #538 | The replay sees which key each request carries, the project's or the app's. |
| S5.06, S5.12-S5.14, S5.19, S5.20, S5.25-S5.27, S5.31, S5.32 | journey | #537 | What Bardo does with a refusal, a cancel, a missing permission or a busy port: written answers and a program holding the port. |
| S10.02, S10.05-S10.09, S10.17, S10.18, S10.21, S10.23-S10.26, S10.28, S10.30, S10.32, S10.40-S10.42, S10.45, S10.47, S10.48, S10.55, S10.56, S10.59, S10.61, S10.62, S10.67-S10.75, S10.78, S10.80-S10.82 | journey | #537 | Reviews, limits, interruptions, lost answers and a crash at the due time, on written answers and a clock the QA build can move. An answer a network gives differently in real life shows as an unexpected answer in session E. |
| S11.03-S11.06, S11.12, S11.17, S11.19-S11.21, S11.25-S11.34, S11.36, S11.37, S11.39-S11.43 | journey | #534 | How Bardo shows, keeps and ranks by numbers it was given: written answers with hidden, missing, refused and deleted posts. |
| S13.06 | journey | #538 | A backup with a scheduled post and the agent running needs no network. |
