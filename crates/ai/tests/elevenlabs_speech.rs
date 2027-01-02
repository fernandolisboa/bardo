//! ElevenLabs narration against recorded responses (see
//! `fixtures/elevenlabs/README.md`). No test calls ElevenLabs.

mod common;

use std::time::Duration;

use bardo_ai::ElevenLabsSpeech;
use bardo_ai::elevenlabs::{
    CONTEXT_CHARS, MAX_SPEECH_CHARS, OUTPUT_FORMAT, SPEECH_URL, V4_CONTEXT_CHARS, parse_speech,
};
use bardo_ai::http::Method;
use bardo_domain::{
    ApiKey, GenerationPresets, Metered, NarrationModel, Provider, ProviderFailureKind,
    SpeechRequest, SpeechSynthesizer, VoiceRef,
};
use common::{Scripted, fixture, recording_sleeper};

const KEY: &str = "sk_test_elevenlabs_key_0001";
const TEXT: &str = "Hello, world. It is 1969.";
const WYATT: &str = "FrS6cKLB1wg4WYgPa9GW";

fn key() -> ApiKey {
    ApiKey::parse(Provider::ElevenLabs, KEY).unwrap()
}

fn request() -> SpeechRequest {
    SpeechRequest {
        voice: VoiceRef::elevenlabs(WYATT, "Wyatt").unwrap(),
        model: NarrationModel::MultilingualV2,
        presets: GenerationPresets {
            stability: 60,
            similarity: 75,
            style: 35,
            speed: 95,
        },
        text: TEXT.into(),
        previous_text: None,
        next_text: None,
    }
}

fn speech(answers: &[&str]) -> ElevenLabsSpeech<Scripted> {
    let answers = answers
        .iter()
        .map(|name| fixture("elevenlabs", name))
        .collect();
    let (sleeper, _) = recording_sleeper();
    ElevenLabsSpeech::with_transport(Scripted::new(answers)).with_sleeper(sleeper)
}

#[test]
fn sends_the_text_voice_and_presets_with_the_key_in_a_header() {
    let adapter = speech(&["tts-hello"]);
    adapter.synthesize(&key(), &request()).unwrap();

    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 1);
    let sent = &sent[0];
    assert_eq!(sent.method, Method::Post);
    assert_eq!(
        sent.url,
        format!("{SPEECH_URL}/{WYATT}/with-timestamps?output_format={OUTPUT_FORMAT}")
    );
    assert_eq!(sent.header("xi-api-key"), Some(KEY));
    assert!(!sent.url.contains(KEY));
    assert_eq!(sent.body["text"], TEXT);
    assert_eq!(sent.body["model_id"], NarrationModel::MultilingualV2.code());
    let settings = &sent.body["voice_settings"];
    assert_eq!(settings["stability"], 0.6);
    assert_eq!(settings["similarity_boost"], 0.75);
    assert_eq!(settings["style"], 0.35);
    assert_eq!(settings["speed"], 0.95);
    assert!(sent.body.get("previous_text").is_none());
    assert!(sent.body.get("next_text").is_none());
}

#[test]
fn neighbouring_parts_go_as_short_context() {
    let adapter = speech(&["tts-hello"]);
    let previous = format!("{}End of the part before.", "x".repeat(1_000));
    let next = format!("Start of the next part.{}", "y".repeat(1_000));
    adapter
        .synthesize(
            &key(),
            &SpeechRequest {
                previous_text: Some(previous),
                next_text: Some(next),
                ..request()
            },
        )
        .unwrap();
    let body = &adapter.transport().sent()[0].body;
    let previous = body["previous_text"].as_str().unwrap();
    let next = body["next_text"].as_str().unwrap();
    assert_eq!(previous.chars().count(), CONTEXT_CHARS);
    assert!(previous.ends_with("End of the part before."));
    assert_eq!(next.chars().count(), CONTEXT_CHARS);
    assert!(next.starts_with("Start of the next part."));
}

fn v4() -> SpeechRequest {
    SpeechRequest {
        model: NarrationModel::V4,
        ..request()
    }
}

#[test]
fn eleven_v4_gets_only_the_settings_it_has() {
    let adapter = speech(&["tts-hello"]);
    let result = adapter.synthesize(&key(), &v4()).unwrap();
    let sent = &adapter.transport().sent()[0];
    assert_eq!(
        sent.url,
        format!("{SPEECH_URL}/{WYATT}/with-timestamps?output_format={OUTPUT_FORMAT}")
    );
    assert_eq!(sent.body["model_id"], "eleven_v4");
    assert_eq!(
        sent.body["voice_settings"],
        serde_json::json!({ "stability": 0.6, "similarity_boost": 0.75 })
    );
    assert_eq!(result.model, "eleven_v4");
    assert_eq!(result.billed[0].model, "eleven_v4");
    assert_eq!(result.billed[0].usage.characters, 25);
}

#[test]
fn eleven_v4_reads_square_brackets_instead_of_performing_them() {
    let text = "He wrote [sic] and left. [whispers] Quietly.";
    let bracketed = SpeechRequest {
        text: text.into(),
        previous_text: Some("[sighs] Before.".into()),
        next_text: Some("[laughs] After.".into()),
        ..v4()
    };
    let adapter = speech(&["tts-hello", "tts-hello"]);
    adapter.synthesize(&key(), &bracketed).unwrap();
    // Multilingual v2 knows no tags: its text goes untouched.
    adapter
        .synthesize(
            &key(),
            &SpeechRequest {
                model: NarrationModel::MultilingualV2,
                ..bracketed
            },
        )
        .unwrap();
    let sent = adapter.transport().sent();
    let read = sent[0].body["text"].as_str().unwrap();
    assert_eq!(read, "He wrote (sic) and left. (whispers) Quietly.");
    assert_eq!(read.chars().count(), text.chars().count());
    assert_eq!(sent[0].body["previous_text"], "(sighs) Before.");
    assert_eq!(sent[0].body["next_text"], "(laughs) After.");
    assert_eq!(sent[1].body["text"], text);
}

#[test]
fn eleven_v4_timings_keep_the_scripts_own_brackets() {
    let text = "It (still) says [sic].";
    let timed = |characters: &str| {
        let count = characters.chars().count();
        let mut answer = fixture("elevenlabs", "tts-hello");
        answer.body = serde_json::json!({
            "audio_base64": "//uQxAAAFFSV",
            "alignment": {
                "characters": characters.chars().map(String::from).collect::<Vec<_>>(),
                "character_start_times_seconds": vec![0.0; count],
                "character_end_times_seconds": vec![0.1; count],
            },
        })
        .to_string();
        let speech = parse_speech(&answer, NarrationModel::V4, text).unwrap();
        let text: String = speech
            .alignment
            .chars
            .iter()
            .map(|c| c.text.as_str())
            .collect();
        text
    };
    assert_eq!(timed("It (still) says (sic)."), text);
    // Timings of another text are not the script's, character by character.
    assert_eq!(timed("It still says (sic).!!"), "It still says (sic).!!");
}

#[test]
fn eleven_v4_gets_a_shorter_context() {
    let adapter = speech(&["tts-hello"]);
    adapter
        .synthesize(
            &key(),
            &SpeechRequest {
                previous_text: Some("é".repeat(1_000)),
                next_text: Some("ã".repeat(1_000)),
                ..v4()
            },
        )
        .unwrap();
    let body = &adapter.transport().sent()[0].body;
    for side in ["previous_text", "next_text"] {
        let context = body[side].as_str().unwrap();
        assert_eq!(context.chars().count(), V4_CONTEXT_CHARS, "{side}");
    }
}

#[test]
fn an_unusable_eleven_v4_reading_is_billed_under_v4() {
    let failure = speech(&["tts-misaligned"])
        .synthesize(&key(), &v4())
        .unwrap_err();
    assert_eq!(failure.billed.unwrap().model, "eleven_v4");
}

#[test]
fn returns_the_audio_timings_of_the_text_as_sent_and_the_billed_cost() {
    let result = speech(&["tts-hello"])
        .synthesize(&key(), &request())
        .unwrap();

    assert!(result.audio.starts_with(&[0xFF, 0xFB]), "MP3 frames");
    assert_eq!(result.model, NarrationModel::MultilingualV2.code());
    assert_eq!(result.billed[0].usage.characters, 25);
    assert_eq!(result.billed.len(), 1);
    let text: String = result
        .alignment
        .chars
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(text, TEXT, "not the normalized text");
    let first = &result.alignment.chars[0];
    assert_eq!(first.start, Duration::from_millis(50));
    assert_eq!(first.end, Duration::from_millis(130));
}

#[test]
fn falls_back_to_normalized_timings_and_the_text_length() {
    let result = speech(&["tts-normalized-only"])
        .synthesize(&key(), &request())
        .unwrap();
    let text: String = result
        .alignment
        .chars
        .iter()
        .map(|c| c.text.as_str())
        .collect();
    assert_eq!(text, "Hello, world. It is nineteen sixty-nine.");
    assert_eq!(
        result.billed[0].usage.characters,
        TEXT.chars().count() as u64
    );
}

#[test]
fn a_part_is_at_most_half_the_models_limit() {
    const { assert!(MAX_SPEECH_CHARS <= 5_000) };
    assert_eq!(speech(&[]).max_chars(), MAX_SPEECH_CHARS);
}

#[test]
fn errors_are_classified() {
    for (name, kind) in [
        ("tts-rejected", ProviderFailureKind::Rejected),
        ("tts-quota-exceeded", ProviderFailureKind::LimitReached),
        ("tts-voice-not-found", ProviderFailureKind::Unexpected),
        ("tts-voice-not-trained", ProviderFailureKind::VoiceNotTaken),
        ("tts-no-audio", ProviderFailureKind::Unexpected),
        ("tts-misaligned", ProviderFailureKind::Unexpected),
    ] {
        let failure = speech(&[name]).synthesize(&key(), &request()).unwrap_err();
        assert_eq!(failure.kind, kind, "{name}: {}", failure.detail);
    }
    let quota = speech(&["tts-quota-exceeded"])
        .synthesize(&key(), &request())
        .unwrap_err();
    assert!(quota.detail.contains("credits"), "{}", quota.detail);
}

#[test]
fn rate_limits_are_retried_before_failing() {
    let adapter = speech(&["tts-rate-limited", "tts-hello"]);
    assert!(adapter.synthesize(&key(), &request()).is_ok());
    assert_eq!(adapter.transport().sent().len(), 2);
}

#[test]
fn a_busy_service_is_retried_before_failing() {
    let adapter = speech(&["tts-system-busy", "tts-hello"]);
    assert!(adapter.synthesize(&key(), &request()).is_ok());
    assert_eq!(adapter.transport().sent().len(), 2);
}

#[test]
fn a_reading_whose_answer_is_lost_is_asked_for_once() {
    let adapter = ElevenLabsSpeech::with_transport(Scripted::losing_the_answer());
    let failure = adapter.synthesize(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(adapter.transport().sent().len(), 1);

    let adapter = speech(&["tts-gateway-timeout"]);
    let failure = adapter.synthesize(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(adapter.transport().sent().len(), 1);
}

#[test]
fn a_reading_that_cannot_be_used_says_what_it_billed() {
    // The characters were read and charged, whatever came back with them.
    let failure = speech(&["tts-misaligned"])
        .synthesize(&key(), &request())
        .unwrap_err();
    let billed = failure.billed.expect("a reading bills its characters");
    assert_eq!(billed.model, NarrationModel::MultilingualV2.code());
    assert_eq!(
        billed.usage,
        Metered::characters(request().text.chars().count() as u64)
    );
    let rejected = speech(&["tts-rejected"])
        .synthesize(&key(), &request())
        .unwrap_err();
    assert_eq!(rejected.billed, None);
}

#[test]
fn offline_is_unreachable() {
    let (sleeper, _) = recording_sleeper();
    let failure = ElevenLabsSpeech::with_transport(Scripted::offline())
        .with_sleeper(sleeper)
        .synthesize(&key(), &request())
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
}
