# Gemini fixtures

Raw HTTP responses (status line, headers, body) that the image tests replay
instead of calling `POST /v1beta/models/{model}:generateContent`. Noise
headers (cookies, dates, trace ids) were dropped.

Recorded on 2026-10-02 from the live API with an invalid key:

- `generate-rejected.http`.

Written from the documented response shape, because recording them needs a
real key (re-record when image generation misbehaves with a real key):

- `generate-image.http`: a thought (text and a draft image, both marked
  `thought`) and the final image, with usage including thinking tokens.
  The images are tiny 16×9 PNGs (`scene-16x9.png` is the final one), not
  drawings.
- `generate-blocked-prompt.http` (`promptFeedback.blockReason`),
  `generate-image-safety.http` (`finishReason: IMAGE_SAFETY`, no image),
  `generate-rate-limited.http`, `generate-overloaded.http`.
- `generate-image-nano-banana-3.http` and `generate-image-pro.http` (#568):
  the same answer from Nano Banana 3 (more thinking at its default level)
  and from Nano Banana Pro (1,120 image tokens for a 2K picture), written
  on 2026-12-13 from the documented shape and Google's per-image token
  counts.

Synthetic, for edge cases: `generate-text-only.http` (text, no image),
`generate-image-no-breakdown.http` (usage without the per-modality
breakdown),
`generate-not-an-image.http` (inline data that is not an image).

Not an answer: `look-2x3.png` is a 400×600 gradient the app's fake image
generator returns for a persona's look (#188).

Lost and failed answers (ADR-0030): `generate-internal.http` (the API's
own 500, `INTERNAL`, written from the documented error shape) and
`generate-bad-gateway.http` (synthetic, a front end's 502 page in place of
the API's answer).

## Video analysis (`gemini_video.rs`)

Replayed by the video analyst's tests in place of the Files API
(`POST /upload/v1beta/files`, `GET` and `DELETE /v1beta/files/{id}`) and
`models.generateContent`. All written from the documented response shapes
on 2026-12-03, because recording them needs a real key (re-record when the
real-key session finds a difference):

- The resumable upload: `files-start.http` (the upload's address and a
  chunk granularity of 4 bytes, so a test stages a ten-byte file in three
  chunks), `files-chunk.http`, `files-finalized.http` (the file, still
  `PROCESSING`) and `files-query-active.http` (the answer to the `query`
  command: four bytes held).
- The file's state: `files-processing.http`, `files-active.http`,
  `files-failed.http`.
- Removal: `files-deleted.http`, `files-not-found.http`,
  `files-forbidden.http`.
- The analysis: `analyse-video.http` (the answer as JSON text, usage with
  thinking tokens), `analyse-max-tokens.http` (cut at its limit),
  `analyse-blocked.http` (`promptFeedback.blockReason`).
- A YouTube link (#386), written from the documented shapes on 2026-12-03:
  `analyse-youtube.http` (the answer to an analysis of a ten-minute
  excerpt read from its address) and `analyse-youtube-private.http` (the
  API's own `INVALID_ARGUMENT` for a video Gemini cannot read; the message
  is a guess at the wording, which the real-key session checks).
- Moments seen (#716), written from the documented shapes on 2026-12-24:
  `analyse-moments.http` (the answer about half an hour of a staged copy)
  and `analyse-moments-youtube.http` (about the first hour of a video at
  its address, with one moment under the length asked). The app's tests
  replay them through this adapter.

The error answers (`generate-rate-limited`, `generate-internal`,
`generate-bad-gateway`, `generate-rejected`) are the image tests' own.
