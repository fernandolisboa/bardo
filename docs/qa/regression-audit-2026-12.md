# Regression checks audit, December 2026

- Date: 2026-12-12
- Scope: every checkbox of the regression pass #226, in its session issues #227 to #240, bodies and comments, as they stood on 2026-12-12
- Plan this feeds: `docs/spec/ai-qa.md`
- Per-check table: `docs/qa/regression-audit-2026-12.csv`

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
| person-hardware | Needs hardware or a judgment the runner cannot give (a graphics card, Windows display scaling, a second monitor, sound, sleep, the taskbar). Stays in the short manual list. |

Routes come from the check's wording and session and are a first proposal; each journey ticket confirms them.

## Totals

1455 checks: **1265 valid**, **159 to rewrite**, **31 obsolete**. Not one was ticked yet.

| Session | Issue | Checks | Valid | Rewrite | Obsolete | journey | capture | real-account | person-hardware |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| S1 Setup and update | #227 | 14 | 8 | 6 | 0 | 10 | 0 | 1 | 3 |
| S2 Preview and GPU | #228 | 16 | 16 | 0 | 0 | 0 | 0 | 0 | 16 |
| S3 Keys and test project | #229 | 40 | 36 | 4 | 0 | 17 | 22 | 0 | 1 |
| S4 Editor first look | #230 | 9 | 9 | 0 | 0 | 7 | 0 | 0 | 2 |
| S5 Network connections | #231 | 36 | 35 | 1 | 0 | 0 | 0 | 36 | 0 |
| S6 Start the clocks | #232 | 1 | 1 | 0 | 0 | 0 | 0 | 1 | 0 |
| S7 Creation in depth | #233 | 305 | 234 | 71 | 0 | 75 | 228 | 0 | 2 |
| S8 Editing in depth | #234 | 50 | 48 | 2 | 0 | 44 | 0 | 0 | 6 |
| S9 Render and export | #235 | 9 | 9 | 0 | 0 | 8 | 0 | 0 | 1 |
| S14 Performance capture | #236 | 90 | 88 | 2 | 0 | 0 | 60 | 0 | 30 |
| S10 Publishing in depth | #237 | 80 | 76 | 4 | 0 | 0 | 0 | 76 | 4 |
| S11 Metrics and ranking | #238 | 43 | 42 | 1 | 0 | 0 | 0 | 43 | 0 |
| S12 Shell, look, tours, guide | #239 | 742 | 645 | 66 | 31 | 686 | 0 | 0 | 25 |
| S13 Close-out | #240 | 20 | 18 | 2 | 0 | 16 | 0 | 3 | 1 |
| **All** | | **1455** | **1265** | **159** | **31** | **863** | **310** | **160** | **91** |

## Obsolete checks

To strike from their session issues once the plan is accepted. Nothing was closed or edited by this audit.

| Check | Issue | Group | Why, and what covers it now |
| --- | --- | --- | --- |
| S12.17 | #239 | Workspace (#60) | Workspace layout retired (#395); navigation now S12.668-S12.678 |
| S12.18 | #239 | Workspace (#60) | Workspace layout retired; jobs line and Costs entry now S12.670-S12.671 |
| S12.19 | #239 | Workspace (#60) | Workspace layout retired; sidebar fit now S12.668, S12.677 |
| S12.20 | #239 | Workspace (#60) | Workspace stepper replaced by the stage strip (#399, S12.685) |
| S12.21 | #239 | Workspace (#60) | Workspace stepper replaced by the stage strip (#399, S12.685, S12.689) |
| S12.22 | #239 | Workspace (#60) | Scene grid replaced by table/gallery (#395, #401: S12.644-S12.647, S12.712-S12.723) |
| S12.23 | #239 | Workspace (#60) | Breadcrumb gone; switcher covered by S12.148-S12.150, S12.672 |
| S12.24 | #239 | Studio (#61) | Studio layout retired (#395); migration covered by S12.641-S12.642 |
| S12.25 | #239 | Studio (#61) | Studio layout retired (#395) |
| S12.26 | #239 | Studio (#61) | Studio scenes table replaced; keys now S12.645, S12.664 |
| S12.27 | #239 | Studio (#61) | Studio layout retired; keyboard in fields stays in S12.645/S12.664 |
| S12.28 | #239 | Studio (#61) | Studio top tabs retired; tab row S12.684, S12.689 |
| S12.29 | #239 | Studio (#61) | Studio top tabs retired |
| S12.30 | #239 | Studio (#61) | Studio status bar retired; S12.643, S12.671 |
| S12.32 | #239 | Narrow window and snap (#142, #151, #153). So | Workspace sidebar / Studio two-line tabs retired; narrow shell now S12.672-S12.676 |
| S12.33 | #239 | Narrow window and snap (#142, #151, #153). So | Rail behaviour now S12.673 (Bancada) |
| S12.35 | #239 | Narrow window and snap (#142, #151, #153). So | Studio top bar retired; widening back covered by S12.673, S12.676 |
| S12.36 | #239 | Narrow window and snap (#142, #151, #153). So | Two tour buttons replaced by one help button (#399, S12.682, S12.680) |
| S12.48 | #239 | Screen tours (#107–#111, #129) | Header tour buttons with New replaced by the help menu (#399, S12.682) |
| S12.49 | #239 | Screen tours (#107–#111, #129) | Header tour buttons replaced by the help menu (#399, S12.682) |
| S12.154 | #239 | #334: navigation by project (PR #346) | Navigation order changed by #398 (S12.668); Jobs moved to the title bar |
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

### Changed by the redesign (13)

| Check | Issue | What changed |
| --- | --- | --- |
| S12.34 | #239 | editor at 640 px: the top bar and Jobs placement changed with the title bar jobs line (#398) |
| S12.41 | #239 | welcome tour now has nine steps in Bancada (#399, S12.688), drop the two-layout run |
| S12.46 | #239 | the Guide menu is now the help button menu (#399, S12.682) |
| S12.50 | #239 | place names changed (Ideas, Videos, Narrators, World, Styles) and one interface style |
| S12.51 | #239 | Costs in Workspace no longer exists, Bancada lights the Costs entry |
| S12.56 | #239 | the setting is now called Hints (#399, S12.688), New marks live on the help button |
| S12.59 | #239 | info marks stay only where money, irreversible steps or network rules apply (#402), most are field hints now |
| S12.147 | #239 | only one interface style now, drag area checked by S12.672 |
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
| offer tours on new screens | S12.56 |
| personas | S7.06, S7.37, S14.63 |
| projects › | S7.11, S12.396 |
| studio | S3.02, S3.05, S3.27, S7.233, (no id), S10.04, S10.12, S11.08, S12.69, S12.90, S12.234, S12.272, S12.320 |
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

## Other open test issues

- **#166** (Windows-only checks in CI): its classification of the old 377-step script is superseded by this audit and the plan; the CI it built (installer, app, look, media jobs) is the base the plan extends. It closes when the plan's tracking issue takes its place.
- **#207** (Project screen at 640 × 600, Format runs off the edge in Workspace, scene list collapses in Studio): both layouts are gone since #395; the narrow window is now covered by S12.672 to S12.676 and S12.646. It can close as not planned once a Bancada journey at 640 × 600 passes.

