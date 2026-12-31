# Study: the app scored, before, now and after

- Status: Done. Scored again on 2026-12-30, after the fixes: nothing is under 9. What is left is #1019, #1020 and #1021, under #851. The first round was #964 to #975, #983 to #985 and #879.
- Date: 2026-12-29, and 2026-12-30 for the final score
- Kind: a review of the whole app for bugs and for the look, with a score that a second reviewer can repeat.
- Scored first: `main` at `a096084` with four open pull requests merged on top: #959 (`89c45a8`), #960 (`9698f7a`), #961 (`f421333`) and #963 (`df254b9`).

## The question

How good is each place now, from 0 to 10; what is broken; what would bring every place to 9 at least; and how much of a 10 is within reach of code alone. After the fixes a fresh review scores again with the rubric below, and the three numbers stand side by side.

## After the fixes: the final score (2026-12-30)

Scored on `main` at `7137aa0`, with every fix, all four proposals and what their reviews found merged.

| | Before (#726) | 29 December | Estimated | **After** |
| --- | --- | --- | --- | --- |
| The 38 places | 6.8 | 9.2 | 9.9 | **9.9** |
| The 17 stages, from the idea to the post | 7.8 | 9.2 | 9.6 | **9.9** |
| Across the app: works, words, keyboard, themes, widths, help | – | 8.7 | 9.5 | **9.5** |
| Places under 9 | 38 | 8 | 0 | **0** |
| The lowest place | 3.0 | 7.4 | 9.4 | **9.4** |

**Nothing is under 9, and it is not a 10 in everything.** 14 of the 38 places and 11 of the 17 stages lost no check. The lowest place is *Highlights: sources* (9.4); the lowest area is *Widths* (9.0), under its estimate of 9.5. Nothing crashed, and no work or money was lost.

What would take it further is filed under #851, each a pull request of its own: **#1019**, five places that answer wrong or do not answer (the only bugs found); **#1020**, what waits leads and the leading button is in view at 640 and 800 px, which is worth most; **#1021**, ten small look defects.

**How far to trust it**

- The scores were written down before the tables below were opened, but **the reviewer was not fully blind**: the earlier totals, and the list of places under 9, were already known. Every point taken names its check for that reason.
- Part of the last tenths is the reviewer, not the app. In 9 places (*Themes*, *Video: header and stages*, *Capture*, *Highlight*, *Products*, *Channels*, *Ask Bardo*, *Settings: appearance*, *Settings: dossier*) and in most stages, the final passes the estimate either because a later fix went further than planned or because this reviewer did not take a point the other one took, such as the many fields of a channel or the two fields of *Ask Bardo*. The stages read best as "at the estimate, 9.6, or a little over".
- *Before* was scored by eye from 1 to 5 and doubled. With today's rubric it would be about a point kinder (see below).
- A 10 says that no check failed in what was seen. It does not say that nothing can be better.

**Not in any figure:** Windows itself, its high contrast, 125% and a screen reader (#527, #226); sound and motion; an upload with a real account; what the models make, which keeps the default voice of *Narration* open; the later 3D parts (#735, #736).

![Two places in Palco at 640 px where the leading button is out of sight](score-review/5-after-640.png)

### Places

*After* is Clear / Order / Same / Finish / Works, then the mean.

| Place | Before | 29 Dec | Estimated | After | | What still takes points | Answered by |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Overview | 8.5 | 9.4 | 10.0 | 10 / 10 / 9 / 10 / 10 | **9.8** | Caderno, narrow: free rows show an arrow, the paid one a button with text | #1021 |
| Overview, first use | 3.0 | 9.8 | 10.0 | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Research | 7.5 | 9.0 | 9.8 | 10 / 10 / 10 / 10 / 9 | **9.8** | A run with fresh numbers ends with no answer | #1019 |
| Themes | 7.0 | 7.8 | 9.6 | 10 / 9 / 10 / 10 / 10 | **9.8** | At 1920 px the cards use the left half | #1021 |
| Videos | 7.5 | 9.6 | 10.0 | 10 / 10 / 9 / 10 / 10 | **9.8** | As Overview, in Caderno | #1021 |
| Video: header and stages | 7.0 | 9.2 | 9.8 | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Dossier | 7.0 | 8.1 | 9.8 | 10 / 10 / 10 / 9 / 10 | **9.8** | A chip cut in Caderno at 640 px | #1021 |
| Brief (ad) | 8.0 | 9.2 | 9.8 | 10 / 10 / 10 / 9 / 10 | **9.8** | The claims are a box inside a box | #1021 |
| Script | 5.0 | 9.0 | 10.0 | 10 / 10 / 9 / 10 / 10 | **9.8** | On *Music*, Save and Discard changes are on with nothing changed | #1019 |
| Narration | 5.0 | 9.2 | 9.8 | 10 / 10 / 10 / 9 / 10 | **9.8** | The notes of the check are a box inside a box | #1021 |
| Capture | 6.5 | 7.4 | 9.4 | 9 / 10 / 10 / 10 / 10 | **9.8** | *Build* below the fold at 640 px, and at 800 in Caderno | #1020 |
| Scenes | 7.0 | 8.9 | 10.0 | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Clips | 7.5 | 8.6 | 10.0 | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Editor | 7.5 | 9.2 | 9.8 | 10 / 10 / 10 / 9 / 10 | **9.8** | A name shown only to the mouse; focus rings that touch the pictures | – |
| Render | 5.5 | 9.1 | 9.8 | 10 / 10 / 10 / 9 / 10 | **9.8** | One figure smaller and off the baseline of the others | #1021 |
| Publish | 5.5 | 8.4 | 9.8 | 10 / 10 / 10 / 9 / 10 | **9.8** | *Mark as posted* with no link: the error is away from the field, and the keyboard too | #1019 |
| Highlights: sources | 7.0 | 9.0 | 9.8 | 8 / 10 / 10 / 9 / 10 | **9.4** | The open source has no title; the leading *Keep* under the player at 640 px; a player button past its card | #1020 |
| Highlight | 6.5 | 9.4 | 9.6 | 9 / 10 / 10 / 10 / 10 | **9.8** | At 640 and 800 px the leading button is below the window | #1020 |
| World | 7.0 | 8.6 | 9.8 | 9 / 10 / 10 / 10 / 10 | **9.8** | A pose waits for review, and *New character* leads | #1020 |
| Styles | 7.0 | 9.4 | 9.8 | 9 / 10 / 10 / 10 / 10 | **9.8** | Three texts wait, and *New learned style* leads | #1020 |
| Narrators | 7.5 | 9.2 | 10.0 | 9 / 10 / 10 / 10 / 10 | **9.8** | "Global" said twice in a row | #1021 |
| Products | 7.5 | 9.0 | 9.6 | 9 / 10 / 10 / 10 / 10 | **9.8** | "Global" said twice in a row | #1021 |
| Templates | 7.0 | 9.2 | 10.0 | 10 / 10 / 10 / 9 / 10 | **9.8** | A variable breaks in the middle of its braces in Caderno | #1021 |
| Channels | 5.0 | 9.0 | 9.6 | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Accounts | 8.0 | 9.8 | 10.0 | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Performance | 4.5 | 9.0 | 10.0 | 10 / 10 / 10 / 9 / 10 | **9.8** | A gap in the title with one channel | #1021 |
| Library | 8.5 | 9.4 | 10.0 | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Jobs | 6.0 | 9.4 | 10.0 | 10 / 10 / 10 / 10 / 9.5 | **9.9** | A missing vision model is blamed on ffmpeg | #1019 |
| Costs | 7.0 | 9.0 | 10.0 | 10 / 10 / 10 / 9 / 10 | **9.8** | A chip cut in Palco at 640 px | #1021 |
| Guide | 8.5 | 9.8 | 10.0 | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Ask Bardo | 8.0 | 9.8 | 9.8 | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Search (Ctrl+K) | 7.5 | 10.0 | 10.0 | 10 / 10 / 10 / 10 / 9 | **9.8** | A waiting idea is not found by its title | #1019 |
| Appearance panel | 8.5 | 10.0 | 10.0 | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Settings: keys and plans | 6.0 | 10.0 | 10.0 | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Settings: appearance | 7.5 | 9.8 | 9.8 | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Settings: dossier | 5.0 | 9.6 | 9.6 | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Settings: this project | 7.5 | 8.8 | 10.0 | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Settings: the other places | 7.5 | 9.6 | 10.0 | 10 / 10 / 10 / 9 / 10 | **9.8** | A chip cut in *About*, Bancada at 800 px | #1021 |

### From the idea to the post

*Asks / Carries / Guards / Starts*, then the mean.

| Stage | Before | 29 Dec | Estimated | After | | Why |
| --- | --- | --- | --- | --- | --- | --- |
| Research | 7 | 9.5 | 9.75 | 10 / 9 / 10 / 10 | **9.75** | A run that finds everything fresh does not say so (#1019) |
| Ideas | 6.5 | 8.75 | 9.5 | 10 / 9 / 10 / 10 | **9.75** | The navigation counts the ideas that wait and opens on *Research* (#1020) |
| Dossier | 9.5 | 9.5 | 9.75 | 10 / 10 / 10 / 10 | **10** | No check lost |
| Brief (ads) | 10 | 9.75 | 10 | 10 / 10 / 10 / 10 | **10** | No check lost |
| Script | 5 | 8.75 | 9.75 | 10 / 10 / 10 / 10 | **10** | No check lost |
| Narration | 8 | 9.25 | 9.25 | 9 / 10 / 10 / 10 | **9.75** | The narrator is asked for only here when the channel has none; the default voice model is still open |
| Scenes | 8.5 | 9.25 | 9.5 | 10 / 10 / 10 / 10 | **10** | No check lost |
| Clips | 8.5 | 9.25 | 9.75 | 10 / 10 / 10 / 10 | **10** | No check lost |
| Music | 6 | 9 | 9.25 | 9 / 10 / 10 / 10 | **9.75** | A script goes on with no word that the music is missing, until *Render* says it |
| Edit | 8.5 | 9.25 | 9.5 | 10 / 10 / 10 / 10 | **10** | No check lost |
| Render | 9 | 9.5 | 10 | 10 / 10 / 10 / 10 | **10** | No check lost |
| Post texts | 7 | 9.25 | 9.5 | 10 / 10 / 10 / 10 | **10** | No check lost |
| Thumbnail, chapters | 6 | 8.75 | 9.25 | 10 / 10 / 10 / 10 | **10** | No check lost |
| Upload and post | – | 8 | 9.5 | 10 / 9 / 10 / 10 | **9.75** | The link of a post is asked for with no field in hand (#1019) |
| Highlights | 9 | 9.5 | 9.75 | 10 / 9 / 10 / 10 | **9.75** | The leading button of a cut is out of sight in a narrow window (#1020) |
| Run ahead | 8 | 9.5 | 9.5 | 10 / 10 / 10 / 10 | **10** | No check lost |
| Performance | 7.5 | 9.25 | 9.25 | 10 / 10 / 10 / 10 | **10** | No check lost |

### Across the app

| Area | 29 Dec | Estimated | After | Why |
| --- | --- | --- | --- | --- |
| Works | 8.0 | 9.5 | **9.5** | Nothing crashed, and no work or money was lost. Five small answers that are wrong or missing (#1019) |
| Words and languages | 7.5 | 9.5 | **9.5** | One name for each thing. One wrong text, "Global" twice, one tour card twice as long as the others |
| Keyboard and focus | 9.5 | 9.5 | **9.5** | The editor included. In a wide window *No jobs* and the search box take no Tab stop; words of a narration play by mouse only |
| Themes and styles | 9.5 | 9.5 | **9.8** | Ten themes and three styles hold; the figures of *Render* differ in Palco |
| Widths, 640 to 1920 px | 8.0 | 9.5 | **9.0** | Below its estimate: at 640 and 800 px three leading buttons are out of sight (#1020), four chips are cut, and *Ideas* leaves half of a 1920 px window |
| Guide, tours and help | 9.5 | 9.5 | **9.5** | Every tour started walks by keyboard; F1 opens the page of the place. One card is long |

### How it was done

- **Shot:** the same 52 places, themes, languages and sizes as on 29 December, in the three styles: 780 pictures, and a log of every text wider than its box.
- **Used by hand:** a fresh install up to its first channel; approving an idea and opening its video; the editor (play, split, undo); a render of three files, cancelled and resumed; an export for YouTube; the cuts of a highlight; forms left with unsaved words; a wrong budget; the search; tours and Tab walks by keyboard.
- **Checked:** each bug against the code and the open issues. **No paid call:** stand-in keys, with the network blocked.

## Before the fixes: the first score (2026-12-29)

From here on the page is as it was written before the fixes: *Now* means 29 December.

| | Before (#726) | Now | Estimated |
| --- | --- | --- | --- |
| The 38 places | 6.8 | **9.2** | **9.9** |
| The 17 stages, from the idea to the post | 7.8 | **9.2** | **9.6** |
| Across the app: works, words, keyboard, themes, widths, help | – | **8.7** | **9.5** |
| Places under 9 | 38 | 8 | 0 |
| The lowest place | 3.0 | 7.4 | 9.4 |

The average hides the point: 8 places are under 9 (Capture 7.4, Themes 7.8, Dossier 8.1, Publish 8.4, Clips 8.6, World 8.6, Settings: this project 8.8, Scenes 8.9), and so are four stages of the flow. What pulls them down:

1. **Two steps of the way have no way on.** An idea that was approved has no button to its video, and a script can only begin with a paid call: there is no place to type or paste one.
2. **The last step is the hardest to find.** On *Publish*, uploading and linking the post are about 1,700 px down, under the checks, the chapters and the thumbnail.
3. **A refusal says where to go and does not take you.** About 35 texts name a tab of Settings with no button.
4. **What waits is not what leads.** Dossier, Clips, Highlights and an ad's brief open on, or lead with, something other than the thing that waits.
5. **Small things in many places.** "1 files", a finished scene drawn as an empty tile, titles cut in a narrow window.

Nothing crashed and nothing typed was lost.

**How to read the comparison.** #726 scored by eye from 1 to 5, and those figures are doubled here. The new rubric counts checks, and is kinder. To know by how much, twelve of the old places (Overview, Themes, Performance, Channels, Script, Scenes, Render, Publish, Costs, Dossier, Narration, World) were scored again from the old pictures with the new rubric, on the four criteria a picture shows: **7.3 then, 8.8 now**, where doubling says 6.2. So about one point of the gain is the ruler.

**How to read the estimate.** It gives back only the checks the filed issues, #962, #879 and the proposals answer. It is a ceiling: a fresh reviewer finds new things, as this one did after every fix of #726. A final average of 9.5 with no place under 9 would be a good result.

## The rubric

A place is scored in the default window (1260 × 780) and then at 640, 800 and 1920 px, in the three interface styles together, light, dark and both high contrasts, in Portuguese and in English, with example data and in a fresh install. A fault in one style, one language or one width counts.

**Clear, Order, Same, Finish.** Five checks each, worth 2 points: 2 when it holds, 1 when it holds in part or fails in one style, language or width, 0 when it fails.

| | Clear | Order | Same | Finish |
| --- | --- | --- | --- | --- |
| 1 | The title says what the place or the open record is | Content starts by 180 px, 220 with the attention line | Text has its role; titles alike | Edges line up |
| 2 | The next step is in view without scrolling and is the leading button | One leading button | Choices, filters and buttons come from the kit | No text cut or over another, 640 to 1920 px, both languages |
| 3 | A state is said in words, never by color or shape alone | What matters most is first and largest; the rest is folded | Header, panel, list and record behave as in sibling places | Even spacing, no box inside a box |
| 4 | An empty or locked place says why and has the button | What belongs together is together, once | Nothing is lost in any style | Pictures and graphs shown well: every video and scene with its picture |
| 5 | One name for one thing, no word from inside the app, read once | Width is used: under a third blank while the content scrolls, at 1260, 1600 and 1920 px | Legible in every theme | Focus, hover, tooltips and keyboard |

**Works.** Starts at 10. Take 4 for lost work or money, 2 for a wrong result or a dead end, 1 for an action that fails or answers without a way on, 0.5 for a wrong text.

The score of a place is the mean of the five. A stage of the flow has four criteria from 0 to 10: *Asks* (the right question at the right time), *Carries* (uses what is known, and takes you on), *Guards* (what is said before money or a post), *Starts* (the defaults). An area across the app is one figure with its reason.

**Rules for the next reviewer**
- Score what is on screen, not what was merged. Name the check behind every point taken.
- What is decided in `docs/spec/`, and what the two studies of #726 list as left as it is, takes no point.
- What was not seen is listed as not seen; it is neither a 10 nor a 0.
- Do not read the scores below before giving yours.

## Scores: places

*Now* and *Estimated* are Clear / Order / Same / Finish / Works, then the mean.

| Place | Before | Now | | Estimated | | What takes the points | Answered by |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Overview | 8.5 | 8 / 9 / 10 / 10 / 10 | **9.4** | 10 / 10 / 10 / 10 / 10 | **10.0** | In Bancada the stage is dashes with no word; pages stop at 920 px | #975, C |
| Overview, first use | 3.0 | 10 / 9 / 10 / 10 / 10 | **9.8** | 10 / 10 / 10 / 10 / 10 | **10.0** | Three steps that lead; half the page is blank | C |
| Research | 7.5 | 9 / 7 / 10 / 10 / 9 | **9.0** | 10 / 9 / 10 / 10 / 10 | **9.8** | Runs the research again instead of going on; the length is said on every card; no way to the privacy policy | #965, #968, #975 |
| Themes | 7.0 | 7 / 7 / 10 / 9 / 6 | **7.8** | 9 / 9 / 10 / 10 / 10 | **9.6** | An approved idea leads nowhere; two names for ideas; many figures per idea | #964, #965, #879, D |
| Videos | 7.5 | 9 / 9 / 10 / 10 / 10 | **9.6** | 10 / 10 / 10 / 10 / 10 | **10.0** | The format in full on every row; the table stops at 920 px | #879, C |
| Video: header and stages | 7.0 | 9 / 9 / 10 / 8 / 10 | **9.2** | 10 / 10 / 10 / 9 / 10 | **9.8** | In a narrow window the title is "The..." beside a button that is off | #970 |
| Dossier | 7.0 | 8 / 5 / 9 / 9 / 9.5 | **8.1** | 10 / 9 / 10 / 10 / 10 | **9.8** | The AI check stands before the entries; adding leads while two wait | #969, #965 |
| Brief (ad) | 8.0 | 8 / 9 / 10 / 9 / 10 | **9.2** | 10 / 10 / 10 / 9 / 10 | **9.8** | The button that confirms is about 1,350 px down | #968 |
| Script | 5.0 | 8 / 10 / 10 / 10 / 7 | **9.0** | 10 / 10 / 10 / 10 / 10 | **10.0** | Only the AI can start a script; without a key it is a dead end | A, #965, #879 |
| Narration | 5.0 | 9 / 8 / 10 / 10 / 9 | **9.2** | 10 / 9 / 10 / 10 / 10 | **9.8** | Making it again is under the checks; the refusal has no button | #965, C |
| Capture | 6.5 | 8 / 5 / 8 / 7 / 9 | **7.4** | 9 / 9 / 10 / 9 / 10 | **9.4** | Three cards before the takes; the recording cannot be played | #972, #965 |
| Scenes | 7.0 | 9 / 9 / 10 / 8 / 8.5 | **8.9** | 10 / 10 / 10 / 10 / 10 | **10.0** | A finished composed scene has no picture; "1 clips" | #967, #966, #965, C |
| Clips | 7.5 | 8 / 8 / 10 / 8 / 9 | **8.6** | 10 / 10 / 10 / 10 / 10 | **10.0** | As Scenes; opens on the first scene while two clips wait for review | #967, #968, #965, C |
| Editor | 7.5 | 9 / 9 / 10 / 8 / 10 | **9.2** | 10 / 10 / 10 / 9 / 10 | **9.8** | No picture for a composed scene; proxies counted twice; a ruler label under the playhead | #967, #975 |
| Render | 5.5 | 8 / 9 / 10 / 9 / 9.5 | **9.1** | 10 / 10 / 10 / 9 / 10 | **9.8** | Once rendered, nothing leads to Publish; "1 files" | #968, #966 |
| Publish | 5.5 | 9 / 6 / 10 / 10 / 7 | **8.4** | 10 / 9 / 10 / 10 / 10 | **9.8** | Uploading and posting are at the very bottom, about 1,700 px down; says Ready for a file that is gone | B, #962, #965, #975 |
| Highlights: sources | 7.0 | 8 / 8 / 10 / 9 / 10 | **9.0** | 10 / 10 / 10 / 9 / 10 | **9.8** | Opens on Details while moments wait on another tab | #968 |
| Highlight | 6.5 | 10 / 8 / 10 / 9 / 10 | **9.4** | 10 / 9 / 10 / 9 / 10 | **9.6** | Two buttons for one action; six cards of settings | #975 |
| World | 7.0 | 8 / 8 / 9 / 9 / 9 | **8.6** | 10 / 10 / 10 / 9 / 10 | **9.8** | The portrait is below the fold; the title says Edit character | #971, #965 |
| Styles | 7.0 | 10 / 9 / 10 / 9 / 9 | **9.4** | 10 / 9 / 10 / 10 / 10 | **9.8** | A proposed text is announced more than once; the name is cut in Palco at 640 px | #970, #965 |
| Narrators | 7.5 | 8 / 10 / 9 / 10 / 9 | **9.2** | 10 / 10 / 10 / 10 / 10 | **10.0** | Title says Edit narrator; persona and narrator for one thing | #971, #879, #965 |
| Products | 7.5 | 9 / 9 / 9 / 9 / 9 | **9.0** | 10 / 9 / 10 / 9 / 10 | **9.6** | Title says Edit product; dates under every picture | #971, #965 |
| Templates | 7.0 | 8 / 9 / 9 / 10 / 10 | **9.2** | 10 / 10 / 10 / 10 / 10 | **10.0** | Save is on with nothing changed; in Portuguese its name is also the AI models' | #975, D |
| Channels | 5.0 | 8 / 9 / 9 / 9 / 10 | **9.0** | 9 / 9 / 10 / 10 / 10 | **9.6** | Title says Edit channel; about 40 fields; summaries cut | #971, #975 |
| Accounts | 8.0 | 10 / 9 / 10 / 10 / 10 | **9.8** | 10 / 10 / 10 / 10 / 10 | **10.0** | Stops at 920 px | C |
| Performance | 4.5 | 9 / 6 / 10 / 10 / 10 | **9.0** | 10 / 10 / 10 / 10 / 10 | **10.0** | Channel, post, channel again; empty figures beside the empty state | #974, C |
| Library | 8.5 | 8 / 10 / 9 / 10 / 10 | **9.4** | 10 / 10 / 10 / 10 / 10 | **10.0** | Same titles as World, Narrators and Products | #971, #879 |
| Jobs | 6.0 | 8 / 10 / 10 / 9 / 10 | **9.4** | 10 / 10 / 10 / 10 / 10 | **10.0** | A failed job shows 100%; the video's name is what gets cut | #975 |
| Costs | 7.0 | 8 / 9 / 9 / 9 / 10 | **9.0** | 10 / 10 / 10 / 10 / 10 | **10.0** | "0 providers"; names cut with room below; a trail that does nothing | #974, #966, C |
| Guide | 8.5 | 10 / 10 / 10 / 9 / 10 | **9.8** | 10 / 10 / 10 / 10 / 10 | **10.0** | The index cuts its longest names | #975 |
| Ask Bardo | 8.0 | 10 / 9 / 10 / 10 / 10 | **9.8** | 10 / 9 / 10 / 10 / 10 | **9.8** | Two fields to write in: which one asks what | – |
| Search (Ctrl+K) | 7.5 | 10 / 10 / 10 / 10 / 10 | **10.0** | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Appearance panel | 8.5 | 10 / 10 / 10 / 10 / 10 | **10.0** | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Settings: keys and plans | 6.0 | 10 / 10 / 10 / 10 / 10 | **10.0** | 10 / 10 / 10 / 10 / 10 | **10.0** | No check lost | – |
| Settings: appearance | 7.5 | 10 / 10 / 10 / 9 / 10 | **9.8** | 10 / 10 / 10 / 9 / 10 | **9.8** | The rows of themes leave holes | – |
| Settings: dossier | 5.0 | 9 / 9 / 10 / 10 / 10 | **9.6** | 9 / 9 / 10 / 10 / 10 | **9.6** | A long table of licenses in the terms of the licenses | – |
| Settings: this project | 7.5 | 9 / 8 / 8 / 9 / 10 | **8.8** | 10 / 10 / 10 / 10 / 10 | **10.0** | A wall of open fields where Keys and plans is a list; an error cut | #973, #970 |
| Settings: the other places | 7.5 | 10 / 10 / 10 / 8 / 10 | **9.6** | 10 / 10 / 10 / 10 / 10 | **10.0** | Titles cut at 640 px; a heading over the wrong column in Networks | #970, #879 |

*Settings: this project* had no line of its own in #726 and takes the one of the other tabs.

## Scores: from the idea to the post

*Asks / Carries / Guards / Starts*, then the mean. Read and seen, never paid for: whether the words, the pictures and the voice are good is not in these figures.

| Stage | Before | Now | | Estimated | | Why |
| --- | --- | --- | --- | --- | --- | --- |
| Research | 7 | 10 / 9 / 9 / 10 | **9.5** | 10 / 9 / 10 / 10 | **9.75** | Measures the format and goes on to ideas; the privacy refusal has no button |
| Ideas | 6.5 | 10 / 6 / 10 / 9 | **8.75** | 10 / 9 / 10 / 9 | **9.5** | Format, first line and own results are in; an approved idea does not lead to its video |
| Dossier | 9.5 | 10 / 10 / 9 / 9 | **9.5** | 10 / 10 / 10 / 9 | **9.75** | Still the strongest; its waiting entries are not what leads |
| Brief (ads) | 10 | 9 / 10 / 10 / 10 | **9.75** | 10 / 10 / 10 / 10 | **10** | All settled before a word is written; the last button is out of sight |
| Script | 5 | 6 / 10 / 10 / 9 | **8.75** | 10 / 10 / 10 / 9 | **9.75** | Written for its format, with your note and a length check; a script of your own cannot be brought in |
| Narration | 8 | 10 / 9 / 10 / 8 | **9.25** | 10 / 9 / 10 / 8 | **9.25** | Length and facts are said before paying; which voice model is the better default only ears can tell |
| Scenes | 8.5 | 9 / 9 / 10 / 9 | **9.25** | 10 / 9 / 10 / 9 | **9.5** | Openings are cut for the format |
| Clips | 8.5 | 8 / 10 / 10 / 9 | **9.25** | 10 / 10 / 10 / 9 | **9.75** | The hook is made at 1080p; the review that waits is not what opens |
| Music | 6 | 9 / 9 / 9 / 9 | **9** | 9 / 9 / 10 / 9 | **9.25** | Written from the script and offered where it is missing |
| Edit | 8.5 | 9 / 9 / 10 / 9 | **9.25** | 9 / 10 / 10 / 9 | **9.5** | Opening text, pacing and cut suggestions |
| Render | 9 | 10 / 8 / 10 / 10 | **9.5** | 10 / 10 / 10 / 10 | **10** | Says what is missing; does not lead on to Publish |
| Post texts | 7 | 10 / 9 / 9 / 9 | **9.25** | 10 / 9 / 10 / 9 | **9.5** | Three titles, told the format |
| Thumbnail, chapters | 6 | 8 / 9 / 9 / 9 | **8.75** | 9 / 9 / 10 / 9 | **9.25** | Written from the script; still far down the page |
| Upload and post | – | 7 / 9 / 7 / 9 | **8** | 10 / 9 / 10 / 9 | **9.5** | The last step is the hardest to find; Ready for a file that is gone (#962) |
| Highlights | 9 | 9 / 10 / 10 / 9 | **9.5** | 10 / 10 / 10 / 9 | **9.75** | Suggestions wait behind a tab |
| Run ahead | 8 | 10 / 9 / 10 / 9 | **9.5** | 10 / 9 / 10 / 9 | **9.5** | Now with music and thumbnail |
| Performance | 7.5 | 9 / 9 / 10 / 9 | **9.25** | 9 / 9 / 10 / 9 | **9.25** | Results reach the next ideas |

## Scores: across the app

| Area | Now | Estimated | Why |
| --- | --- | --- | --- |
| Works | **8.0** | **9.5** | No crash and no lost work in the pass: a fresh install, an idea to its script, a cut, three renders and four exports. One dead end (Ideas), one way in that is missing (Script), one wrong "Ready" (#962), refusals with no button |
| Words and languages | **7.5** | **9.5** | 22 texts wrong with a count of one; ideas and themes; persona and narrator; in Portuguese, Modelos for two things |
| Keyboard and focus | **9.5** | **9.5** | Every place walked with Tab in the reviews of the last days; spot checks here |
| Themes and styles | **9.5** | **9.5** | Light, dark and both high contrasts hold in the three styles |
| Widths, 640 to 1920 px | **8.0** | **9.5** | Nothing overlaps; titles lost at 640; from 1200 to 1599 px a page stops at 920 |
| Guide, tours and help | **9.5** | **9.5** | Every place has its page and its tour; the index cuts names |

## What cannot be scored here

A 9 in these needs something other than this code or this machine, and no figure above claims it:

- **Windows itself:** its title bar, its own high contrast and font, 125% on a real screen, screen readers. Waits for the AI QA pass (#527, #528) and the manual regression (#226).
- **What the models make:** scripts, pictures, voices, clips. Only the capture run (#540) shows it. The default voice model of *Narration* stays open until then, which keeps that stage at 9.25.
- **Sound and motion:** heard and seen moving by a person.
- **Speed:** the pass ran with a processor drawing the screen. Typing and lists were measured in #944 and #946.
- **3D scenes:** the later parts (#735, #736) do not exist yet.

## Fixes

Filed, each a pull request of its own. The order and what may run beside what are in #851.

| Order | Issue | Size | What a user sees today |
| --- | --- | --- | --- |
| 1 | #964 Ideas: approving an idea opens the way to its video | S | "Video started" and no way to it |
| 2 | #967 A composed scene shows its picture wherever scenes are listed | S | A finished scene drawn as an empty tile |
| 3 | #970 A narrow window keeps the title before a button that is off | S | "The..." beside a button that is off |
| 4 | #966 One of a thing is written in the singular | S | "Render 1 files now?" |
| 5 | #965 A refusal that names a place has the button that goes there | M | "Save a Claude key under Settings", with nothing to press |
| 6 | #969 Dossier: the entries come before the AI check, and confirming leads | S | The paid check stands before the entries it is about |
| 7 | #968 The leading button is the next step, and it is in view | M | The button of the next step out of sight, or not leading |
| 8 | #971 A record's title is its name, and a character opens on its portrait | M | "Edit character", and the face below the fold |
| 9 | #972 Capture: hear and see the recording, and the takes come first | M | Three cards of text, and a recording that cannot be played |
| 10 | #973 Settings › This project lists its keys as Keys and plans does | S | Fifteen open key fields |
| 11 | #974 Performance and Costs: order, repeats and what zero says | S | Channel, one post, channel again |
| 12 | #975 Small defects of the scored review | M | Eleven small ones |

Last, alone: #879 (words), then the final score. #962 comes before #968.

![An approved idea, with no way to its video](score-review/1-idea-approved.png)

![The Capture stage](score-review/3-capture.png)

![A title in a narrow window](score-review/4-title-640.png)

## Proposals

Each changes how a screen works or a name the owner knows, so each was put to the owner, who chose all four on 2026-12-29. A and B are needed for 9 in every stage; without C and D the average loses about 0.1.

### A. A script of your own (#983)

- **Today:** *Script* with no script has one button, **Generate script · about $0.16**. Someone who has a text, or has no key, stops there, and so does everything after.
- **Proposed:** **Write it myself** beside it opens the same page, empty, to type or paste. The first **Save** makes the script; the checks, the length and the narration work on it as on any other. **Generate** stays, and the new script waits beside a text of your own until it is accepted. An ad's brief still comes first.
- **Moves:** Script 9.0 to 10; the stage 8.75 to 9.75, and it stays under 9 without this. **Size:** M, not the S first said here: the table of scripts has to change. After #961.

### B. Publish starts with publishing (#984)

![The foot of Publish, where uploading is](score-review/2-publish-foot.png)

- **Today:** the head has **Export**, then come the player, the texts, their check, chapters, thumbnail, the note on synthetic content and the render. The upload, the folder of the export and the link of the post are last. After an export no button leads. With an account connected, **Export** still leads.
- **Proposed:** a block *Post* right under the network's name with the one thing to do next: **Review upload** when its account is connected, **Export** when it is not, then **Show in folder** and the field for the link. What the network must be told (synthetic content) sits there too. Texts, check, chapters and thumbnail follow.
- **Moves:** Publish 8.4 to 9.8; the stage 8 to 9.5, and it stays under 9 without this. **Size:** M. After #962 and #968.

### C. Windows from 1200 to 1599 px are used (#985)

- **Today:** #901 gave windows from 1600 px their own layout. Between 1200 and 1599, the default window among them, a page stops at 920 px (680 in Caderno) while the header, the notices and the figures go to the edge: two right edges, and in Palco the money of *Overview* and the side of *Costs* fall below the fold. In Caderno, *Scenes* and *Clips* leave half of a 1920 px window blank.
- **Proposed:** pages with lists, tables and cards fill the window from 1200 px; texts and forms keep their measure. In Caderno the scenes take the width of the page and the script keeps its column.
- **Moves:** 0.2 on about ten places, *Widths* 8 to 9.5. **Size:** M. After #971. Changes *Narrower windows* in `docs/spec/interface-styles.md`.

### D. One name for each thing (#879)

- **Today:** the place, its count and its buttons say *Ideas*; its tab, **Suggest themes** and the messages say *Themes*, which is also a field of the channel. In Portuguese, *Modelos* is the place of the prompt templates and also the AI models in Settings and Costs.
- **Proposed:** *Ideas* everywhere, *Themes* only for the channel's recurring subjects. In Portuguese the place becomes *Modelos de prompt*. Built inside #879, where *Search or go to* still finds the old names.
- **Moves:** Themes, Templates and *Words*. **Size:** S.

## How it was done

- **Shot:** 52 places in the three styles: light in Portuguese at 1260 × 780, light in English at 1260 × 2300, dark in English at 1920 × 1040, high contrast dark in Portuguese at 640 × 600 and high contrast light in English at 800 × 700. 780 shots, and a log of every text cut by its box.
- **Used by hand:** a fresh install with no key, from the channel to the script; with example data, the editor (split, play, undo), a render for three networks, the export of four, approving ideas, highlights, the project menu, Publish with accounts connected.
- **Checked:** each bug against the code. Open issues and pull requests are not repeated here.
- **No paid call.**
