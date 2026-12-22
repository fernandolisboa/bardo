# BytePlus clip fixtures

Raw HTTP responses (status line, headers, body) that the scene clip tests
replay instead of calling BytePlus ModelArk (#679):
`POST /contents/generations/tasks`, `GET /contents/generations/tasks/{id}`,
`GET /contents/generations/tasks` (the task list) and the clip's download.

All are written from the documented shapes (docs.byteplus.com, read on
2026-12-18: create, retrieve and list video generation tasks, Seedance 2.5
draft mode, ModelArk error codes), because recording them needs a funded
ModelArk account. Re-record them when clips misbehave with a real key
(the real-key check on the regression pass). The create page and the 2.6 and
2.5 series tutorial, read on 2026-12-22 (#730), give Seedance 2.6 and 2.6
Flash the same request and answers, so they reuse these files:

- `submit-submitted.http`, `submit-final.http` (a draft's final),
  `status-queued.http`, `status-succeeded.http` (a 720p clip with its
  tokens and seed), `status-failed-refused.http`
  (`InputImageSensitiveContentDetected.PrivacyInformation`),
  `status-expired.http`, `status-unknown.http` (404, `NotFound`).
- `status-running.http`, `status-cancelled.http`, `cancel-accepted.http`
  (200 with `{}`), `cancel-started.http` (a task that is running): the
  page on cancelling or deleting a task, read on 2026-12-22 (#291). It
  says a running task cannot be cancelled and not with which error, so
  that one's status and code are a guess; the adapter does not read them.
- `submit-declined.http` (400, a picture refused as a real person),
  `submit-rejected.http` (401).
- `list-one.http` (the submission's task among others, found by its
  model and seed), `list-none.http`.

A server error or an unreadable answer to a submission is built inline in
the tests: the clip may have started, so it is looked for, never resent.

Synthetic, for edge cases: `status-succeeded-no-video.http`, and
`download-clip.http` (not a real video: just the `ftyp` box marker an MP4
starts with).
