# Lyria fixtures

Raw HTTP responses (status line, headers, body) that the music tests replay
instead of calling the Gemini API: `lyria-4` through
`POST /v1beta/interactions`. Noise headers were dropped; ids are
placeholders, and the track is a few bytes that start as an MP3 file does.

Written from the documented shapes (aistudio.google.com/docs: Music
generation, Lyria 4, the Interactions API, API errors; read on
2026-12-22), because recording them needs a funded key. Re-record when Lyria
misbehaves with a real key:

- `track.http`: a `model_output` step with the structure as text and the
  track as base64 MP3; `track-with-lyrics.http`: the text is lyrics, so the
  track sings.
- `text-only.http`: Lyria declining in words, no track; `not-mp3.http` and
  `empty-audio.http`: a track that cannot be used.
- `failed-blocked.http` (a documented "generation blocked" code),
  `failed.http`, `incomplete.http`: an interaction that ended without a
  track.
- Refusals, as the API errors page gives them: `declined-prompt.http` (a
  prompt the policy blocks, told in words), `blocked-prompt.http` (one
  blocked with a documented code and no such words), `rejected.http`, `permission.http`,
  `model-not-found.http`, `no-credits.http`, `rate-limited.http`,
  `overloaded.http`, `internal.http` and `bad-gateway.http`, as for
  transcription.
