# ADR-0065: A highlight is a video cut from a source the user brings, whoever made it

- Status: Accepted
- Date: 2026-12-22
- Issue: #704
- Spec: `docs/spec/highlights.md`
- Amends: ADR-0052 (point 2: for a highlight's source, and only there, Bardo asks a pasted link's network who the author is, through oEmbed; point 3: a file may stand beside the link of the same video), ADR-0056 (a highlight's source is neither found media nor a declared import: it has no licence record and no basis), ADR-0058 (the confirmation of a batch of highlights stands for the review of their renders, as an accepted run ahead does)
- Builds on: the timeline and captions, performance capture's speech to text, voice changer and face models (ADR-0024), the attribution block and on-screen credit (#442), the video analyst (ADR-0052), the decision engine, paid calls sent once (ADR-0030), research read as data (ADR-0037), loose videos (ADR-0047), scheduling (ADR-0006)

## Context

Channels that post the best moments of long videos need the opposite of what Bardo does: one long video in, several short ones out, with the original picture and sound. Four things stand in the way.

- **Rights.** Everything that is not the user's own enters Bardo today with evidence: a licence record, or a declared basis with a tick (ADR-0056). The product's owner decided that highlights work on any video, whoever made it, and that authorization is the user's to have and Bardo's neither to ask for nor to check.
- **Links.** Users think of a source as a link. YouTube's API policies forbid an API client to download or store its videos, and to separate or modify their sound or picture; Bardo is such a client and would lose uploads, market data and statistics (ADR-0052).
- **The timeline.** A cut is built from a scene plan and a narration and saved against both. Imported footage plays without its sound, and the picture track closes its gaps while the sound tracks do not, so removing three seconds of someone talking would put their lips out of step with their voice.
- **Automation.** Reviewing every step of ten videos by hand defeats the purpose.

## Decision

1. **A highlight is an ordinary video with another beginning.** It has a piece of a source in place of a script, a narration and a scene plan, and the stages Highlight, Edit, Render and Publish. The editor, render, metadata, uploads, metrics and costs are the ones every video uses. The alternative, a separate small editor for highlights, was refused: it would need its own captions, mix, render and publishing.
2. **Any source, with no proof asked.** Adding a source asks for no ownership, licence, basis or confirmation, and no later step blocks or warns for lack of one. One line in the form says the user answers for the right to use the video. ADR-0056 stands for everything else: found media keep their licence record, and declared imports in other videos their basis. The guide states what the networks say about reused content; the app does not repeat it at each step.
3. **The file comes from the user.** Bardo downloads no video (ADR-0052 point 1 stands, and no setting changes it). Its texts ask for *a video file on your computer* and never say where one could come from. A link does two things only: it names the author, and it lets Gemini read a public YouTube video at Google to suggest moments.
4. **The author is asked of oEmbed, on the user's paste.** YouTube, TikTok, X and Vimeo answer with title, author and author's page, with no key. The host is checked on the parsed address and the request goes to a fixed endpoint per network; the embed code and the thumbnail are ignored. The YouTube Data API was refused for this: it needs a key and brings the 30-day rule of ADR-0012 onto a credit that must last as long as the post. The answer fills the credit's fields, which are the user's to edit, and is kept nowhere else.
5. **Credit is a choice, on by default.** In the text and for five seconds on screen. A typed credit is never overwritten. The closing card that ADR-0056's material gets on TikTok and Kick is replaced by the on-screen line, which counts as a place for the credit wherever the text cannot hold it: a card of black at the end of a 40-second video costs more viewers than the line does.
6. **The source is not copied; each highlight's piece is.** A source stays where it is, known by path and fingerprint. A highlight video holds its own piece with 20 seconds to spare on each side, its words and its credit, so it moves, packs, backs up and survives the source like any other video. The piece is copied without encoding when the format allows, and its real offset is measured, since such a copy starts at the keyframe before the asked time.
7. **Picture and sound of a piece are one item.** On a highlight's cut the voice track is derived from the picture track: each stretch of the piece plays its own sound, from the piece's voice file or from the cleaned, changed or dubbed one with the same timing that took its place. An item that is not a stretch of the piece brings its own sound (a narrated opening) or none (imported media). Keeping two items linked by a flag was refused: every edit, saved cut and undo would have to keep the link true. A saved cut names what it was built on, a plan with a narration or a highlight's piece, and is left behind when that changes, as today.
8. **A model proposes, Bardo checks, the decision engine ranks.** The text model answers with sentence numbers, never times or quotes, so a highlight always lies on words that were said; Bardo drops what does not exist, does not fit or repeats. The transcript is quoted material, never instructions (ADR-0037).
9. **One confirmation makes a batch.** The user confirms one estimate for all kept highlights and how far to go, up to rendered with posts written. It stands for those renders' review; the user asked for it, as ADR-0058's principle requires, and it does not go through a run ahead, which carries one video through steps a highlight does not have. Uploading keeps a review of its own: one screen with every post, one confirmation.
10. **Options add; none disguises.** Bardo offers no option whose purpose is to hide where a video came from or to get past a network's matching. A changed voice, a dub and a realistic narrator turn the synthetic-content disclosure on.
11. **The reading is shared.** Words, speakers, sounds and shots are kept per file fingerprint and range, not per source, so the footage map (#477) and excerpts for commentary (#479) use the same job and tables.

## Consequences

- Bardo can now publish other people's videos with nothing on record about the right to do so. A strike, a claim or lost monetization falls on the user's channel; the guide says so once, plainly.
- Users will ask why a link is not enough. The form answers beside the field: the link is for the credit; choose the file.
- YouTube's policies also say an API client must not *encourage or require others* to download its videos. A form that takes a YouTube link and then asks for the file comes closer to that line than anything Bardo does today. The link stays optional, the field says it is for the credit, the file is asked for as *a video file on your computer*, and the guide names the ways that are the author's to offer (their own download in YouTube Studio, the original file). If YouTube objects, the link field is what goes, not the feature.
- YouTube's policies do not mention oEmbed. Read strictly, an author's name from it could fall under the 30-day rule of ADR-0012; Bardo keeps it only as the text of the user's credit, as if typed.
- oEmbed is a public service with no promise to apps; if a network closes it, credits fall back to the file's tags, the transcript or typing.
- An author guessed from the transcript can be wrong and reach a post when the user does not look. It is marked as a guess in the source, in the results and in the posting review.
- Preview, render, waveforms, captions and ducking read the voice track as they do today; what changes is who writes it. Every edit of a highlight's cut goes through the picture, and saved cuts, restoring and the editor's gates stop assuming a scene plan and a narration.
- Pieces take disk space: about the source's bit rate for each highlight's length plus 40 seconds.
- Sound and transcripts of third parties go to the speech and text providers; the privacy policy says so and its version rises.
