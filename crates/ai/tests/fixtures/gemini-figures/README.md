# Fixtures of figures with a see-through ground

Raw HTTP responses (status line, headers, body) that `gemini_figures.rs`
replays instead of calling `POST /v1beta/interactions` (#823). None was
recorded by the app: recording them needs a real key (re-record when the
capture run finds a difference).

- `drawn.http`: the shape and the token counts of an answer the pose sheet
  spike got on 2026-12-22 (`docs/spikes/pose-sheets/ledgers/`), checked
  against the Interactions API reference on 2026-12-24. The picture is a
  12 × 16 block on nothing (`figure-3x4.png`), not a drawing.
- `refused.http`: the filter's refusal the spike met three times in 95
  (HTTP 400, `prohibited_content`), written from its log and the API's error
  shape.
- `no-picture.http`, `not-a-picture.http`, `drawn-uncounted.http`,
  `refused-counted.http`, `invalid.http`: synthetic, from the same shapes.
