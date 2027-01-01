# OpenAI fixtures

Raw HTTP responses (status line, headers, body) that the OpenAI text
generation tests (`tests/openai.rs`, #565) replay instead of calling the
Responses API (`POST /v1/responses`).

Written on 2026-12-13 from the documented response, streaming-event and
error shapes (developers.openai.com: *Responses*, *Streaming events*,
*Error codes*, *Rate limits*), because recording them needs a real key
and spends credits. Re-record them when generation misbehaves with a real
key; the QA pass's capture run records them for real (ADR-0059).

An answer is a stream of server-sent events (`content-type:
text/event-stream`): `response.created`, `response.in_progress`, the
reasoning item, the message item, text deltas, and one of the three ends
(`response.completed`, `response.incomplete`, `response.failed`), which
carries the response with its status and usage. The usage counts every
token sent (`input_tokens`, with the part read from the prompt cache in
`input_tokens_details.cached_tokens`) and every token written
(`output_tokens`, with the reasoning in
`output_tokens_details.reasoning_tokens`).

- `responses-prose.http`: a prose answer in three deltas; 1,024 of its
  1,840 input tokens came from the cache, 410 of its 612 output tokens
  are reasoning.
- `responses-themes.http`: a structured-output (JSON) answer.
- `responses-pictures.http`: a JSON answer about pictures sent with the
  task.
- `responses-quick.http`: an answer by the quick model (`gpt-6-luna`).
- `responses-themes-not-streamed.http`: the same answer as one response
  object, as a server that does not stream hands it over.
- `responses-dropped-midway.http`: a stream that ends inside an event,
  after part of the text arrived: a lost answer without a count.
- `responses-error-midway.http`: an `error` event after part of the text
  arrived: a lost answer.
- `responses-overloaded-at-start.http`: an `error` event before anything
  else, so nothing was generated.
- `responses-refusal.http`: a refusal content part instead of the text.
- `responses-content-filter.http`: an answer the moderation stopped
  (`incomplete`, `content_filter`).
- `responses-max-output-tokens.http`: an answer cut at the token limit
  (`incomplete`, `max_output_tokens`).
- `responses-failed.http`: a response that failed on OpenAI's side after
  it began (`failed`, `server_error`).
- `responses-invalid-prompt.http`: a prompt OpenAI's usage policy flagged
  (`failed`, `invalid_prompt`).

Error statuses answer with a JSON body, `{"error": {"message", "type",
"param", "code"}}`:

- `responses-rejected.http`: 401, `invalid_api_key`.
- `responses-rate-limited.http`: 429, `rate_limit_exceeded`, with
  `retry-after`.
- `responses-slow-down.http`: 429, `slow_down`, with `retry-after`.
- `responses-credit-exhausted.http`: 429, `credit_balance_exhausted`
  (type `insufficient_quota`): waiting does not lift it.
- `responses-spend-limit.http`: 429, `project_spend_limit_exceeded`.
- `responses-overloaded.http`: 503, `server_is_overloaded`, with
  `retry-after`.
- `responses-server-error.http`: 500 in OpenAI's own words.
- `responses-context-too-long.http`: 400, `context_length_exceeded`.
- `responses-country.http`: 403, a country OpenAI does not serve.
- `responses-model-not-found.http`: 404, `model_not_found`.
- `responses-bad-gateway.http`: 502 from a gateway, not OpenAI speaking.

## Pictures (`tests/openai_images.rs`, #568)

Replayed in place of the Images API (`POST /v1/images/generations` and
`POST /v1/images/edits`). Written on 2026-12-13 from the documented
response and error shapes (developers.openai.com: *Image generation*,
*Images › Create image* and *Create image edit*), for the same reason as
above. The pictures are the tiny 16×9 PNG of `../gemini/scene-16x9.png`,
not drawings; the token counts are made up within the documented fields.

- `images-generated.http`: a picture from Sunburst at the standard
  quality, with usage (`input_tokens` and their text/picture split,
  `output_tokens` with its `output_tokens_details`).
- `images-edited.http`: a picture from Flare at the fine quality, drawn
  with reference pictures (input picture tokens, a few output text
  tokens).
- `images-figure.http` and `images-figure-edited.http`: a figure on a
  see-through ground, and one drawn from another, at a pose's size and the
  standard quality (#828). The picture's tokens are OpenAI's own figure for
  that size; those of the picture sent are a guess, since its pages do not
  say.
- `images-no-picture.http` (synthetic): an answer with usage and no
  picture.
- `images-moderation-blocked.http`: `moderation_blocked` with
  `moderation_details` at the input stage.
- `images-unverified.http`: an organization not verified for the picture
  models (403).
- `images-rate-limited.http` (`rate_limit_exceeded`, with `retry-after`)
  and `images-quota.http` (`insufficient_quota`, never sent again).
- The text tests' `responses-rejected.http`, `responses-bad-gateway.http`
  and `responses-server-error.http` stand for the same answers here.

## Web research (#567)

Written on 2026-12-13 from OpenAI's web search guide and the Responses API
reference (the `web_search_call` item and its `search`, `open_page` and
`find_in_page` actions, sources on request, `url_citation` annotations).
The stream carries `response.web_search_call.*` progress events that the
reader passes over; the end event's response holds every output item.

- `research-whole.http`: a search with three sources (one of them not
  used), an opened page, a look inside it, and notes that cite two pages
  and name a third by its address; 30,720 of 48,210 input tokens from the
  cache.
- `research-max-output-tokens.http`: a research cut at its room
  (`incomplete`, `max_output_tokens`) after two calls.
- `research-no-notes.http`: a research whose last item is a call, so it
  wrote no notes after it.
- `research-failed-uncounted.http`: a research that failed after two
  calls with no count of its tokens (`failed`, `rate_limit_exceeded`).
- `research-calls-only.http`: a research that searched and wrote no text
  at all.
- `research-content-filter.http`: a research the moderation stopped after
  two calls (`incomplete`, `content_filter`).

A `web_search_call` item is added with only its action's type and done
with the whole action; one citation in `research-whole.http` carries the
`utm_source=openai` OpenAI adds to the addresses it cites.

Video analysis with client reads (#588), one file per turn of a run, each
a streamed answer of `gpt-6.3-astra`. Written from the *Video
understanding* guide, not recorded: the output item's field names are
confirmed by the real-key checks of #588.

- `video-metadata.http`: a turn whose one call asks for the video's
  metadata (`action: "metadata"`).
- `video-read.http`: a turn whose one call reads frames and sound of a
  stretch at a rate and size within the copy.
- `video-greedy.http`: a call for the whole 10 minutes of frames at 2 a
  second, past the read budget, refused by Bardo in words.
- `video-read-11.http` to `video-read-16.http`: one-second reads of small
  frames, one a turn, for runs that reach the turn cap (and a closing
  turn that still reads).
- `video-two-calls.http`: a turn with two calls, of which only the first
  is served.
- `video-answer.http`: the answer, as JSON by the analysis schema.
- `video-cut.http`: an answer cut at its room (`incomplete`).
- `video-dropped.http`: a stream that stops before its end.
- `video-audio-too-large.http`: a turn refused with `audio_too_large`
  (HTTP 400).
