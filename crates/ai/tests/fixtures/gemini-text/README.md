# Gemini text fixtures

Raw HTTP responses (status line, headers, body) that the Gemini text
generation tests (`tests/gemini_text.rs`, #566) replay instead of calling
the Gemini API
(`POST /v1beta/models/{model}:streamGenerateContent?alt=sse`).

Written on 2026-12-13 from the documented response, finish-reason and
error shapes (Google AI Studio docs: *Generate content*, *Thinking*,
*Structured output*, *API errors*, *Troubleshooting*), because recording
them needs a real key and spends credits. Re-record them when generation
misbehaves with a real key; the QA pass's capture run records them for
real (ADR-0059).

An answer is a stream of server-sent events with no event names, each a
`GenerateContentResponse`: pieces of the candidate's text, the last with
its `finishReason`, and `usageMetadata` counting what was used so far.
The count includes every token sent (`promptTokenCount`, with the part
read from the implicit cache in `cachedContentTokenCount`) and every token
written (`candidatesTokenCount`, plus the thinking in
`thoughtsTokenCount`, billed as output).

- `stream-prose.http`: a prose answer in three pieces; 1,024 of its 1,840
  input tokens came from the cache, 410 of its 612 output tokens are
  thinking.
- `stream-themes.http`: a JSON answer by schema, in two pieces.
- `stream-pictures.http`: a JSON answer about pictures sent with the task.
- `stream-quick.http`: an answer by the quick model
  (`gemini-3.5-flash-lite`).
- `generate-whole.http`: the same answer as one response object, as a
  server that does not stream hands it over.
- `stream-dropped-midway.http`: a stream that ends inside an event, after
  part of the text arrived: a lost answer.
- `stream-error-midway.http`: an error (`INTERNAL`) after part of the text
  arrived: a lost answer.
- `stream-overloaded-at-start.http`: an error (`UNAVAILABLE`) in place of
  the answer, so nothing was written.
- `stream-blocked-prompt.http`: a prompt Gemini blocked
  (`promptFeedback.blockReason`, no candidate).
- `stream-safety.http`: an answer the safety filters stopped
  (`finishReason: SAFETY`).
- `stream-max-tokens.http`: an answer cut at the token limit
  (`MAX_TOKENS`).
- `stream-malformed.http`: an answer that ended as `MALFORMED_RESPONSE`,
  with a `finishMessage`.
- `stream-empty.http`: a `STOP` with no text.

Error statuses answer with Google's JSON body, `{"error": {"code",
"message", "status", "details"}}`:

- `text-rejected.http`: 400 `INVALID_ARGUMENT`, reason `API_KEY_INVALID`.
- `text-rate-limited.http`: 429 `RESOURCE_EXHAUSTED`, a per-minute quota,
  with `RetryInfo.retryDelay` `7s`.
- `text-daily-quota.http`: 429 `RESOURCE_EXHAUSTED`, a per-day quota:
  waiting a few seconds does not lift it.
- `text-minute-and-day.http`: 429 naming a per-minute and a per-day
  quota at once: the day's is not lifted by waiting.
- `text-long-wait.http`: 429 on a per-minute quota asking for 41.5 s,
  longer than the adapter holds a job: left to the queue.
- `text-prepay-depleted.http`: 402, the prepaid credit used up.
- `text-overloaded.http`: 503 `UNAVAILABLE`.
- `text-internal.http`: 500 `INTERNAL` in Google's own words.
- `text-too-long.http`: 400 `INVALID_ARGUMENT`, a prompt over the input
  limit.
- `text-location.http`: 400 `FAILED_PRECONDITION`, a country the API does
  not serve.
- `text-model-not-found.http`: 404 `NOT_FOUND`.
- `text-permission.http`: 403 `PERMISSION_DENIED`.
- `text-bad-gateway.http`: 502 from a gateway, not Google speaking.
