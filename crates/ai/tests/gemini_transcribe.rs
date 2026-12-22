//! Gemini Transcribe against recorded responses (see
//! `fixtures/gemini-transcribe/README.md`). No test calls Google.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use bardo_ai::GeminiTranscription;
use bardo_ai::gemini_transcribe::{
    INTERACTIONS_URL, MAX_AUDIO_BYTES, MAX_INLINE_AUDIO_BYTES, MODEL,
};
use bardo_ai::google_clips::{API_URL, UPLOAD_URL};
use bardo_ai::http::Method;
use bardo_domain::{
    ApiKey, Provider, ProviderFailureKind, SpeechTranscriber, TranscriptionExtras,
    TranscriptionRequest,
};
use base64::Engine as _;
use common::{Scripted, fixture, recording_sleeper};
use serde_json::json;

const KEY: &str = "AIzaSyBardoTestKey00000000000000000000";
const AUDIO: &[u8] = b"RIFF\x24\x00\x00\x00WAVEfmt test-audio";
const FILE_URI: &str = "https://generativelanguage.googleapis.com/v1beta/files/a7k3bardoaudio";

fn key() -> ApiKey {
    ApiKey::parse(Provider::Gemini, KEY).unwrap()
}

fn transcriber(answers: &[&str]) -> GeminiTranscription<Scripted> {
    transcriber_and_waits(answers).0
}

fn transcriber_and_waits(
    answers: &[&str],
) -> (GeminiTranscription<Scripted>, Arc<Mutex<Vec<Duration>>>) {
    let answers = answers
        .iter()
        .map(|name| fixture("gemini-transcribe", name))
        .collect();
    let (sleeper, waits) = recording_sleeper();
    (
        GeminiTranscription::with_transport(Scripted::new(answers)).with_sleeper(sleeper),
        waits,
    )
}

fn request(audio: &[u8]) -> TranscriptionRequest<'_> {
    TranscriptionRequest {
        audio,
        file_name: "capture-1.wav",
        language: Some("pt"),
        extras: TranscriptionExtras::default(),
    }
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

#[test]
fn it_is_googles_and_bills_the_gemini_key() {
    assert_eq!(transcriber(&[]).provider(), Provider::Gemini);
}

#[test]
fn a_recording_is_heard_word_by_word_with_its_times() {
    let adapter = transcriber(&["words"]);
    let transcript = adapter.transcribe(&key(), &request(AUDIO)).unwrap();

    assert_eq!(transcript.model, MODEL);
    let words: Vec<&str> = transcript.words.iter().map(|w| w.text.as_str()).collect();
    assert_eq!(
        words,
        ["Olá,", "pessoal.", "Hoje", "vamos", "falar", "de", "café."]
    );
    assert_eq!(transcript.words[0].start, ms(100));
    assert_eq!(transcript.words[0].end, ms(420));
    assert_eq!(transcript.words[6].start, ms(2_400));
    assert_eq!(transcript.words[6].end, ms(2_950));

    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].method, Method::Post);
    assert_eq!(sent[0].url, INTERACTIONS_URL);
    assert_eq!(sent[0].header("x-goog-api-key"), Some(KEY));
    assert_eq!(
        sent[0].body,
        json!({
            "model": "gemini-transcribe-1",
            "input": [{
                "type": "audio",
                "data": base64::engine::general_purpose::STANDARD.encode(AUDIO),
                "mime_type": "audio/wav",
            }],
            "generation_config": {
                "transcription_config": {
                    "mode": { "type": "verbatim", "timestamp_granularities": ["word"] },
                    "language_codes": ["pt"],
                },
            },
        })
    );
}

#[test]
fn a_source_is_heard_with_who_says_each_word() {
    let adapter = transcriber(&["speakers"]);
    let offer = adapter.offer();
    assert!(offer.extras.speakers);
    assert!(!offer.extras.sounds);
    assert!(offer.longest < Duration::from_secs(15 * 60));
    let transcript = adapter
        .transcribe(
            &key(),
            &TranscriptionRequest {
                extras: TranscriptionExtras {
                    speakers: true,
                    // Not offered, so not asked and not refused.
                    sounds: true,
                },
                ..request(AUDIO)
            },
        )
        .unwrap();
    assert_eq!(
        adapter.transport().sent()[0].body["generation_config"]["transcription_config"]["mode"],
        json!({
            "type": "verbatim",
            "diarization_mode": "speaker",
            "timestamp_granularities": ["word"],
        })
    );
    let speakers: Vec<Option<&str>> = transcript.speakers.iter().map(Option::as_deref).collect();
    assert_eq!(
        speakers,
        [Some("spk:0"), Some("spk:0"), Some("spk:1"), Some("spk:1")]
    );
    assert_eq!(transcript.words[2].text, "Tudo");
    assert_eq!(transcript.words[3].end, ms(2_950));
    assert!(transcript.sounds.is_empty());
}

#[test]
fn without_a_language_google_detects_it() {
    let adapter = transcriber(&["words"]);
    adapter
        .transcribe(
            &key(),
            &TranscriptionRequest {
                language: None,
                file_name: "take.MP3",
                ..request(AUDIO)
            },
        )
        .unwrap();
    let body = &adapter.transport().sent()[0].body;
    let config = &body["generation_config"]["transcription_config"];
    assert!(config.get("language_codes").is_none(), "{config}");
    assert_eq!(body["input"][0]["mime_type"], "audio/mp3");
}

#[test]
fn a_recording_with_no_speech_has_no_words() {
    let transcript = transcriber(&["silence"])
        .transcribe(&key(), &request(AUDIO))
        .unwrap();
    assert!(transcript.words.is_empty());
}

#[test]
fn a_billed_transcript_that_cannot_be_used_is_a_lost_answer() {
    // Google heard (and billed) the recording: never sent again by itself.
    for name in ["no-word-times", "bad-time", "huge-time", "no-transcript"] {
        let adapter = transcriber(&[name]);
        let failure = adapter.transcribe(&key(), &request(AUDIO)).unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::AnswerLost, "{name}");
        assert_eq!(adapter.transport().sent().len(), 1, "{name}");
    }
}

#[test]
fn work_that_ended_without_a_transcript_says_so() {
    let failure = transcriber(&["failed"])
        .transcribe(&key(), &request(AUDIO))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::ProviderDown);
    assert!(
        failure.detail.contains("The audio could not be processed."),
        "{}",
        failure.detail
    );

    // Blocked: declined, so the queue does not pay for it again.
    let failure = transcriber(&["failed-blocked"])
        .transcribe(&key(), &request(AUDIO))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Declined);

    // Stopped part-way: it may be billed, so it is never sent again.
    let failure = transcriber(&["incomplete"])
        .transcribe(&key(), &request(AUDIO))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
}

#[test]
fn a_format_google_does_not_read_is_refused_before_anything_is_sent() {
    let adapter = transcriber(&[]);
    let failure = adapter
        .transcribe(
            &key(),
            &TranscriptionRequest {
                file_name: "take.mov",
                ..request(AUDIO)
            },
        )
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    assert!(adapter.transport().sent().is_empty());

    let failure = adapter.transcribe(&key(), &request(&[])).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(adapter.transport().sent().is_empty());
}

#[test]
fn each_refusal_reads_as_its_reason() {
    let cases = [
        ("rejected", ProviderFailureKind::Rejected),
        ("permission", ProviderFailureKind::NotAllowed),
        ("model-not-found", ProviderFailureKind::NotAllowed),
        ("no-credits", ProviderFailureKind::LimitReached),
        ("unreadable-audio", ProviderFailureKind::Unexpected),
        ("region", ProviderFailureKind::NotAllowed),
        ("internal", ProviderFailureKind::ProviderDown),
    ];
    for (name, kind) in cases {
        let adapter = transcriber(&[name]);
        let failure = adapter.transcribe(&key(), &request(AUDIO)).unwrap_err();
        assert_eq!(failure.kind, kind, "{name}: {}", failure.detail);
        assert_eq!(adapter.transport().sent().len(), 1, "{name}");
    }
}

#[test]
fn a_busy_service_is_tried_again_and_then_reads_as_a_limit_or_an_outage() {
    let adapter = transcriber(&["rate-limited", "overloaded", "words"]);
    adapter.transcribe(&key(), &request(AUDIO)).unwrap();
    assert_eq!(adapter.transport().sent().len(), 3);

    let failure = transcriber(&["rate-limited"; 4])
        .transcribe(&key(), &request(AUDIO))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);

    let failure = transcriber(&["overloaded"; 4])
        .transcribe(&key(), &request(AUDIO))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::ProviderDown);
}

#[test]
fn a_paid_call_whose_answer_is_lost_is_sent_once() {
    let adapter = GeminiTranscription::with_transport(Scripted::losing_the_answer());
    let failure = adapter.transcribe(&key(), &request(AUDIO)).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(adapter.transport().sent().len(), 1);

    let adapter = transcriber(&["bad-gateway"]);
    let failure = adapter.transcribe(&key(), &request(AUDIO)).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(adapter.transport().sent().len(), 1);

    let adapter = GeminiTranscription::with_transport(Scripted::offline());
    let failure = adapter.transcribe(&key(), &request(AUDIO)).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
}

fn large() -> Vec<u8> {
    let mut audio = b"RIFF\x24\x00\x00\x00WAVE".to_vec();
    audio.resize(MAX_INLINE_AUDIO_BYTES + 1, 0);
    audio
}

#[test]
fn a_large_recording_is_uploaded_heard_by_its_address_and_deleted() {
    let audio = large();
    let (adapter, waits) = transcriber_and_waits(&[
        "upload-start",
        "upload-processing",
        "file-active",
        "words",
        "file-deleted",
    ]);
    let transcript = adapter.transcribe(&key(), &request(&audio)).unwrap();
    assert_eq!(transcript.words.len(), 7);
    // One wait before asking whether Google has it.
    assert_eq!(*waits.lock().unwrap(), [Duration::from_secs(2)]);

    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 5);
    assert_eq!(sent[0].url, UPLOAD_URL);
    assert_eq!(sent[0].header("x-goog-upload-command"), Some("start"));
    assert_eq!(
        sent[0].header("x-goog-upload-header-content-type"),
        Some("audio/wav")
    );
    assert_eq!(
        sent[0].header("x-goog-upload-header-content-length"),
        Some(audio.len().to_string().as_str())
    );
    // The bytes go to the session's address, without the key.
    assert!(sent[1].url.contains("upload_id=AHVrFxBardoTestAudio01"));
    assert_eq!(sent[1].header("x-goog-api-key"), None);
    assert_eq!(sent[1].raw_body.len(), audio.len());
    assert_eq!(sent[2].url, format!("{API_URL}/files/a7k3bardoaudio"));
    assert_eq!(sent[3].url, INTERACTIONS_URL);
    assert_eq!(
        sent[3].body["input"],
        json!([{ "type": "audio", "uri": FILE_URI, "mime_type": "audio/wav" }])
    );
    assert_eq!(sent[4].method, Method::Delete);
    assert_eq!(sent[4].url, format!("{API_URL}/files/a7k3bardoaudio"));
}

#[test]
fn an_upload_is_deleted_even_when_hearing_it_failed() {
    let audio = large();
    let adapter = transcriber(&["upload-start", "file-active", "failed", "file-deleted"]);
    let failure = adapter.transcribe(&key(), &request(&audio)).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::ProviderDown);
    let sent = adapter.transport().sent();
    assert_eq!(sent.last().unwrap().method, Method::Delete);
}

#[test]
fn an_upload_google_could_not_take_is_not_heard() {
    let audio = large();
    let adapter = transcriber(&["upload-start", "file-failed", "file-deleted"]);
    let failure = adapter.transcribe(&key(), &request(&audio)).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(
        failure.detail.contains("could not be processed"),
        "{}",
        failure.detail
    );
    assert!(
        adapter
            .transport()
            .sent()
            .iter()
            .all(|sent| sent.url != INTERACTIONS_URL)
    );
}

#[test]
fn the_recording_goes_only_to_googles_own_host() {
    let audio = large();
    let adapter = transcriber(&["upload-start-elsewhere"]);
    let failure = adapter.transcribe(&key(), &request(&audio)).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert_eq!(adapter.transport().sent().len(), 1);
}

#[test]
fn an_upload_google_never_finishes_is_deleted_and_reads_as_an_outage() {
    let audio = large();
    let mut answers = vec!["upload-start", "upload-processing"];
    answers.extend(["upload-processing"; 45]);
    answers.push("file-deleted");
    let adapter = transcriber(&answers);
    let failure = adapter.transcribe(&key(), &request(&audio)).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::ProviderDown);
    let sent = adapter.transport().sent();
    assert_eq!(sent.last().unwrap().method, Method::Delete);
    assert!(sent.iter().all(|sent| sent.url != INTERACTIONS_URL));
}

#[test]
fn an_upload_whose_status_cannot_be_asked_is_deleted_and_not_heard() {
    let audio = large();
    let adapter = transcriber(&[
        "upload-start",
        "upload-processing",
        "file-status-gone",
        "file-deleted",
    ]);
    let failure = adapter.transcribe(&key(), &request(&audio)).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    let sent = adapter.transport().sent();
    assert_eq!(sent.last().unwrap().method, Method::Delete);
    assert!(sent.iter().all(|sent| sent.url != INTERACTIONS_URL));
}

#[test]
fn a_recording_too_large_to_upload_is_refused_before_anything_is_sent() {
    let mut audio = b"RIFF".to_vec();
    audio.resize(MAX_AUDIO_BYTES + 1, 0);
    let adapter = transcriber(&[]);
    let failure = adapter.transcribe(&key(), &request(&audio)).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    assert!(adapter.transport().sent().is_empty());
}
