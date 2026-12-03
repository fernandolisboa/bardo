# Spike: how stock controls take an interface style's sizes (issue #394)

Date: 2026-12-03. Decision: [ADR-0053](../adr/0053-a-style-places-and-shapes-the-interface-a-theme-only-colors-it.md) stands as written. Spec: [`docs/spec/interface-styles.md`](../spec/interface-styles.md), whose *Spacing and density*, *Interface size* and *How it enters the code* sections hold what this spike decided.

The spike ran in a Linux container with no graphics card (Xvfb, Vulkan on the CPU) and on GitHub's `windows-latest` runner (no graphics card either, so Direct3D on the CPU, as the showcase walk runs) through the `control-sizes-spike` workflow. Both draw at a display scale of 1. Every height and text size below came out the same on both; where the two differ (text shaping, how a family is found) the section says so.

## What was built

No app code. `spikes/control-sizes-probe/` is a standalone crate with its own workspace and lock file, so the app's build and tests never compile it. It depends on the component library at the app's pin (gpui-kit 0.7.0) and, like the app, forbids `unsafe`.

| Piece | What it does |
| --- | --- |
| `control-sizes-probe` | Opens a 1000 × 700 window and walks through its steps as the showcase walk does: for each it writes `<step>.json` (the bounds of every control and the text size and line height its label resolved to, read from inside the control) and waits for a script to photograph the window |
| Steps `stock`, `<style>-wrappers`, `<style>-rem-for-text`, `<style>-rem-for-height`, `<style>-both`, `<style>-size-090/110/125` | A button (primary and outline with an icon), an input and a select at Bancada's and Palco's three densities, by each candidate; then the seven spacing steps and the library's four text sizes at that rem |
| Step `scope` | Stock controls at a window rem of 20 px, and the same inside a rem scope of 16 px |
| Steps `menu-*` (Linux) | A select's menu and a popup menu, stock, with rows the choice draws, and inside a rem scope; the script opens each with a click and the rows' text size is read |
| Step `figures` | A column of prices in each family, by default and with tabular figures, and the widths of ten ones and ten zeros as the platform's text system shapes them, at two weights |
| Steps `shadows-light`, `shadows-dark` | Eight box shadows (hard, offset both ways, spread only, blurred in a color, hairline, overlay, accent, two layers) on a light and a dark ground |
| `tools/fonts.py` | Fetches the styles' families by SHA-256 and makes the renamed and static variants that *Tabular figures and the families* tests |
| `walk.ps1`, `walk.sh` | Photograph each step on Windows and on Linux |

Run it: `python tools/fonts.py fonts`, `cargo build`, then `./walk.sh target/debug/control-sizes-probe fonts out` from `spikes/control-sizes-probe` (Linux, with a display), or the workflow by hand for Windows.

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

A rem per style cannot give a style its control: the library ties each height to a text size (32 px with 14 or 16 px text at Medium) and scales the pair together, and neither style has that pair (Bancada wants 28 with 13, Palco 40 with 14). One of the two is always wrong, so the wrappers are needed anyway. What the rem would add is the library's own text (menus, tooltips) at the style's body size, and it pays for that by bending every padding and gap in the app, which are rem helpers: a 12 px gap becomes 11, a 16 px padding 15, and Palco and Bancada stop sharing a scale. The scope below gets the same result only where it is wanted.

![A rem per style: Bancada fit to its text and to its height, Palco fit to its height](control-sizes/rem-per-style.png)

### What the wrappers have to do

- All three controls apply what `Styled` set on their frame after their size class, so `.h()`, `.px()` and `.rounded()` hold. A style's radius goes in the same way (a button's through its own `rounded`).
- **A button's label ignores `Styled`.** The button gives its class's text size to an inner element, so a button with a 28 px frame still draws its label at 14 px (Small) or 16 px (Medium). The label has to go in as a child that carries the role's size; the button then has no label of its own, so the same text is given as its accessible name.
- **`Input::h` is not `Styled::h`.** The input has a method of its own named `h` (the height of a text area), which the compiler picks and which does nothing on a one-line input. The wrapper calls `Styled::h(input, height)`.
- An input's and a select's text take `text_size` through `Styled`. An input's line height stays the library's 1.25 rem (20 px), which fits every height above.
- A select's choices are drawn by the choice's own type, so their rows take the role's size there. Its stock rows draw at 14 px.
- The size class still matters under the wrapper: it picks the icon's size and the inner gaps. Small suits Bancada, Medium suits Palco; the style's data names it.

## Menus, tooltips and the rem scope

Some text is sized inside the library with no way in: the rows of a popup menu (14 px, in a row 26 px high whatever the text) and a select's stock rows. GPUI can draw a subtree against another rem (`Window::with_rem_size`, which Zed wraps in an element of its own). The probe's `RemScope` is that element, some seventy lines.

- At a window rem of 20 px, stock controls inside a scope of 16 px measure exactly the stock table above, and a block of 1 rem is 16 px inside and 20 outside.
- A menu opened from inside a scope keeps the scope's rem, although it is drawn later and on top: GPUI stores the rem with each deferred draw. A popup menu and a select's menu inside a scope of 14.857 px draw their rows at 13 px.

![Menus: a select's stock rows, rows the choice draws, the same in a rem scope; a popup menu stock and in a scope](control-sizes/menus.png)

Not measured: a tooltip. The library's tooltip draws at 0.875 rem (14 px) and the window draws it outside any scope, so a scope around the button does not reach it, and a stock button offers no way to hand it a styled one. A tooltip at a role's size has to be attached by the kit itself (the library's `Tooltip` is `Styled`). #397 settles it with the kit's test.

## The spacing scale and what the code writes today

Counted on main on 2026-12-03, in `crates/ui/src` outside the editor's modules (some 60 files, the kit and the arrangements included):

| What | Count |
| --- | --- |
| Text sizes | 652, every one a rem helper: `text_xs` 343, `text_sm` 299, ten others |
| Paddings, gaps and margins | 1,458: 1,330 rem helpers on the scale's steps (`_1` to `_6`, `_8`), 106 rem helpers off them (`_0p5` 52, `_1p5` 46, a few others), 22 in literal px |
| Other sizes in literal px | 365: widths 91, heights 48, minimum and maximum widths 60, squares 28, and smaller groups |
| Stock controls built on the spot | 635: 522 buttons, 70 inputs, 43 selects, with 577 size classes named |

Nine in ten paddings and gaps are already the spec's seven steps, written as rem helpers. So the scale is in rem units (0.25 to 2 rem), not px: it costs no rewrite, and a rem size follows *Interface size* by itself. The work is elsewhere: the 652 text sizes become roles, the 635 controls move into the kit, the 128 off-scale or literal paddings are settled one by one, and the other literal px sizes move to rem units before *Interface size*.

## Interface size

With the rem never a style's, it is free to be the interface size: 14.4, 16, 17.6 and 20 px for 90, 100, 110 and 125%. The probe draws the wrappers with every size in rem units (the px value over 16):

| | 90% | 100% | 110% | 125% |
| --- | --- | --- | --- | --- |
| Bancada's controls | 22 / 25 / 29 | 24 / 28 / 32 | 26 / 31 / 35 | 30 / 35 / 40 |
| Bancada's body | 11.7 | 13 | 14.3 | 16.25 |
| Palco's controls | 32 / 36 / 40 | 36 / 40 / 44 | 40 / 44 / 48 | 45 / 50 / 55 |
| Palco's body | 12.6 | 14 | 15.4 | 17.5 |
| Spacing scale | 4, 7, 11, 14, 18, 22, 29 | 4, 8, 12, 16, 20, 24, 32 | 4, 9, 13, 18, 22, 26, 35 | 5, 10, 15, 20, 25, 30, 40 |
| The library's `text_xs` / `text_sm` | 10.8 / 12.6 | 12 / 14 | 13.2 / 15.4 | 15 / 17.5 |

GPUI rounds layout to whole pixels and leaves text sizes fractional, so edges stay sharp and the steps are not exact multiples. The spec's floor of 11 px for any text has to be applied by the kit's text roles (Bancada's 11 px caption would be 9.9 at 90%); text the library sizes by itself drops to 10.8 px at 90%, which is one more reason to bring it into the kit or a scope.

![Bancada at 90 and 125%, Palco at 125%, and the scope that holds part of a window at another rem](control-sizes/interface-size.png)

In the app as it is, with the window's rem moved by hand: all text, paddings, gaps, buttons and icons follow, and what is written in literal px does not. On the Overview the sidebar stays 215 px wide, the title bar 31 px high, the navigation's rows 34 px apart and a chip 22 px high, so at 125% text outgrows the boxes around it.

![The Overview on main at a rem of 16 and of 20 px](control-sizes/rem-in-the-app.png)

So *Interface size* works, on two conditions the spec now states: the literal px sizes outside the editor move to rem units first (or are named as exceptions: hairlines, the focus ring, pictures), and the editor, whose timeline has its own zoom and 254 literal px sizes, is drawn inside a rem scope of 16 px.

## Tabular figures and the families

The four proportional families carry tabular figures as the OpenType feature `tnum` (Geist Mono has none to carry: every glyph is one width). The probe shapes ten ones and ten zeros in each family with the platform's text system, at 100 px:

| Family | Ones, default | Zeros, default | Ones and zeros with `tnum` | The same at semibold |
| --- | --- | --- | --- | --- |
| Geist | 384 (Linux 348) | 663 (Linux 672) | 600 and 600 | 624 and 624 |
| Barlow | 350 (Linux 353) | 565 | 527 and 527 | 538 and 538 |
| Barlow Condensed (on Windows under a name of its own, see below) | 256 (Linux 237) | 444 | 434 and 434 | 475 and 475 |
| Instrument Sans | 391 (Linux 380) | 666 (Linux 680) | 600 and 600 | 600 and 600 |

With `tnum` asked for, ones and zeros are the same width in every family, on Windows (DirectWrite) and on Linux (cosmic-text), so prices and times line up in columns in the style's own family. A monospace family for figures, as Bancada has, is a choice of the style and not a need.

Three things about the families came out on the way:

- **"Barlow Condensed" is not found on Windows.** GPUI asks DirectWrite for a family by name with a normal width. DirectWrite files a family's widths under one name, so the condensed faces sit under "Barlow" as a width GPUI's font has no field to ask for, and the name "Barlow Condensed" finds nothing: the text falls back to the system's font, at one weight (the fourth column of the first row in the picture). Linux finds it. The same faces under a family name of their own ("Barlow Titling" in the probe: only the name table changed, the width class kept or not) are found on both, with both weights and tabular figures.
- **A variable font's weight is not applied on Linux.** Geist, Geist Mono and Instrument Sans come as one variable file each. On Windows semibold draws as semibold; on Linux the same file draws regular at every weight (a word measures the same at 400 and 600). Static files cut from the variable one ("Geist Static" in the probe, Regular and SemiBold) draw both weights on both, and on Windows measure exactly what the variable file does. JetBrains Mono, which the app embeds as static files today, has both weights on both.
- **Text is not the same width on the two.** In Geist a fifteen-letter word is 809 px wide at 100 px on Windows and 785 on Linux, and Barlow differs by 1%: the two text systems space letters differently. Whether a label fits is judged on the Windows walk, not on a Linux screenshot.

![The families on Windows and on Linux, by default and with tabular figures, at two weights](control-sizes/figures.png)

## Shadows

Eight shadows on a light and a dark ground, read pixel by pixel on both machines: a hard red shadow 8 px down is a strip of exactly 8 px of pure red, a spread of 4 px is exactly 4 px of the color, an offset to the side shows on that side only, and the falloff of the blurred ones agrees between Linux (Vulkan on the CPU) and Windows (Direct3D on the CPU) within one level out of 255 at every point sampled. A shadow of any color, offset, blur and spread therefore draws without a graphics card as the code asks, and the showcase walk photographs the shadows a user sees.

One thing the pictures show: a black shadow barely reads on a dark ground (the overlay shadow moves the ground by four levels), which is why the spec has dark themes tell levels apart by tone and outline.

![The eight shadows on the Windows runner, light and dark](control-sizes/shadows.png)

## Decisions

1. **The window's rem is the interface size, never a style's**: 16 px times 90, 100, 110 or 125%, set through the library's theme where the app applies its own.
2. **The kit builds every stock button, input and select** and gives it the style's height, side padding and radius through `Styled`, and the text role as described under *What the wrappers have to do*. No screen builds one or names a size class.
3. **A style's sizes and the text roles are data in px at 100%, applied in rem units**, so they follow the interface size. A text role never goes under 11 px.
4. **The spacing scale is in rem units**, on the steps the code already uses.
5. **A rem scope** (one small element in the kit) holds part of a window at another rem: menus the library draws, at the body role's size, and the editor under *Interface size*.
6. **The ratchet counts** text sizes, paddings and gaps off the scale or in literal px, and stock controls built outside the kit; a second count, the other literal px sizes, reaches zero before *Interface size* is offered.
7. **A test of the kit draws each control and reads its height and text size**, so a new pin of the library that changes how a control takes its size fails there and not on a screenshot.
8. **Families are embedded as static files, one per weight**, as JetBrains Mono is, so the weights draw the same on Windows and in the Linux screenshots. **Figures use `tnum`** in the style's family.
9. **Barlow Condensed is embedded under a family name of its own** (a copy with its name table changed, which the SIL Open Font License allows, the copy staying under that license), or Palco's titles take another family. #405 chooses; the name "Barlow Condensed" cannot be used as it is.

## What it changes in the slices

| Slice | What changes |
| --- | --- |
| #396 Design tokens | The text roles and a style's sizes are applied in rem units. The kit gains its constructors for the stock button, input and select, and the test that draws them. The ratchet counts as decision 6 says, and does not count a rem helper on a step of the scale. Geist and Geist Mono are embedded as static files, two weights each. The window's rem is set through the library's theme, at 16 px for now |
| #397 Kit families | Button ranks are built on the kit's constructor. The rem scope for the menus the library draws; tooltips at a role's size, which this spike did not measure |
| #405 Palco | Decision 9. Palco's data names the library's Medium class for its controls |
| #408 Interface size | The setting is the window's rem. Before it is offered: the count of other literal px sizes at zero, the editor in a rem scope of 16 px, the 11 px floor in the kit's text roles. The walk runs at 90 and 125% |

The spec's *Growing* list gains one value for a new style: the size class its controls start from. A new style still changes no screen and never touches the rem.

## Checks on a real Windows machine

Nothing in this spike ships, so nothing is added to the regression session now. Two things the runner cannot show go on the slices that ship them:

- **A display scale above 100%.** Both machines draw at a scale of 1, so the whole-pixel steps in the tables above are for a display at 100%; how they fall at 125 and 150% was not seen. #408 checks its walk at 90 and 125% on such a display too.
- **The families on a machine that has them installed.** A user who has Barlow or Geist installed has two copies of a family, the system's and the app's. Which one DirectWrite picks was not seen on the runner, which has neither. #396 (Geist) and #405 (Barlow) check that the embedded one draws.
