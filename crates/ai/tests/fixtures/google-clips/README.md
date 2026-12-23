# Google clip fixtures

Raw HTTP responses (status line, headers, body) that the clip tests replay
instead of calling the Gemini API: Gemini Omni Flash's
`POST /v1beta/interactions` and `GET /v1beta/interactions/{id}`, and the clip
download from the Files API. Noise headers were dropped; ids are
placeholders.

Recorded on 2026-10-02 from the live API with an invalid key, and the same
on 2026-11-25:

- `omni-submit-rejected.http`: the API wraps this error in a one-element
  array, with a numeric code and a status.

Written from the documented response shapes (aistudio.google.com/docs: Gemini
Omni Flash, the Interactions API reference, background execution, API
errors; read on 2026-11-25 for `gemini-omni-1.2-flash`), because recording
them needs a funded key. Google documents background runs for its text
models and agents, not for Omni; the shapes assume Omni answers the same
way, as 1.1 did. Re-record when Google clips misbehave with a real
key:

- `omni-submit.http`, `omni-in-progress.http`, `omni-completed.http` (the
  clip inline in a `model_output` step, and the usage of a 7-second 720p
  clip: 5,792 video tokens a second), `omni-completed-uri.http` (the clip
  as a Files API address), `omni-completed-text.http` (a refusal as text, no
  clip), `omni-failed.http`, `omni-failed-blocked.http` (a documented
  "generation blocked" code), `omni-cancelled.http`,
  `omni-requires-continuation.http` (stopped part-way, with no clip).
- Refusals, as the API errors page gives them (`error.code` in snake case
  and `error.message`; the messages are examples):
  `omni-submit-rate-limited.http` (429), `omni-submit-overloaded.http` (503),
  `omni-submit-model-not-found.http` (404), `omni-submit-invalid.http` (400)
  and `omni-submit-no-credits.http` (402, a prepaid balance at zero).
- `not-found.http` (an interaction Google no longer keeps),
  `download-expired.http`.

Clip edits (#370), written from the documented shapes (aistudio.google.com/docs:
Gemini Omni Flash, "Edit your own videos" and its limitations; the Files API
guide and reference, resumable upload; API errors; read on 2026-12-02):

- `files-upload-start.http` (the resumable upload's first answer: the
  address to send the bytes to, in `x-goog-upload-url`),
  `files-upload-processing.http` (the upload's last answer: the file, still
  being processed), `files-get-active.http` and `files-get-failed.http`
  (`files.get` once processed, or not).
- `omni-edit-region.http`: the Gemini API's refusal of a request from where
  it is not offered (400 `FAILED_PRECONDITION`, "User location is not
  supported"); `omni-edit-failed-region.http`: an edit that ended failed for
  the region limit on uploaded videos (the message is an example).
- Synthetic: `files-upload-start-elsewhere.http` (an upload address off
  Google's host, which the adapter refuses to send the clip to), and
  `omni-edit-quota-region.http` (a per-minute limit whose words mention a
  region, as Google's quota messages do, which stays a limit).

Extensions (#494; "Extend a video" of the same guide, read on 2026-12-23)
use the same shapes: the upload of an edit, a new clip's submission, and the
usage in `omni-completed.http`, from which the billed seconds are read.
Google does not document whether that usage counts the new seconds or the
whole returned video.

The edit submission itself is answered as a new clip's (`omni-submit.http`).
Re-record these with a real key and an account outside the EEA, Switzerland
and the UK.

Kept from an earlier shape of the API: `omni-queued.http`. The reference no
longer lists `queued` among the statuses; the adapter still reads it.

Synthetic, for edge cases: `submit-bad-gateway.http` (a gateway's page in
front of the API, not Google speaking), `submit-no-handle.http` (a submission
answered without the interaction it started), `submit-internal.http` (500 in
Google's words), and `download-clip.http` and the inline clip in
`omni-completed.http` (not a real video: just the `ftyp` box marker an MP4
starts with).
