# Recorded Firecrawl responses

Answers of Firecrawl's free indexes and two refusals, recorded on 2026-12-17 for the spike in [`../../firecrawl.md`](../../firecrawl.md) with keyless calls (no account, no credits). They are kept as fixtures for the adapter's tests.

Each file is the response body as Firecrawl sent it, with long text cut: abstracts, passages and snippets end after 160 characters with ` …`, a paper lists its first three authors, and the sign-up links in the refusals are replaced by `<redacted>`. Field names, order and every other value are unchanged.

| File | Request |
| --- | --- |
| `papers-chicxulub.json` | `GET /v2/search/research/papers?query=how did the Chicxulub impact cause dinosaur extinction&k=5` |
| `papers-chicxulub-mechanism.json` | `GET /v2/search/research/papers?query=Chicxulub impact winter soot sulfate extinction mechanism&k=8` |
| `papers-plano-real.json` | `GET /v2/search/research/papers?query=Plano Real stabilization Brazil hyperinflation 1994&k=8` |
| `papers-metroid.json` | `GET /v2/search/research/papers?query=history of the Metroid video game series&k=8` |
| `gov-ftc-influencers.json` | `GET /v2/search/gov?query=FTC disclosure rules for sponsored social media posts&k=5` |
| `gov-coppa-youtube.json` | `GET /v2/search/gov?query=COPPA rule YouTube channels made for kids&k=8` |
| `gov-plano-real.json` | `GET /v2/search/gov?query=Plano Real 1994 Brazil currency reform&k=8` |
| `gov-keyless-cap.json` | `GET /v2/search/gov?query=history of the Metroid video game series&k=8`, refused with 429 by the keyless daily cap |
| `alexandria-search-no-key.json` | `POST /v2/search` with `sources: ["alexandria"]` and no key, refused with 403 |
