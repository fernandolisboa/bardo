# ElevenLabs fixtures

Raw HTTP responses (status line, headers, body) that the voice list,
stock preview, narration and alignment tests replay instead of calling
`GET /v2/voices`, a voice's `preview_url`,
`POST /v1/text-to-speech/{voice_id}/with-timestamps` and
`POST /v1/forced-alignment`. Noise headers (cookies, dates, trace ids)
were dropped.

Recorded on 2026-10-02 from the live API with an invalid key:

- `voices-rejected.http`, `tts-rejected.http`, `alignment-rejected.http`.
- `alignment-missing-file.http`: the validation error of a form without
  its file (422, `detail` as a list).

Written from the documented response shape, because recording them needs a
real key (re-record when the voice picker or narration misbehaves with a
real key):

- `voices-page-1.http`: a default voice, a cloned voice and an entry with an
  unusable id; more pages follow.
- `voices-page-2.http`: the last page, repeating one voice from page 1,
  with a plain HTTP preview link (dropped).
- `voices-missing-permission.http`, `voices-rate-limited.http`.
- `tts-hello.http`: "Hello, world. It is 1969." with character timings of
  the text as sent and of the normalized text, and a `character-cost`
  header. The audio is a one-second tone (the media crate's
  `tone-1s-raw.mp3`), not speech.
- `tts-quota-exceeded.http`, `tts-rate-limited.http`,
  `tts-voice-not-found.http`.

- `alignment-hello.http`: "Hi, you. It is 1969." aligned, with character
  and word timings and a `loss` score; Bardo reads only the characters.
- `alignment-rate-limited.http`.

- `preview-gone.http`: the storage host's answer for a preview that no
  longer exists (404, an XML error).

Synthetic, for edge cases: `preview-ok.http` (a text body standing in
for MP3 bytes), `preview-down.http`, `preview-empty.http`,
`alignment-no-timings.http` (an empty character list),
`voices-not-json.http`,
`tts-normalized-only.http` (no timings of the text as sent, no cost
header), `tts-no-audio.http`, `tts-misaligned.http` (timing lists of
different lengths).

Music (`POST /v1/music`), written from the documented shapes because
composing needs a paid plan (re-record when generating music misbehaves
with a real key):

- `music-track.http`: a text body standing in for the MP3 bytes.
- `music-bad-prompt.http`: the `bad_prompt` refusal of a prompt with
  copyrighted material, with its `prompt_suggestion`.
- `music-missing-permission.http`, `music-quota-exceeded.http`,
  `music-rate-limited.http`.

Captures (#189): speech-to-text (`POST /v1/speech-to-text`), the Voice
Changer (`POST /v1/voice-changer/{voice_id}`) and the Voice Isolator
(`POST /v1/audio-isolation`).

Recorded on 2026-10-23 from the live API with an invalid key:

- `stt-rejected.http`, `voice-changer-rejected.http`,
  `isolation-rejected.http`.
- `isolation-missing-file.http`: the validation error of a form without
  its audio (422, `detail` as a list).

Written from the documented response shapes, because recording them needs
a real key and paid calls (re-record when importing a capture misbehaves
with a real key):

- `stt-words.http`: "Hi, you. It is 1969." as words, with the spacing
  entries and a sound event (`audio_event`) between them.
- `tts-probe.json`, `tts-probe-rewritten.json`: written, the showcase's probe
  read aloud, and with another first sentence; the sound comes from the
  recording.
- `stt-crew.json`: written, two people over five minutes, for the journeys of
  the footage map (`elevenlabs-crew`).
- `stt-speakers.http`: an answer to `diarize` and `tag_audio_events`
  (#706; read on 2026-12-22): a `speaker_id` for each word, sound events
  between them, one with no end and one with no time.
- `voice-changer-audio.http`, `isolation-audio.http`: a text body standing
  in for the MP3 bytes.
- `voice-changer-voice-not-found.http`.

Synthetic, for edge cases: `stt-no-words.http`, `stt-rate-limited.http`,
`voice-changer-rate-limited.http`, `voice-changer-empty.http`.

Lost answers (ADR-0030). Synthetic, a gateway's 504 page in place of the
API's answer: `tts-gateway-timeout.http`, `alignment-gateway-timeout.http`,
`music-gateway-timeout.http`, `stt-gateway-timeout.http`,
`voice-changer-gateway-timeout.http`, `isolation-gateway-timeout.http`.
Written from the documented error shape: `tts-system-busy.http` (the API's
own 503, `system_busy`, which started nothing).

Dubbing (#718), the project-based API (`/v1/dubbing/project`), written from
the documented shapes read on 2026-12-24, because recording them needs a
paid dub (re-record when a dub misbehaves with a real key):

- `dub-ordered.http`, `dub-project-*.http`: the project, as it is created
  and as it goes; `dub-project-failed.http` is one that could not be
  prepared and was given back.
- `dub-language-*.http`: the one language of it, up to its signed links;
  `dub-language-again.http` answers a language asked for again.
- `dub-transcript.http`: its words, with a segment that kept its own speech
  (`disabled`) and one with no translation.
- `dub-list-page-*.http`, `dub-list-empty.http`: the list, which echoes the
  reference and never names the languages.
- `dub-sound.http`: a text body standing in for the FLAC bytes;
  `dub-deleted.http`; `dub-missing-permission.http`.
