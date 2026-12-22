//! Lyria music against recorded responses (see `fixtures/lyria/README.md`).
//! No test calls Google.

mod common;

use std::time::Duration;

use bardo_ai::LyriaMusic;
use bardo_ai::lyria::{API_REVISION, INTERACTIONS_URL, LONGEST, MODEL, music_text};
use bardo_domain::{ApiKey, Metered, MusicGenerator, MusicRequest, Provider, ProviderFailureKind};
use common::{Scripted, fixture, recording_sleeper};
use serde_json::json;

const KEY: &str = "AIzaSyBardoTestKey00000000000000000000";

fn key() -> ApiKey {
    ApiKey::parse(Provider::Gemini, KEY).unwrap()
}

fn lyria(answers: &[&str]) -> LyriaMusic<Scripted> {
    let answers = answers.iter().map(|name| fixture("lyria", name)).collect();
    let (sleeper, _) = recording_sleeper();
    LyriaMusic::with_transport(Scripted::new(answers)).with_sleeper(sleeper)
}

fn request(seconds: u64) -> MusicRequest {
    MusicRequest {
        prompt: "  Warm lo-fi beat, soft piano, vinyl crackle, 80 bpm.  ".into(),
        length: Duration::from_secs(seconds),
    }
}

#[test]
fn it_is_googles_and_bills_the_gemini_key() {
    assert_eq!(lyria(&[]).provider(), Provider::Gemini);
}

#[test]
fn a_track_comes_as_mp3_with_the_text_lyria_wrote() {
    let adapter = lyria(&["track"]);
    let music = adapter.compose(&key(), &request(95)).unwrap();

    assert_eq!(music.model, MODEL);
    assert!(music.audio.starts_with(b"ID3"));
    let structure = music.structure.unwrap();
    assert!(structure.contains("\"vocals\": false"), "{structure}");

    let sent = adapter.transport().sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].url, INTERACTIONS_URL);
    assert_eq!(sent[0].header("x-goog-api-key"), Some(KEY));
    assert_eq!(sent[0].header("Api-Revision"), Some(API_REVISION));
    assert_eq!(
        sent[0].body,
        json!({
            "model": "lyria-4",
            "input": "Warm lo-fi beat, soft piano, vinyl crackle, 80 bpm.\n\n\
                      Instrumental only, no vocals. Make the track 1 minute 35 seconds long.",
        })
    );
}

#[test]
fn the_length_is_asked_for_in_words() {
    let text = |seconds| music_text(&request(seconds));
    assert!(text(45).ends_with("Make the track 45 seconds long."));
    assert!(text(60).ends_with("Make the track 1 minute long."));
    assert!(text(121).ends_with("Make the track 2 minutes 1 second long."));
    assert!(text(180).ends_with("Make the track 3 minutes long."));
    // Lyria makes no song shorter than this; the app ends it at the
    // video's end.
    assert!(text(20).ends_with("Make the track 45 seconds long."));
}

#[test]
fn a_track_that_sings_comes_back_with_its_lyrics_for_review() {
    let music = lyria(&["track-with-lyrics"])
        .compose(&key(), &request(60))
        .unwrap();
    assert!(music.structure.unwrap().contains("[Chorus]"));
}

#[test]
fn a_track_longer_than_lyria_makes_is_refused_before_anything_is_sent() {
    let adapter = lyria(&[]);
    let failure = adapter
        .compose(&key(), &request(LONGEST.as_secs() + 1))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    assert!(
        failure.detail.contains("4 minutes 45 seconds"),
        "{}",
        failure.detail
    );
    assert!(adapter.transport().sent().is_empty());
}

#[test]
fn a_track_shorter_than_any_provider_makes_is_refused_before_anything_is_sent() {
    let adapter = lyria(&[]);
    let failure = adapter.compose(&key(), &request(2)).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::NotAllowed);
    assert!(adapter.transport().sent().is_empty());
}

#[test]
fn a_completed_answer_that_cannot_be_used_is_recorded_as_a_billed_track() {
    for name in ["text-only", "not-mp3", "empty-audio"] {
        let failure = lyria(&[name]).compose(&key(), &request(60)).unwrap_err();
        let billed = failure.billed.expect(name);
        assert_eq!(billed.model, MODEL, "{name}");
        assert_eq!(billed.usage, Metered::tracks(1), "{name}");
    }
    // A refusal before anything was made bills nothing.
    let failure = lyria(&["declined-prompt"])
        .compose(&key(), &request(60))
        .unwrap_err();
    assert!(failure.billed.is_none());
}

#[test]
fn text_without_a_track_is_lyria_declining() {
    let failure = lyria(&["text-only"])
        .compose(&key(), &request(60))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Declined);
    assert!(
        failure.detail.contains("imitates a specific artist"),
        "{}",
        failure.detail
    );
}

#[test]
fn a_track_that_is_not_mp3_or_is_empty_is_not_a_track() {
    for name in ["not-mp3", "empty-audio"] {
        let failure = lyria(&[name]).compose(&key(), &request(60)).unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::Unexpected, "{name}");
    }
}

#[test]
fn work_that_ended_without_a_track_says_why() {
    let failure = lyria(&["failed-blocked"])
        .compose(&key(), &request(60))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Declined);

    let failure = lyria(&["failed"])
        .compose(&key(), &request(60))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::ProviderDown);

    // Stopped part-way: it may be billed, so it is never sent again.
    let failure = lyria(&["incomplete"])
        .compose(&key(), &request(60))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
}

#[test]
fn each_refusal_reads_as_its_reason() {
    let cases = [
        ("declined-prompt", ProviderFailureKind::Declined),
        ("blocked-prompt", ProviderFailureKind::Declined),
        ("region", ProviderFailureKind::NotAllowed),
        ("rejected", ProviderFailureKind::Rejected),
        ("permission", ProviderFailureKind::NotAllowed),
        ("model-not-found", ProviderFailureKind::NotAllowed),
        ("no-credits", ProviderFailureKind::LimitReached),
        ("internal", ProviderFailureKind::ProviderDown),
    ];
    for (name, kind) in cases {
        let adapter = lyria(&[name]);
        let failure = adapter.compose(&key(), &request(60)).unwrap_err();
        assert_eq!(failure.kind, kind, "{name}: {}", failure.detail);
        assert_eq!(adapter.transport().sent().len(), 1, "{name}");
    }
}

#[test]
fn a_busy_service_is_tried_again_before_failing() {
    let adapter = lyria(&["rate-limited", "overloaded", "track"]);
    adapter.compose(&key(), &request(60)).unwrap();
    assert_eq!(adapter.transport().sent().len(), 3);

    let failure = lyria(&["rate-limited"; 4])
        .compose(&key(), &request(60))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::LimitReached);
}

#[test]
fn a_track_whose_answer_is_lost_is_asked_for_once() {
    let adapter = LyriaMusic::with_transport(Scripted::losing_the_answer());
    let failure = adapter.compose(&key(), &request(60)).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(adapter.transport().sent().len(), 1);

    let adapter = lyria(&["bad-gateway"]);
    let failure = adapter.compose(&key(), &request(60)).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(adapter.transport().sent().len(), 1);

    let adapter = LyriaMusic::with_transport(Scripted::offline());
    let failure = adapter.compose(&key(), &request(60)).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
}
