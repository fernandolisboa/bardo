# Firecrawl index fixtures

Raw HTTP responses (status line, headers, body) that the Firecrawl index
tests replay instead of calling Firecrawl.

Recorded on 2026-12-17 from Firecrawl's free indexes with keyless calls,
for spike #553: the bodies are the files of
`docs/spikes/firecrawl/recorded/` as they are there (long text cut after
160 characters with ` …`, sign-up links replaced by `<redacted>`), under a
status line and a content type. The requests are listed in that folder's
README.

- `papers-chicxulub.http`, `papers-chicxulub-mechanism.http`,
  `papers-plano-real.http`, `papers-metroid.http`: Research Index answers.
- `gov-ftc-influencers.http`, `gov-coppa-youtube.http`,
  `gov-plano-real.http`: Government Index answers.
- `gov-keyless-cap.http`: the keyless daily cap, refused with 429.

Written from the documented shapes, because recording them needs an
account (re-record when a lookup misbehaves with a real key):

- `papers-key-rejected.http` (401), `papers-payment-required.http` (402),
  `papers-timeout.http` (504 with an empty body, as the Research Index
  documents when it gives up after 5 seconds), `gov-outage.http` (a
  gateway's 502 page).
- `papers-not-succeeded.http`: a 200 whose body says it failed.
- `papers-odd-ids.http`: a paper known only by its DOI scored exactly at
  the floor, one with no id Bardo can address, one with no score, one
  whose first PMC id is empty, one whose score is text.
- `papers-forbidden.http`: a 403, with the body Firecrawl sent the spike
  for a keyless Alexandria search (`docs/spikes/firecrawl/recorded/alexandria-search-no-key.json`).
- `gov-twin-pdfs.http`: two pages of one PDF and another agency's PDF of
  the same title.
- `gov-mixed.http`: results under `gov` (asked with `sources`) and `web`,
  a plain `http` page and a PDF.
