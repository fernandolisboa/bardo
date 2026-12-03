# ADR-0053: A style places and shapes the interface; a theme only colors it

- Status: Accepted
- Date: 2026-12-02
- Issue: #393
- Spec: `docs/spec/interface-styles.md`
- Builds on: interface themes (#59), screen parts (#60), layouts (#61), ADR-0047 (projects and their colors)

## Context

The interface has two choices today. An **interface theme** carries colors and also corners, border width and the font; a **layout** (Workspace, Studio) only places the parts every screen builds. An audit of the showcase walk's screenshots found that what makes the app look unfinished is in neither: there is no type scale, no spacing scale, no levels of surface and no rule for the accent, because the tokens stop at color, radius, border and font, and screens size their text and gaps by hand (the spec, *Goal*).

Three directions were designed on one foundation: a dense studio tool (Bancada), a picture-first one in the project's color (Palco) and a calm, typographic one (Caderno). They differ in arrangement and in type, corners and surfaces, which a layout cannot carry and a theme should not. Rather than pick one, the user chooses between them. What had to be settled is how such a choice sits beside themes without multiplying into combinations nobody can test.

## Decision

1. **An interface style takes the layout's place.** A style is an arrangement, as a layout was, plus the shape of what it arranges: type families and the size of each text role, corners, heights, and how surface levels are told apart (tone, lines or shadow). Three are added: Bancada, Palco, Caderno. `UiStyle` replaces `LayoutId`. A style never decides what is shown, what a click does, or a color. The two earlier layouts, Workspace and Studio, retire: a profile on either moves to Bancada, which starts as Workspace's arrangement and keeps Studio's scenes table as a view.
2. **Screens still only build parts, and more of them as data.** A style arranges the parts and has a default among the ready forms of a part (a video's scenes as a table, a gallery or a reading list). A screen never asks which style is on. Every part and action is reachable in every style under the same label and rank: a style may fold a part away, never drop it or reword it. For a style to shape what it places, parts a screen hands over drawn today (header actions, the toolbar, the inspector's body, the Overview's content) become data: actions with a rank, facts, sections.
3. **A theme is colors.** A base theme no longer carries corners, border width or a font. Terminal themes stay whole themes and keep square corners, framed panels and their monospace family in every style; high contrast themes keep their outlines and their own selection and status tones, turn a style's shadow into an outline and do not draw a style's tinted ground or wash. The style keeps the arrangement and the sizes under all of them. A theme's family says which of these it is, not its radius.
4. **The foundation is shared and named.** Every style fills the same roles: five text roles in two weights, one spacing scale of seven steps, four surface levels that differ in every base theme, three families of small parts (button, chip, fact). The kit reads roles; a ratchet in CI counts sizes written by hand outside the kit and the arrangements and may only go down, to zero before a second style can be chosen. The editor is exempt.
5. **Accent and density are their own choices; corners and font are not yet.** The accent (the primary action and what is chosen, nothing else) is *automatic*, one of the eight project colors or the open project's color, and applies to base themes; terminal and high contrast themes keep their own. Focus keeps the theme's color whatever the accent. Density (compact, comfortable, spacious) changes heights, paddings and gaps, never type. Corners and families belong to the style, or to a terminal theme, in this first set of choices.
6. **One pure function resolves them.** *Style × theme × accent × density* becomes the values the interface paints with, as plain data in `app`, the project colors included. The rules of points 3 and 5 and the contrast of every combination are tested there, without a window. A stored choice the showing theme cannot take (an accent under a terminal theme) is kept and not shown.
7. **Chosen in two places.** Settings › Appearance holds every choice; an Appearance button in the title bar holds the main ones. Each applies at once and is a profile setting the settings file carries. A stored value a version does not know reads as the default; an import keeps the current value instead.
8. **The editor stays apart**, the same in every style, with its own palette, as it was in every layout.
9. **Styles and choices are meant to grow.** Nothing counts them. A new style is a value of `UiStyle`, its values as data, one arrangement, its card and its run of the walk; it changes no screen, adds no role, level or family, and anything it needs that no screen builds arrives as a part every style can use. A new choice is a profile setting with a default that changes nothing, one more input of the pure function, a rule for terminal and high contrast themes, and its test, with the combinations it adds to the walk counted before it is built.

## Consequences

- Every screen change has to work in three arrangements, and the showcase walk runs once per style. The two old layouts retire first, as the arrangements this work replaces; later styles each add one run of the walk.
- Most of the work is not the styles but moving some two thousand hand-written sizes onto the scales, screen by screen, under the ratchet.
- The pinned component library sizes its own buttons, inputs and selects; how they take a style's sizes is settled by a spike before the tokens are written, and decides how an interface size can be offered.
- Themes get simpler (ten color schemes), and a new style is data and one arrangement, with no change to any screen.
- Each new independent choice multiplies what is tested, so each arrives with its test and says which combinations are walked: contrast per base theme and accent, the walk per style and per density. This is the price of going on adding styles and choices, and the reason both enter only through data and the pure function.
- Five font families (Geist, Geist Mono, Barlow, Barlow Condensed, Instrument Sans) are embedded beside JetBrains Mono, two weights each, which grows the installer by their size, and base themes no longer draw in the Windows interface font.
- Under a terminal theme the three styles look closer to one another than under a base theme: same corners, outlines and family, different arrangement and sizes.
