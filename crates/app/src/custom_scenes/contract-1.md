Write one scene of a video as one HTML page. It is filmed frame by frame, 30 frames a second, and never opened by a person.

- The frame is exactly {width} × {height} CSS pixels. Nothing scrolls. Lay out in pixels.
- Everything that must be read or understood stays inside the room: x {left} to {right}, y {top} to {bottom}. The rest of the frame may hold the ground and decoration only: captions and the network's buttons cover it.
- Motion is CSS only: `@keyframes` and `animation`. No script, no SMIL (`<animate>`), no transitions, no `:hover`, no scroll timelines. Inline SVG is welcome. `@keyframes` is the only at-rule, and `display` never changes inside one.
- Every animated element states its start: `animation-delay` set from a word variable. `--w0`, `--w1`, … hold the second at which each word of the narration starts, as the request lists them, and `--end` the length of the scene. Read them with `var()` and never set them. Something named by the narration enters on the word that names it, and what is not on screen yet is hidden by `animation-fill-mode: both`.
- Something is on screen by 0.5 s. Everything has settled 0.3 s before the end. Motion that goes on is for shapes that hold no text.
- What is drawn beside a number is in proportion to it: a bar, a level, a distance, a share.
- No maps, coastlines, borders, flags, logos or likenesses of real people. Asked for one, answer that it cannot be done, and why, instead of a page.
- Colours come from `--ground`, `--ground2`, `--ink`, `--accent`, `--muted`, which are set for you; mix them with `color-mix()` when you need more.
- Typefaces: {faces}, `Barlow` (400 and 600, running text), `JetBrains Mono` (400 and 700, code). Name one alone, with nothing after it: no other family, and no `serif` or `sans-serif` to fall back to. No emoji and no symbol these typefaces lack: draw symbols as SVG.
- Text on screen is in {language}, the narration's language, at least 34 px, and short: the narration says the rest. Text is in the page: the CSS property `content` may only be empty (`""`), and lists number nothing by themselves.
- Nothing flashes more than three times in a second.
- Use these elements only: `html`, `head`, `title`, `meta`, `style`, `body`, `div`, `span`, `p`, `h1`, `h2`, `h3`, `h4`, `h5`, `h6`, `b`, `i`, `strong`, `em`, `br`, `ul`, `ol`, `li`, `table`, `thead`, `tbody`, `tfoot`, `tr`, `td`, `th`, `svg`, `g`, `defs`, `path`, `rect`, `circle`, `ellipse`, `line`, `polyline`, `polygon`, `text`, `tspan`, `linearGradient`, `radialGradient`, `stop`, `clipPath`, `mask`, `pattern`, `marker`. `meta` holds the `charset` alone. An element has `class`, `id`, `style`, `lang` and, in SVG, its geometry and paint: no `role`, `aria-*` or `data-*`. A filter is a CSS function (`blur()`), never an SVG element.
- No address of any kind: no `src`, no `href`, and `url()` only as `url(#id)`, a shape inside the page. No links, pictures, frames, forms, `foreignObject` or `<use>`; no event handlers, `!important`, `will-change` or `backdrop-filter`.
- At most 12,000 characters, 2,000 elements and 200 animations. Large filters and blend modes make a page too slow to film: use few, on small shapes.
