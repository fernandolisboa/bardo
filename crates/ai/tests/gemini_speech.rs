//! Narration with Gemini's voices against recorded responses (see
//! `fixtures/gemini-speech/README.md`). No test calls Google.

mod common;

use bardo_ai::gemini_speech::{INTERACTIONS_URL, MAX_SPEECH_CHARS, MODEL, VOICES, style_line};
use bardo_ai::{GeminiSpeech, GeminiVoices};
use bardo_domain::{
    ApiKey, GenerationPresets, Metered, Provider, ProviderFailureKind, SpeechRequest,
    VoiceCategory, VoiceLibrary, VoiceReader, VoiceRef,
};
use common::{Scripted, fixture, recording_sleeper};
use serde_json::json;

const KEY: &str = "AIzaSyBardoTestKey00000000000000000000";

fn key() -> ApiKey {
    ApiKey::parse(Provider::Gemini, KEY).unwrap()
}

fn speech(answers: &[&str]) -> GeminiSpeech<Scripted> {
    let answers = answers
        .iter()
        .map(|name| fixture("gemini-speech", name))
        .collect();
    let (sleeper, _) = recording_sleeper();
    GeminiSpeech::with_transport(Scripted::new(answers)).with_sleeper(sleeper)
}

fn request() -> SpeechRequest {
    SpeechRequest {
        model: Default::default(),
        voice: VoiceRef::gemini("Kore", "Kore").unwrap(),
        presets: GenerationPresets::default(),
        text: "Hello there, world.".into(),
        previous_text: Some("Before.".into()),
        next_text: Some("After.".into()),
    }
}

#[test]
fn it_is_googles_and_reads_parts_of_a_few_minutes() {
    let adapter = speech(&[]);
    assert_eq!(adapter.provider(), Provider::Gemini);
    assert_eq!(adapter.max_chars(), MAX_SPEECH_CHARS);
    // 16,384 audio tokens at 25 a second: even read at ten characters a
    // second, a part stays well under the most the model gives.
    const { assert!(MAX_SPEECH_CHARS / 10 * 25 < 16_384) };
}

#[test]
fn a_reading_comes_as_wav_with_its_tokens() {
    let adapter = speech(&["speech"]);
    let read = adapter.read(&key(), &request()).unwrap();

    assert!(read.audio.starts_with(b"RIFF"));
    assert_eq!(read.model, MODEL);
    assert_eq!(
        read.usage,
        Metered {
            input_tokens: 11,
            output_tokens: 50,
            ..Metered::default()
        }
    );

    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].url, INTERACTIONS_URL);
    assert_eq!(sent[0].header("x-goog-api-key"), Some(KEY));
    // The text around a part has no field at Google: it is not sent.
    assert_eq!(
        sent[0].body,
        json!({
            "model": "gemini-3.8-flash-tts",
            "input": [{
                "type": "user_input",
                "content": [{
                    "type": "text",
                    "text": "Hello there, world.",
                    "annotations": [{
                        "type": "speech_metadata",
                        "style": "Narrate at a natural pace.",
                    }],
                }],
            }],
            "response_format": { "type": "audio" },
            "generation_config": { "speech_config": [{ "voice": "Kore" }] },
        })
    );
}

#[test]
fn presets_become_the_style_line() {
    let presets = |stability, style, speed| GenerationPresets {
        stability,
        similarity: 75,
        style,
        speed,
    };
    assert_eq!(
        style_line(presets(50, 0, 100)),
        "Narrate at a natural pace."
    );
    assert_eq!(
        style_line(presets(20, 40, 80)),
        "Narrate slowly, with a lively, varied delivery, expressively."
    );
    assert_eq!(
        style_line(presets(90, 80, 120)),
        "Narrate briskly, with a steady, even delivery, very expressively."
    );
}

#[test]
fn an_answer_without_usage_still_reads() {
    let read = speech(&["no-usage"]).read(&key(), &request()).unwrap();
    assert_eq!(read.usage, Metered::default());
}

#[test]
fn a_completed_answer_that_cannot_be_used_is_billed_at_its_usage() {
    for name in ["text-only", "not-wav", "empty-audio"] {
        let failure = speech(&[name]).read(&key(), &request()).unwrap_err();
        let billed = failure.billed.expect(name);
        assert_eq!(billed.model, MODEL, "{name}");
        assert_eq!(billed.usage.output_tokens, 50, "{name}");
    }
    let failure = speech(&["text-only"]).read(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Declined);
    assert!(failure.detail.contains("can't read"), "{}", failure.detail);
}

#[test]
fn work_that_ended_without_audio_says_why() {
    let failure = speech(&["failed-blocked"])
        .read(&key(), &request())
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Declined);

    let failure = speech(&["failed"]).read(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::ProviderDown);

    // Stopped part-way: it may be billed, so it is never sent again.
    let failure = speech(&["incomplete"])
        .read(&key(), &request())
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(failure.billed.unwrap().usage.input_tokens, 58);
}

#[test]
fn each_refusal_reads_as_its_reason() {
    let cases = [
        ("declined-prompt", ProviderFailureKind::Declined),
        ("region", ProviderFailureKind::NotAllowed),
        ("rejected", ProviderFailureKind::Rejected),
        ("permission", ProviderFailureKind::NotAllowed),
        ("model-not-found", ProviderFailureKind::NotAllowed),
        ("no-credits", ProviderFailureKind::LimitReached),
        ("internal", ProviderFailureKind::ProviderDown),
    ];
    for (name, kind) in cases {
        let adapter = speech(&[name]);
        let failure = adapter.read(&key(), &request()).unwrap_err();
        assert_eq!(failure.kind, kind, "{name}: {}", failure.detail);
        assert_eq!(adapter.transport().sent().len(), 1, "{name}");
    }
}

#[test]
fn a_busy_service_is_tried_again_before_failing() {
    let adapter = speech(&["rate-limited", "overloaded", "speech"]);
    adapter.read(&key(), &request()).unwrap();
    assert_eq!(adapter.transport().sent().len(), 3);
}

#[test]
fn a_reading_whose_answer_is_lost_is_asked_for_once() {
    let adapter = GeminiSpeech::with_transport(Scripted::losing_the_answer());
    let failure = adapter.read(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(adapter.transport().sent().len(), 1);

    let adapter = speech(&["bad-gateway"]);
    let failure = adapter.read(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(adapter.transport().sent().len(), 1);
}

#[test]
fn another_providers_voice_or_too_long_a_text_is_refused_before_sending() {
    let adapter = speech(&[]);
    let mut eleven = request();
    eleven.voice = VoiceRef::elevenlabs("abc123", "Wyatt").unwrap();
    assert_eq!(
        adapter.read(&key(), &eleven).unwrap_err().kind,
        ProviderFailureKind::NotAllowed
    );
    let mut long = request();
    long.text = "a ".repeat(MAX_SPEECH_CHARS);
    assert_eq!(
        adapter.read(&key(), &long).unwrap_err().kind,
        ProviderFailureKind::NotAllowed
    );
    assert!(adapter.transport().sent().is_empty());
}

#[test]
fn the_named_voices_are_listed_without_a_call() {
    let voices = GeminiVoices::new().voices(&key()).unwrap();
    assert_eq!(GeminiVoices::new().provider(), Provider::Gemini);
    assert_eq!(voices.len(), VOICES.len());
    let kore = voices
        .iter()
        .find(|voice| voice.reference.id() == "Kore")
        .unwrap();
    assert_eq!(kore.reference.provider(), Provider::Gemini);
    assert_eq!(kore.category, VoiceCategory::Default);
    assert_eq!(kore.labels, ["Firm"]);
    assert!(kore.preview_url.is_none());
}
