# Gemini speech fixtures

Raw HTTP responses (status line, headers, body) that the narration tests
replay instead of calling the Gemini API: `gemini-3.8-flash-tts` through
`POST /v1beta/interactions`. Noise headers were dropped; ids are
placeholders, and the audio is a WAV file of four samples.

Written from the documented shapes (aistudio.google.com/docs: Speech
generation, the Interactions API reference for `usage`, API errors; read on
2026-12-14), because recording them needs a funded key. Re-record when the
model misbehaves with a real key:

- `speech.http`: a `model_output` step whose audio block is a whole WAV
  file (unary answers default to `audio/wav`), with the usage in text and
  audio tokens; `no-usage.http`: the same without usage.
- `text-only.http`: the model answering in words, no audio; `not-wav.http`
  and `empty-audio.http`: audio that cannot be used.
- `failed-blocked.http` (a documented "generation blocked" code),
  `failed.http`, `incomplete.http`: an interaction that ended without
  audio.
- Refusals, as the API errors page gives them: `declined-prompt.http`,
  `rejected.http`, `permission.http`, `model-not-found.http`,
  `no-credits.http`, `rate-limited.http`, `overloaded.http`,
  `internal.http`, `bad-gateway.http` and `region.http`, as for Lyria.
