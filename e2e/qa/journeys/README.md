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
| `every_look` | `false` for journeys whose result no look changes (a paid call, a render): they run once, in a look that moves on with the file and the pass, so they have to work in all three interface styles (`play.sh --pass 1` and `--pass 2` play the other two). Otherwise each runs in a light, a dark, a terminal and a high contrast theme, the interface styles turned over them. |
| `upkeep` | Recordings of what Bardo asks in its own time once a post is up or an account connected (`youtube-numbers`, `youtube-account-read`): they answer after those of `cassettes`, and a run does not fail when nobody asked. |
| `first_look` | Beside `every_look = false`: `true` plays the file in the first look (Paper, Bancada) in every pass, for steps that go by where words are (`away`). |
| `window` | `width`, `height` (inner pixels at 100%, 1000 × 700 unless told; times the scale it must fit in 1920 × 1080), `scale` (Windows' display scale, up to 175) and `keyboard` (a layout's id: `00010416` is ABNT2). |
| `minutes` | How long a run takes, where its steps do not tell (a long render): 40 at most, a job's share. |
| `environment` | What Windows' environment says to Bardo beside what it says on the runner: `{ OneDrive = "{documents}" }` is a OneDrive that syncs Documents. |
| `leave_offers` | `true` leaves the tour's offer on screen; the runner puts it away otherwise. |

`first-start` is a Bardo never opened, in the look it chooses itself, so its file has `every_look = false` and no evidence with `look` and no `prepare`.

A journey of its own may have `only_in` or `not_in` (the looks of a step, below), for what only one interface style has.

## A step

At most one action, then what it brings about:

| Action | |
| --- | --- |
| `click`, `double_click`, `right_click`, `hover` | A target (below). |
| `away = [x, y]`, beside a `click` or a `hover` | So far from the middle of the target, right and down: for what is not in the tree, as a link inside a text of the Guide. Only in a file with `first_look = true`, since the text moves with each look. |
| `fill = { field, text }` | Clicks the field and replaces what it holds. |
| `type`, `press` | Text for what has the keyboard; keys (`ctrl+k`, `shift+tab`, `f1`). |
| `places` | Keys by where they are on the keyboard (scan codes: `["27", "shift+28", "altgr+03"]`), for a layout. |
| `drag = { from, to }` or `{ from, by = [x, y] }` | `holding = "alt"` (or `ctrl`, `shift`) keeps a key down all along; `rest = 1.5` keeps the pointer where it got to for so many seconds before it lets go, for a `video` of what a drag shows. |
| `wheel = { over, notches }` | Down when negative. A target out of sight is rolled into view by itself. |
| `choose_file` | Answers Windows' own file window with a path, or with several, one a line; `""` cancels it. |
| `resize = [w, h]` | |
| `bardo` | `open`, `close` (its close button), `kill` (a power cut) or `again` (the Bardo that started itself again after a step that waited for `{ closed = true }`, as a restore does). With `until`, `close` waits for Bardo's question; the step that answers it waits for `{ closed = true }`. |
| `harness` | A `bardo-e2e` command, with Bardo closed: `put` and its states, or `set-aside`, after which Bardo opens as one never opened, with `{work}` and `{exports}` as they were. `machine …` is what happens to the computer around Bardo (a key deleted by hand, a folder moved, a full drive, what a package holds written to a file), so Bardo may be open. `file`, `disk`, `measure` and `wait` (below) also run beside an open one. |
| `beside` | One that opens no Bardo, run while the window is open: `["clock", "+3d2h"]` (or a time of the computer's zone) moves Bardo's clock and its agent's ahead, `["consent", "allow"]` or `"deny"` (or `"error:<code>"`) answers the page of a sign-in just begun, which a QA build opens in no browser, `["timezone", "America/New_York"]`, `["hold-port", "47147"]` and `["free-port", "47147"]`, `["delete-files", "{projects}/**/render-*.mp4"]`, `["rename-files", …, ".away"]`. |

**`until` names the result.** The step ends when all of it holds at once, within `within` seconds (10); with evidence, it must still hold when the picture is taken. A condition the screen does not show by itself (`query`, `asked`, `file`) gives the screen two seconds more before the picture. When all of it already held before the action it proves nothing, and the runner stops there: name something the step changes. (What held in part is noted in `steps.json`; `bardo`, `harness` and `beside` steps are not asked, and may go without `until`.) Only when no machine can tell, `only_the_picture = "why"` takes a changed picture instead; a caret that blinks is no change, an animation is, and so is the highlight under the pointer, which any key puts away. When the action has to do nothing (a click outside a dialog, a shortcut that is off), `nothing_happens = "why"` stops the runner if anything in the tree changed within a second.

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
| `window` | Windows has the window so: `"maximized"`, `"minimized"`, `"half"` of the screen, `"moved"` since the step began, or its inner size at 100% (`"640x600"`); `"file"` is Windows' own file window open over it, which `choose_file` then answers |

Paths take `{exports}`, `{projects}`, `{documents}`, `{data}` (Bardo's database), `{local}` (its logs and backups), `{work}` (an empty folder for the run), `{program}` (where Bardo is installed), `{repository}` and `{cassettes}` (the run's recordings and requests), `*` in the last piece and `**/` before it.

`only_in` and `not_in` keep a step to looks: `light`, `dark`, `terminal`, `contrast`, `bancada`, `palco`, `caderno`, `en-US`, `pt-BR`, `narrow`.

## The computer around Bardo

`harness = ["machine", …]`, the ones a journey is likely to want. Those with `to` write a text file a reviewer reads (`files`).

| `machine …` | What it does |
| --- | --- |
| `stand-in`, program, answers… | Puts a stand-in of `claude` or `agy` where the plan's own installer does; its answers are folders of `crates/ai/tests/fixtures` or of `e2e/qa/plans`, the first for the check of the sign-in, the others one for each run. `stand-in at`, path, answers… puts it in a file of the user's |
| `uninstall`, program | Takes that stand-in away |
| `sign-in`, plan, minutes | The plan is signed in, for so long |
| `browser-answers`, `allowed`, account (or `denied`); `close-browser` | Answers, or closes, the page of a plan's sign-in |
| `programs`, to; `running`, to, names… | Where each plan's program is; what of it runs under Bardo now |
| `opened`, to | Every page Bardo asked the browser for |
| `keys`, to; `forget-key`, provider; `forget-keys` | The names in the keychain, never a value; takes one or all away |
| `look-in`, `list`, `read-in`, to, path | What a folder or a package holds; the whole tree; one part's text |
| `search`, to, text, places… | Whether the text is anywhere in them, packages included |
| `write`, `copy`, `move`, `remove`, `big-file` | Files of the user's |
| `second-bardo`, seconds | Another window of Bardo on the same data |
| `set-up`, `{program}` | Runs the installer again over Bardo, closed (Windows) |
| `setup-choices`, file | What the installer leaves when a settings file was picked on its page |
| `never-send`, `{cassettes}`, texts… | No body may hold these from now on |
| `sent`, to, `{cassettes}` | Every address asked, and whether a body held what none may |
| `addresses`, to | Every address the pass can ask, with the privacy policy's words (`e2e/qa/addresses.toml`) |
| `wait`, seconds | For what no screen tells |

**No request may hold** the user's folder or name, the run's folder, the repository's or the temporary one, the made-up key of any provider or the place a picture or a video was taken: the player looks in every body, whole, and a journey where one did fails. It does not look at headers, where the key belongs, nor at what a plan's own program is given.

## A target

A name, or `{ name, role, within, above, nth, at }`; it must be the only one, or the runner stops and says how many there are.

- `name` is the whole name in en-US, `starts` its start (`"Draw again · about "`, whose price moves) and `contains` a part of it (`" more: "`, whose number moves), which need a `pt` where the journey runs in pt-BR. There the name is looked up in `crates/app/locales`, values included; a user's own words stay. Where a text has two translations the plan asks which: give it as `pt`.
- `role` is UI Automation's: `button`, `tabitem`, `edit`, `listitem`, `checkbox`, `combobox`, `group`, `text`…
- `within` is the card or dialog it is in, another target.
- `above` is the control right under the panel it scrolls in (the editor's *Split (S)*, under the inspector): the tree also places what a panel hides, so without it the click may land on what lies below.
- `nth` counts from 1, only where no name tells two apart.
- `at = [across, down]`, from 0 to 1, is where on it: how a trim handle or a crop frame, which have no name, is reached.
- `{ role = "window", at = [x, y] }` is the window itself, borders included: how its title bar and its edges are dragged (`title-bar.toml`).

`docs/spikes/ui-automation.md` says what the tree holds. When a journey stops, its `stopped-NN.png` and `.tree.json` in the `qa-harness` artifact show what was there.

## Evidence

`evidence = [{ check = "S12.682" }]` takes the window's picture once the step's result holds. With it:

- `expect`: conditions that make the harness's verdict; without any, the check is for the reviewers alone. A `hides` there needs a step that acts on the same target or waits for it: what was never there is hidden, too;
- `video = true`: the seconds around the step, from `since` steps before, as MP4, GIF and a sheet of frames;
- `screen = true`: the picture is of the whole screen, for where the window is or for a menu of Windows, which no picture of Bardo shows. A move needs one before it too;
- `files`: files a user could open, copied beside the picture with their length and codec;
- `look = true`: about how it looks, so also taken in pt-BR, at 90% and 125% and at 640 × 600. Only the journeys with such evidence run there, each whole, so their steps must work in all of them and may not lean on a journey of the file that has none.

Reviewers get `qa-evidence`: nothing in it, names included, says what the harness thinks. `qa-harness` has the verdicts, the trees, the steps' times, the requests and Bardo's logs; `bardo-videos` every video Bardo rendered or exported.

## Traps

- Esc in a search with text empties it; a second one closes it.
- High contrast draws in Windows' own font, which the local player does not have: how many facts a header puts away, or whether a button keeps its label, may differ there. Name the part that stays, or give the window more room.
- A video of a few seconds can end before the next step looks at it: put the evidence on the click that plays it, with `only_the_picture`. A step like that with `video = true` goes on three seconds into what plays.
- A picture shows what is on screen, not all that is in the tree: `hover` what it has to show, which rolls it into view.
- "Save changes" on a product already used asks again ("Save anyway").
- The search's button and its field have the same name: tell them apart by `role`.
- A row of the search or of a menu has its name in a `text` inside it. Other texts and notices are not in the tree: wait for a button they bring, a `query` or an `asked`.
- A recording answers the same whatever was asked. A journey with its own script or narration brings its own answers.
- A request with no recording fails the run, even when every step went well.
- A run fails too when nothing asked for one of its recordings, unless a condition says `asked` with `times = 0`: a step that asks for one belongs in every look its file runs in. Where the answer has to be in the language of the screen, list both `x` and `x-pt`: a run takes the one of its language.

- *Play* on a scene's clip opens the computer's own video player: no picture of Bardo shows the clip. The cut's player in Render does: click its slider at a fraction of its width, hover its *Play*, and photograph the frame.
- What a pop-up's own box scrolls out of sight still has a place inside the window, so the runner clicks there, on what is behind: `wheel` over the box first.
- Typing is not instant: the list under a field follows letter by letter, and what a step waits for may hold before the last one. Wait for the field too (`{ field = …, is = "the whole text" }`), or the next step acts on a list that still moves.
- Windows plays a release build: what only a development copy offers (*3D scenes* in Settings and in the Guide, until the installed Bardo offers them) is not there, although the local player, a debug build, shows it.
- A theme of high contrast or of the terminal brings its own accent, so *Accent* is not in the Appearance panel; Caderno folds the channel of a video's header into “+11”, its narrow window has a menu in place of the rail, and it opens a scene in the list, not beside it. Say `not_in` or `only_in` where a step meets one.
- A file's recordings have to be asked for in every look its journeys run in: paid journeys go in a file with no `look` evidence, and `every_look = false` where no look changes their result.
- The theme and the style of a run turn with the pass. A journey that changes one waits for something else (the panel closing) and says the choice in `expect`, which may already hold.
- Under 960 px the navigation is a rail of icons, and in Caderno a menu: journeys with `look` evidence go to a place with Ctrl+K and a click on the row's `text`.
- *Ideas*, *Highlights*, *Guide* and *Settings* can name two tabs or rows once open: `nth = 1` is the navigation's.
- The search leaves out the place on screen, and its tree holds only the rows in sight.
- A text typed is not translated. Where a step types what pt-BR says otherwise, write it twice, with `not_in` and `only_in = ["pt-BR"]`.
- Links inside a text of the Guide are not in the tree (`away` reaches one). The card they open is reached from an answer of Ask Bardo, whose *Show me* is a button (`ask-paid.toml`).
- F1 opens the Guide and closes the Ask panel; it does not close the Guide. *Videos* in the navigation goes back to the video that was open, not to the list: `All videos` in its header does.
- *More actions* names one button per row: `nth = 1` is the header's. Its menu, a select and a switcher close with Esc, and the Jobs panel stays open over what comes after.
- The notices of a video open with *See all*, or *Details* when there is one alone.
- A `hides` proves something only for what was there: show it first, in the same journey.

## How much fits

A run of a file is one look, and a job takes 40 minutes of them. A step takes about half a second here and about one on Windows; opening Bardo takes three. Journeys of 10 to 50 steps are easy to follow when one stops: one subject, from where it starts to where a user would be done. Split a file where the seed, the recordings or the looks differ, not by number of checks. One journey can answer for many checks: the same picture may name several in its `evidence`.

## Trying one

`cargo test -p bardo-e2e journeys` reads every file: its form, its names in both languages, its recordings and its SQL. `cargo run -p bardo-e2e -- journeys plan plan.json 0 e2e/qa/journeys` prints the jobs. `../local/play.sh` plays one on Linux in seconds ([how](../local/README.md)): write it there, in every look. What counts is the Windows runner: open a pull request with it.
