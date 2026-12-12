# Spike: how stock controls take an interface style's sizes (issue #394)

Date: 2026-12-03. Decision: [ADR-0053](../adr/0053-a-style-places-and-shapes-the-interface-a-theme-only-colors-it.md), which needs no change (*What it changes* says how two of its lines now read). Spec: [`docs/spec/interface-styles.md`](../spec/interface-styles.md), whose *Spacing and density*, *Interface size* and *How it enters the code* sections hold what this spike decided.

The spike ran in a Linux container with no graphics card (Xvfb, Vulkan on the CPU) and on GitHub's `windows-latest` runner (no graphics card either, so Direct3D on the CPU, as the showcase walk runs) through the `control-sizes-spike` workflow. Both draw at a display scale of 1. Every height and text size of the control, scope, figures and shadows steps came out the same on both; the menu steps ran on Linux only; where the two differ (text shaping, how a family is found) the section says so.

## What was built

No app code. `spikes/control-sizes-probe/` is a standalone crate with its own workspace and lock file, so the app's build and tests never compile it. It depends on the component library at the app's pin (gpui-kit 0.7.0) and, like the app, forbids `unsafe`.

| Piece | What it does |
| --- | --- |
| `control-sizes-probe` | Opens a 1000 × 700 window and walks through its steps as the showcase walk does: for each it writes `<step>.json` (the bounds of every control and the text size and line height its label resolved to, read from inside the control) and waits for a script to photograph the window |
| Steps `stock`, `<style>-wrappers`, `<style>-rem-for-text`, `<style>-rem-for-height`, `<style>-both`, `<style>-size-090/110/125` | A primary button, a default button with an icon, an input and a select at Bancada's and Palco's three densities, by each candidate; a button with `Styled` alone, to show what its label does; then the seven spacing steps and the library's four text sizes at that rem |
| Step `scope` | Stock Medium controls at a window rem of 20 px, and the same inside a rem scope of 16 px |
| Steps `menu-*` (Linux) | A select's menu and a popup menu, stock, with rows the choice draws, and inside a rem scope; the script opens each with a click and the rows' text size is read |
| Step `figures` | A column of prices in each family, by default and with tabular figures; whether the text system found the family; the widths of ten ones and ten zeros as it shapes them, at two weights |
| Steps `shadows-light`, `shadows-dark` | Eight outer box shadows (hard, offset both ways, spread only, blurred in a color, hairline, overlay, accent, two layers) on a light and a dark ground |
| `tools/fonts.py` | Fetches the styles' families by SHA-256 and makes the renamed and static variants that *Tabular figures and the families* tests |
| `tools/shadows.py` | Reads the pixels around each shadow, and compares two systems' pictures pixel by pixel |
| `tools/count_sizes.py` | Counts the sizes the interface crate writes by hand, at a commit |
| `walk.ps1`, `walk.sh` | Photograph each step on Windows and on Linux |

Run it from `spikes/control-sizes-probe`: `pip install -r tools/requirements.txt`, `python tools/fonts.py fonts`, `cargo build`, then `./walk.sh target/debug/control-sizes-probe fonts out` (Linux with X11; the script's header lists what it wants), or the workflow by hand for Windows. The pictures below are contact sheets of the steps' screenshots, put together with ImageMagick.

The two styles' sizes are the spec's (*The three styles*): Bancada's controls are 24, 28 and 32 px high with body text at 13 px; Palco's are 36, 40 and 44 px with body at 14 px. Caderno (32, 36 and 40 px with body at 15 px) was not drawn: the issue asks for two styles, and the chosen approach takes any height and text size.

## The library as it comes

A control takes a size class, and the class fixes its height and its text in rem units. At the default rem of 16 px:

| Class | Button | Input | Select |
| --- | --- | --- | --- |
| XSmall | 20 high, text 12 | 20, text 12 | 20, text 12 |
| Small | 24, text 14 | 24, text 14 | 24, text 14 |
| Medium | 32, text 16 | 32, text 14 | 32, text 14 |
| Large | 32, text 16 | 44, text 16 | 44, text 16 |

No class is 28 or 40 px high, none draws 13 px, and at Medium a button's label is larger than the text of the input beside it. The library sets the window's rem itself, on every frame, from its theme's font size (16 px unless the theme says otherwise), so the rem is set through the theme and nowhere else.

![The library's size classes, then the wrappers at Bancada's and at Palco's sizes](control-sizes/controls.png)

## The candidates

| Candidate | Control height | Control text | Spacing scale (4, 8, 12, 16, 20, 24, 32 at 16 px) |
| --- | --- | --- | --- |
| **Wrappers** (rem 16): height, padding and text set through `Styled` | Bancada 24 / 28 / 32, Palco 36 / 40 / 44: as asked, all three controls | 13 and 14: as asked | Untouched |
| **A rem per style, fit to the text** (Bancada 14.857 px, so that 0.875 rem is 13; Palco 16) | Bancada Medium 30, Small 22 (wants 28); Palco is the stock table (32, wants 40) | Input and select 13, button 14.86 (Bancada); Palco's button 16 (wants 14) | Bancada: 4, 7, 11, 15, 19, 22, 30 |
| **A rem per style, fit to the height** (Bancada 14 px, so that Medium is 28; Palco 20) | 28 and 40 at Medium; no class gives the other densities | Bancada: button 14, input 12.25. Palco: button 20, input 17.5 | Bancada: 3, 7, 10, 14, 17, 21, 28. Palco: 5, 10, 15, 20, 25, 30, 40 |
| **Both** (the rem fit to the text, and wrappers) | As asked | As asked | Bent as in the second row |

A rem per style cannot give a style its control: the library ties each height to a text size (32 px with 14 or 16 px text at Medium) and scales the pair together, and neither style has that pair (Bancada wants 28 with 13, Palco 40 with 14). One of the two is always wrong, so the wrappers are needed anyway. What the rem would add, in *Both*, is every text the library sizes at 0.875 rem (menus, tooltips) at the style's body size, for free. Its price is a coupling: the 1,436 paddings and gaps the app writes as rem helpers would depend on each style's body size (a 12 px gap is 11 in Bancada and would be 13 in Caderno), so the spec's one scale for every style would be one only in name, and a style could not change its text without moving its spacing. The scope below gives the library's text the body size only where it is wanted. *Interface size* bends the steps in the same way, but for every style alike and because the user asked for it.

Two ways around the wrappers were looked at in the library's source and not drawn:

- **A custom size class.** The library's size takes a pixel value (`Size::Size`), and its documentation shows one. A button reads a side padding (a fifth of the value) and its icon's size from it: it sets no height, and the label stays at 1 rem. An input takes its text from it (0.875 of the value) and falls back to a height of 24 px. It does less than `Styled`.
- **A change upstream.** The button has the method that would do it, `content_style`, which sets the inner element's style, but it is private to the library. Made public, it would take the label workaround away. Worth asking for; the kit's constructor is where it would be used, so nothing else changes if it comes.

![A rem per style: Bancada fit to its text and to its height, Palco fit to its height](control-sizes/rem-per-style.png)

### What the wrappers have to do

- All three controls apply what `Styled` set on their frame after their size class, so `.h()`, `.px()` and `.rounded()` hold. A style's radius goes in the same way (a button's through its own `rounded`).
- **A button's label ignores `Styled`.** The button gives its class's text size to an inner element, so a button with a 28 px frame still draws its label at 14 px (Small) or 16 px (Medium). The label has to go in as a child that carries the role's size; the button then has no label of its own, so the same text is given as its accessible name.
- **`Input::h` is not `Styled::h`.** The input has a method of its own named `h` (the height of a text area), which the compiler picks and which does nothing on a one-line input. The wrapper calls `Styled::h(input, height)`.
- An input's and a select's text take `text_size` through `Styled`. An input's line height stays the library's 1.25 rem (20 px), which fits every height above.
- A select's choices are drawn by the choice's own type, so their rows take the role's size there. Its stock rows draw at 14 px (at the Small and Medium classes).
- The size class still matters under the wrapper: it picks the icon's size and the inner gaps. The probe draws Bancada at Small and Palco at Medium, at every density. The kit can pick the class from the style's comfortable height (Small up to 32 px, Medium above), so a style's data need not name one.

## Menus, tooltips and the rem scope

Some text is sized inside the library: the label rows of a popup menu (0.875 rem, 14 px, in a row 26 px high whatever the text) and a select's stock rows. GPUI can draw a subtree against another rem (`Window::with_rem_size`, which Zed wraps in an element of its own). The probe's `RemScope` is that element, some seventy lines.

- At a window rem of 20 px, stock Medium controls inside a scope of 16 px measure exactly the Medium row of the stock table above, and a block of 1 rem is 16 px inside and 20 outside.
- A menu opened from inside a scope keeps the scope's rem, although it is drawn later and on top: GPUI stores the rem with each deferred draw. Measured on Linux: a popup menu and a select's menu inside a scope of 14.857 px draw their rows at 13 px, and at 14 px outside one.

![Menus: a select's stock rows, rows the choice draws, the same in a rem scope; a popup menu stock and in a scope](control-sizes/menus.png)

A popup menu has another way in: a row the caller draws (`PopupMenuItem::element`), as a select's choices are drawn. It can carry any size, and has to rebuild what a label row gives (the label and the key hint; the icon is kept). The scope keeps the stock rows, so it is the first choice; #397 may use drawn rows where a scope does not suit.

Not measured:

- **A tooltip.** The library's tooltip draws at 0.875 rem (14 px) at the window's root, outside any scope, so a scope around the button does not reach it, and a stock button offers no way to hand it a styled one. A tooltip at a role's size has to be attached by the kit itself (the library's `Tooltip` is `Styled`). #397 settles it with the kit's test.
- **The other stock parts that size themselves by class.** Outside the editor the app builds 31 checkboxes (the probe draws one beside the controls, with its label at the class's size, but does not measure it), 30 text areas, 17 button groups and 14 tabs. #397 brings each into the kit the same way or says why it stays.

## The spacing scale and what the code writes today

Counted with `tools/count_sizes.py` at commit `b938569` (the one that added the spec), in the 65 files of `crates/ui/src` outside the editor's modules, the kit and the arrangements included:

| What | Count |
| --- | --- |
| Text sizes | 652 rem helpers: `text_xs` 343, `text_sm` 299, ten others (two more sizes, the release notes' headings, are in px) |
| Paddings, gaps and margins | 1,458: 1,330 rem helpers on the scale's steps (`_1` to `_6`, `_8`), 106 rem helpers off them (`_0p5` 52, `_1p5` 46, a few others), 22 in literal px |
| Other sizes in literal px | 365 `px(` apart from the paddings; about 290 with tests and zeros left out: widths 91, heights 48, minimum and maximum widths 60, squares 28, and smaller groups |
| Stock controls built on the spot | 635: 522 buttons, 70 inputs, 43 selects. A size class is named 577 times, most of them on these controls (the rest on spinners, button groups, progress bars) |

Nine in ten paddings and gaps are already the spec's seven steps, written as rem helpers. So the scale is in rem units (0.25 to 2 rem), not px: it costs no rewrite, and a rem size follows *Interface size* by itself. The work is elsewhere: the 652 text sizes become roles, the 635 controls move into the kit, the 128 off-scale or literal paddings are settled one by one, and the other literal px sizes move to rem units before *Interface size*.

## Interface size

Under every candidate *Interface size* is the window's rem: nothing else reaches the paddings and gaps written as rem helpers or the library's own sizes. A rem per style would compose with it (the style's rem times the size), with the style's bent scale bent again. With the rem never a style's it is simply 14.4, 16, 17.6 and 20 px for 90, 100, 110 and 125%. The probe draws the wrappers with height, side padding and text in rem units (the px value over 16):

| | 90% | 100% | 110% | 125% |
| --- | --- | --- | --- | --- |
| Bancada's controls | 22 / 25 / 29 | 24 / 28 / 32 | 26 / 31 / 35 | 30 / 35 / 40 |
| Bancada's body | 11.7 | 13 | 14.3 | 16.25 |
| Palco's controls | 32 / 36 / 40 | 36 / 40 / 44 | 40 / 44 / 48 | 45 / 50 / 55 |
| Palco's body | 12.6 | 14 | 15.4 | 17.5 |
| Spacing scale | 4, 7, 11, 14, 18, 22, 29 | 4, 8, 12, 16, 20, 24, 32 | 4, 9, 13, 18, 22, 26, 35 | 5, 10, 15, 20, 25, 30, 40 |
| The library's `text_xs` / `text_sm` | 10.8 / 12.6 | 12 / 14 | 13.2 / 15.4 | 15 / 17.5 |

GPUI rounds layout to whole pixels of the display and leaves text sizes fractional, so edges stay sharp and the steps are not exact multiples (and where an edge falls can move one by a pixel). The spec's floor of 11 px for any text is arithmetic the probe does not draw: Bancada's 11 px caption would be 9.9 at 90%, so the floor goes where the roles are resolved (the spec's pure function, which a test reaches without a window). Text the library sizes by itself drops to 10.8 px at 90%, which is one more reason to bring it into the kit or a scope.

![Bancada at 90 and 125%, Palco at 125%, and the scope that holds part of a window at another rem](control-sizes/interface-size.png)

In the app as it is, built on Linux from main with one line changed for the picture (the library theme's font size, which is the rem, read from an environment variable; not committed): all text, paddings, gaps, buttons and icons follow, and what is written in literal px does not. On the Overview the sidebar stays 216 px wide, the title bar 32 px high, the navigation's rows 34 px apart and a chip 22 px high, so at 125% text outgrows the boxes around it.

![The Overview on main at a rem of 16 and of 20 px](control-sizes/rem-in-the-app.png)

So *Interface size* works, on conditions the spec now states. The literal px sizes outside the editor move to rem units first, or are named as exceptions (hairlines, the focus ring, corners, shadows, pictures shown for review). The editor writes 254 `px(` of its own and its timeline has a zoom, so in #408 it is held at 100% inside a rem scope of 16 px: it stays as it is at every interface size, which is a limit of that slice and not a wish, and the spec says so. And a window's class is measured over the interface size; the smallest window stays 640 × 600 px, and what 125% does in it is #408's to settle.

## Tabular figures and the families

The four proportional families carry tabular figures as the OpenType feature `tnum` (Geist Mono has none to carry: every glyph is one width). The probe shapes ten ones and ten zeros in each family with the platform's text system, at 100 px:

| Family | Ones, default | Zeros, default | Ones and zeros with `tnum` | The same at semibold |
| --- | --- | --- | --- | --- |
| Geist | 384 (Linux 348) | 663 (Linux 672) | 600 and 600 | 624 and 624 (Linux, from the variable file: 600, the weight is not applied; see below) |
| Barlow | 350 (Linux 353) | 565 | 527 and 527 | 538 and 538 |
| Barlow Condensed (on Windows under a name of its own, see below) | 256 (Linux 237) | 444 | 434 and 434 | 475 and 475 |
| Instrument Sans | 391 (Linux 380) | 666 (Linux 680) | 600 and 600 | 600 and 600 |

With `tnum` asked for, ones and zeros are the same width in every family, on Windows (DirectWrite) and on Linux (cosmic-text), so prices and times line up in columns in the style's own family, as long as the column keeps one weight: a semibold figure is wider than a regular one in Geist, Barlow and Barlow Condensed. A monospace family for figures, as Bancada has, is a choice of the style and not a need.

Three things about the families came out on the way:

- **"Barlow Condensed" is not found on Windows.** With the same files loaded, Linux lists the families "Barlow" and "Barlow Condensed"; Windows lists "Barlow" alone, and a text asked for in "Barlow Condensed" resolves to the fallback: the system's font, at one weight (the fourth column of the first row in the picture). DirectWrite files a family's widths under one name, so the condensed faces sit inside "Barlow" as a width, and GPUI asks for a family by name at the normal width: its font has no field for another. The same faces under a family name of their own ("Barlow Titling" in the probe: only the name table changed, the width class kept or set to normal) are found on both, with both weights and tabular figures. One family was tried; another whose name ends in a width is likely to behave the same and is checked when it is picked.
- **A variable font's weight is not applied on Linux.** Geist, Geist Mono and Instrument Sans come as one variable file each. On Windows semibold draws as semibold; on Linux the same file draws regular at every weight (a word measures the same at 400 and 600). Static files cut from the variable Geist ("Geist Static" in the probe, Regular and SemiBold) draw both weights on both, and on Windows measure exactly what the variable file does; Geist Mono and Instrument Sans were not cut, and are expected to follow. JetBrains Mono, which the app embeds as static files today, has both weights on both.
- **Text is not the same width on the two.** In Geist a fifteen-letter word is 809 px wide at 100 px on Windows and 785 on Linux, and Barlow differs by 1%: the two text systems space letters differently. Whether a label fits is judged on the Windows walk, not on a Linux screenshot.

![The families on Windows and on Linux, by default and with tabular figures, at two weights](control-sizes/figures.png)

## Shadows

Eight outer shadows on a light and a dark ground, read with `tools/shadows.py` on both machines' pictures. A hard red shadow 8 px down is a strip of exactly 8 px of pure red; a spread of 4 px is exactly 4 px of the color on all four sides; an offset to the side shows on that side only. Compared pixel by pixel in a band of 40 px around each card, Linux (Vulkan on the CPU) and Windows (Direct3D on the CPU) are within two levels out of 255 of each other, and by more than one in a few hundred pixels, mostly of the accent, overlay and layered shadows.

So an outer shadow with a color, an offset, a blur and a spread draws under software rendering as the code asks, and the showcase walk, which runs without a graphics card, shows a style's shadows. Both machines were software renderers: no picture from a graphics card was compared, and inset shadows were not drawn.

One thing the pictures show: a black shadow barely reads on a dark ground (the overlay shadow moves the ground by four or five levels), so in a dark theme a shadow cannot be what tells an overlay from what is under it; the overlay's tone has to.

![The eight shadows on the Windows runner, light and dark](control-sizes/shadows.png)

## Decisions

1. **The window's rem is the interface size, never a style's**: 16 px times 90, 100, 110 or 125%, set through the library's theme where the app applies its own.
2. **The kit builds every stock button, input and select** and gives it the style's height, side padding and radius through `Styled`, and the text role as described under *What the wrappers have to do*. No screen builds one or names a size class; the kit picks the class from the style's comfortable height.
3. **A style's sizes and the text roles are data in px at 100%, applied in rem units**, so they follow the interface size. A text role never goes under 11 px; the pure function that resolves the roles holds the floor.
4. **The spacing scale is in rem units**, on the steps the code already uses.
5. **A rem scope** (one small element in the kit) holds part of a window at another rem: the menus the library draws, at the body role's size, and the editor under *Interface size*.
6. **The ratchet has two counts.** The first: text sizes, paddings and gaps off the scale or in literal px, and stock controls built outside the kit. The second: every other literal px size outside tests, the kit's and the arrangements' included, which reaches zero before *Interface size* is offered.
7. **A test of the kit draws each control and reads its height and text size**, so a new pin of the library that changes how a control takes its size fails there and not on a screenshot.
8. **Families are embedded as static files, one per weight**, as JetBrains Mono is, so the weights draw the same on Windows and on Linux. **Figures use `tnum`** in the style's family, in columns of one weight.
9. **Barlow Condensed cannot be asked for by that name.** #405 embeds it under a family name of its own (a copy with its name table changed, which the SIL Open Font License allows, the copy staying under that license) or picks another family for Palco's titles.

## What it changes

| Slice | What changes |
| --- | --- |
| #396 Design tokens | The text roles and a style's sizes are applied in rem units. The kit gains its constructors for the stock button, input and select, which take a rank from the start (drawn as today's variants, so #397 does not touch every button again), and the test that draws them. The ratchet's two counts, as decision 6 says; a rem helper on a step of the scale is not counted, so "spacing helpers that take a step" are GPUI's own. Geist and Geist Mono are embedded as static files, two weights each. The window's rem is set through the library's theme, at 16 px for now |
| #397 Kit families | The ranks are drawn on the kit's constructor. The rem scope for the menus the library draws; tooltips at a role's size and the other stock parts (checkbox, text area, button group; the tabs with #399), which this spike did not measure |
| #403 Every remaining screen | "The ratchet reaches zero" is its first count |
| #405 Palco | Decision 9 |
| #408 Interface size | The setting is the window's rem. Before it is offered: the ratchet's second count at zero, the editor held at 100% in a rem scope of 16 px, the 11 px floor in the pure function, the library's 0.75 rem text in the kit or a scope. Window classes are measured over the size; what a size above 100% does in the smallest window. The walk runs at 90 and 125% |

What #397 settled is in the spec (*How it enters the code*): menus take rows the kit draws rather than a scope, tooltips are attached by the kit at the caption role, and the checkbox, text area, progress bar and button group (as the segmented control) are built by the kit.

ADR-0053 needs no change. Two of its lines read differently now: the ratchet of its point 4 "counts sizes written by hand", which no longer includes a rem helper on a step of the scale (so its "some two thousand hand-written sizes" are about 780 text sizes and paddings, 635 controls and 290 other px sizes); and its five embedded families stay five unless #405 picks another family for Palco's titles.

The spec's *Growing* list gains what a new style's families have to be (static files in two weights, under a name Windows finds, with tabular figures or a family for figures). A new style still changes no screen and never touches the rem, and a later choice of the user's (a font, corners) is still one more input of the pure function: nothing here counts the styles.

## Checks on a real Windows machine

Nothing in this spike ships, so nothing is added to the regression session now. Three things the runner cannot show go on the slices that ship them:

- **A display scale above 100%.** Both machines draw at a scale of 1, so the whole-pixel steps in the tables above are for a display at 100%; how they fall at 125 and 150% was not seen. #408 checks its walk at 90 and 125% on such a display too.
- **Shadows on a graphics card.** #396, which gives overlays the style's shadow, compares one on a machine with a graphics card with the walk's picture.
- **The families on a machine that has them installed.** A user who has Barlow or Geist installed has two copies of a family, the system's and the app's. GPUI's code asks the app's collection first; the runner has neither family installed, so this was read and not seen. #396 (Geist) and #405 (Barlow) check that the embedded one draws.
