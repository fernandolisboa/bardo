# Journeys

A journey is what a user does with Bardo to see one thing work, written as steps in a TOML file. The AI QA (`docs/spec/ai-qa.md`) plays it on a Windows runner against the installed QA build, with real mouse and keyboard input and every provider answered from recordings (`../cassettes/`), and keeps evidence for the checks each step names.

Files here are played by every pass (a push to `qa/pass-N`) and by a pull request that changes them. `../runner/` has the same format and proves the runner itself; its checks (`R.01`…) are not in the catalog. `../calibration/` has it too, with defects put in on purpose to try the reviewers on (`K.01`…). `.github/workflows/qa.yml` is the workflow, `e2e/windows/qa.ps1` one job of it, `crates/e2e/qa-runner` the runner.

## A file

One file is one seed and the journeys on it, in order: a later journey finds what an earlier one made. Bardo opens anew for each journey and is ended after it.

```toml
about = "Palette and search"          # for the report
seed = "showcase"                     # or "empty", or "first-start"
prepare = [["save-keys"]]             # bardo-e2e commands after the seed; ["save-keys", "but", "typesafe"] leaves one without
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
| `every_look` | `false` for journeys whose result no look changes (a paid call, a render): they run once, in a look that the file's name and the pass choose, so they have to work in all three interface styles (`play.sh --pass 1` and `--pass 2` play the other two). Otherwise each runs in a light, a dark, a terminal and a high contrast theme, the interface styles turned over them. |
| `first_look` | Beside `every_look = false`: `true` plays the file in the first look (Paper, Bancada) in every pass, for steps that go by where words are (`away`), or by a list that another style does not have (the scenes' rows are not there in Caderno). |
| `upkeep` | Recordings of what Bardo asks in its own time once a post is up or an account connected (`youtube-numbers`, `youtube-account-read`): they answer after those of `cassettes`, and a run does not fail when nobody asked. |
| `window` | `width`, `height` (inner pixels at 100%, 1000 × 700 unless told; times the scale it must fit in 1920 × 1080), `scale` (Windows' display scale, up to 175) and `keyboard` (a layout's id: `00010416` is ABNT2). |
| `minutes` | The most a run may take, where its steps do not tell (a long render): 60 at most, and over 40 it has a job to itself. |
| `environment` | What Windows' environment says to Bardo beside what it says on the runner: `{ OneDrive = "{documents}" }` is a OneDrive that syncs Documents. |
| `leave_offers` | `true` leaves the tour's offer on screen; the runner puts it away otherwise. |

Three more commands for `prepare`, beside `change` (a state of `e2e/qa/states/`):

- `["source-file", "<name>"]` puts a made recording where a journey's file window finds it: two hours, one with no sound, one that no player reads.
- `["add-source", "<name>", "<channel>", "<link>", "<author>"]` adds that recording to Highlights, as the form would.
- `["connect", "<network>", …]` signs the accounts of those networks in, with made tokens; `["connect", "all"]` every account there is.

`first-start` is a Bardo never opened, in the look it chooses itself, so its file has `every_look = false` and no evidence with `look` and no `prepare`.

A journey of its own may have `only_in` or `not_in` (the looks of a step, below), for what only one interface style has.

## A step

At most one action, then what it brings about:

| Action | |
| --- | --- |
| `click`, `double_click`, `right_click`, `shift_click`, `hover` | A target (below). |
| `fill = { field, text }` | Clicks the field and replaces what it holds. `\n` in the text presses Enter. |
| `away = [x, y]`, beside a `click` or a `hover` | So far from the middle of the target, right and down: for what is not in the tree, as a link inside a text of the Guide. Only in a file with `first_look = true`, since the text moves with each look. |
| `again = 3`, beside a `click` or a `press` | The same once more after so many seconds, with no look at the screen between: plays and pauses part of the way. While a video plays, one look at the tree takes Windows seconds, and a *Pause it* of its own may come after the end. With `only_the_picture`. |
| `type`, `press` | Text for what has the keyboard; keys (`ctrl+k`, `shift+tab`, `f1`). |
| `places` | Keys by where they are on the keyboard (scan codes: `["27", "shift+28", "altgr+03"]`), for a layout. |
| `drag = { from, to }` or `{ from, by = [x, y] }` | `holding = "alt"` (or `ctrl`, `shift`) keeps a key down all along; `rest = 1.5` keeps the pointer where it got to for so many seconds before it lets go, for a `video` of what a drag shows. |
| `wheel = { over, notches }` | Down when negative. A target out of sight is rolled into view by itself. |
| `choose_file` | Answers Windows' own file window with a path, or with several, one a line or each in quotes; `""` cancels it. |
| `resize = [w, h]` | |
| `passes = true`, beside `until` | What it waits for does not last (a job at work, a wait that ends by itself): the picture is taken as soon as it shows, and not once the screen has stood still, when it may be gone. A state `running` or `queued` in `until` asks for the same. |
| `bardo` | `open`, `close` (its close button), `kill` (a power cut) or `again` (the Bardo that started itself again after a step that waited for `{ closed = true }`, as a restore does). With `until`, `close` waits for Bardo's question; the step that answers it waits for `{ closed = true }`. |
| `harness` | A `bardo-e2e` command, with Bardo closed: `put` and its states, for one, or `set-aside`, after which Bardo opens as one never opened, with `{work}` and `{exports}` as they were. `machine …` is what happens to the computer around Bardo (a key deleted by hand, a folder moved, to another drive too, a full drive, what a package holds, what the providers were asked, `machine asked {exports}/asked.txt {log}`, every word of the last request, `machine last-asked`, the rows that a query finds in Bardo's data, or how long each finished job took with its wait in the queue, written to a file), so Bardo may be open. So may it be for `set`, which changes a row of its data: the screen shows it when it reads that row again. `file`, `disk`, `measure`, `sent`, `write`, `wait` and `windows-mode` (below) also run beside an open Bardo. |
| `beside` | One that opens no Bardo, run while the window is open: `["clock", "+3d2h"]` (or a time of the computer's zone) moves Bardo's clock and its agent's ahead, `["consent", "allow"]` or `"deny"` (or `"error:<code>"`) answers the page of a sign-in just begun, which a QA build opens in no browser (the page Bardo then shows there is kept as `{logs}/sign-in-page.html`), `["list-tokens"]` writes in `{logs}/tokens.txt` which accounts have tokens in the vault, by a short fingerprint of each, and when the access was renewed and ends, `["list-requests", "{any}.tiktokapis.com"]` writes in `{logs}/requests.txt` what those hosts were asked and the status each answered (with `"whole"` after the host, what each request said too), `["timezone", "America/New_York"]`, `["hold-export", "2"]` (the next export waits once it wrote two networks, as on a slow disk, until it is cancelled or two minutes go by), `["hold-port", "47147"]` and `["free-port", "47147"]`, `["delete-files", "{projects}/**/render-*.mp4"]`, `["rename-files", …, ".away"]`, `["long-copy", "{projects}/**/render-tiktok.mp4", "40"]` (beside it, the same file so many times over, as `render-tiktok.mp4.long.mp4`), `["copy-file", "{projects}/**/capture-*.mov", "{work}/mine.mov"]` (one file, by a path `choose_file` can take), `["grow-files", …, "70"]` (megabytes more, for an upload in many pieces), `["hold-files", …]` (a player has them open for two minutes). `["slow-start", …]` puts a video's index at its end, and `["slow-speech", …]` makes a narration last twice as long. |

**`until` names the result.** The step ends when all of it holds at once, within `within` seconds (10); with evidence, it must still hold when the picture is taken. What is saved (`query`, `asked`, `file`) holds before the screen shows it: the picture waits two seconds more, and what comes later still (a preview, a clip) needs a `shows` or a step of its own. When all of it already held before the action it proves nothing, and the runner stops there: name something the step changes. (What held in part is noted in `steps.json`; `bardo`, `harness` and `beside` steps are not asked, and may go without `until`.) Only when no machine can tell, `only_the_picture = "why"` takes a changed picture instead; a caret that blinks is no change, an animation is, and so is the highlight under the pointer, which any key puts away. When the action has to do nothing (a click outside a dialog, a shortcut that is off), `nothing_happens = "why"` stops the runner if anything in the tree changed within a second (an age like "27 min ago" may go on).

| Condition | Holds when |
| --- | --- |
| `shows`, `hides` | the target is in the tree (more than one will do), or is not |
| `chosen` | the tab, row, segment or box is the chosen one |
| `off` | the button does nothing now. Not for a segment or another choice: Windows' tree never says that one is off, so it holds before any step |
| `on` | the button works: for one that was off while Bardo did something |
| `field` with `is` or `holds` | the field has that text |
| `query` with `is` or `holds` | that SQL's first value is that (Bardo's own database, read only) |
| `file`, with `holds` if its text matters | the file is there |
| `no_file` | no such file is there (any more: a step before it, or its own, must have seen or made one) |
| `asked`, with `times` | that recording was started since the journey began, so many times |
| `closed = true` | Bardo ended by itself, with no error |
| `opened` | Windows opened that for Bardo: part of the title, or of the address, of a browser's or Explorer's window. The runner moves it beside Bardo, so its evidence takes `screen = true`; the journey's end closes it |
| `window` | Windows has the window so: `"maximized"`, `"minimized"`, `"half"` of the screen, `"moved"` since the step began, or its inner size at 100% (`"640x600"`); `"file"` is Windows' own file window open over it, which `choose_file` then answers |

Paths take `{exports}`, `{projects}`, `{documents}`, `{data}`, `{logs}` (of Bardo and its agent), `{local}` (what stays on this computer: the browsers known, the showcase's source videos, its logs and backups), `{work}` (an empty folder for the run), `{program}` (where Bardo is installed), `{models}` (the vision models beside Bardo; take one away with `file aside` to `{models}-aside`, which the next stage puts back if the journey stops), `{repository}` and `{cassettes}` (the run's recordings and requests), `*` for part of a name, and `**` in place of a folder for every one under it.

`only_in` and `not_in` keep a step to looks: `light`, `dark`, `terminal`, `contrast`, `bancada`, `palco`, `caderno`, `en-US`, `pt-BR`, `narrow`, and `90` and `125` (the size of the interface).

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
| `set-up` | Runs the installer again over Bardo, closed (Windows: the runner does it itself) |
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
- A picture shows what is on screen, not all that is in the tree: `hover` what it has to show, which rolls it into view. What is in view already may change nothing: the step goes on with a note. So a `hover` proves nothing by itself: a tooltip or a light it must cause needs an `until`.
- "Save changes" on a product already used asks again ("Save anyway").
- The search's button and its field have the same name: tell them apart by `role`.
- A row of the search or of a menu has its name in a `text` inside it. Other texts and notices are not in the tree: wait for a button they bring, a `query` or an `asked`.
- A recording answers the same whatever was asked. A journey with its own script or narration brings its own answers.
- A request with no recording fails the run, even when every step went well.
- A run fails too when nothing asked for one of its recordings, unless a condition says `asked` with `times = 0`: a step that asks for one belongs in every look its file runs in. Where the answer has to be in the language of the screen, list both `x` and `x-pt`: a run takes the one of its language.

- *Play* on a scene's clip opens the computer's own video player: no picture of Bardo shows the clip. The cut's player in Render does: click its slider at a fraction of its width, hover its *Play*, and photograph the frame.
- What a pop-up's own box scrolls out of sight still has a place inside the window, so the runner clicks there, on what is behind: `wheel` over the box first.
- Typing is not instant: the list under a field follows letter by letter, and what a step waits for may hold before the last one. Wait for the field too (`{ field = …, is = "the whole text" }`), or the next step acts on a list that still moves.
- While a video plays, a step on Windows takes from four to twenty seconds (over two minutes in a large window), and a short video is over two steps later. To show it playing, click *Play* and then *Pause*, with nothing between; near its end, wait for *Pause* to leave by itself.
- What loads by itself moves what is under it: in the form of a composed scene, wait for the line about browsers to leave before a click.
- To open a video from the search, wait for its title in the first row (`within = { within = { role = "list" }, role = "listitem", nth = 1 }`) and click it there: the page behind may show the same title, and the guide's rows come before the video's. Not Enter, which runs the row under the pointer once the pointer moves over the list, and the player moves it.
- A list that grows, or a notice that goes when a job ends, moves the buttons below it: wait a second (`harness = ["wait", "1"]`) before the click.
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

## Where a journey of the editor starts, and what happens beside Bardo

`prepare` may run `["stage", <name>]` on the showcase, then `["proxies"]` and `["wait-jobs"]`. The editor's are `clips`, `pacing`, `hours` (forty minutes in 180 scenes), `depth`, `excerpts`, `map`, `films` (files to import), `ad`, `speaker`, `ahead` and `opening`; what each leaves is said above its function in `crates/e2e/src/seed/stage.rs`. Data of an older Bardo is in `e2e/qa/profiles`.

These `harness` commands work with Bardo open:

| Command | What it does |
|---|---|
| `file aside <files> <folder>`, `file back <folder>` | puts files out of reach, and back where they were |
| `file remove`, `copy`, `move`, `spoil`, `grow` | deletes files, copies one over another or to a new name, moves a folder, makes files unreadable, makes them larger |
| `disk fill <file> <MB>`, `disk free <file>` | leaves that much room on the file's drive, and gives it back; with `0` it keeps taking what is freed |
| `measure <files> <folder> [<from>-<to>]` | writes frames, a picture and figures of the sound of each file, for `files` of the evidence |
| `remove-keys` | takes the keys of `save-keys` away again, with Bardo closed |
| `sent <cassette> <file>` | writes what was sent to that recording so far, for `files` of the evidence: words that go out and no screen shows |
| `write <sql>` | changes a row; it fails where none changes |
| `wait <seconds>` | lets a player play |
| `windows-mode <light \| dark>` | Windows' own mode, for a theme that follows it; Windows only |

- On a full disk Bardo cannot record how a job ended: wait for *No jobs in progress* and read the picture, not a `query`.
- After an edit Render ticks every network again; after a render only those with no current file.
- The ring of the keyboard is not in the tree: a `press = "tab"` says `only_the_picture`, and its picture proves it.

## Where a journey of a highlight starts

`prepare` runs `["stage", <name>]` on the showcase, then `["proxies"]` and `["wait-jobs"]`. Each makes its own film, with faces that Bardo's models find and voices that are tones, one pitch a person, so that a file's sound can be told apart:

| Stage | What is there |
|---|---|
| `talk` | *The night the dish heard it again*: two people taking turns, alone and together, with seconds to spare at both ends |
| `walker` | someone who walks across the picture |
| `camera` | three lessons with a small camera over the screen: in two corners, one with a border, one that is not found |
| `fillers` | the same things said with pauses and filler words, in English and in Portuguese, over a clapper; the first also has six highlights kept and not made; with a mark for the channel in `Films` |
| `hush` | nobody speaks |
| `long` | six and a half minutes of one voice, and two highlights kept: over 2:20 and over 3 minutes |
| `sync` | a flash and a clap at every second, in H.264, HEVC and VP9, one with a variable frame rate and one whose sound starts late |
| `films` | films and sounds to import |

They leave the channel with every option off, as its last batch; `["write", "DELETE FROM highlight_last_options"]` after them is a channel with no batch yet. `connect <network>` signs an account in. `file list <pattern> <file>` writes what a folder holds, and `measure voices <files> <folder>` compares voices of one length, sample by sample. What the providers answer about these films is `e2e/qa/cassettes/answers/night_shift.py`.

- Going back from the editor lands on *Render* of a video opened straight into it, and on *Highlight* once that stage was open.
- Over the editor the search lists no other video: go back first.
- A cut is saved a moment after it changes; a `query` waits for it. New translations reach the cut when the editor opens it.
- With a text field in use, Ctrl+Z undoes what was typed: click *Undo*.
- The preview draws a moment after the click that changed it. Take its picture on a step of its own, `harness = ["wait", "1"]`, or it shows the cut as it was.
- A video's folder holds only the start of a long title, so a pattern of its files does too: `{projects}/**/The night the dish h*/render-youtube.mp4`.
- After a render, *Render* has the network that is done unticked: tick it to make its file again.
- Videos that Bardo 0.9.0 made and rendered: [`profiles`](../profiles/README.md).

## How much fits

A run of a file is one look, and a job takes about 12 minutes of them, and more when a pass would need over 256 jobs. How long each took in the rounds before tells how they are shared; a file nobody played yet is guessed by its steps. A step takes about half a second here and about one and a half on Windows; opening Bardo takes five, and setting a run up some ten (half a minute for the first of a job, which draws the showcase's pictures for the others). Journeys of 10 to 50 steps are easy to follow when one stops: one subject, from where it starts to where a user would be done. Split a file where the seed, the recordings or the looks differ, not by number of checks. One journey can answer for many checks: the same picture may name several in its `evidence`.

## Rounds of a pull request

The first push of a pull request plays every journey it changes. A later one plays the runner's own proof and, of the changed journeys, only the runs that no earlier round had green, or whose steps, look, recordings, states, files or Bardo are not the same as they were (`crates/e2e/src/journeys/rounds.rs` has the list). The summary says how many runs count from earlier rounds, and from which. What the runner is made of (`crates/e2e/qa-runner`) is not in that list: waiting longer does not unsay that Bardo did it. A change that makes the runner *stricter* about what holds raises `RULES` there, and everything plays again. A push to `qa/pass-N`, or the workflow started by hand, plays everything.

- Put everything known to be wrong right in one push. Two or three fixes cost minutes, not another whole round.
- A file's looks come from its name and the pass, whatever the files beside it. A renamed file gets others, and plays again.
- A change to Bardo itself plays everything again. So keep a fix of a journey out of the sources of the app.

## Played twice

A run that stopped is played once more in the same job. If it holds then, it is green and the summary lists it as **unstable**, with what stopped it the first time; the `qa-harness` artifact keeps that first time in `<run>.first-try`. It is work left to do, not noise: find what the journey should have waited for, or the defect of Bardo that a user may meet, too.

There is no second time when a check broke, when Bardo ended by itself, did not open or did not close, when something happened that must not (`nothing_happens`), or when Bardo asked for something that nothing was recorded for. Those fail the run at once.

## Trying one

`cargo test -p bardo-e2e journeys` reads every file: its form, its names in both languages, its recordings and its SQL. `cargo run -p bardo-e2e -- journeys plan plan.json 0 e2e/qa/journeys` prints the jobs. `../local/play.sh` plays one on Linux in seconds ([how](../local/README.md)): write it there, in every look. What counts is the Windows runner: open a pull request with it.
