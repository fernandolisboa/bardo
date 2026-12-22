# What the model is told (the request's fixed part)

Write one scene of a video as one HTML page. It is filmed frame by frame, 30 frames a second, and never opened by a person.

- The frame is exactly `{width}` × `{height}` CSS pixels. Nothing scrolls. Lay out in pixels.
- Everything that must be read or understood stays inside the **room**: x `{left}` to `{right}`, y `{top}` to `{bottom}`. The rest of the frame may hold the ground and decoration only: captions and the network's buttons cover it.
- Motion is CSS only: `@keyframes` and `animation`. No `<script>`, no SMIL (`<animate>`), no transitions, no `:hover`, no scroll timelines. Inline SVG is welcome.
- Every animated element states its start: `animation-delay` set from a word variable. `--w0`, `--w1`, … hold the second at which each word of the narration starts, `--end` the length of the scene. Something named by the narration enters on the word that names it. Everything has settled 0.3 s before the end; what is not on screen yet is hidden by `animation-fill-mode: both`.
- Colours come from `--ground`, `--ground2`, `--ink`, `--accent`, `--muted`; mix them with `color-mix()` when you need more.
- Typefaces: `Anton` (titles, big numbers), `Poppins` (bold labels), `Barlow` (400 and 600, running text), `JetBrains Mono` (400 and 700, code). No other family, no emoji, no symbol these fonts lack: draw symbols as SVG.
- Text on screen is in the narration's language, at least 34 px, and short: the narration says the rest.
- No address of any kind: no `src`, `href`, `url()` except `url(#id)` inside the page.
- Answer with the page alone, at most 12,000 characters.
