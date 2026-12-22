# Gemini Transcribe fixtures

Raw HTTP responses (status line, headers, body) that the transcription tests
replay instead of calling the Gemini API: `gemini-transcribe-1` through
`POST /v1beta/interactions`, and the Files API upload, status and delete for
a recording too large to go inline. Noise headers were dropped; ids are
placeholders.

Written from the documented shapes (aistudio.google.com/docs: Audio
transcription, Gemini Transcribe 1, File input methods, the Files API guide,
API errors; read on 2026-12-13), because recording them needs a funded key.
Re-record when transcription misbehaves with a real key:

- `words.http`: a verbatim transcript in a `model_output` step, the words in
  the text block's annotations as `word_info` entries with `start_offset` and
  `end_offset` in seconds (`"0.100s"`) and byte offsets into the text.
- `speakers.http`: an answer to `diarization_mode: "speaker"` (#706; read
  on 2026-12-22): two speakers.
- `silence.http` (no speech, no words), `no-word-times.http` (text without
  annotations), `bad-time.http` (a time that is not seconds),
  `no-transcript.http` (a step with nothing in it).
- `failed.http` and `incomplete.http`: an interaction that ended without a
  transcript.
- Refusals, as the API errors page gives them: `rejected.http` (an invalid
  key, wrapped in a one-element array as the Interactions API does),
  `unreadable-audio.http` (400), `permission.http` (403),
  `model-not-found.http` (404), `no-credits.http` (402, a prepaid balance at
  zero), `rate-limited.http` (429), `overloaded.http` (503),
  `internal.http` (500 in Google's words) and `bad-gateway.http` (a gateway's
  page, the answer lost).
- The upload: `upload-start.http` (the session's address),
  `upload-start-elsewhere.http` (an address off Google's host, never used),
  `upload-processing.http`, `file-active.http`, `file-failed.http` and
  `file-deleted.http`.
