# ADR-0051: A clip edit is an order of the scene clip job, sent once

- Status: Accepted
- Date: 2026-12-02
- Issue: #370 (a slice of #367)
- Builds on: ADR-0049 (a scene is adjusted through a reviewed proposal and edits, not redraws), ADR-0030 (paid calls are sent once), ADR-0029 (reference shots)

## Context

The scene chat (#368, #369) proposes *Edit this clip* when a change is about how a clip looks. Gemini Omni Flash, Bardo's default clip model, edits a video: the clip goes with an English instruction to the same Interactions API that makes clips, and the result is a new clip with the same motion. Three things had to be settled: where the edit runs, how the clip reaches Google, and how it is priced and kept from being paid twice.

## Decision

1. **The scene clip job runs it, as an edit order.** A clip order may carry an edit (the clip it edits, the instruction and the frame shape). The job submits it through the same once-only machinery as a new clip: the note that it was sent before it is sent, the cost recorded when Google accepts it and taken back when Google fails it, the result waiting for review beside the current clip. No new job kind, and *Use new clip* and *Discard* settle it as any new clip.
2. **A clip generator says whether it edits.** `ClipGenerator` gains `clip_editing` (the models and the longest clip it edits), `stage_video` and `submit_edit`, refusing by default; only Google's adapter edits.
3. **The edit is of one clip.** It is offered only when a Gemini key is saved and the clip, read from its file by ffprobe, is 3 to 15 seconds long (Omni makes and bills at least 3) and 16:9 or 9:16 (within 3%), and never on a scene of the product in use, whose picture was checked (the job checks that again before sending). The order names the clip; if the scene uses another clip before the edit is sent, nothing is sent. The scene's image and motion prompt never change.
4. **The clip goes inline when small, else through the Files API.** Up to 20 MiB it is sent inline with the request. A larger clip is uploaded first (resumable upload, free) and waited for until Google has processed it; the upload address and the file's address must be on Google's API host. Google keeps an upload 48 hours, so an upload older than 24 hours, or of another clip or instruction, is made again before sending.
5. **It is sent once.** Google takes no idempotency key and lists no interactions, and an edit is looked for nowhere: a lost answer ends the order as *may have started*, its cost counted, and only the user's retry sends it again.
6. **It is priced as the clip's seconds.** The request asks for the clip's own duration, and the estimate and the record are the clip's seconds at the model's per-second rate for the scene's resolution, under the cost purpose *clip edit*. The input video is not priced on its own, since Google prices Omni by the seconds it makes; a real-key check confirms that an edit bills no more than that, and that the duration asked for is taken.
7. **Google's region limit is told plainly.** Google does not edit uploaded videos in the EEA, Switzerland or the UK; a refusal of the request (400 or 403 in those words) fails the scene as *not allowed*, and an edit Google ends failed for it fails as a failed request; both say so and carry Google's words, shown under *Details* in the chat, and the chat's other options remain. A limit or an outage keeps its own kind whatever its words mention.

## Consequences

- One place keeps the paid-once rules, review and stale handling for clips, whether made or edited.
- The probe runs whenever the chat is shown or an option applied; a clip that does not read is not offered an edit.
- If Google starts billing input video or changes the edit's duration rules, only the rate table and the adapter change.
