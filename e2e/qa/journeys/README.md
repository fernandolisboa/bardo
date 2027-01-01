# Journeys

A journey is what a user does with Bardo to see one thing work, written as steps in a TOML file. The AI QA (`docs/spec/ai-qa.md`) plays it on a Windows runner against the installed QA build, with real mouse and keyboard input and every provider answered from recordings (`../cassettes/`), and keeps evidence for the checks each step names.

Files here are played by every pass (a push to `qa/pass-N`) and by a pull request that changes them. `../runner/` has the same format and proves the runner itself; its checks (`R.01`…) are not in the catalog. `../calibration/` has it too, with defects put in on purpose to try the reviewers on (`K.01`…). `.github/workflows/qa.yml` is the workflow, `e2e/windows/qa.ps1` one job of it, `crates/e2e/qa-runner` the runner.

## A file

One file is one seed and the journeys on it, in order: a later journey finds what an earlier one made. Bardo opens anew for each journey and is ended after it.

```toml
about = "Palette and search"          # for the report
seed = "showcase"                     # or "empty", or "first-start"
prepare = [["save-keys"]]             # bardo-e2e commands after the seed
cassettes = ["claude-text-quick:2"]   # what answers, tried in this order

[[journey]]
id = "search-by-keyboard"
about = "Opens the search, finds a place and goes there"

[[journey.step]]
do = "Open the search"
press = "ctrl+k"
until = [{ shows = { name = "Search or go to…", role = "edit" } }]
evidence = [{ check = "S12.682", look = true }]
```

| Key of the file | What it does |
| --- | --- |
| `every_look` | `false` for journeys whose result no look changes (a paid call, a render): they run once, in a look that moves on with the file. Otherwise each runs in a light, a dark, a terminal and a high contrast theme, the interface styles turned over them. |
| `window` | `width`, `height` (inner pixels at 100%, 1000 × 700 unless told; times the scale it must fit in 1920 × 1080), `scale` (Windows' display scale, up to 175) and `keyboard` (a layout's id: `00010416` is ABNT2). |
| `minutes` | How long a run takes, where its steps do not tell (a long render): 40 at most, a job's share. |
| `leave_offers` | `true` leaves the tour's offer on screen; the runner puts it away otherwise. |

`first-start` is a Bardo never opened, in the look it chooses itself, so its file has `every_look = false` and no evidence with `look` and no `prepare`.

## A step

At most one action, then what it brings about:

| Action | |
| --- | --- |
| `click`, `double_click`, `right_click`, `hover` | A target (below). |
| `fill = { field, text }` | Clicks the field and replaces what it holds. |
| `type`, `press` | Text for what has the keyboard; keys (`ctrl+k`, `shift+tab`, `f1`). |
| `places` | Keys by where they are on the keyboard (scan codes: `["27", "shift+28", "altgr+03"]`), for a layout. |
| `drag = { from, to }` or `{ from, by = [x, y] }` | |
| `wheel = { over, notches }` | Down when negative. A target out of sight is rolled into view by itself. |
| `choose_file` | Answers Windows' own file window with a path. |
| `resize = [w, h]` | |
| `bardo` | `open`, `close` (its close button) or `kill` (a power cut). With `until`, `close` waits for Bardo's question; the step that answers it waits for `{ closed = true }`. |
| `harness` | A `bardo-e2e` command, with Bardo closed. |

**`until` names the result.** The step ends when all of it holds at once, within `within` seconds (10); with evidence, it must still hold when the picture is taken. When all of it already held before the action it proves nothing, and the runner stops there: name something the step changes. (What held in part is noted in `steps.json`; `bardo` and `harness` steps are not asked.) Only when no machine can tell, `only_the_picture = "why"` takes a changed picture instead; a caret that blinks is no change, an animation is, and so is the highlight under the pointer, which any key puts away.

| Condition | Holds when |
| --- | --- |
| `shows`, `hides` | the target is in the tree (more than one will do), or is not |
| `chosen` | the tab, row, segment or box is the chosen one |
| `off` | the button does nothing now |
| `field` with `is` or `holds` | the field has that text |
| `query` with `is` or `holds` | that SQL's first value is that (Bardo's own database, read only) |
| `file`, with `holds` if its text matters | the file is there |
| `no_file` | no such file is there (any more: a step before it, or its own, must have seen or made one) |
| `asked`, with `times` | that recording was started since the journey began, so many times |
| `closed = true` | Bardo ended by itself, with no error |

Paths take `{exports}`, `{projects}`, `{data}`, `{work}` (an empty folder for the run) and `{repository}`, `*` in the last piece and `**/` before it.

`only_in` and `not_in` keep a step to looks: `light`, `dark`, `terminal`, `contrast`, `bancada`, `palco`, `caderno`, `en-US`, `pt-BR`, `narrow`.

## A target

A name, or `{ name, role, within, nth, at }`; it must be the only one, or the runner stops and says how many there are.

- `name` is the whole name in en-US, `starts` its start (`"Draw again · about "`, whose price moves), which needs a `pt` where the journey runs in pt-BR. There the name is looked up in `crates/app/locales`, values included; a user's own words stay. Where a text has two translations the plan asks which: give it as `pt`.
- `role` is UI Automation's: `button`, `tabitem`, `edit`, `listitem`, `checkbox`, `combobox`, `group`, `text`…
- `within` is the card or dialog it is in, another target.
- `nth` counts from 1, only where no name tells two apart.
- `at = [across, down]`, from 0 to 1, is where on it: how a trim handle or a crop frame, which have no name, is reached.

`docs/spikes/ui-automation.md` says what the tree holds. When a journey stops, its `stopped-NN.png` and `.tree.json` in the `qa-harness` artifact show what was there.

## Evidence

`evidence = [{ check = "S12.682" }]` takes the window's picture once the step's result holds. With it:

- `expect`: conditions that make the harness's verdict; without any, the check is for the reviewers alone. A `hides` there needs a step that acts on the same target or waits for it: what was never there is hidden, too;
- `video = true`: the seconds around the step, from `since` steps before, as MP4, GIF and a sheet of frames;
- `files`: files a user could open, copied beside the picture with their length and codec;
- `look = true`: about how it looks, so also taken in pt-BR, at 90% and 125% and at 640 × 600. Only journeys with such evidence run there, whole, so their steps must work in all of them.

Reviewers get `qa-evidence`: nothing in it, names included, says what the harness thinks. `qa-harness` has the verdicts, the trees, the steps' times, the requests and Bardo's logs; `bardo-videos` every video Bardo rendered or exported.

## Traps

- Esc in a search with text empties it; a second one closes it.
- A video of a few seconds can end before the next step looks at it: put the evidence on the click that plays it, with `only_the_picture`. A step like that with `video = true` goes on three seconds into what plays.
- A picture shows what is on screen, not all that is in the tree: `hover` what it has to show, which rolls it into view.
- "Save changes" on a product already used asks again ("Save anyway").
- The search's button and its field have the same name: tell them apart by `role`.
- A row of the search or of a menu has its name in a `text` inside it. Other texts and notices are not in the tree: wait for a button they bring, a `query` or an `asked`.
- A recording answers the same whatever was asked. A journey with its own script or narration brings its own answers.
- A request with no recording fails the run, even when every step went well.
- A run fails too when nothing asked for one of its recordings, unless a condition says `asked` with `times = 0`: a step that asks for one belongs in every look its file runs in.

## Trying one

`cargo test -p bardo-e2e journeys` reads every file: its form, its names in both languages, its recordings and its SQL. `cargo run -p bardo-e2e -- journeys plan plan.json 0 e2e/qa/journeys` prints the jobs. Playing one needs the Windows runner: open a pull request with it.
