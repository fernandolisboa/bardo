# Interface styles spec

- Status: Proposed. Defaults chosen on 2026-12-02, and the retirement of the Workspace and Studio layouts decided on 2026-12-03; each slice may revisit its own details before it starts.
- Date: 2026-12-02
- Parent issue: #393 (a sub-issue of the PRD, #4)
- Builds on: interface themes (#59), screen parts (#60), layouts (#61), the title bar drawn by Bardo, the project switcher and project colors (ADR-0047), the compact video header (#366), guided tours and the Guide, the settings file (#162), chat placement (#371)
- Decision record: ADR-0053 (`docs/adr/0053-a-style-places-and-shapes-the-interface-a-theme-only-colors-it.md`)
- Screens: `docs/design/styles.md`

## Goal

Bardo works, and looks unfinished. An audit of the showcase walk's screenshots on 2026-12-02 (35 places in both layouts and both languages, the ten themes on the places the walk shows them in, at 1000 × 700 and 640 × 600; samples in `docs/design/earlier/before-styles/`) found the same causes on every screen:

| # | Problem | What shows |
| --- | --- | --- |
| 1 | The header swallows the screen | On the Scenes stage at 1000 × 700 the scenes start 408 px down in Workspace (58% of the window) and 368 px down in Studio (53%). No scene picture fits above the fold. |
| 2 | No type scale | Screen, section and card titles sit between 14 and 20 px at similar weights. |
| 3 | Everything is a box with the same border | Cards inside cards inside panels, all with a 1 px border on nearly equal grounds. No levels, no shadow. |
| 4 | The accent does everything | Selection, primary buttons, "next step", "new" chips, the current stage, priority and the budget warning share one color. The Overview shows a primary button per video. |
| 5 | Chips, buttons and facts look alike | A narrator's name and a format read as buttons; ordinary buttons read as labels; the segmented control marks its choice in gray, as if disabled. |
| 6 | Help competes with the work | Two tour buttons with "new" marks in every header, an info mark beside most labels, a fixed sentence under every title. |
| 7 | A video app with almost no pictures | The Overview, the video list and Ideas are text only; scene pictures are small and below the fold. |
| 8 | Studio does not scale | Its top tabs wrap to two rows at 1260 px (en-US) and three at 1000 px (pt-BR); the stage tabs wrap too. |
| 9 | Uneven density | A loose sidebar beside tight forms; Overview cards spend 150 px on three lines; the right column changes width from screen to screen. |
| 10 | Long forms with no grouping | Narrators, World, Products and Channels are one full-width column of equal fields, with loose actions above. |

The editor is the exception: its own palette, even density and a clear hierarchy.

This feature gives the interface a **common foundation** (a type scale, a spacing scale with densities, surface levels, a rule for the accent, a one-line header, pictures first) and, on it, three **interface styles** the user chooses between: **Bancada**, **Palco** and **Caderno**. A style is chosen like a theme: in Settings › Appearance and from an **Appearance** button in the title bar.

## Principles

- **Screens build parts; a style arranges and shapes them.** The rule of layouts stays (CONTEXT.md, *Layout*): a screen decides what is shown and what a click does, never where it goes or how it is drawn. Every part and every action a screen builds is reachable in every style, under the same label and with the same rank. A style may fold a part behind a disclosure or a menu, never drop it, and never rewrites a text: a fact has one short form, and a style only chooses how facts are joined and where they sit. Three styles must not become three apps.
- **Four independent choices.** *Style* (where things go and their shape), *Theme* (colors), *Accent* (the color of the primary action and the selection) and *Density* (how much fits). Changing one never resets another. Each applies at once, without a restart, and keeps the place, the selection, the scroll and what is typed in unsaved fields, as changing the layout does today.
- **The accent means one thing.** One primary action per screen, and what is chosen. Warnings, news, priority and "to review" have their own treatments, and no state is told by color alone.
- **The work starts high.** At comfortable density and 100% size, a screen's collection or content starts no lower than 180 px from the top of a 1000 × 700 window (today, 408 on the Scenes stage). When a video has something to say, its attention line (*Notices*, below) stands above that and takes 40 px at most, however many notices there are.
- **Pictures first.** A video and a scene are always shown with their picture.
- **Help in one place.** One help button per screen; an info mark only where it earns its place.
- **Every combination is legible.** Contrast is tested for every theme and every accent it accepts. A stored choice that cannot be shown under the current theme is kept, not shown, and the control says so.
- **Nothing the user set is lost.** Stored choices migrate; a value this version does not know reads as the default.
- **Made to grow.** More styles and more choices are expected after these. A new style is its values, one arrangement and its card, with no change to any screen; a new choice is one more input of the function that resolves the look, with its test. Nothing counts styles: the Style control, the Appearance panel and the showcase walk take however many exist.

## Vocabulary

Each slice adds its terms to `docs/CONTEXT.md` when it lands.

| Term | Meaning |
| --- | --- |
| **Interface style** | Where every screen places its parts and how they are shaped: the navigation, the header, the type families and sizes, corners, heights, and how surfaces are told apart. Three ship: Bancada, Palco, Caderno. Chosen per profile. Takes the place of **Layout**. Never changes what anything does, and never a color. On the screen always *Interface style* (pt-BR *Estilo da interface*), never *Style* alone: a *visual style* is the look of a video's pictures (ADR-0032), and the Styles place of the navigation holds those and what was learned from reference videos (#381). In code, `UiStyle`. |
| **Interface theme** | The colors of the interface, as today, in ten schemes. A base theme no longer carries corners or a font; a terminal theme still does (below). |
| **Theme preference** | A light theme, a dark theme, and the **mode** that says which shows: light, dark, or following Windows. Both themes are kept whichever shows. |
| **Accent** | The color of the primary action and of what is chosen. *Automatic* (the style's choice), one of the eight project colors, or *the open project's color*. |
| **Density** | Compact, comfortable or spacious: the heights of rows and controls, paddings and gaps. Never a type size. |
| **Interface size** | 90, 100, 110 or 125%: how large type and spacing are drawn, together. It is the window's rem (16 px at 100%), the same in every style. Not a style's sizes, and not density. |
| **Type scale** | Five named text roles (caption, body, heading, title, display) in two weights. A style gives each a family and a size. |
| **Surface level** | One of four: *ground* (the window), *panel*, *raised* (a card, a chosen segment) and *overlay* (menus, popovers, dialogs). A style decides how levels are told apart: tone, lines or shadow. A field or a well is not a level: it is the theme's sunken tone, inside any level. |
| **Scenes view** | How the scenes of a video are shown on the Scenes and Clips stages: *table*, *gallery* or *reading*. Any style shows any view; each has a default. Not the storyboard plan (ADR-0029), which says what the scenes are. |
| **Miniature** | The small picture that stands for a video or a scene wherever it is listed. |
| **Appearance button** | The button in the title bar that opens the quick choices: style, mode and theme, accent, density. |

## The common foundation

It holds in every style. A style supplies the values.

### Type

| Role | Used for |
| --- | --- |
| **caption** | Column heads, labels, counters, times, secondary lines |
| **body** | Everything else, the title of a list's row included |
| **heading** | Titles of cards, sections and the inspector |
| **title** | The screen's title |
| **display** | A featured title or figure (the video to resume, the month's spending) |

Two weights: regular and one strong weight (semibold). Today's medium goes to one or the other. Figures (prices, times, counts) line up in columns with tabular figures (the `tnum` feature), which the styles' proportional families carry and the text system applies on Windows and on Linux (#394). They line up within one weight (a semibold figure is wider than a regular one in Geist and in Barlow), so a column of figures keeps one weight. Outside the terminal themes, which are monospace throughout, figures are drawn in the text's face (#644): a monospace family inside proportional text leaves a gap each side of an amount's mark and changes face mid-line. A family whose figures are proportional by default gets a cut of its own with tabular figures (*Geist Tabular*, *Instrument Sans Tabular*), and a high contrast theme draws its figures in the system's font, as its text. A family is embedded as static files, one per weight, as JetBrains Mono is: a variable file's weight is applied by DirectWrite and not by the text system GPUI uses on Linux, and a static file draws the same on both. A family is asked for by a name the text system of Windows finds: "Barlow Condensed" is not found by that name there, so #405 embeds it under a family name of its own, *Barlow Titling* (the same outlines, the name tables rewritten, as the license allows under another name). No text role is smaller than 11 px at any interface size. The kit's text helpers take a role, not a number.

As fixed in #866: a text that names no role inherits the size of the window, 16 px in every style, which made the names of a list larger than the title of the record they open in Bancada, and the title of a check smaller than what it holds in Palco. The size ratchet reads sizes in the sources and cannot see one that is missing, so a test (`crates/ui/src/text_roles.rs`) draws every place with the showcase's data, in every style, at 1260 × 780 and 640 × 600 px, and fails with each text laid out at that size. For a state those data do not reach, the window's own size is the body's (`kit::text_ground`). The title of a list's row is the body role in every style, the chosen one no larger; a row with nothing under its title is as high as the density's row.

### Spacing and density

Paddings and gaps come from one scale of seven steps: 0.25, 0.5, 0.75, 1, 1.25, 1.5 and 2 rem, which are 4, 8, 12, 16, 20, 24 and 32 px at 100% size. The scale is in rem units because the code already is: nine in ten of the paddings and gaps the interface crate writes are GPUI's rem helpers on these very steps (`gap_2`, `px_3`), and a size in rem units follows the interface size by itself.

**The window's rem is 16 px times the interface size, and the same in every style.** A style never changes it: the scale belongs to every style, and what the component library draws is in rem units too. The spike (#394, `docs/spikes/control-sizes.md`) measured what a rem per style does: no rem gives a style its control height and its text together, and one fit to the text bends every step of the scale (4, 7, 11, 15, 19, 22 and 30 px for Bancada).

A style gives, for each density, the heights of a control, a row and a row with a miniature, and the padding of a panel (the table under *The three styles*). These and the text roles are written as px at 100% and applied in rem units (the value over 16), so they follow the interface size too. The header, the stage strip and the toolbar have one height per style and do not follow density. The inspector and the aside have one width each per style and window class (*Narrower windows*), the same on every screen.

As fixed in #867: a screen has one left edge. Its header, tabs, toolbar and notices and what a page holds start 16 px from the screen's side (`PAGE_PAD` in `layout/common.rs`; a page had 24), and a test (`crates/ui/src/page_edge.rs`) compares them on one page of each kind, in every style, at 640, 1000, 1260 and 1920 px. A floating card that starts the screen (Palco's list, its table of scenes) starts there too, and so do the rows of a list beside a record in the other styles. A record beside its list keeps its own 24. What draws no frame gives its padding back at the start of a line, so its words stand under the words over it: the first tab, whose mark is as wide as its words, and a quiet button (`kit::line_start`), whose padding there is 8 px in every style, the least a card or a well keeps at its sides. One that follows another control, or ends a row, keeps the density's. A field of one line and one of several start their words at the same place (`kit::input`, `kit::text_area`): the library adds a padding of its own to the second, and the kit only the rest. A well (`kit::well`) is a column, so a gap set on it shows.

### Interface size

*Interface size* (#408) is the window's rem: 14.4, 16, 17.6 or 20 px for 90, 100, 110 and 125%. Type and spacing follow together because both are in rem units: the text roles, the spacing scale, a style's heights, paddings and widths, and what the component library sizes by itself. The pure function takes the interface size and gives the rem and each text role in rem units, the floor included (no role under 11 px ÷ the size), so the floor is tested without a window. GPUI lays out on whole pixels of the display, so edges stay sharp and the steps are not exact multiples: on a display at 100%, the scale at 90% is about 4, 7, 11, 14, 18, 22 and 29 px, and Bancada's comfortable control is 25 px high.

By rule, these do not follow:

- hairlines, outlines and the focus ring, which stay 1 and 2 px, and corners and shadows, which the component library's theme holds in px, in every theme (the title and display a terminal theme holds at 20 and 24 px follow, like any text);
- a picture shown for review, which keeps its px (the gallery's 222 and 124, the inspector's, a preview); a miniature in a list (a row, a card, the Overview's slots) follows the size, so the cache of #400 holds miniatures large enough for the largest slot of any style at 125% on a display scaled to 150% (720 × 405 px);
- the editor. In #408 it is drawn inside a rem scope (*How it enters the code*) of 16 px, so it stays as it is today at every interface size, its menus with it, while a dialog or a tooltip opened over it follows the window. Its timeline has a zoom of its own and it writes some 250 sizes in literal px, which would otherwise have to move first. Bringing the editor's text to the interface size is a later step, not part of these slices;
- a text role at its floor: at 90% Bancada's caption stays at 11 px while its body goes to 11.7.

The px figures of this spec are for 100%. A window's class (*Narrower windows*) is measured in the same unit, the window's width over the interface size, so at 125% a window 1200 px wide measures 960 (it is in the class under 1200, and one of 1199 px is under 960); and the header's 180 px line is 180 px at 100%: at the other sizes nothing may wrap or clip. The smallest window stays 640 × 600 px of the screen, which GPUI takes when the window opens, so at 125% the narrow shell would have the room of 512 × 480, which no arrangement is drawn for.

**A size above 100% gives way in a window too small for it** (#408). The size on screen is the largest of the four, no larger than the chosen one, at which the window still measures 640 × 560: 110% from 704 × 616 px of window and 125% from 800 × 700. 90 and 100% always show. The choice stays in the profile, the size on screen follows the window as it is resized, and Settings › Appearance says under the field when the two differ. So the narrow shell is never drawn with less room than at 100%, a walk shot at 125% in 1000 × 700 measures 800 × 560 (the class under 960), and the pure function (`InterfaceSize::shown_in`) is tested without a window.

Everything else written in px does not follow either, and has to move first: outside the editor the interface crate writes about 290 sizes in literal px (tests and zeros left out), mostly widths and heights (the sidebar's width, the navigation's rows, a chip's height, the title bar). Before *Interface size* is offered each becomes a size in rem units or one of the exceptions above, and text the library sizes at 0.75 rem (10.8 px at 90%) is brought into the kit or a rem scope before 90% is offered. A few sizes inside the component library are px too (a popup menu's label row is 26 px high whatever its text): the walk at 90 and 125% checks that nothing is clipped, and where a menu's text is, the kit draws that menu's rows itself.

### Surfaces

Four levels (ground, panel, raised, overlay), which differ in every base theme: today Paper draws panel and raised in the same white, and no theme has an overlay tone. A border is drawn only where it separates two things of the same level (table rows, a panel's edge); a box never sits in a box of the same level. Overlays carry the style's shadow, read from one token (today each overlay sets its own), or an outline in high contrast and terminal themes. An outer shadow with a color, an offset, a blur and a spread draws under software rendering as the code asks, within two levels out of 255 between Direct3D and Vulkan (#394), so the showcase walk, which runs without a graphics card, shows a style's shadows; how they compare on a machine with a graphics card is a check for the regression session.

### Color

- The **accent fill** is for the one primary action of a screen (below).
- The **accent tint** and edge mark what is chosen: the picked row, the current place, the stage on screen. A switch that is on, a slider and a progress bar keep the accent too: they show a chosen or reached value. A bar that warns (a budget nearly spent) uses the warning tone.
- **Focus** is its own ring, 2 px, in the theme's focus color whatever the accent, drawn outside the selection's edge, so a selected and a focused item differ. The ring around what a tour lights is the same.
- A **warning** uses the warning tone with its icon and words; **to review** and **new** the info tone, as a chip or a dot beside a word; **priority** a number; a **stage's state** a mark (below).
- A miniature's placeholder is a neutral ground with the project's color as a small swatch, not a fill. At a picture's size (a card of Palco's grid, the featured video) the placeholder's shape takes a light tint of the project's color and the first letter of the video's title, so it reads as a video without a picture yet and not as a picture that failed to load (#640). The Bardo mark keeps the theme's own color.

**The primary action** of a screen is, in this order: (1) in an open dialog, the dialog's, and nothing behind the dialog is primary; (2) else the pending decision of the picked item (*Use new* on a scene with a new picture), in the inspector or the open item; (3) else the stage's next step, in the toolbar (*Draw the scenes*, *Animate 5 clips*, *Render*, *Publish*), when the stage has one ready; (4) else the screen's create action, in the header (*New video*, *New character*); (5) else none. A form's *Save* is primary while the form has changes. The Overview features one video, the one touched last, with its next step as the primary; the others are listed with quiet actions.

How the order holds in code (#397): a button never names the primary rank. It names the **lead** it claims (*dialog*, *decision*, *next step*, *create*), and the kit grants the primary rank to the first button of the strongest lead claimed on screen; every other claimant is drawn as a secondary button. *Touched last* is the video opened last (its creation, while it was never opened). A lead is claimed only by a button that can run: a *Save* that is disabled, or a step held back, asks for nothing. The tour's card and a form that floats over the screen (the project switcher's) claim the dialog lead. Actions that repeat per item of a list (approve this theme, connect this account, save this provider's key) are secondary: the screen's primary is the one that moves the whole screen on.

### Three families

- **Button**: an action, with a **rank** the screen gives it: *primary* (accent fill), *secondary*, *quiet* (text only) or *danger*. A style draws ranks; it never changes one. A button is never a choice: no screen marks one as chosen with a stock button's `selected` (a test of the kit refuses it, and lists the few buttons that stay pressed while what they open or play is open).
- **Chip**: a state (*ready*, *to review*, *failed*). Small, with a tone, never clickable.
- **Fact**: something true about the item (a channel, a format, a narrator, a price). Plain text, with a label or an icon, no ground and no border.

The **segmented control** shows its choice raised, on the panel's ground.

**One of a few** (#868) is always that control, in the form its choices need: `kit::segmented` on one line, `kit::choices` where they may wrap, `kit::choices_in_columns` for a grid of places or a list of long names (one column). The choice in force is raised and semibold, never drawn as a disabled button, also while the others are held. From six choices it is a button that names the one in force and opens the others in a menu (`kit::choice_select`); `kit::one_of` picks between the two where the number of choices varies. In high contrast the choice in force also carries a check.

**A filter that is on or off** (#868), and any choice that stands beside others and is on or off on its own, is a **toggle chip** (`kit::toggle_chip`): a pill with an edge, which takes the selection's tint, its edge, a check and semibold text when on. A setting in a form that is on or off stays a checkbox or a switch.

### Header, tabs and stages

A screen's header is one line: where it is (a way back when inside a video), the title, the facts, the help button, a *more* menu, and the create action when the screen has one. A video's summary line (#366) becomes its facts, and its settings open from them. Nothing wraps: the title names what is open, so facts leave first, from the right into a "+N" that opens them, while the title would be shorter than 400 px for a title of 18 px (about thirty letters in the widest of the themes' fonts, and more px in proportion for a larger size, #660, #900); with no fact left the title shortens with an ellipsis down to 160 px (267 px for Palco's 30 px, #639), and shorter only where even that has no room. In a video the way back is an arrow alone in every window (#900). A place with tabs (Ideas, World, Channels and accounts, the Global library) shows them as one row under the header, where a video shows its stages; the screen's own controls (a choice of kind) stand at the end of that row, since the header's title is then the entry's (#639).

A video's stages are one strip, one row high. Each stage shows the mark of its state and at most one short fact ("1 to review", "0 of 5"):

| State (`StageState`) | Mark |
| --- | --- |
| Done | A check |
| Working | A spinner |
| Attention | A dot in the info tone, with the count as the stage's fact |
| Partial | A half-filled ring |
| Open | An empty ring |
| Locked | A lock |

The stage on screen has the selection's treatment. The strip holds up to nine stages (an ad's brief and a capture's takes included) and never wraps: when it does not fit, stages give up their fact, then their name, starting with the ones farthest from the stage on screen; a stage without its name keeps its mark and shows the name on hover, on focus and to screen readers. The slice chooses between measuring the names and deciding by the window's width and the number of stages.

### Help

One **help button** per screen opens the menu the Guide entry opens today: the screen's explaining sentence as its first line, then the tour of this screen, the tour of this stage, panel or list where there is one, and the Guide page. F1 and Shift+F1 do what they do today, and the navigation's Guide entry opens the Guide. While tours are offered (the existing setting, shown as *Hints*) and a tour of the screen has been neither taken nor dismissed, the button shows its label (*Tour of this screen*) beside the icon; afterwards, the icon alone. The editor keeps its own tour button.

As built for Bancada (#399): the heights of the header, the tab row, the stage strip and the toolbar are data beside a style's other values (`bars` in `styles.json`: 48, 36, 44, 44). What shows in a bar's room is decided by pure rules (`fit_header`, `fit_tabs`, `fit_strip` in `bardo_app`) from widths the interface measures, and placed by one element that never wraps (`kit::line`). The header's facts, its *more* menu, its actions and the help sentences are data (`parts::Header`); a screen's own controls (a month, a kind, a video's *Edit* pencil) stay drawn elements beside them. A tabbed place takes its entry's name as the title. A stage's fact is its note, and the info dot's count is in that fact; the optional state, which the issue's list of marks did not have, is a dash. The strip's stages give up their fact, then their name, the farthest from the stage on screen first, later stages before earlier ones at the same distance; the stage on screen never gives up its name (#639). A line of segments (the Overview's featured video) names every stage under its segment only while each name fits its share whole; in less room it names the stage on screen alone, never a stump of each (#639). Over a collection with its inspector the toolbar is a bar of the style's height, out of the scroll; it grows when a screen puts more than a line in it (an estimate under an action), and the scenes' view switch became two icons so that the Scenes toolbar is one line beside the inspector at 1000 px. In a narrow window the help button keeps the icon alone. The walk records, with each shot, the header's and the strip's top and height beside the style's line, where the collection starts and where it starts once no notice is over it; `check-shots` fails a bar taller than its line and scenes that start lower than 180 px at 1000 px (as built: 167 for the table, 179 for the gallery). The info marks this slice turned were each header's (now the help menu's first sentences) and the one on the table's column names; marks beside fields stay for the slices that redo those screens (#401 to #403).

**The title first (#900).** A video's channel was a picker of up to 200 px before its title, which cut a title of 30 letters in the default window of Palco and Caderno; it narrowed only once every fact had left (#639). Now the channel is the first fact after the title and no picker stands in a video's header: the way here is the way back to the list, an arrow alone in every window with its name in a tooltip (`Header::back`), which never yields, then the facts leave from the right while the title is under its ease (#660), then the title shortens. What the picker did, going to another channel's videos, is in the menu beside the title, under the channel's own videos; the fact opens the video's settings like every other, where the channel is named and is no choice, because a video stays in its channel. The facts are in the order they are worth keeping: channel, an ad's product, narrator, who appears, format, what the video costs against its cap, and only then its mode (the longest names of all), its length, its look, its own models, its niche, its age and what was spent.

**Notices, as built (#899).** What a screen wants to say is data (`parts::Notice`: tone, weight, short text, full text, what is under it, actions), not an element. A pure rule in `bardo_app` (`attention_line`) orders the notices, worst first and otherwise as the screen gave them, and one line under the strip, or under the header where there are no stages, says how many there are, the first two in a few words and what a run ahead left unseen, in the tone of the worst. The line is one control high plus 8 px, never wraps, and gives up the unseen count first, then the second name (`fit_attention`). *See all* opens every full text with its buttons, in at most 45% of the window's height, and scrolls past that, with a bar that stays on screen to say so. The month's budgets come after the stage's own warnings of the same weight, since they are the same on every stage. With one notice the line is that notice; with none there is no line. Three things never go in it, because they belong where the work is: a question that waits for an answer, an error of what the user just did, and the reason a button is off. The AI checks of a stage are a button of its toolbar with the count of open notes, and *Who appears* is a fact of the header, right after the narrator (the first name and how many more). A toolbar's controls take their shorter form before its actions lose their names. The month's budgets are said in the navigation, in Costs, in a video's line and in the question before a job that passes them, not on World, Styles, Narrators, Products or Themes. `check-shots` holds the scenes to 180 px plus the line, with the notices on, and the line to 40 px.

As fixed in #637: a toolbar's leading action and its info mark are never cut by the bar. Once its facts have left, its other actions are icons and the leading one has lost its estimate, a toolbar that still does not fit beside its controls first shows the shorter form of the controls that have one (`Toolbar::shorter`; the scenes' view switch becomes one button with the views in its menu, `kit::segmented_menu`), and only then takes a second line (`fit_toolbar_lines`): the controls keep the first, the facts and actions go to the second, in the widest form it holds. (In Palco the toolbar shared the strip's row then; since #900 it is a bar of its own there too.) It is placed by `kit::lines`, a line that may take more than one line, each as high as the one. The walk records a toolbar that still cut its end (`toolbar_cut`), and `check-shots` lists it under `cut_toolbar`. Buttons side by side in an inspector (*Use the new picture*, *Keep the current one*) go one under the other when the column does not hold them (`kit::buttons`).

As fixed in #641: a page's figures (`ScreenParts::summary`) are a grid, not a row of cards each as wide as the column. Cards go in pairs, each card at least 168 px, a pair growing by as many shares as it holds cards, so the cards of a row share its width: four across where the room holds them (a page 1000 px wide with no list beside it), two by two in the detail column beside a list, one under the other in the least room; a row never holds three of four and leaves the fourth alone. A figure with nothing to show ("—") is one cell like the others. A number is set at the display role, the title role where its card does not hold it whole with what is beside it on one line, and where neither does, what is beside it goes under it and the number alone takes the largest of display, title and heading that fits (`kit::first_fitting`). A value with no digit in it is said in words (*On*, *By Claude*) and is set at the heading role in the text's face. The walk records a figure that its card did not hold at any size (`figure_held`), and `check-shots` lists it under `held_figure`.

An **info mark** stays where a click spends money, where something cannot be undone and where a network's rule applies. Elsewhere it goes, and its text becomes the field's hint, shown under the field while it has the focus and still ending with *More in the guide*. In Settings (#878) each field says one sentence, always: what the choice made does. What the setting is goes to its label's tooltip or stays in the guide, and *More in the guide* stands once per group, beside its name. Each slice does this for the screens it touches. The guide coverage test (`crates/app/src/guide.rs`) is unchanged.

### Miniatures

Every video and every scene is listed with its miniature: the Overview, the video list, the stages. A scene's is its picture (`Scene::picture`: the composed shot, else the drawn image in use; a picture waiting for review never counts). A video's is that of the first scene of its current plan that has one. A miniature is never cropped: where scenes are reviewed (the Scenes and Clips stages, the inspector) its slot takes the video's shape; in a list of videos the slot is 16:9 and an upright picture sits whole and centered in it. Before a picture exists, the placeholder in the video's shape; a video outside any project has no swatch.

Miniatures are small copies made off the interface thread and kept in a cache folder of the app's data, keyed by the picture's file and its modified time. The cache is left out of backups and project packages, loses a project's entries with the project, and can always be made again; a missing miniature shows the placeholder and never blocks a list.

### Forms

Fields come in named groups, two columns when the width allows. An item's actions (import from another project, open an item file, export, make global) live in the item's own *more* menu, not above the form.

### Command palette

*Search or go to…* in the title bar, also on Ctrl K: type to reach any place, any video of the open project, any project, the Appearance choices, and the actions the current screen gives as data (its header's and its toolbar's). It runs what the screens already do, and nothing paid without the confirmation the screen asks.

As built (#407): the list is `bardo_app`'s (`Bardo::command_list`), drawn with the component library's command list with its own filter off, so matching is Bardo's (case and accents ignored, every word typed in the row's name, a name that starts with it first). Groups, in order: *On this screen*, *Go to*, *Videos*, *Projects*, *Appearance*, *Help*. Before anything is typed it lists the screen's actions, the screens usable now, the newest six videos, six projects and *Appearance…*; typing reaches every place (one that needs a project or a video that is not open, and a locked stage of the open video, are listed with the reason and cannot be picked), every video and project, each Appearance choice (the themes of the mode showing, as the panel), *Ask Bardo: “…”* and the guide's five best sections. The screen's actions are the header's buttons, the rows of its *more* menu and the toolbar's buttons, taken from the screen's parts as the arrangement draws them; a row runs the screen's own click after reading the screen as last drawn again, and an action that left or stopped being possible meanwhile is not run. The field is 340 wide, narrows to 160 before the project switcher's name is cut short, and is its icon alone under 960; the Appearance button stands right of it. Over the editor it offers places, Appearance and help; it does not open during a tour or over the missed posts. Opening it closes a pointer of the help assistant and answers the welcome tour's offer with *Not now*; it closes, leaving the keyboard where it went, when the keyboard leaves it, when the title bar is pressed and when the Guide, a tour or Ask Bardo is asked for over it. A style adds nothing to it: the list is an overlay like any other.

### Narrower windows

| Window | What yields |
| --- | --- |
| Under 1200 wide | The aside goes under the content; in a video's header *Run ahead…* shows its icon only (#506); the inspector narrows to 320 (300 in Palco); a table gives up columns from the right, least important first. |
| Under 960 wide | The navigation collapses, as Workspace's does today; *Search or go to…* and the Appearance button show their icons only; the jobs line leaves the title bar for the navigation's Jobs entry. The inspector lies over the collection's right side, opened by picking an item and closed with Esc or its own button. |
| 640 × 600 (the narrow shell) | As under 960, and the gallery and the reading view give way to the table. The title bar keeps a drag area at least 120 px wide. |

The widths are for 100% size: at another, a window is classed by its width over the interface size (*Interface size*).

As built for Bancada (#398): the class is a pure function of the width (`bardo_app::WindowClass`), and a style's column widths are data beside its other values (`columns` in `styles.json`: navigation 204, rail 48, inspector 372 and 320, aside 288). The columns beside a screen are classed by the room the open jobs panel leaves when it stands beside the screen. The whole navigation takes the style's width or what its longest entry needs when that is more (a terminal theme's monospace family runs wide), so no entry wraps or is cut; the walk records the width with each shot and fails a base theme that needed more than the style's. The month's spending stands beside Costs as an amount, with a mark before it when a budget warns or is reached; how far the budgets stand is in the entry's tooltip, with no bar. The inspector over the collection starts open on each place, its button or Esc puts it away, and picking an item or its *Show the details* button, which stays at that corner, brings it back; a tour or a pointer holds it open. In the title bar the project switcher gives way first (its name is cut, and its channel count goes to its tooltip under 960), then the jobs line, and the drag area never.

## The three styles

Starting values, tuned by each style's slice without adding a role. Sizes in px at 100% size. Where three values are given they are for compact / comfortable / spacious.

| | **Bancada** | **Palco** | **Caderno** |
| --- | --- | --- | --- |
| Idea | The editor's language for the whole app: a studio tool | The picture in front, in the project's color | The video as a document read top to bottom |
| Families | Geist; its tabular figures (as *Geist Tabular*) for figures (#644) | Barlow; Barlow Condensed (as *Barlow Titling*) for heading, title and display | Instrument Sans; its tabular figures (as *Instrument Sans Tabular*) for figures |
| caption / body / heading / title / display | 11 / 13 / 15 / 18 / 24 | 12 / 14 / 22 / 30 / 40 | 13 / 15 / 18 / 28 / 34 |
| Corners (control / panel) | 5 / 8 | 10 / 18, buttons fully round | 8 / 12 |
| Levels told apart by | Tone and hairlines; shadow on overlays only | A card one tone above a ground tinted with the accent, with a shadow in light themes; no hairlines | Rules and white space; no panels; one wash for what is open |
| Navigation | A sidebar (204) with icons and counters | A floating panel (212) with icons | A column of text (236), no icons |
| Navigation, collapsed | A rail of icons | A floating rail of icons | A menu button that opens the column over the content |
| Control height | 24 / 28 / 32 | 36 / 40 / 44 | 32 / 36 / 40 |
| Row | 26 / 30 / 34 | 32 / 36 / 40 | 28 / 32 / 36 |
| Row with a miniature | 56 / 64 / 72 | 64 / 72 / 80 | 56 / 64 / 72 |
| Panel padding and gap | 12 / 16 / 20 | 16 / 20 / 24 | 16 / 20 / 24 |
| Header / strip / toolbar | 48 / 44 / 44 | 48 / 44 / 44 | 52 / 44 / 40 |
| Inspector / aside, from 1200 wide | 372 / 288 | 330 / none (cards under the content) | 372 / 240 |
| Default scenes view | Table | Gallery | Reading |
| Default accent (*Automatic*) | The theme's | The open project's color | The theme's |
| How much shows per screen | Most | Medium | Least |

- **Bancada** is for long sessions: more per screen, figures in columns, the same manner as the editor from start to end. It keeps the list-with-inspector structure the screens already have, so it comes first and is the default.
- **Palco** fits what the product makes. Its gallery of upright miniatures shows at a glance what otherwise takes opening scene by scene: whether a character, an object and the color hold from scene to scene. It depends on pictures (a new project is mostly placeholders) and is roomier on forms and tables.
- **Caderno** is the calmest and reads best on Script and Narration. It shows less per screen. Its default view of scenes, *reading*, opens the picked scene in place, in the list, with what the inspector shows; it was the one part that did not exist, so it came last.
- **As built for Caderno (#406).** The text of a page keeps to a **measure** of 680 (`columns.page`; 920 in Bancada and Palco), as does the record beside a list; a page with sections beside it and a table keep the full width. A card is its content under a rule; what is open (the scene opened in place) sits on the **wash**, the theme's panel tone, with an outline as well under a terminal theme and in place of the wash under high contrast. The navigation's rows carry a dot in place of an icon, and the current one is told by weight and by the dot in the accent. Below 960 px of window width the navigation is a menu button on a strip over the screen; it opens the column over the content and gives it the keyboard, closes on a choice, on Esc and on a click outside, and stays open while a tour or a pointer of the help assistant lights one of its rows. The header is 52 high, so that a video's scenes still start within the first 180 px of a 1000 × 700 window. The reading view keeps its rows to the measure, opens a scene with its pictures beside its fields when the video is upright, and gives way to the table below 720 px of room.

As built for Palco (#405):

- **Values.** Everything in the table is data in `styles.json`, with what the table did not name: the family for titles (`titles`), the shape of buttons (`corners.buttons: round`), how far the accent tints the ground (`ground_tint`: 5% in a light theme, 10% in a dark one), the shadow under a card (`card_shadow`, two layers) and the manner `tinted-cards`. Barlow's figures are tabular, so Palco has no separate family for figures.
- **The tinted ground** is the theme's ground with the accent mixed over it and then held to the theme ground's luminance (moved toward black until it is no brighter), so every text the theme guarantees on its ground keeps its contrast on the tinted one, by construction; a test checks every base theme with every accent. A gray accent over a gray ground leaves it as it was.
- **Cards and floating panels.** A card is the *raised* tone with no outline, and the card shadow in a light theme. What the arrangement floats over the ground (the navigation, a list beside its record, the inspector, a table of scenes, a pinned bar) is the *panel* tone with the same shadow, so a card inside one is still a tone above it. *No hairlines* means: no outline around a card or a floating panel, no rule under a bar or between columns. A rule inside a card stays where it separates two things of the same level (table rows, the foot of the navigation and of the inspector), as *Surfaces* says.
- **Round buttons.** A stock button, a segment of a segmented control and a stage of the strip take half the control's height as their corner. A round stage on screen has the selection's tint and the strong weight, and no line under it.
- **Titles.** The heading, title and display roles are drawn in the title family. Under a terminal theme they are held to 16 / 20 / 24 (the heading too: Palco's 22 would be larger than the held title) and drawn in the theme's own family.
- **The toolbar has a line of its own (#900).** Under the stages, and under the attention line when there is one, over the scenes and beside the inspector, as in the other styles. As first built (#405) it shared the strip's row from 960 px of room, fitted there by a rule of its own (`fit_strip_row`); the toolbar's controls never yield, so in the default window seven stages of nine lost their names, and at 1000 px the toolbar left the row anyway and stood over the attention line. The stages' names are how the user finds the way, and the attention line (#899) gave back most of the height this takes. The rest came from the bars, which were 56, 48 and 48, and from the room over the first row: the scenes still start within 180 px and the line at 1000 × 700. A toolbar a screen still hands over drawn, and one of a screen with no stages, is a bar under the header, on the ground, with no rule.
- **The gallery fills its row (#900).** The cards of a row share all of it (`gallery_card`): a card gives up to a tenth of the style's width when that lets one more in, and grows otherwise, so no column is left empty beside the inspector. A last row's cards are as wide as the others'. Bancada and Caderno keep the pictures at the style's size.
- **The header** is every style's (`layout/common.rs`). Its help button names the screen's tour beside its icon only from 780 px of screen width (the window less the navigation and a jobs panel beside it), in every style: Bancada at 1000 px has it, Palco with its wider navigation does not. In a narrow window Palco's larger controls and the way here, which never yield, leave the title less than the least it keeps elsewhere (160 px for a title of 18 px, in proportion for a larger one): the least it may be cut to there is a value of the style (`bars.title_narrow`, 72 for Palco), which the walk checks.
- **Notices** are the attention line, as in Bancada: here a rounded card on the ground between the stages and the toolbar.
- **The aside** has no column (`columns.aside` is 0): its parts go under the content in every window.
- **Videos** show as cards in rows, each under its picture; the cards of a row share its width (none under 224 px: three in a window 1000 px wide, two in the narrowest), a last row's cards as wide as the rows over it (#640); the featured video is a card with its picture at 216 px beside its title in the display role, the picture over the rest in a narrow window. The column names of Bancada's table of videos have no place on a card and are not drawn.
- **Terminal and high contrast themes** shape themselves as in Bancada (square or their own corners, their own family, no shadow): floating panels and cards keep their outline there, and the ground is the theme's, untinted.
- **Not done here**, because it would change a screen module or a part: the navigation's card names no project (the title bar's switcher does), and the Overview's providers are not folded behind *See by provider*.

All three share the title bar (the mark, the project switcher, *Search or go to…*, the Appearance button, the jobs line, which moves there from the navigation, and the window buttons) and the editor, which is the same in every style, as it is in every layout today. The month's spending shows on the Costs entry of the navigation in every style, and in its tooltip while the navigation is collapsed.

### Scenes views

Views are for the scenes of a video, on the Scenes and Clips stages (a `Grid` collection today). Every other collection has one form per style, drawn from the parts that exist (rows in Bancada and Caderno, cards in Palco); tables such as Costs and Jobs stay tables in every style and take the content's whole width.

| View | Shows | The picked scene opens |
| --- | --- | --- |
| **Table** | One row per scene: number, miniature, narration over the picture's prompt, time, the scene's facts as columns (image, clip, model, cost, as Studio's table has), state. Studio's keys work, and are listed in the help menu. | In the style's inspector |
| **Gallery** | One miniature per scene in the video's shape, 222 high when upright and 124 when wide, wrapping into rows; under each, its number, time and narration. Today's scene cards, with the picture in front. | In the style's inspector |
| **Reading** | One row per scene: time, narration over the prompt, a small miniature | In place, in the list; no inspector shows |

The view is chosen on the stage's toolbar and in Settings, for every video. The style's own view is a property of the style; Bancada's own is the table (#401; it was the gallery from #395 until then). A row holds the number, the miniature in the video's shape, the narration over the prompt (one line each), the time, the facts and the state. The table shows the columns that fit beside the inspector and gives the rest up from the right: the facts from the last (cost, model, clip, image), never leaving one alone and only while the text keeps 240 px; then the time, then the state. Number, miniature and narration always show, and what gave way stays in the inspector. Under 720 px of window (the narrow shell) the gallery gives way to the table (`ScenesForm::in_window`), and its segment on the toolbar says so. The scene chat's *beside the scene* placement follows the picked scene: in the inspector, or inside the open scene in the reading view.

### Styles and themes

A theme colors every style. Two families of themes also shape it:

- **Base themes** (Paper, Sand, Graphite, Slate) are colors only. Corners, border width and families come from the style.
- **Terminal themes** (Black Gold, Brass, Phosphor, Phosphor Light) stay whole themes: in every style they keep square corners, framed panels in place of shadows, their own accent and JetBrains Mono for all text. The style still decides where things go and the sizes, with title and display held to 20 and 24, since a monospace family runs wide. Where a style has no panels (Caderno), the outlines go on the navigation and on what is open.
- **High contrast** themes keep their 2 px outlines, their own accent and their own selection and status tones. A style's shadow becomes an outline, and a style's tinted ground or wash is not drawn; what is chosen also carries a check or semibold text.

So the accent choice applies to base themes. Under a terminal or high contrast theme the control shows the theme's accent and says the theme brings its own; the stored choice is kept for when a base theme shows again.

### Accent

*Automatic* is the default: the theme's own accent, untouched, in Bancada and Caderno; the open project's color in Palco (the theme's accent while no project is open). The eight colors are the project colors (`ProjectColor`), whose values move from the interface crate to data beside the themes. Each has, for light and for dark, a fill, the text on it, a text color for links and an edge; the tint of what is chosen is computed over each theme's own grounds. The contrast test checks each against every base theme, and that it stands apart from that theme's warning and danger tones; a color that fails under a theme gets that theme's own variant of it, and none is hidden. In the Accent control a color is never labeled with a theme's name (the color coded `slate` is not *Slate*).

## Choosing

### Settings, a list of places

Settings has more places than a row of tabs holds, so they stand in a list at the side (#906), in five groups:

| Group | Places |
|---|---|
| **General** | Appearance, Language and help, Storage, Backup, About |
| **AI** | Keys and plans, Who does the work, Checks |
| **Production** | Dossier, Media banks, Motion guides, Custom scenes, 3D scenes |
| **Publishing** | Networks, Publishing, Metrics |
| **This project** | the open project's own keys and budgets |

- **The list is the collection of the screen** (`ListRoom::Names`, 240 px), and the open place its record. Where the place would keep less than 400 px beside it (`Fit::place_beside`), the list is the page (`ListRoom::Page`) and the place opens over it, with *Settings* before its name as the way back. A pick of Settings in the navigation shows the list; a link, a tour or a pointer opens its place.
- **The keyboard**: ↑/↓ go through the list and Enter opens the marked place; Esc closes the open row or the setup steps, then goes back to the list, with the focus on the place it came from.
- **The search** over the list looks through the names of the options, the places and what an option is for (`Bardo::find_settings`), without accents or capitals. A result opens its place, scrolls to the option and rings it for a moment. The index is written in `settings_search.rs`, and a test fails when a place draws an option that is not in it.
- **Keys and plans are rows**: the provider, what it is for, whether its key is saved, and one button. The button opens the row in place, with the field, its test, its notes and its links; one row is open at a time. Plans are rows of the same list under a heading of their own.
- **Who does the work** holds every choice of a provider or a model, and which of a key and a plan pays.
- A place's code never changes: links written before this list still land. Who does the work (`settings/work`) and Language and help (`settings/language`) are new codes, and the anchors that moved to them are read under the old ones too.

### Settings › Appearance

In this order: **Interface style** (a card per style, Bancada, Palco, Caderno, each a small drawing of its arrangement and one line; the cards wrap into rows as styles are added); **Mode** (light, dark or follow Windows) and the **Theme** for light and for dark; **Accent** (*Automatic*, *The open project's*, and the eight colors, each named); **Density**; **Sidebar** (*automatic*: whole from 960 px of window width and collapsed below; *always whole*; *always collapsed*); **Hints** (the existing choice to offer tours); **Scenes view** (the style's own, table, gallery, reading); **Start screen** (the Overview, or the last video open); **Chat placement** (as today). **Interface size** (#408; 90, 100, 110, 125%: type and spacing together; pictures and the editor keep their size, *Interface size*) comes after Density, in the same group.

While only Bancada exists, the control shows its one card.

### The Appearance button

In the title bar, right of *Search or go to…* (alone in that spot until the command palette lands). It opens a panel with **Interface style**, **Mode**, **Theme** (of the mode showing), **Accent** and **Density**, and a link to Settings › Appearance. A choice applies at once and is saved to the profile; the panel stays open to try another. It is reached by Tab and from the command palette; arrows move inside a group, Esc closes it and returns the focus to the button. Every swatch has a name, read by screen readers and shown on hover and focus. Over the editor the panel says that the editor keeps its own look.

### What is stored

Profile settings:

| Setting | Values | Default | Takes the place of | Slice |
| --- | --- | --- | --- | --- |
| Style | `bancada`, `palco`, `caderno` | `bancada` | The column `ui_layout`, renamed `ui_style` (`workspace` and `studio` read as `bancada`) | #395; `palco` #405; `caderno` #406 |
| Scenes view | `style`, `table`, `gallery`, `reading` | `style` | A profile on Studio starts on `table` | #395; `reading` #406 |
| Theme preference | `system:<light>:<dark>`, `light:<light>:<dark>`, `dark:<light>:<dark>` | `system:paper:graphite` | `fixed:<theme>` reads as that theme's mode, the other slot at its default | #404 |
| Accent | `auto`, `project`, a project color's code | `auto` | | #404 |
| Density | `compact`, `comfortable`, `spacious` | `comfortable` | | #404 |
| Sidebar | `auto`, `whole`, `collapsed` | `auto` | | #404 |
| Start screen | `overview`, `last-video` | `overview` | | #404 |
| Interface size | `90`, `100`, `110`, `125` | `100` | | #408 |

A value a version does not know reads as the default, as the theme and layout already do.

The settings file keeps its key `theme` and gains one key per setting above. An import reads each value strictly and keeps the current one when it does not know it; a `fixed:<theme>` of an older file is converted, not compared with what a newer Bardo would write; an older file's `layout` is ignored and never changes the style.

## Workspace and Studio

Both layouts retire in the first slice (decided on 2026-12-03). A profile on either moves to Bancada, which starts as Workspace's arrangement and keeps Studio's scenes table as the table view (a profile that was on Studio starts on it). They go because they are the two arrangements the redesign replaces, not to hold the number of styles down: Studio's top tabs no longer fit fourteen places (problem 8), and Workspace is what Bancada starts from. More styles are expected after the three (*Growing*).

### What changes for someone used to today

| Today | After |
| --- | --- |
| Studio's status bar shows budgets and the jobs line at all times | The jobs line in the title bar; the month's spending on the Costs entry of the navigation; budgets on the Overview and in Costs |
| Studio's inspector under the table | The inspector beside the collection, or over it in a narrow window |
| Studio's top tabs | The sidebar |
| Workspace's scene cards | The gallery view, in any style |
| *Tour of this screen* and *Tour of this stage* as labeled buttons | One help button; it keeps its label until the screen's tour is taken or dismissed |
| A sentence under every title | The first line of the help menu, and empty states |
| An info mark beside most labels | Kept for money, what cannot be undone and a network's rule; elsewhere the field's hint |
| Base themes in the Windows interface font | The style's family (Geist in Bancada) |

## Work that lands meanwhile

The redesign takes many slices, and other features keep landing between them: new places (the Styles place of #381), new actions, fixes to what a button says when it is disabled. None of it may be lost when a screen is redrawn, and none of it should have to be done twice.

**For a redesign slice:**

- It starts from `main` as it is that day, never from the screens as this spec or `docs/design/styles.md` describe them. Where they differ, `main` is right about what a screen does, and the spec about how it is drawn.
- Before it changes a screen it writes that screen's **inventory** in the PR: every part, action (with what disables it and the reason shown), fact, notice, empty state, key, tour, info mark and Guide link the screen has on `main`. After the change each line is ticked as reachable under the same label, or says where its text went (an info mark to a hint). A line is never dropped silently; dropping one is a decision for the issue.
- The tests of the screen's state in `app` pass unchanged, or change only where the slice says why.
- A place added since this spec joins the nearest slice that has not run, at the latest the one that clears the remaining screens (#403), and the showcase walk gains its shots when it lands, as every new place's does today.

**For any other work while the redesign runs:**

- It builds on the kit and the parts as they are on `main` that day, and gives actions and facts as data wherever the screen already does.
- Once the ratchet exists (#396) it adds no size written by hand, so nothing has to be migrated after it.
- It never asks which style is on, and uses no color outside the tokens.
- Help it adds goes where help lives at the time: the Guide's menu today, the help button once #399 lands. Something that answers questions about the app is one more entry of that menu and of the command palette (#407), and a link that takes the user to a place and a control points at the anchors the tours already use.
- When it touches a piece a pending slice will redraw (the title bar, the navigation, a header, the help menu, Settings › Appearance), its issue says so, and the slice's inventory picks it up.

## Growing

More styles and more choices are meant to follow. What each costs is fixed here so that adding one is routine.

**A new style** is:

1. a value of `UiStyle`, with its code;
2. its values as data: families (embedded with their license as static files, regular and semibold, under a family name the text system of Windows finds, with tabular figures or a family for figures, and optionally one for titles), the five text roles, heights and paddings for the three densities, corners and the shape of buttons, the widths of the columns, the measure of a page's text and the heights of the bars, how levels are told apart (with the tint of the ground and the shadow of a card where its manner has them, or the wash and the outline of what is open where its manner has no panels) and what *Automatic* means for its accent; its default scenes view is a method of `UiStyle`;
3. one arrangement in `crates/ui/src/layout/`: how it frames the columns of a screen (docked panels or floating cards, `Frame`), the navigation's frame and the manner of its rows (icons or text), whole and collapsed (a rail, or a button that opens the column over the content: then the shell gives it the names it shows and holds it open while a tour lights a row), what it draws over a screen's body (the header, the strip, and whether the toolbar shares the strip's row), and its videos. What goes in the columns, and how they yield in narrower windows, is shared by every arrangement (`layout/common.rs`), so a style adds no second copy of it;
4. its card (a small drawing and one line), a section in `docs/design/styles.md` and a paragraph in the Guide;
5. its job of the showcase walk (a name in the look job's matrix), and the contrast pairs of its surface manner.

It changes no screen module, adds no text role, level or family of parts, and drops or rewords nothing a screen builds. A style that needs a part no screen builds yet (as Caderno needs a scene that opens in place) adds it as a part, available to every style. The slices of Palco (#405) and Caderno (#406) are the first two uses of this list, and correct it where it proves wrong: Palco's corrected items 2, 3 and 5, and found that a terminal theme's hold on the title and display sizes must reach the heading as well. Caderno's corrected items 2 and 3 (the measure, a manner without panels, the manner of the navigation's rows and a collapsed form that is not a rail), and found three things the list had not counted: a family whose figures are proportional by default needs a second family cut from it with tabular figures, since the text system picks no font feature per run; a style whose bars are taller must still let a video's scenes start within 180 px of the top at 1000 × 700, which the walk checks; and a new scenes view, unlike a new style, does touch one screen module, for its entry in the view switch of Scenes (item 1 of *A new choice*).

**A new choice** (corners, a font, a navigation on the other side, a scenes view, a theme of the user's own) is:

1. a profile setting with a default that changes nothing for who never opens it, carried by the settings file;
2. one more input of the pure function, or a value a part reads, never a question a screen asks;
3. a rule for what it does under terminal and high contrast themes;
4. its test, and the shots it adds to the walk, counted before it is built: a choice that multiplies the combinations (corners times styles times themes) says which of them are walked.

It is offered in Settings › Appearance; the Appearance button keeps to the few choices tried often.

## How it enters the code

What the code is today decides the size of this work:

- **Sizes are written by hand.** Outside the editor, in the 65 files of the interface crate (counted by #394 on the commit that added this spec, the kit and the arrangements included; `spikes/control-sizes-probe/tools/count_sizes.py` counts them again):
  - a text size in 652 places, each a rem helper of GPUI's and all but ten of them `text_xs` (343) or `text_sm` (299): today's caption and body;
  - a padding, gap or margin in 1,458 places: 1,330 rem helpers on the steps of the scale, 106 off them (mostly 2 and 6 px) and 22 in literal px;
  - about 290 other sizes in literal px, mostly widths and heights (365 `px(` apart from the paddings, with tests and zeros counted);
  - 635 stock controls built on the spot (522 buttons, 70 inputs, 43 selects), and a size class named 577 times, most of them on these controls.

  The kit holds almost none of them. The foundation therefore lands as tokens and kit helpers plus a **ratchet**: an `xtask` check (like `lint-deps`) with two counts, each of which may only go down.

  The first counts, outside the kit and the arrangements, a text size, a padding, gap or margin off the scale or in literal px, and a stock button, input or select built outside the kit (its size class is a size written by hand). A rem helper on a step of the scale is the scale, and is not counted, so most paddings and gaps stay as they are. Each slice brings the screens it touches to zero; one slice clears the rest before a second style or a density can be chosen.

  The second counts every other size in literal px outside tests, the kit's and the arrangements' included, and reaches zero before *Interface size* is offered: a slice that redraws a screen clears that screen of it too, and #408 clears what is left. A size that moves is written through a kit helper that takes px at 100% and applies rem units; one that stays in px by rule (a hairline, the focus ring, a picture) goes through a kit helper that says so. Neither is counted.

  The editor's modules are exempt from both. The ratchet cannot tell a panel's padding, which follows density, from a fixed gap. So the kit's parts that density moves (a panel or card, a list's row) take their padding and gap from the density, a slice that redraws a screen moves it onto them, and its review checks that no screen pads a panel or spaces its rows with a helper of its own; the walk at three densities shows it for the screens it photographs.
- **Stock controls take their sizes from the kit.** The pinned component library fixes the height and the label size of its button, input and select by size class and by the window's rem, and the spike (#394) measured the ways around it. The kit builds every stock button, input and select; no screen builds one or names a size class.
  - The kit sets the height and the side padding on the control's frame through `Styled`, which all three apply after their size class, and the text role of an input and of a select the same way. It picks the size class from the style's comfortable control height (Small up to 32 px, Medium above), the same at every density: the class still sets the icon and the inner gaps.
  - A button's label goes in as a child that carries the role's size, with the same text as the button's accessible name, because a button applies its size class's text to an inner element that `Styled` does not reach.
  - A select's choices, and what is typed to search them, take the size of the field's text, in every style and interface size (#868): the library draws both at 0.875 of the select's own size, so the kit gives it the body role's size over that.
  - `Input::h` is the library's own method for a text area and does nothing on a one-line input: the kit calls `Styled::h`.
  - The label rows of a popup menu are sized by the library, at 0.875 rem. The kit draws a menu inside a **rem scope**: a small element that draws its child against another rem, here the one at which 0.875 rem is the body role's drawn size (14.857 px for Bancada at 100%). A menu opened from inside a scope keeps the scope's rem. As built (#397), the app's popup menus use **rows the kit draws** (`kit::menu_item`), at the body role: a scope around a menu's trigger would also shrink the trigger, which is a button of the style's own size. The rem scope stays in the kit (`kit/stock.rs`) for the editor, which #408 holds at 100%.
  - A tooltip is drawn at the window's root, outside any scope, and a stock button's own tooltip cannot be styled: the kit attaches tooltips itself, at a role's size. As built (#397): `kit::tip` draws a tooltip at the caption role for any element with an id, an icon button attaches its name that way, and a stock button that needs one sits in a box that shows it (`Tipped`), which is also how a button says why it is held back. A long tooltip wraps at 420 px, or at what the window has if that is less (#779).
  - What holds a value stands on a field's ground: an input, a select and, since #779, a button that names the choice in force and opens the others in a menu (`kit::choice_button`), which keeps that ground while its menu is open. A filter over a list that holds one of several values is such a button too (#868). A button whose menu holds actions keeps a button's ground, and stands on the theme's selected tone while pressed or open.
  - A test of the kit draws each control and reads its height and its text size, so a new pin of the library that changes any of this fails there.

  The other stock parts that size themselves by class (outside the editor: 31 checkboxes, 30 text areas, 17 button groups, 14 tabs) were not measured. As built (#397): the kit builds the checkbox (`kit::checkbox`), the text area (`kit::text_area`) and the progress bar (`kit::progress`); a button group became the kit's segmented control (`kit::segmented`), drawn from stock buttons; the tabs stay with the library until the tab row of #399; a switch and a slider stay as they are, since they hold no text and their sizes are in rem units. The ratchet's first count includes all of these built outside the kit.
- **Several parts are opaque.** A screen hands its toolbar, content, aside, header actions and inspector body over as drawn elements, so a style can place them but not shape them. The designs need these as data: an **action** (label, rank, estimate, what it runs), a **fact**, the header's facts and actions, the Overview's featured video and its videos as a collection of tiles with a miniature, the inspector's sections, a form's groups. Each arrives with the slice that needs it (*Slices*), and the old arrangement of that part goes in the same slice.

Where things go:

- **Domain** (`crates/domain/src/appearance.rs`): `UiStyle` takes `LayoutId`'s place; `Accent`, `Density`, `SidebarMode`, `ScenesView`; `UiThemePreference` keeps both slots and a mode.
- **App** (`crates/app/src/appearance.rs`): a style's values (type, heights and paddings per density, corners, surface manner), the accents and the project colors are plain data beside `themes.json`. One pure function resolves *style × theme × accent × density* (and, from #408, the interface size) into what the interface paints with, so the rules above and the contrast of every combination are tested without a window. A theme's family, not a radius of zero, says that it is a terminal theme.
- **UI**: `Tokens` (`crates/ui/src/appearance.rs`) gains the type roles, the heights and paddings, the overlay level and the shadow; the kit (`crates/ui/src/kit.rs`) reads them, applies sizes in rem units, builds the stock controls and holds the rem scope. The window's rem is set where the theme is applied (the library's theme carries it as its font size). The styles are the arrangements of `crates/ui/src/layout/`; the scenes views and the new typed parts live in `crates/ui/src/parts.rs`. Families are embedded like JetBrains Mono (all under the SIL Open Font License, each with its license file), two weights each, as static files (*Type*).
- **The ratchet** is `cargo xtask lint-sizes` (`xtask/src/sizes.rs` says what each count holds, by pattern); `xtask/sizes.toml` records where the counts stand and `--record` lowers them. They started, with #396, at 1,628 for the first and 232 for the second. The first is higher than the sum of the list above because it also counts a weight that is not one of the scale's two.
- **What the library still draws its own way** (found by #396): a popup of the library's (a select's list, a popup menu) sits on the overlay level but keeps the library's own shadow, which it does not let a theme set; the overlay shadow of a style is drawn on the overlays the kit builds. In a theme that draws no shadow (terminal, high contrast) the library's is turned off with it.
- **Storage**: one migration per slice that adds settings, taking the next free number at the time.

## Testing

- **Contrast**: the pairs tested per theme today, for every base theme with every accent, light and dark; the pairs of each style's surface manner (text on a tinted ground in Palco, on the wash in Caderno); the accent apart from warning and danger; the four levels apart in every base theme.
- **Resolution**: unit tests of the pure function for the rules of *Styles and themes*, for every density, and for unknown stored values.
- **The ratchet**, in CI, and a test of the kit that draws each stock control and reads the height and the text size it came out with.
- **Interface size** (#408): unit tests of the pure function for each size and the floor; the showcase walk at 90 and 125%.
- **The showcase walk** (the Look job, `e2e/README.md`) runs once per style, as it runs once per layout today, and adds: the Overview, the video list, Scenes, Costs and Settings › Appearance at the three densities; the Overview and Scenes in Palco in each of the eight accents, on Paper and on Graphite. The job is split per style to stay inside its time limit (as built, #405: a matrix of the look job, each started with `--style <code>`; the shots in a chosen accent are compared among themselves). Each shot's record gains the bounds of the navigation, the header, the stage strip and the collection (the tour registry already knows them) and the grounds the pure function resolved, so the checks can say: nothing wraps; the Scenes collection starts no lower than 180 px at 1000 × 700, comfortable, plus the attention line where there is one; the ground on screen is the resolved one, tinted or not.
- **Windows**: checks that need the real system (the embedded families on a machine that has the same families installed, shadows on a machine with a graphics card, a display scale above 100%, following Windows' light and dark, the title bar's drag area) were added to the regression session on #239; new ones go in `e2e/qa/slices/`, and what only a person can check in `e2e/qa/manual.toml` (`docs/spec/ai-qa.md`).

## Not in this feature

- The editor's own screen: it is the reference, and stays the same in every style and, in these slices, at every interface size (*Interface size*).
- New screens or new functions, other than the command palette.
- Views for collections other than scenes.
- Animation. *Reduce motion* arrives with the first animation.
- A style per project, or per window.
- Choices of corners and of font apart from the style, and a theme made by the user (duplicate a theme and change its base colors): not in these slices. Each can come later by the rules of *Growing*.

## Acceptance

- The choices are independent, apply without a restart and survive a restart, a settings export and an import.
- A screen works in a combination when the showcase walk draws it and its checks pass: nothing wraps in the navigation, the header, the tabs or the strip, no text is clipped or overlaps, and the 180 px line holds, with the attention line's 40 px where there is one. Every screen works in every combination the walk photographs (*Testing*), down to the narrow shell.
- Every part and action of a screen is reachable in every style under the same label and rank.
- The ratchet's first count is at zero before Palco lands, its second before *Interface size* is offered; no screen shows two primary buttons.
- Every theme and accent combination passes the contrast test.
- A profile from before this feature opens with its theme, and with Bancada.
- Guide pages and tours updated in the same PR as each screen change (coverage test in `crates/app/src/guide.rs`); new terms in `docs/CONTEXT.md`.

## Slices

One at a time: all touch the kit, the parts and the texts.

0. **#394 Spike: stock controls at each style's sizes.** Done (`docs/spikes/control-sizes.md`): the kit builds the stock controls and gives them a style's height and text role; the rem is the interface size and never a style's; the spacing scale is in rem units; tabular figures work in the styles' families, which are embedded as static files.
1. **#395 Interface styles take the layouts' place.** `UiStyle` with Bancada, which starts as Workspace's arrangement; Studio retires and its scenes table stays as the table view, beside the gallery; stored layouts and the settings file migrate. Built: the style's own scenes view is the gallery for now, and the keys of the table sit behind an ⓘ on its column names until the help menu (#399).
2. **#396 Design tokens: the type roles, heights and paddings by density, the four levels, read by the kit.** The pure function; the kit's text roles and sizes in rem units, its constructors for the stock button, input and select (which take a rank from the start, drawn as today's variants) and the test that draws them; the ratchet, counting what *How it enters the code* lists; Geist and Geist Mono embedded; base themes become colors only, with levels that differ.
3. **#397 Kit families: button ranks, chip and fact, the segmented control, focus apart from selection, and one primary action per screen.** Actions and facts as data. The rem scope for the menus the library draws, tooltips at a role's size, and the other stock parts (checkbox, text area, button group).
4. **#398 Bancada's shell: the compact navigation with counters, and the title bar with the jobs line.**
5. **#399 One-line header, tab row, stage strip and one help button.** The header's facts and actions as data; info marks to hints on the screens it touches.
6. **#400 Miniatures: the Overview and the video list show each video's picture.** The featured video and the videos as tiles; the cache.
7. **#401 Scenes: the table with miniatures, the gallery with the picture in front, and a clean inspector.** The inspector's sections as data. Built: a stage's toolbar is data (`Toolbar`: controls, facts, actions, the info mark) drawn on one line by the pure rule `fit_toolbar`, which drops the facts, then the names of the actions that do not lead (they show as icons), then the leading action's estimate (it stays in its tooltip); the inspector is a heading and sections (`InspectorHeading`, `InspectorSection`: a label, a value or a body, quiet actions beside the label); a notice is one line with its action (`NoticeLine`); a scene's state is a word with a dot when it waits for the user (`State`); *Who appears* rests as one line on the stage.
8. **#402 Forms in groups: Narrators, World, Products, Channels.** Built: a form is data (`Form`: the item's heading with its *more* menu, notices about the whole item, then `FormGroup`s of `FormField`s: a label, a control, an error, a hint, an info mark where one stays). The style lays the fields by the pure rules `form_columns` (two columns from 576 px of room for the form, one below) and `form_rows` (fields pair up in order; a wide one takes its row); Bancada's form beside its list has 708 px at 1260 and falls to one column under about 1130 px of window, and the inspector column beside a grid is always one. Narrators, World, Products, Channels and a network account's form are on it. An item's actions (the imports, *Bring into the project*, *Duplicate*, *Export*, *Archive*, *Delete*, *Move to another project*, and what sharing offers) are rows of the heading's *more* menu; an action that cannot run stays in the menu, disabled, with its reason under its name; the form an action opens (an import, a bring, a share) shows under the heading. *Save* sits in a bar pinned under the form, with what waits for an answer (a delete, dropped pictures, the uses of a global item) over it, and claims the screen's lead only while the form differs from what was saved. A hint shows while its field holds the focus (`holds_focus`); a choice that holds no focus (segments) shows its hint always. Info marks that stayed: realistic voice and ad ownership (a network's rule), the voice sample, a world picture, the production mode, the clip and take models, clip fit, stretch limit and research depth (money), the render preset (a network's values). What an item's actions do, said by a mark beside the old buttons, is a sentence of the screen's help menu. The lists of these screens are Bancada's rows, with a square picture slot when any row has a picture (World's kept reference picture; a narrator's look and a product's images are not files the list reads, and stay for a later slice).
9. **#403 Every remaining screen on the scales.** Ideas, Costs, Jobs, Performance, Templates, Settings, the Guide: the ratchet's first count reaches zero. Built: every screen outside the editor writes its text by role, its paddings and gaps on the scale (an off-scale gap goes through `kit::scaled`) and builds its stock controls through the kit, the stages of a video and the places added since this spec (Styles, the dossier, the media banks) included. The first count is zero and **has no allowance**: `xtask/sizes.toml` records the second count only and refuses a `first` key, so `cargo xtask lint-sizes` fails on any text size, off-scale spacing or stock control a screen writes by hand. The second count went from 177 to 39 on the way: a width or height that follows the interface size goes through `kit::scaled`, a hairline or a picture shown for review through `kit::fixed`; what is left is the tour's geometry, the floating chat, the window's own size and the tokens' corners, for #408. The Jobs panel lists its jobs as rows of one table across the panel's width, with the percent as a figure in its own column, where each job was a card inside the panel; Costs already drew its providers and rates as tables across the content. Info marks turned by this slice: the niches field's and the template fields' became field hints, the marks beside the titles of the research results, the ideas and the template variables became sentences of the help menu, and the test jobs' became a line under their title; the marks where a click spends money (research, suggesting themes, Costs) stay. The marks of Settings and of the Styles place, and their forms in groups, are #551, since they need those screens as forms.
   **#551 Settings as forms in groups** (split from #403). Built: every Settings tab draws from `Form` in the room its place has (`layout::page_form_columns`: two columns from 576 px of room, which Bancada has at 1260 px of window, with the list of places beside it since #906, and not at 1000). A media bank is a field with its state after the label and what it is for as the hint, as a provider's key and a plan were until they became rows (#906); a network's app is a group with its ID and secret side by side; the panels that draw their own part of a tab (the updates, the privacy policy, a backup, the settings file) draw it as a group of the same form (`layout::page_group`). A group may light its name and note alone for a tour (`FormGroup::head_anchor`), where the whole group is a long list. Info marks turned: a mark beside a section's title (the provider keys, the plans, the networks' apps, the interface style) became a sentence of the tab's help menu with the guide's link, and a title whose text was already on screen keeps it as the group's note; a mark beside a field you type in or pick from (the decision engine, the analysis limit, when metrics sync, a bank's key) became the field's hint while it holds the focus, the line that was always under the field staying at rest; a mark beside a switch or a choice of buttons became a hint that always shows. The marks that stay in Settings are about money: the project budget's, and those of the choices that set what later runs cost (research depth, the review's model, Ask Bardo's model), as on Channels. Why a setting saved at once was not saved shows as a notice over its control (`FormField::failed`), its hint staying, where it was a notice over the tab (Appearance, whose choices are not all fields, keeps one notice over the tab); a field's own error (`error`) still takes the hint's place. The forms that open on an action (a restore's review, the settings file's export and import, a newer release) stay panels of their own. The Styles place and the info marks of Performance, the dossier with its Media tab, the metrics panels and the stages outside Scenes are their own issues, split from this one by area.
   **#554 Styles as forms in groups** (split from #551). Built: the Styles place draws from `Form`. A learned style's Text tab is the name and the render line, a **Sections** group with the six sections two to a row where the window has the room, then **Names kept out** and **Suggested settings** as groups of the same form, with *Save* pinned at the foot (`kit::save_bar`); Reference videos and Use and sharing draw their parts as groups under the same heading. *Delete*, *Bring into the project*, the sharing actions and both imports are the item menu beside the name (`StyleItemAction::of` says which are offered and why one is held: an action whose own form or question is already open is held), and the form or question such an action opens shows under the name. A new style offers its two ways as two groups, one under the other, and has the imports in the same menu. A field may carry what belongs to it under its hint (`FormField::after`: the render line's pending text). Info marks turned: the marks beside a field you type in (the name, the render line, a reference video's label, a YouTube link) became the field's hint while it holds the focus; the marks beside a title (what a learned style is, the catalog words, the check for names, pending text, names kept out, suggested settings, reference videos, measures, estimates, the boards) became sentences of the help menu, each shown only while its part is on screen (`StyleHelp::of`); the mark beside the *Make a board* checkbox became a line that always shows. The mark that stays is *Write again*'s, a click that spends money. The info marks of Performance, the dossier with its Media tab and the metrics panels are #555, and those of the stages outside Scenes #558.
   **#555 Info marks by the rule on Performance and the dossier** (split from #551; a video's stages outside Scenes are #558). Built: the sentences the help menu says of these screens come from pure rules in `bardo_app` (`PerformanceHelp::of`, `MetricsHelp::of`, `DossierHelp::of`), each offered only while what it explains is drawn, and the interface adds the guide section (`Help::explain_all`: sentences in a row that share a section share one *More in the guide*, under the last). Info marks turned: a mark beside a figure's label or value (engaged views, reach, interactions, RPM, CPM, playback-based CPM, *Not monetized*, *Hidden*, the dash of a number a network left out) and beside a chart's title (retention, its drops) became a sentence that names the figure first ("CPM: …"), on Performance and on the Publish stage, which show the same panels; the mark beside *Sync now* became a sentence too: what a sync uses of each network's allowance costs no money and holds no click back, so it is not a network's rule in the sense that keeps a mark. Performance's toolbar stays a row the screen draws, since a list screen's bar wraps and a line of data does not. A mark beside a post's state (an upload retrying, processing, scheduled, due, missed, sent as a draft, stopped, over the limit, or *Not found*) said what is true now and what to do, so it became a line that always shows under the state, ending with the guide's link (`guide::note`). In the dossier the marks beside titles and buttons (the stage, *Start the dossier*, the marks, a suggested finish, the open questions, the runs, the entries, *Confirm all waiting*, saving to the World, the media terms, the search of the banks, declared imports, own footage, credits on screen) became sentences for the tab on screen; the mark beside an entry's name became the guide's link under its hint while the field holds the focus, and the one beside a declared import's basis a line that always shows with the link, since a choice of buttons holds no focus. The runs' mark held only the title *Runs*; its sentence is new. The marks that stay are about money: the research, the story bible and the review of the candidates. The help menu's sentences scroll past 240 px, so its own rows stay inside the smallest window, and the scroll follows the highlight the keys move. The entries' mark held the empty list's words; its sentence is new, as the runs' is.
   **#558 Info marks by the rule on a video's stages outside Scenes** (split from #555). Built: each part of a stage that had a mark beside its title or beside a free button notes itself as it is drawn, and the pure rule `StageHelp::of` in `bardo_app` turns what the frame drew into the help menu's sentences, in the order the stage shows them; a sentence whose text does not name its subject says the title first ("Mode: …"). Info marks turned into sentences: on Brief, the stage, the claims, the offer and call to action, and *Confirm the brief*; on Script, the version's line and *Versions in other languages*; on Narration, the delivery notes and the player's words; on Capture, the takes, what they cost, and for the first take its mode, analysis, control video, set, approval, performed clip and preflight checks, which each had their mark on the first take only; in the Scenes inspector, the end card; on Render, the stage and *This video's settings*; on Publish, the stage, the chapters, the thumbnail, the credits and *Check the pages again*, the post, what a sync reads, an ad's review, and the export for ads with its texts and windows. A mark beside a state (a narration, a render or an export that reads *Out of date*) became a line that always shows under the state with the guide's link, and so did the marks beside a choice that holds no focus (the brief's *Length*, *Use this track*, *Also show in Feed*) and the one that listed what *As posted* adds. A mark beside a field you type in or pick from became a hint while the field holds the focus: a Reel's cover, an ad's brand accounts, the end card's second line, and in the video's settings the narrator, the format, the length and the visual style, whose hint shows under the four of them, as wide as the group. The marks that stay: money (*Generate script* and writing again, the claims check, the dossier check, the music prompt and track, *Make version*, *Generate narration*, *Import recording*, *Import capture*, a take's prompt, its draft and final, the test take, writing the metadata, the thumbnail's text and the chapters, the check of the post texts, a post on X, the production mode), what cannot be undone (accepting a new script, *Remove capture*, the upload review) and a network's rule (*Made for kids*, sending the thumbnail, the synthetic-content label, the commercial disclosure). The video's header was already data (#399): no stage draws a fact or an action of the header by hand. *Style for this video*, the panel the video's settings share with Channels, keeps its marks: it is one panel on two screens and is turned with Channels' own.
10. **#404 Appearance choices and the Appearance button: mode and theme, accent, density, sidebar, start screen.**
11. **#405 Palco: floating navigation and cards, the project's color, the gallery by default.** Barlow Condensed under a family name of its own, or another family for titles.
12. **#406 Caderno: text navigation and the reading view, where a scene opens in place.**
13. **#407 Command palette: Search or go to, Ctrl K.**
14. **#408 Interface size.** The window's rem, after the last sizes in literal px move to rem units (the ratchet's second count at zero); the editor held at 100% in a rem scope; window classes by the window's width over the size; the walk at 90 and 125%. Built: `InterfaceSize` in the profile (`ui_size`, migration 0123) and the settings file (`size`), one more input of `resolve_at`, which gives the rem and holds every text role at the floor; the size on screen gives way in a small window (*Interface size*) and follows the window's bounds. The ratchet's second count is zero and recorded so: the tour's geometry, the floating chat and the guide's indent went to `kit::scaled_px` (px at the size on screen), and the window's own size, the theme's corners and shadows and the brand's threshold to `kit::fixed`. The editor is drawn in `kit::at_standard_size` (a rem scope of 16 px). The command list's group heading, which the library writes at 0.75 rem, is drawn in `kit::over_the_text_floor`, a rem scope where that is never under 11 px. `layout::Room` and `WindowClass::of` take the window measured over the size (`appearance::measure`), and so does what the walk reports of a shot. The field is a segmented choice in Settings › Appearance, *Room on screen*, after Density; the Appearance tour keeps its seven steps, so its Density step names the size and the field is an anchor pointers light (as the sidebar's is); *Search or go to* offers each size. A shot of the walk reports the size it was drawn at and its window's measure, and the check holds both to the plan (`wrong_interface`; the scenes' start by the measure). The cache of miniatures names its files by a making number too, so the larger box makes each anew. A row of a list (`kit::row`) no longer shrinks under its height when its column runs out of room, which at 125% (and at 640 px before) drew the rows of a long list over one another. The walk shows every place at 90 and 125% in Bancada, and the Overview and Scenes in the other styles, with 125% in 800 × 700 too (`--only <text>` walks the shots whose name holds it).
15. **#409 Design sheets of the three styles, the Guide's pictures, and a last pass over the ten themes.**

Slices 1 to 5 already change the whole app.
