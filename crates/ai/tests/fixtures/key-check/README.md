# Key check fixtures

Raw HTTP responses (status line, headers, body) that the key check tests
replay instead of calling providers. Noise headers (cookies, request ids,
dates) were dropped.

Recorded on 2026-10-01 from the live APIs with an invalid key:

- `*-rejected.http`, one per provider (Kling's on 2026-10-20).

Written from each provider's documented response shape, because recording
them needs a real key (re-record when a check misbehaves with a real key):

- `*-valid.http`, `claude-overloaded.http`,
  `elevenlabs-missing-permission.http`, `gemini-service-disabled.http`,
  `higgsfield-no-credits.http`, `typesafe-rate-limited.http`,
  `youtube-data-quota.http`, `kling-no-such-task.http`,
  `kling-no-units.http`.

Synthetic, for edge cases: `proxy-error-page.http`, `unknown-status.http`.

BytePlus (#194): `byteplus-valid.http` (404 for a task that cannot exist)
and `byteplus-rejected.http` (401) are written from ModelArk's documented
error shape, like the other BytePlus fixtures; the storage half of the
check is tested in `tests/byteplus.rs`.

OpenAI (#570): `openai-valid.http` (the model list), `openai-rejected.http`
(401 `invalid_api_key`) and `openai-restricted.http` (403 for a restricted
project key that may not read models) are written from OpenAI's documented
error shape, like the adapter's fixtures in `fixtures/openai`.

Firecrawl (#672): the test is one free lookup in the Research Index.
`firecrawl-rejected.http` (401) and `firecrawl-no-credits.http` (402) are
the adapter's fixtures of the same answers (`fixtures/firecrawl`);
`firecrawl-valid.http` is a one-record answer in the recorded shape;
`firecrawl-rate-limited.http` (429) and `firecrawl-not-succeeded.http`
(a 200 that says it failed) are written from Firecrawl's documented error
shape. Re-record with a real key when a check misbehaves.
