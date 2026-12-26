# Study: how the app looks and handles, place by place

- Status: Reviewed. The fixes are filed under #851, with their build order. The owner chose all seven proposals on 2026-12-26: they are #899 to #906, and #851 has the build order of everything.
- Date: 2026-12-26
- Kind: a review of every screen, the first half of #726. The second half, the flow from the idea to the post, has its own study (`2026-12-idea-to-post-review.md`).

## The question

Every place of the app, in its three interface styles: what is broken, what is merely plain, and what would make it clear and good to look at. Redoing a screen was allowed.

## Short answer

The base is good. Colors, icons, components and wording belong to one family, the ten themes hold, and since #849 nothing is cut at 640 px. Most places score 3 or 4. What keeps them from a 5 is less about ornament than about order:

1. **Notices come before the work.** A video at work shows up to seven bands before its first scene: run ahead, cap, month's budgets, scenes in another style, two AI checks, who appears. At 1260 × 780 the list of scenes starts at 525 px; the spec asks for 180.
2. **The empty app says nothing.** A new user meets a gray sentence with no button on Overview, Research, Themes, Videos and Performance.
3. **A large window is half blank.** At 1920 px a page keeps to 920 px, at the left.
4. **The video is hard to see and hear.** The script is edited in a small box, the narration is a *Play* button with no wave, and Render and Publish show no picture of what they are about to make.
5. **The same thing looks different from place to place.** Four looks for a choice, titles with no size of their own, prices away from the button that spends them.

## How it was done

- **Shot:** 49 places with their tabs, in the three styles, on `main` at `d35a033`: light at 1260 × 2300, dark at 1260 × 780 and 1920 × 1040, high contrast light and dark, black gold, phosphor and sand at 800 × 700 and 640 × 600; Portuguese and English. 735 shots, on example data given pictures that look like real use.
- **Opened by hand:** a fresh install, a project with no channel, the project menu and its dialogs, the search, Ask Bardo, the Appearance panel, the settings of a video, what is unseen, the run ahead's form, a budget question, the forms of Themes, the editor with a scene and a caption selected.
- **Checked:** each finding against the code and `docs/spec/`. What was decided there is a proposal here, not a bug.
- **Read again:** the optional items the visual reviews of earlier slices left. Those that still hold are in the issues, marked *also check*.
- **Not seen:** Windows itself (shots are Linux, no title bar buttons, high contrast in a stand-in font), sound, 90% and 125%, animations, states that only a paid run makes. *Settings › 3D scenes* was scored as built; its later parts (#735, #736) do not exist yet.

## Scores

1 to 5. *Clear*: one knows what the place is for and what to do next. *Order*: the eye goes to what matters. *Same*: alike to the other places. *Finish*: spacing, alignment, detail. Scored on the default window and the three styles together.

| Place | Clear | Order | Same | Finish | Why |
| --- | --- | --- | --- | --- | --- |
| Overview | 5 | 4 | 4 | 4 | The next step leads; half blank when wide, and money says nothing of the budget |
| Overview, first use | 1 | 1 | 3 | 1 | One gray sentence, no button |
| Research | 4 | 4 | 4 | 3 | Reads well; a result leads nowhere (#857) |
| Themes | 4 | 3 | 4 | 3 | Three ideas fit; ten figures and four buttons each |
| Videos | 4 | 4 | 4 | 3 | Stage and next step at a glance; no filter, no *new*, published ones without a picture |
| Video: header and stages | 4 | 3 | 4 | 3 | The strip is excellent; the channel's field takes the room of the title |
| Dossier | 4 | 3 | 3 | 4 | Rich and sourced; many marks per entry |
| Brief (ad) | 4 | 4 | 4 | 4 | Clear form, a box inside a box for the claims |
| Script | 3 | 2 | 3 | 2 | A small box of 110-letter lines over a stack of checks, music and languages |
| Narration | 3 | 2 | 3 | 2 | *Play* and a clock; the button that makes it is at the bottom |
| Capture | 3 | 3 | 4 | 3 | Dense, but in the order of the work |
| Scenes | 4 | 2 | 4 | 4 | Strong table, gallery and details, under half a screen of notices |
| Clips | 4 | 3 | 4 | 4 | As Scenes, with one notice less |
| Editor | 4 | 4 | 4 | 3 | Works like an editor; the music track is out of sight |
| Render | 3 | 3 | 3 | 2 | The count contradicts the ticks, and nothing shows the video |
| Publish | 3 | 2 | 3 | 3 | Five notices, then a long form with no view of the post |
| Highlights: sources | 4 | 3 | 4 | 3 | Good list of moments; sources with no picture |
| Highlight | 3 | 3 | 4 | 3 | Six cards of settings and no way to watch it there |
| World | 4 | 3 | 4 | 3 | The portrait is two screens down |
| Styles | 4 | 3 | 4 | 3 | A proposed text is shown three times |
| Narrators | 4 | 4 | 4 | 3 | Clear; uneven sliders |
| Products | 4 | 4 | 4 | 3 | Clear; the hint is always about *Idea* |
| Templates | 4 | 3 | 4 | 3 | Loose list, small boxes for long texts |
| Channels | 2 | 2 | 3 | 3 | Opens on a blank form of about 40 fields |
| Accounts | 4 | 4 | 4 | 4 | One card per network, its state first |
| Performance | 3 | 2 | 3 | 1 | The chart ends at half of its card and has no values |
| Library | 4 | 4 | 5 | 4 | The same screens under tabs |
| Jobs | 3 | 2 | 4 | 3 | A test counter sits above the user's jobs |
| Costs | 3 | 4 | 4 | 3 | "$14.45 of $10.00 · 79%"; seven rows with nothing |
| Guide | 5 | 4 | 4 | 4 | Reads well; loose index |
| Ask Bardo | 4 | 4 | 4 | 4 | Steps with *Show me*; its last field is cut |
| Search | 3 | 4 | 4 | 4 | Does not know *Ideas* nor *Channels and accounts* |
| Appearance panel | 5 | 4 | 4 | 4 | Tries a look at once; Palco's sample leaks |
| Settings: keys | 3 | 2 | 4 | 3 | Who does the work, ten keys and three plans in one page |
| Settings: appearance | 4 | 4 | 4 | 3 | Good samples; each hint said twice |
| Settings: dossier | 2 | 2 | 3 | 3 | A wall of licenses, and checks that are not about the dossier |
| Settings: the other tabs | 4 | 3 | 4 | 4 | Short and clear; 14 tabs, four behind a menu |

By style: **Bancada** is the most even. **Palco** is the most beautiful when there are pictures and pays the most for notices and for the toolbar that shares the strip's row: at 1260 px the strip keeps two of nine names. **Caderno** reads best on Script and Guide, and is the one where an empty picture disappears.

## Fixes

Filed, ready to build, in the order that avoids building twice: the shared pieces first.

| | Issue | Size | What a user sees today |
| --- | --- | --- | --- |
| 1 | #866 Every text takes a role | S | Names in lists larger than the title of what they open |
| 2 | #867 Fields, headers and quiet buttons line up | S | Text in long fields starts 8 px to the right; pages with two left edges |
| 3 | #868 One look for a choice and for a filter | M | Four looks, one of them like a disabled button |
| 4 | #875 The price sits with its button | M | The price under *Save*, the paid button at the other end |
| 5 | #876 A narrow window keeps the list in view | S | A panel over half of every idea, opened by nobody |
| 6 | #869 An empty screen has the button for it | M | "Create one on Channels", and no button |
| 7 | #870 Search finds places by their names | S | "Ideas" opens the help |
| 8 | #871 Forms open on a record | M | *Channels* opens on a blank form; *Save* is on with nothing to save |
| 9 | #874 Render and Publish agree with themselves | M | "0 of 5 chosen" beside four ticks |
| 10 | #872 Performance: a chart that can be read | M | Bars end at half, dates at the edge |
| 11 | #873 Costs: shares that add up | S | "$14.45 of $10.00 · 79%" |
| 12 | #877 Editor: the whole timeline in view | M | The music track out of sight |
| 13 | #878 Settings: one subject per tab | M | Pacing and excerpts under *Dossier* |
| 14 | #879 Words: ages, names and reasons | S | "42 h ago"; *persona* and *narrator* for one thing |
| 15 | #880 Small polish | S | Test jobs on top, a menu of nine equal actions |

1 to 5 touch the kit and go one at a time. From 10 on they touch different screens and can run beside each other. 4, 9 and #856 share the Render and Publish stages with the flow's list: one at a time there.

## Proposals

Each changes how a screen works or something the spec decided. Pictures of what is proposed are in `look-and-handling/`: they are drawings, not the app.

### 1. One attention line in place of the stack of notices

Filed as #899.

![A video's scenes with one line of notices](look-and-handling/1-attention-line.png)

- **Today:** up to seven bands before the work, on every stage; the month's budgets also on World, Styles, Narrators, Products and Themes, while the navigation already warns.
- **Proposed:** one line under the strip, in the tone of the worst: how many notices, the first two in few words, *Unseen*, and *See all*, which opens the full texts with their buttons. The AI checks of a stage become one button of its toolbar with the count of open notes; who appears becomes a fact of the video. What blocks a step stays beside its button.
- **Changes in the spec:** notices are above the content (`interface-styles.md`); this keeps the place and changes the form.
- **Files:** `parts.rs`, `layout/*`, `spend.rs`, `run_ahead.rs`, `projects/*`. **Size:** L. **Kind:** fix by a redesign.

### 2. The title whole, and Palco's toolbar on its own line

Filed as #900.

![Palco with the whole title and all the names of the stages](look-and-handling/2-video-header.png)

- **Today:** the channel's field takes 200 px of the header, so Palco and Caderno cut a title of 30 letters in the default window; in Palco the toolbar takes the strip's row and the names of seven stages go.
- **Proposed:** the channel becomes the first fact after the title, and changing it goes to the video's settings, where narrator and format are. Palco's toolbar gets a line of its own and its gallery fills the row.
- **Changes in the spec:** the toolbar in the strip's row (#405) and the title that gives way last (#637). The 180 px line needs proposal 1.
- **Files:** `parts.rs`, `kit/bars.rs`, `layout/palco.rs`, `projects.rs`. **Size:** M. **Kind:** taste, with a cut title as the reason.

### 3. A large window is used

Filed as #901.

![Videos at 1920 px](look-and-handling/3-wide-window.png)

- **Today:** over 1200 px nothing changes: a maximized window on a full HD screen is blank from the middle on.
- **Proposed:** a new class from 1600 px. Collections (Videos, Overview, World's list, Highlights) fill the width with cards; a record puts its groups in two columns; the script and the guide keep their measure, centered. Videos gets *New video*, a filter by channel, and the published ones apart, with picture and views.
- **Changes in the spec:** *Narrower windows* gains its other half.
- **Files:** `app` (`WindowClass`), `styles.json`, `layout/*`, `overview.rs`, `projects.rs`. **Size:** L. **Kind:** taste.

### 4. A first use that leads to the first video

Filed as #902.

![Overview with three steps](look-and-handling/4-first-use.png)

- **Today:** "No project yet", and 16 entries in the navigation.
- **Proposed:** Overview shows three steps (a channel, a key, a first idea), each with its button and its state, plus the tour and the import from another copy. It goes away by itself, or with *Skip*. #869 is still needed for the other places.
- **Files:** `app/src/overview.rs`, `overview.rs`, `tour.rs`. **Size:** M. **Kind:** taste.

### 5. The script as a page to write on

Filed as #903.

![The script with its checks beside it](look-and-handling/5-script-surface.png)

- **Today:** a box of 13 px and 110 letters a line; under it two checks, the music prompt, the track and the languages, each a screen down.
- **Proposed:** the text at a reading size and measure, one sentence of narration per line as the scenes read it, with what the checks point at marked in the text and their notes beside it. *Music* and *Other languages* are tabs of the stage.
- **Beside the flow's list:** #853 (length) and #854 (your own note) land on this screen; build it after them, or before and let them follow.
- **Files:** `projects.rs`, `projects/script_review.rs`, `projects/music.rs`. Marks inside an editable text need a look at the component library first. **Size:** L. **Kind:** taste.

### 6. See and hear the video on its stages

Filed as #904 for the sound, #905 for the picture.

![Render with a player](look-and-handling/6-stage-player.png)

- **Today:** Narration is a *Play* button and a clock. Render, Publish and a highlight show no picture: to see what is about to be made one opens the editor, to see what was made one leaves Bardo.
- **Proposed:** one player, used by the four: the narration's wave to click on, with the notes of the check on it; the cut as it is, in the network's shape, or the rendered file.
- **Files:** a kit part over `editor`'s preview and `sound.rs`; `projects/{render,export,upload}.rs`, `highlights`. **Size:** L, may go in two (sound, then picture). **Kind:** taste.

### 7. Settings as a list with groups

Filed as #906.

![Settings with its places at the side](look-and-handling/7-settings-list.png)

- **Today:** 14 tabs in a row, four behind a menu; the first is the longest page of the app.
- **Proposed:** the places in five groups at the side, with a search; keys as a list where each row says what it is for and whether it is saved, its field opening in the row; *Who does the work* on a page of its own.
- **Changes in the spec:** Settings draws from tabs (#403, #551). Links and pointers to a tab keep working.
- **Files:** `settings.rs`, `app/src/guide.rs`. **Size:** M. **Kind:** taste. Builds on #878.

All were chosen. Proposals 1 and 2 come before the fixes 4 and 9 of the table, which touch the same bars; 7 follows #878; 4 follows #869; then 3, 5 and 6. The table above has the fixes alone, as filed first, and #886 (Tab scrolls to what has the focus) came later: #851 is the list to follow.

## Left as it is

| Seen | Why it stays |
| --- | --- |
| Themes shows figures of the ranking and many buttons per idea | #859 rebuilds the card with the first line; #879 takes the repeated confidence |
| Large type on Palco's titles | The style's character, decided in the spec |
| Captions small in the 16:9 preview | #783 set size and place by network; not seen broken |
| A form's fields two to a row, long pages of fields | Right for records opened now and then; the new channel is the exception (#871) |
| The high contrast themes in a system font | On purpose: it follows Windows |
| The inspector of Scenes, long and scrolling | Its sections were set in #401, and the picture comes first |
| Motion | Not judged: a walk of still shots cannot see it |

## What the checks need after the build

- **#533** (shell, look, tours): places found by the navigation's names; an empty project; the tour's offer; a window at 800 px opens on its list. With proposals: the attention line, the class from 1600 px, the first use, the list of Settings.
- **#534** (research, themes, performance): the chart with 1, 2, 5 and 60 readings; Costs with an app key and a project key.
- **#535** (creation): a price beside every paid button; forms unchanged, changed and incomplete.
- **#536** (editing, render): every track in view at 1000 × 700; the count on Render free, blocked and out of date.
- **#537** (publishing): the two *Write again*; the head of a post.
- **#540** (capture run): its shots move with every proposal; it runs after the build.
- **#541** (reviewer): the scores of this study are the *before* for the places that change.
- **#226**: high contrast on Windows with its own font; 125% on a real screen.
