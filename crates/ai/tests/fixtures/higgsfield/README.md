# Higgsfield fixtures

Raw HTTP responses (status line, headers, body) that the clip tests replay
instead of calling the Higgsfield API: `POST /files/generate-upload-url`, the
presigned upload `PUT`, `POST /estimate/{model}`, `POST /{model}`,
`GET /requests/{id}/status` and the clip download. Noise headers were
dropped; storage and CDN hosts are placeholders.

Same body as the live API with an invalid key (recorded for the key check on
2026-10-01): `submit-rejected.http`.

Written from the documented response shapes (docs.higgsfield.ai: requests
and lifecycle, file uploads, errors, rate limits, billing), because
recording them needs a funded key. Re-record when clips misbehave with a
real key:

- `upload-url.http`, `upload-stored.http`, `estimate.http`,
  `submit-queued.http`.
- `status-queued.http`, `status-in-progress.http`, `status-completed.http`,
  `status-failed.http`, `status-nsfw.http`, `status-canceled.http`,
  `status-not-found.http`.
- `cancel-accepted.http` (202, no body: a queued request cancelled),
  `cancel-started.http` (400: processing started). Written from the
  "Requests" page read on 2026-12-22 (#291), which gives the statuses and
  not the 400's body.
- `submit-no-credits.http` (403), `submit-concurrency.http` (400 when the
  account's concurrent requests are taken), `submit-invalid.http` (422 with
  a validation list), `submit-model-not-found.http` (404),
  `submit-overloaded.http` (503).

Takes (#192) replay the same answers, plus two written from the documented
shapes: `upload-url-video.http` (an upload URL for `video/mp4`) and
`estimate-take.http` (a 30-second Kling 3.0 Motion Control final).
Re-record both, and a `submit-queued.http` for each take model, with a
funded key.

Synthetic, for edge cases: `status-completed-no-video.http`,
`upload-expired.http`, `download-expired.http`, and `download-clip.http`
(not a real video: just the `ftyp` box marker an MP4 starts with).

A clip that ends on a given frame (#362) sends the staged image in the field
each model page names: `last_image_url` for Kling 3.0 Standard,
`end_image_url` for Seedance 2.0 and MiniMax H3 (checked on 2026-11-28; the
other models in the catalog take none). Its answers are the same as any
submission's, so it reuses `estimate.http` and `submit-queued.http`.

Kling O3 Image Reference (#619) takes its frames in `first_frame_url` and
`last_frame_url` and the scene's references in `image_urls`, staged like the
first frame (dash.higgsfield.ai's model page, read on 2026-12-17). Its
answers are the same as any submission's, so it reuses `estimate.http` and
`submit-queued.http`.
