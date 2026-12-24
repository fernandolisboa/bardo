//! ElevenLabs dubbing (#718) against recorded responses (see
//! `fixtures/elevenlabs/README.md`). No test calls ElevenLabs.

mod common;

use std::time::Duration;

use bardo_ai::ElevenLabsDubbing;
use bardo_ai::elevenlabs_dubbing::{DUBBING_MODEL, DUBBING_URL};
use bardo_ai::http::Method;
use bardo_domain::{
    ApiKey, ContentLanguage, DubHandle, DubRequest, DubStanding, DubbedLine, Dubber, Provider,
    ProviderFailureKind,
};
use common::{Scripted, fixture, recording_sleeper};

const KEY: &str = "sk_test_elevenlabs_key_0001";
const PROJECT: &str = "dubprj_4k2n8v";
const LANGUAGE: &str = "dublng_9x1c7m";

fn key() -> ApiKey {
    ApiKey::parse(Provider::ElevenLabs, KEY).unwrap()
}

fn scripted(answers: &[&str]) -> Scripted {
    Scripted::new(
        answers
            .iter()
            .map(|name| fixture("elevenlabs", name))
            .collect(),
    )
}

/// One whose order is answered with `paid` and the rest with `free`.
fn dubber(paid: &[&str], free: &[&str]) -> ElevenLabsDubbing<Scripted> {
    let (sleeper, _) = recording_sleeper();
    ElevenLabsDubbing::with_transports(scripted(paid), scripted(free)).with_sleeper(sleeper)
}

fn request() -> DubRequest<'static> {
    DubRequest {
        audio: b"RIFF-stand-in-for-the-highlight",
        file_name: "voice.wav",
        language: ContentLanguage::Portuguese,
        reference: "bardo-7f3a",
    }
}

fn dub() -> DubHandle {
    DubHandle {
        project: PROJECT.into(),
        language: Some(LANGUAGE.into()),
    }
}

#[test]
fn orders_a_dub_into_one_language_in_one_call() {
    let adapter = dubber(&["dub-ordered"], &[]);
    assert_eq!(adapter.order(&key(), &request()).unwrap(), dub());
    let sent = adapter.transports().0.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        (sent[0].method, sent[0].url.as_str()),
        (Method::Post, DUBBING_URL)
    );
    assert_eq!(sent[0].header("xi-api-key"), Some(KEY));
    let form = String::from_utf8_lossy(&sent[0].raw_body).into_owned();
    for (name, value) in [
        ("model_id", DUBBING_MODEL),
        ("target_language", "pt-BR"),
        ("reference", "bardo-7f3a"),
    ] {
        assert!(
            form.contains(&format!("name=\"{name}\"\r\n\r\n{value}\r\n")),
            "{form}"
        );
    }
    assert!(form.contains("name=\"file\"; filename=\"voice.wav\""));
}

#[test]
fn an_order_whose_answer_is_lost_is_sent_once_and_found_by_its_reference() {
    let adapter = ElevenLabsDubbing::with_transports(Scripted::losing_the_answer(), scripted(&[]));
    let failure = adapter.order(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    assert_eq!(adapter.transports().0.sent().len(), 1);

    let adapter = dubber(
        &[],
        &["dub-list-page-1", "dub-list-page-2", "dub-project-ready"],
    );
    let found = adapter.find(&key(), "bardo-7f3a").unwrap();
    assert_eq!(found, Some(dub()));
    let sent = adapter.transports().1.sent();
    assert!(sent[1].url.ends_with("&cursor=cur%3D2"), "{}", sent[1].url);
    let adapter = dubber(&[], &["dub-list-empty"]);
    assert_eq!(adapter.find(&key(), "bardo-7f3a").unwrap(), None);
}

#[test]
fn a_refused_order_says_why() {
    for (name, kind) in [
        ("dub-missing-permission", ProviderFailureKind::NotAllowed),
        ("isolation-missing-file", ProviderFailureKind::Unexpected),
        ("isolation-gateway-timeout", ProviderFailureKind::AnswerLost),
    ] {
        let failure = dubber(&[name], &[]).order(&key(), &request()).unwrap_err();
        assert_eq!(failure.kind, kind, "{name}: {}", failure.detail);
    }
}

#[test]
fn a_dub_is_looked_at_until_it_is_there() {
    let look = |free: &[&str]| dubber(&[], free).look(&key(), &dub()).unwrap();
    assert_eq!(
        look(&["dub-project-preparing", "dub-language-queued"]),
        DubStanding::Working
    );
    assert_eq!(
        look(&["dub-project-ready", "dub-language-processing"]),
        DubStanding::Working
    );
    assert_eq!(
        look(&["dub-project-ready", "dub-language-completed"]),
        DubStanding::Done
    );
    // What could not be prepared was given back.
    let DubStanding::Refused(why) = look(&["dub-project-failed"]) else {
        panic!("the project failed");
    };
    assert!(why.contains("no_speech_detected"), "{why}");
    // What was prepared is made again for nothing.
    let DubStanding::Failed { again, .. } = look(&["dub-project-ready", "dub-language-failed"])
    else {
        panic!("only the language failed");
    };
    assert!(again);
    let gone = look(&["dub-project-gone"]);
    assert!(matches!(gone, DubStanding::Failed { again: false, .. }));
    let adapter = dubber(&["dub-language-again"], &[]);
    let next = adapter
        .again(&key(), &dub(), ContentLanguage::Portuguese)
        .unwrap();
    assert_eq!(next.project, PROJECT);
    assert_eq!(next.language.as_deref(), Some("dublng_2b5d8q"));
    let sent = adapter.transports().0.sent();
    assert_eq!(sent[0].url, format!("{DUBBING_URL}/{PROJECT}/language"));
    assert_eq!(sent[0].body["target_language"], "pt-BR");
    assert!(adapter.wait(0) < adapter.wait(50));
}

#[test]
fn fetches_the_sound_and_the_words_and_then_forgets_the_dub() {
    let adapter = dubber(
        &[],
        &[
            "dub-language-completed",
            "dub-transcript",
            "dub-sound",
            "dub-deleted",
        ],
    );
    let made = adapter.fetch(&key(), &dub()).unwrap();
    assert!(made.audio.starts_with(b"fLaC"));
    assert_eq!(made.model, DUBBING_MODEL);
    let line = |text: &str, start, end| DubbedLine {
        text: text.into(),
        start: Duration::from_millis(start),
        end: Duration::from_millis(end),
    };
    // Neither what kept its own speech nor what has no words.
    assert_eq!(
        made.lines,
        [
            line("Nunca pensei que fosse abrir.", 120, 2_400),
            line("Abriu.", 2_900, 3_500)
        ]
    );
    adapter.forget(&key(), &dub()).unwrap();
    let sent = adapter.transports().1.sent();
    assert_eq!(
        sent[2].url,
        "https://storage.example.com/dub.flac?signature=abc"
    );
    assert_eq!(sent[2].header("xi-api-key"), None, "a signed link");
    assert_eq!(
        (sent[3].method, sent[3].url.clone()),
        (Method::Delete, format!("{DUBBING_URL}/{PROJECT}"))
    );

    let failure = dubber(&[], &["dub-language-processing", "dub-transcript"])
        .fetch(&key(), &dub())
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
}
