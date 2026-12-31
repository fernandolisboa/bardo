//! The provider adapters of a QA build answering from the repository's
//! cassettes (`e2e/qa/cassettes`), and never from the network. The
//! adapters are made as Bardo makes them, with `new()`.

use std::time::SystemTime;

use bardo_ai::kling::DEFAULT_MODEL;
use bardo_ai::{
    ClaudeTextGenerator, ElevenLabsSpeech, GeminiImages, HttpKeyChecker, KlingClips,
    OpenAiTextGenerator, YouTubeMarketData,
};
use bardo_domain::{
    ApiKey, AspectRatio, ClipGenerator, ClipImage, ClipRequest, ClipStatus, ContentLanguage,
    Country, GenerationPresets, ImageFormat, ImageGenerator, ImageRequest, KeyCheckOutcome,
    KeyChecker, Market, MarketData, NarrationModel, Niche, Provider, ProviderFailureKind,
    SpeechRequest, SpeechSynthesizer, StagedImage, TextEffort, TextFormat, TextGenerator,
    TextModel, TextRequest, VoiceRef,
};
use bardo_replay::testing::replayed;

fn key(provider: Provider) -> ApiKey {
    let key = match provider {
        Provider::Higgsfield => "3f9e2c1a-7b4d-4e8f-9a21-5c6d7e8f9a0b:hf_secret_test_0001",
        _ => "bardo-test-key-0001-abcdefghijklmnop",
    };
    ApiKey::parse(provider, key).unwrap()
}

fn prose() -> TextRequest {
    TextRequest {
        model: TextModel::Main,
        effort: TextEffort::Everyday,
        answer_tokens: None,
        instructions: "You plan videos.".into(),
        prompt: "Propose three themes about space history.".into(),
        images: Vec::new(),
        format: TextFormat::Prose,
    }
}

fn themes() -> TextRequest {
    TextRequest {
        format: TextFormat::Json {
            schema: r#"{"type":"object","properties":{"themes":{"type":"array","items":{"type":"string"}}},"required":["themes"],"additionalProperties":false}"#.into(),
        },
        ..prose()
    }
}

const CHECKED: [(Provider, &str); 9] = [
    (Provider::Claude, "claude-key-check"),
    (Provider::OpenAi, "openai-key-check"),
    (Provider::Gemini, "gemini-key-check"),
    (Provider::ElevenLabs, "elevenlabs-key-check"),
    (Provider::Higgsfield, "higgsfield-key-check"),
    (Provider::Kling, "kling-key-check"),
    (Provider::Firecrawl, "firecrawl-key-check"),
    (Provider::TypeSafe, "jev-key-check"),
    (Provider::YouTubeData, "youtube-data-key-check"),
];

#[test]
fn every_key_test_is_answered() {
    let ids = CHECKED.map(|(_, id)| id);
    let Some(report) = replayed("every_key_test_is_answered", &ids, || {
        for (provider, _) in CHECKED {
            let check = HttpKeyChecker::new().check(provider, &key(provider));
            assert_eq!(check.outcome, KeyCheckOutcome::Valid, "{provider:?}");
        }
    }) else {
        return;
    };
    assert_eq!(report.requests, CHECKED.len());
    assert!(report.unmatched.is_empty(), "{:?}", report.unmatched);
    assert!(report.never_played.is_empty(), "{:?}", report.never_played);
}

#[test]
fn text_pictures_and_speech_are_answered_with_files_that_open() {
    let ids = [
        "claude-text-json",
        "openai-text-prose",
        "gemini-pictures-nano-banana-3",
        "elevenlabs-speech",
    ];
    let test = "text_pictures_and_speech_are_answered_with_files_that_open";
    let Some(report) = replayed(test, &ids, || {
        // Streamed.
        let answer = ClaudeTextGenerator::new()
            .generate(&key(Provider::Claude), &themes())
            .unwrap();
        assert!(answer.text.contains("themes"), "{}", answer.text);
        let answer = OpenAiTextGenerator::new()
            .generate(&key(Provider::OpenAi), &prose())
            .unwrap();
        assert!(!answer.text.is_empty());

        // A picture of a real size, not the fixture's few pixels.
        let images = GeminiImages::new();
        let picture = images
            .generate(
                &key(Provider::Gemini),
                &ImageRequest {
                    model: images.models()[0].id.model().to_owned(),
                    prompt: "A lighthouse at dusk.".into(),
                    shape: AspectRatio::Landscape.into(),
                    references: Vec::new(),
                },
            )
            .unwrap();
        assert!(picture.bytes.len() > 5_000, "{}", picture.bytes.len());

        let speech = ElevenLabsSpeech::new()
            .synthesize(
                &key(Provider::ElevenLabs),
                &SpeechRequest {
                    voice: VoiceRef::elevenlabs("FrS6cKLB1wg4WYgPa9GW", "Wyatt").unwrap(),
                    model: NarrationModel::MultilingualV2,
                    presets: GenerationPresets {
                        stability: 60,
                        similarity: 75,
                        style: 35,
                        speed: 95,
                    },
                    text: "Hello, world. It is 1969.".into(),
                    previous_text: None,
                    next_text: None,
                },
            )
            .unwrap();
        assert!(speech.audio.len() > 5_000, "{}", speech.audio.len());
    }) else {
        return;
    };
    assert!(report.unmatched.is_empty(), "{:?}", report.unmatched);
    assert_eq!(report.played_by_origin["written"], 4);
}

#[test]
fn a_clip_is_waited_for_and_downloaded() {
    let test = "a_clip_is_waited_for_and_downloaded";
    let Some(report) = replayed(test, &["kling-clip"], || {
        let clips = KlingClips::new();
        let key = key(Provider::Kling);
        let request = ClipRequest {
            references: Vec::new(),
            model: DEFAULT_MODEL.into(),
            prompt: "Slow push in.".into(),
            image: StagedImage("inline".into()),
            first_frame: ClipImage {
                bytes: vec![0x89, b'P', b'N', b'G', 1, 2, 3],
                format: ImageFormat::Png,
            },
            seconds: 8,
            aspect: AspectRatio::Landscape,
            last: None,
            guide: None,
        };
        let handle = clips.submit(&key, &request, "41-2-1").unwrap().handle;
        let mut asked = 0;
        let video = loop {
            asked += 1;
            match clips.status(&key, &handle).unwrap() {
                ClipStatus::Done { video } => break video,
                other => assert!(asked < 5, "{other:?}"),
            }
        };
        assert_eq!(asked, 3, "submitted, processing, done");
        assert!(clips.download(&key, &video).unwrap().bytes.len() > 10_000);
    }) else {
        return;
    };
    assert_eq!(report.requests, 5);
    assert!(report.unmatched.is_empty(), "{:?}", report.unmatched);
    assert!(report.unfinished.is_empty(), "{:?}", report.unfinished);
}

#[test]
fn a_niches_market_is_answered() {
    let test = "a_niches_market_is_answered";
    let Some(report) = replayed(test, &["youtube-market"], || {
        let sample = YouTubeMarketData::new()
            .recent_uploads(
                &key(Provider::YouTubeData),
                &Niche::new("space history").unwrap(),
                Market {
                    country: Country::UnitedStates,
                    language: ContentLanguage::English,
                },
                None,
                SystemTime::now(),
            )
            .unwrap();
        assert!(!sample.uploads.is_empty());
    }) else {
        return;
    };
    assert_eq!(report.requests, 3);
    assert!(report.unfinished.is_empty(), "{:?}", report.unfinished);
}

/// The request fails in Bardo as one that never left, and the run's report
/// says so: the network would have refused the made-up key instead.
#[test]
fn what_was_not_recorded_fails_and_never_reaches_the_network() {
    let test = "what_was_not_recorded_fails_and_never_reaches_the_network";
    let Some(report) = replayed(test, &["openai-key-check"], || {
        let failure = OpenAiTextGenerator::new()
            .generate(&key(Provider::OpenAi), &prose())
            .unwrap_err();
        assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
        assert!(failure.detail.contains("qa-replay"), "{}", failure.detail);
    }) else {
        return;
    };
    assert!(!report.unmatched.is_empty());
    assert!(
        report.unmatched[0].starts_with("POST api.openai.com/v1/responses"),
        "{:?}",
        report.unmatched
    );
}
