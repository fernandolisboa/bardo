//! The steps that ask one provider for one thing, through the adapter Bardo
//! asks it with.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context as _, anyhow, bail, ensure};
use bardo_ai::*;
use bardo_banks::{Fetcher, OEmbed, built_in};
use bardo_domain::*;

use super::run::{Run, Why as _};

const SECOND: Duration = Duration::from_secs(1);

/// A made-up presenter: no real person's face goes to a clip model.
const PRESENTER: &str = "A friendly 3D animated presenter, a man with short grey hair and a \
     yellow raincoat, from the waist up, facing the camera in a small lighthouse room, soft \
     window light. A made-up character, not a real person. No text.";
const NARRATION: &str = "In nineteen forty-three, American pennies were made of steel. A few \
     were struck in copper by mistake, and one of them can be worth a fortune today.";
const NICHE: &str = "coin collecting";

pub fn key_checks(run: &Run) -> anyhow::Result<()> {
    for (provider, id) in [
        (Provider::Claude, "claude-key-check"),
        (Provider::OpenAi, "openai-key-check"),
        (Provider::Gemini, "gemini-key-check"),
        (Provider::ElevenLabs, "elevenlabs-key-check"),
        (Provider::Higgsfield, "higgsfield-key-check"),
        (Provider::Kling, "kling-key-check"),
        (Provider::TypeSafe, "jev-key-check"),
        (Provider::YouTubeData, "youtube-data-key-check"),
    ] {
        let check = run.take(id, || {
            Ok(HttpKeyChecker::new().check(provider, run.key(provider)?))
        })?;
        ensure!(
            check.outcome == KeyCheckOutcome::Valid,
            "{provider:?}'s key is not accepted: {:?}",
            check.outcome
        );
    }
    Ok(())
}

pub fn free_data(run: &Run) -> anyhow::Result<()> {
    let key = run.key(Provider::YouTubeData)?;
    let sample = run.take("youtube-market", || {
        YouTubeMarketData::new()
            .recent_uploads(
                key,
                &Niche::new(NICHE).why()?,
                Market {
                    country: Country::UnitedStates,
                    language: ContentLanguage::English,
                },
                None,
                SystemTime::now() - 30 * 24 * 3600 * SECOND,
            )
            .why()
    })?;
    ensure!(!sample.uploads.is_empty(), "no uploads in the niche");
    run.take("youtube-numbers", || {
        YouTubeStats::new()
            .statistics(key, &["jNQXAC9IVRw", "dQw4w9WgXcQ"])
            .why()
    })?;
    // No release under test: the feed's own latest is the answer.
    run.take("bardo-release", || match GitHubReleases::new().latest() {
        Ok(_) => Ok(()),
        Err(error) => bail!("{error:?}"),
    })
}

pub fn voices(run: &Run) -> anyhow::Result<()> {
    let key = run.key(Provider::ElevenLabs)?;
    let voices = run.take("elevenlabs-voices", || {
        ElevenLabsVoices::new().voices(key).why()
    })?;
    let sample = voices
        .iter()
        .filter(|voice| voice.category == VoiceCategory::Default)
        .find_map(|voice| voice.preview_url.clone())
        .or_else(|| voices.iter().find_map(|voice| voice.preview_url.clone()))
        .context("no voice of the account has a sample")?;
    run.take("elevenlabs-preview", || {
        ElevenLabsPreviews::new().download(&sample).why()
    })?;
    Ok(())
}

pub fn banks(run: &Run) -> anyhow::Result<()> {
    use FoundKind::{Footage, Picture};
    let banks = built_in(&Fetcher::https(), None);
    let bank = |code: BankCode| {
        banks
            .iter()
            .find(|bank| bank.code() == code)
            .context("a bank")
    };
    let search = |id: &str, code: BankCode, kinds: Vec<FoundKind>| {
        run.take(id, || {
            let query = SearchQuery {
                kinds,
                ..SearchQuery::first("lighthouse", code)
            };
            let found = bank(code)?.search(&query, None).why()?;
            ensure!(!found.is_empty(), "{code:?} found nothing");
            Ok(found)
        })
    };
    let again = |id: &str, code: BankCode, kept: &str, kind: FoundKind| {
        run.take(id, || {
            bank(code)?
                .look_up(kept, kind, None)
                .why()?
                .with_context(|| format!("{code:?} no longer has {kept}"))
        })
    };
    search("commons-pictures", BankCode::Commons, vec![Picture])?;
    search("commons-footage", BankCode::Commons, vec![Footage])?;
    again("commons-look-up", BankCode::Commons, "24852516", Picture)?;
    again(
        "commons-look-up-footage",
        BankCode::Commons,
        "107058792",
        Footage,
    )?;
    search("nasa-search-footage", BankCode::Nasa, vec![Footage])?;
    search("nasa-search", BankCode::Nasa, vec![Picture, Footage])?;
    let clip = again(
        "nasa-look-up",
        BankCode::Nasa,
        "ksc_021706_lighthouse",
        Footage,
    )?;
    let _ = clip;
    search("openverse-search", BankCode::Openverse, vec![Picture])?;
    again(
        "openverse-look-up",
        BankCode::Openverse,
        "79725d88-81f9-41e8-8f6c-b7dc0bbfcbea",
        Picture,
    )?;
    for (id, link) in [
        (
            "oembed-youtube",
            "https://www.youtube.com/watch?v=jNQXAC9IVRw",
        ),
        (
            "oembed-tiktok",
            "https://www.tiktok.com/@someone/video/7106594312292453675",
        ),
        ("oembed-vimeo", "https://vimeo.com/76979871"),
        ("oembed-x", "https://x.com/i/status/507185938620219395"),
    ] {
        let link = SourceLink::parse(link).context("a link")?;
        run.take(id, || OEmbed::https().look_up(&link).why())?;
    }
    Ok(())
}

/// The kinds of text call: prose, JSON by a schema, pictures in, and the
/// quick model.
fn text(
    run: &Run,
    provider: Provider,
    writer: &dyn TextGenerator,
    kinds: &[(&str, TextRequest)],
) -> anyhow::Result<()> {
    for (id, request) in kinds {
        let answer = run.take(id, || writer.generate(run.key(provider)?, request).why())?;
        ensure!(!answer.text.trim().is_empty(), "{id}: an empty text");
        run.bill(
            provider,
            &answer.model,
            Metered::from(answer.usage),
            "a short text",
        );
        run.keep_text(&format!("{id}.txt"), &answer.text)?;
    }
    Ok(())
}

fn prose() -> TextRequest {
    TextRequest {
        model: TextModel::Main,
        effort: TextEffort::Lowest,
        answer_tokens: None,
        instructions: "You plan short videos. Answer in one short paragraph.".into(),
        prompt: "Why is a 1943 copper penny worth so much?".into(),
        images: Vec::new(),
        format: TextFormat::Prose,
    }
}

fn json() -> TextRequest {
    TextRequest {
        prompt: "Propose three themes about coins with a story.".into(),
        format: TextFormat::Json {
            schema: r#"{"type":"object","properties":{"themes":{"type":"array","items":{"type":"string"}}},"required":["themes"],"additionalProperties":false}"#.into(),
        },
        ..prose()
    }
}

fn quick() -> TextRequest {
    TextRequest {
        model: TextModel::Quick,
        ..prose()
    }
}

fn pictures(run: &Run) -> anyhow::Result<TextRequest> {
    Ok(TextRequest {
        prompt: "Say in one sentence what the picture shows.".into(),
        images: vec![TextImage {
            bytes: run.repo_file("e2e/qa/cassettes/media/picture-wide.jpg")?,
            format: ImageFormat::Jpeg,
            label: Some("Picture 1".into()),
        }],
        ..prose()
    })
}

pub fn claude_text(run: &Run) -> anyhow::Result<()> {
    text(
        run,
        Provider::Claude,
        &ClaudeTextGenerator::new(),
        &[("claude-text-json", json()), ("claude-text-quick", quick())],
    )
}

pub fn openai_text(run: &Run) -> anyhow::Result<()> {
    text(
        run,
        Provider::OpenAi,
        &OpenAiTextGenerator::new(),
        &[
            ("openai-text-prose", prose()),
            ("openai-text-json", json()),
            ("openai-text-pictures", pictures(run)?),
            ("openai-text-quick", quick()),
        ],
    )
}

pub fn gemini_text(run: &Run) -> anyhow::Result<()> {
    text(
        run,
        Provider::Gemini,
        &GeminiTextGenerator::new(),
        &[
            ("gemini-text-prose", prose()),
            ("gemini-text-json", json()),
            ("gemini-text-pictures", pictures(run)?),
            ("gemini-text-quick", quick()),
        ],
    )
}

fn research(run: &Run, provider: Provider, id: &str, by: &dyn WebResearcher) -> anyhow::Result<()> {
    let request = ResearchRequest {
        instructions: "You research a short video. Cite each fact's page.".into(),
        prompt: "How many 1943 copper cents are known, and what did the dearest one sell for?"
            .into(),
        images: Vec::new(),
        limits: ResearchLimits {
            searches: 2,
            fetches: 1,
            page_tokens: 5_000,
        },
    };
    let notes = run.take(id, || by.research(run.key(provider)?, &request).why())?;
    ensure!(!notes.text.trim().is_empty(), "{id}: empty notes");
    run.bill(provider, &notes.model, notes.usage, "one web research");
    run.keep_text(&format!("{id}.txt"), &notes.text)
}

pub fn claude_research(run: &Run) -> anyhow::Result<()> {
    research(
        run,
        Provider::Claude,
        "claude-research",
        &ClaudeWebResearcher::new(),
    )
}

pub fn openai_research(run: &Run) -> anyhow::Result<()> {
    research(
        run,
        Provider::OpenAi,
        "openai-research",
        &OpenAiWebResearcher::new(),
    )
}

pub fn jev(run: &Run) -> anyhow::Result<()> {
    let levels = [
        "Off-brand",
        "Loosely related",
        "Related",
        "Fits well",
        "Perfect fit",
    ];
    // The questions of the adapter's own test: the recording keeps their
    // names.
    let questions = Questions::new()
        .ask(
            "fit",
            Question::Score {
                instructions: "How well does the idea fit the channel?".into(),
                levels: levels.map(String::from).to_vec(),
            },
        )
        .why()?
        .ask(
            "format",
            Question::Choice {
                instructions: "Which format suits the idea?".into(),
                options: vec![
                    ("documentary".into(), Some("One story told in depth".into())),
                    ("listicle".into(), None),
                ],
            },
        )
        .why()?
        .ask(
            "safe",
            Question::YesNo {
                instructions: "Is the idea safe for advertisers?".into(),
                yes: Some("No sensitive topics".into()),
                no: None,
            },
        )
        .why()?;
    let decided = run.take("jev-answers", || {
        JevDecisionEngine::new()
            .decide(
                run.key(Provider::TypeSafe)?,
                "A channel about coins. The idea: the 1943 copper penny.",
                &questions,
            )
            .why()
    })?;
    run.bill(
        Provider::TypeSafe,
        &decided.model,
        Metered::from(decided.usage),
        "one decision",
    );
    Ok(())
}

fn picture(
    run: &Run,
    id: &str,
    by: &dyn ImageGenerator,
    request: &ImageRequest,
    name: &str,
) -> anyhow::Result<()> {
    let provider = by.provider();
    let made = run.take(id, || by.generate(run.key(provider)?, request).why())?;
    run.bill(provider, &made.model, made.usage, "one picture");
    run.keep_made(name, &as_png(run, &made)?)
}

/// The next steps read their pictures as PNG, whatever a model drew.
fn as_png(run: &Run, made: &GeneratedImage) -> anyhow::Result<Vec<u8>> {
    if made.format == ImageFormat::Png {
        return Ok(made.bytes.clone());
    }
    run.ffmpeg_bytes(&made.bytes, "img", &[], "png")
}

pub fn gemini_pictures(run: &Run) -> anyhow::Result<()> {
    let by = GeminiImages::new();
    let request = ImageRequest {
        model: by.models()[0].id.model().to_owned(),
        prompt: PRESENTER.into(),
        shape: AspectRatio::Landscape.into(),
        references: Vec::new(),
    };
    picture(
        run,
        "gemini-pictures-nano-banana-3",
        &by,
        &request,
        "presenter.png",
    )?;
    let figure = run.take("gemini-figure", || {
        by.draw_figure(
            run.key(Provider::Gemini)?,
            &FigureRequest {
                model: request.model.clone(),
                prompt: "A cartoon lighthouse keeper standing, whole body, arms at the sides, \
                         on a clear background."
                    .into(),
                references: Vec::new(),
            },
        )
        .why()
    })?;
    run.bill(
        Provider::Gemini,
        &figure.model,
        figure.usage,
        "one figure on a clear background",
    );
    run.keep_made("figure.png", &as_png(run, &figure)?)
}

pub fn openai_pictures(run: &Run) -> anyhow::Result<()> {
    let by = OpenAiImages::new();
    let model = by
        .models()
        .iter()
        .find(|model| {
            let id = model.id.model();
            id.contains(bardo_ai::openai_images::SUNBURST)
                && id.contains(bardo_ai::openai_images::STANDARD)
        })
        .map(|model| model.id.model().to_owned())
        .context("GPT Image 2.6 Sunburst · Standard is not offered")?;
    let look = ImageRequest {
        model,
        prompt: "A 3D animated lighthouse keeper with a white beard and a navy jumper, from the \
                 waist up, facing the camera, plain grey background. A made-up character. No text."
            .into(),
        shape: AspectRatio::Landscape.into(),
        references: Vec::new(),
    };
    picture(run, "openai-pictures", &by, &look, "look.png")?;
    let held = ImageRequest {
        prompt: "The same character holding a copper coin up to the camera.".into(),
        references: vec![ReferenceImage {
            bytes: run.made("look.png")?,
            format: ImageFormat::Png,
        }],
        ..look
    };
    picture(run, "openai-pictures-references", &by, &held, "coin.png")?;
    let mut from = Vec::new();
    for (id, name, prompt) in [
        (
            "openai-figure",
            "openai-figure.png",
            "A cartoon lighthouse keeper standing, from the knees up, arms at the sides.",
        ),
        (
            "openai-figure-from",
            "openai-figure-from.png",
            "The attached picture shows the character. The same character, pointing to the left.",
        ),
    ] {
        let request = FigureRequest {
            model: held.model.clone(),
            prompt: prompt.into(),
            references: std::mem::take(&mut from),
        };
        let figure = run.take(id, || {
            by.draw_figure(run.key(Provider::OpenAi)?, &request).why()
        })?;
        run.bill(
            Provider::OpenAi,
            &figure.model,
            figure.usage,
            "one figure on a clear background",
        );
        run.keep_made(name, &as_png(run, &figure)?)?;
        from.push(ReferenceImage {
            bytes: figure.bytes,
            format: figure.format,
        });
    }
    Ok(())
}

const HOW_IT_IS_MADE: &str = "You watch one video and describe how it is made: its subject, \
     its shots and its pace.";
const HOW_SCHEMA: &str = r#"{"type":"object","properties":{"subject":{"type":"string"},"shots":{"type":"string"},"pace":{"type":"string"}},"required":["subject","shots","pace"],"additionalProperties":false}"#;

fn analysis(source: AnalysisSource, seconds: u64) -> AnalysisRequest {
    AnalysisRequest {
        source,
        excerpt: Excerpt {
            start: Duration::ZERO,
            length: Duration::from_secs(seconds),
        },
        instructions: HOW_IT_IS_MADE.into(),
        schema: HOW_SCHEMA.into(),
        answer_tokens: 4_000,
    }
}

pub fn gemini_video(run: &Run) -> anyhow::Result<()> {
    let key = run.key(Provider::Gemini)?;
    let by = GeminiVideoAnalyst::new();
    let file = run.interview_cut("minute.mp4", 0, 60)?;
    let answer = run.take("gemini-video", || {
        let staged = by
            .stage_until(
                key,
                &VideoFile {
                    path: file,
                    mime: "video/mp4".into(),
                },
                &Stop::never(),
                &|_| {},
            )
            .why()?;
        let answer = by
            .analyse(key, &analysis(AnalysisSource::Staged(staged.clone()), 60))
            .why();
        // Whatever came of it, the file leaves Google's store.
        let removed = by.remove(key, &staged).why();
        let answer = answer?;
        if removed.is_err() {
            run.note("the video was not removed from Google's store, which drops it in two days");
        }
        Ok(answer)
    })?;
    run.bill(
        Provider::Gemini,
        &answer.model,
        answer.usage,
        "a minute of a file watched",
    );
    run.keep_text("gemini-video.json", &answer.text)?;
    let address =
        YouTubeVideo::parse("https://www.youtube.com/watch?v=jNQXAC9IVRw").context("an address")?;
    let answer = run.take("gemini-video-youtube", || {
        by.analyse(key, &analysis(AnalysisSource::Address(address), 18))
            .why()
    })?;
    run.bill(
        Provider::Gemini,
        &answer.model,
        answer.usage,
        "18 seconds of a YouTube video watched",
    );
    run.keep_text("gemini-video-youtube.json", &answer.text)
}

/// Stops after the first paid turn.
struct StopAfterOne {
    stopped: Arc<AtomicBool>,
    billed: Vec<(String, Metered)>,
}

impl AnalysisTurns for StopAfterOne {
    fn kept(&self) -> Option<String> {
        None
    }
    fn sending(&mut self, _most: Metered) -> Result<(), ProviderFailure> {
        Ok(())
    }
    fn answered(&mut self, model: &str, used: Metered, _keep: &str) -> Result<(), ProviderFailure> {
        self.billed.push((model.to_owned(), used));
        self.stopped.store(true, Ordering::Relaxed);
        Ok(())
    }
}

/// A 3-minute file watched by OpenAI, and once more stopped after its first
/// turn.
pub fn openai_video(run: &Run) -> anyhow::Result<()> {
    let key = run.key(Provider::OpenAi)?;
    let by = OpenAiVideoAnalyst::new(Arc::new(bardo_media::BundledFfmpeg::new()));
    let file = run.interview_cut("three-minutes.mp4", 0, 180)?;
    let request = analysis(AnalysisSource::Local(file), 180);
    let answer = run.take("openai-video", || by.analyse(key, &request).why())?;
    run.bill(
        Provider::OpenAi,
        &answer.model,
        answer.usage,
        "three minutes of a file watched",
    );
    run.keep_text("openai-video.json", &answer.text)?;
    let stopped = Arc::new(AtomicBool::new(false));
    let asked = stopped.clone();
    let stop = Stop::when(move || asked.load(Ordering::Relaxed));
    let mut turns = StopAfterOne {
        stopped,
        billed: Vec::new(),
    };
    // Another instruction: the guard refuses the same request twice.
    let request = AnalysisRequest {
        instructions: format!("{HOW_IT_IS_MADE} Say how it opens first."),
        ..request
    };
    if let Err(failure) = by.analyse_in_turns(key, &request, &stop, &mut turns) {
        run.note(&format!("stopped as asked: {:?}", failure.kind));
    }
    for (model, used) in turns.billed {
        run.bill(
            Provider::OpenAi,
            &model,
            used,
            "an analysis stopped after its first turn: only this turn is billed",
        );
    }
    Ok(())
}

pub fn gemini_sound(run: &Run) -> anyhow::Result<()> {
    let key = run.key(Provider::Gemini)?;
    let request = SpeechRequest {
        voice: VoiceRef::gemini("Kore", "Kore").why()?,
        model: NarrationModel::default(),
        presets: GenerationPresets::default(),
        text: NARRATION.into(),
        previous_text: None,
        next_text: None,
    };
    let part = run.take("gemini-speech-part", || {
        GeminiSpeech::new().read(key, &request).why()
    })?;
    run.bill(
        Provider::Gemini,
        &part.model,
        part.usage,
        "one part of narration",
    );
    run.listen("gemini-speech.wav", &part.audio)?;
    let minute = run.interview_sound("minute.mp3", 0, 60)?;
    let heard = run.take("gemini-transcribe-inline", || {
        GeminiTranscription::new()
            .transcribe(
                key,
                &TranscriptionRequest {
                    audio: &minute,
                    file_name: "minute.mp3",
                    language: Some("en"),
                    extras: TranscriptionExtras::default(),
                },
            )
            .why()
    })?;
    ensure!(!heard.words.is_empty(), "no word was heard");
    run.bill(
        Provider::Gemini,
        &heard.model,
        Metered::audio_seconds(60),
        "a minute heard",
    );
    let track = run.take("lyria-track", || {
        LyriaMusic::new()
            .compose(
                key,
                &MusicRequest {
                    prompt: "A curious, light orchestral bed for a story about an old coin. \
                             No vocals."
                        .into(),
                    length: 30 * SECOND,
                },
            )
            .why()
    })?;
    run.bill(
        Provider::Gemini,
        &track.model,
        Metered::tracks(1),
        "one track",
    );
    run.keep_text("lyria-structure.txt", &format!("{:#?}", track.structure))?;
    run.listen("lyria-track.mp3", &track.audio)
}

pub fn first_voice(run: &Run) -> anyhow::Result<VoiceRef> {
    let voices = ElevenLabsVoices::new()
        .voices(run.key(Provider::ElevenLabs)?)
        .why()?;
    voices
        .iter()
        .find(|voice| voice.category == VoiceCategory::Default)
        // Never a clone: it is somebody's own, and what a run makes is public.
        .or_else(|| {
            voices.iter().find(|voice| {
                ![VoiceCategory::Cloned, VoiceCategory::Professional].contains(&voice.category)
            })
        })
        .map(|voice| voice.reference.clone())
        .context("the ElevenLabs account has no voice but clones: add one from its library")
}

fn eleven_speech(voice: VoiceRef, model: NarrationModel, text: &str) -> SpeechRequest {
    SpeechRequest {
        voice,
        model,
        presets: GenerationPresets {
            stability: 60,
            similarity: 75,
            style: 35,
            speed: 95,
        },
        text: text.into(),
        previous_text: None,
        next_text: None,
    }
}

fn bill_speech(run: &Run, speech: &Speech, text: &str, what: &str) {
    if speech.billed.is_empty() {
        run.bill(
            Provider::ElevenLabs,
            &speech.model,
            Metered::characters(text.chars().count() as u64),
            what,
        );
    }
    for one in &speech.billed {
        run.bill(Provider::ElevenLabs, &one.model, one.usage, what);
    }
}

pub fn eleven_sound(run: &Run) -> anyhow::Result<()> {
    let key = run.key(Provider::ElevenLabs)?;
    let voice = first_voice(run)?;
    let said = "Hello, world. It is 1969.";
    let speech = run.take("elevenlabs-speech", || {
        ElevenLabsSpeech::new()
            .synthesize(
                key,
                &eleven_speech(voice.clone(), NarrationModel::MultilingualV2, said),
            )
            .why()
    })?;
    bill_speech(run, &speech, said, "one line of narration");
    run.keep_made("line.mp3", &speech.audio)?;
    run.take("elevenlabs-alignment", || {
        ElevenLabsAlignment::new()
            .align(
                key,
                &AlignmentRequest {
                    audio: &speech.audio,
                    file_name: "line.mp3",
                    text: said,
                },
            )
            .why()
    })?;
    run.bill(
        Provider::ElevenLabs,
        "forced_alignment",
        Metered::audio_seconds(3),
        "the line aligned",
    );
    let minute = run.interview_sound("minute.mp3", 0, 60)?;
    let heard = run.take("elevenlabs-transcription", || {
        ElevenLabsTranscription::new()
            .transcribe(
                key,
                &TranscriptionRequest {
                    audio: &minute,
                    file_name: "minute.mp3",
                    language: Some("en"),
                    extras: TranscriptionExtras {
                        speakers: true,
                        sounds: true,
                    },
                },
            )
            .why()
    })?;
    ensure!(!heard.words.is_empty(), "no word was heard");
    run.bill(
        Provider::ElevenLabs,
        &heard.model,
        Metered::audio_seconds(60),
        "a minute heard",
    );
    let track = run.take("elevenlabs-music", || {
        ElevenLabsMusic::new()
            .compose(
                key,
                &MusicRequest {
                    prompt: "A curious, light orchestral bed for a story about an old coin.".into(),
                    length: 30 * SECOND,
                },
            )
            .why()
    })?;
    run.bill(
        Provider::ElevenLabs,
        &track.model,
        Metered::audio_seconds(30),
        "30 seconds of music",
    );
    run.listen("elevenlabs-music.mp3", &track.audio)
}

/// A voice changed and cleaned: the run's own narration, never a person's.
pub fn eleven_change(run: &Run) -> anyhow::Result<()> {
    let key = run.key(Provider::ElevenLabs)?;
    let voice = first_voice(run)?;
    let line = run.made("line.mp3")?;
    let looped = run.ffmpeg_bytes(
        &line,
        "mp3",
        &["-af", "aloop=loop=-1:size=2e9", "-t", "30"],
        "mp3",
    )?;
    let asked = VoiceChangeRequest {
        audio: &looped,
        file_name: "capture.mp3",
    };
    let changed = run.take("elevenlabs-voice-change", || {
        ElevenLabsVoiceChanger::new()
            .change(key, &voice, GenerationPresets::default(), &asked)
            .why()
    })?;
    run.bill(
        Provider::ElevenLabs,
        &changed.model,
        Metered::audio_seconds(30),
        "30 seconds of voice changed",
    );
    run.listen("voice-changed.mp3", &changed.audio)?;
    let cleaned = run.take("elevenlabs-isolation", || {
        ElevenLabsVoiceIsolator::new().isolate(key, &asked).why()
    })?;
    run.bill(
        Provider::ElevenLabs,
        &cleaned.model,
        Metered::audio_seconds(30),
        "30 seconds of voice cleaned",
    );
    run.listen("voice-cleaned.mp3", &cleaned.audio)
}

/// Waits for a dub Bardo's way, asking as often as Bardo does.
pub fn eleven_dub(run: &Run) -> anyhow::Result<()> {
    let key = run.key(Provider::ElevenLabs)?;
    let by = ElevenLabsDubbing::new();
    let sound = run.interview_sound("dub.mp3", 96, 12)?;
    let dub = run.take("elevenlabs-dub", || {
        let order = by
            .order(
                key,
                &DubRequest {
                    audio: &sound,
                    file_name: "dub.mp3",
                    language: ContentLanguage::Portuguese,
                    reference: &run.tag("dub"),
                },
            )
            .why()?;
        run.in_flight("ElevenLabs dub", &order.project)?;
        let began = Instant::now();
        for looks in 0.. {
            match run.patiently(began, || by.look(key, &order))? {
                DubStanding::Done => break,
                DubStanding::Working => {
                    run.wait(began, by.wait(looks))?;
                }
                other => bail!("the dub came to {other:?}"),
            }
        }
        let made = run.patiently(began, || by.fetch(key, &order))?;
        run.landed(&order.project)?;
        if by.forget(key, &order).is_err() {
            run.note("the dub's project was not removed from the ElevenLabs account");
        }
        Ok(made)
    })?;
    run.bill(
        Provider::ElevenLabs,
        &dub.model,
        Metered::audio_seconds(12),
        "12 seconds dubbed",
    );
    run.listen("dub-pt.mp3", &dub.audio)
}

pub fn eleven_v4(run: &Run) -> anyhow::Result<()> {
    let key = run.key(Provider::ElevenLabs)?;
    let voices = ElevenLabsVoices::new().voices(key).why()?;
    let stock = first_voice(run)?;
    let mut parts = vec![
        ("v4-part-1.mp3", stock.clone(), NARRATION),
        (
            "v4-part-2.mp3",
            stock,
            "Would you know one if it turned up in your change? A magnet tells: steel sticks, \
             copper does not.",
        ),
    ];
    match voices
        .iter()
        .find(|voice| voice.category == VoiceCategory::Cloned)
    {
        Some(cloned) => parts.push((
            "v4-cloned.mp3",
            cloned.reference.clone(),
            "This is my own voice, on the newest model.",
        )),
        None => run.note("the account has no cloned voice: its sentence is left out"),
    }
    for (name, voice, said) in parts {
        let speech = ElevenLabsSpeech::new()
            .synthesize(key, &eleven_speech(voice, NarrationModel::V4, said))
            .why()?;
        bill_speech(run, &speech, said, "narration on Eleven v4");
        if name == "v4-cloned.mp3" {
            // Somebody's own voice: the files of a run are public, so what
            // stays is that every word was said, and when.
            run.keep_text("v4-cloned-heard.txt", &format!("{:#?}", speech.alignment))?;
        } else {
            run.listen(name, &speech.audio)?;
        }
    }
    Ok(())
}

#[allow(clippy::cast_precision_loss)]
fn usd(price: bardo_domain::Money) -> f64 {
    price.micros() as f64 / 1e6
}

/// Bills made seconds at the provider's own price when it gave one.
fn bill_quoted(
    run: &Run,
    provider: Provider,
    model: &str,
    seconds: u64,
    what: &str,
    quoted: Option<f64>,
) {
    let used = Metered::video_seconds(seconds);
    match quoted {
        Some(_) => run.bill_priced(provider, model, used, what, quoted),
        None => run.bill(provider, model, used, what),
    }
}

/// A clip from its first frame to its file.
struct Clip<'a> {
    by: &'a dyn ClipGenerator,
    model: &'a str,
    prompt: &'a str,
    first: Vec<u8>,
    seconds: u32,
    references: Vec<(ClipReferenceJob, &'a str, Vec<u8>)>,
    last: Option<Vec<u8>>,
}

fn frame(bytes: Vec<u8>) -> ClipImage {
    ClipImage {
        bytes,
        format: ImageFormat::Png,
    }
}

impl Clip<'_> {
    fn request(&self, key: &ApiKey) -> anyhow::Result<ClipRequest> {
        let stage = |bytes: &Vec<u8>| self.by.stage_image(key, &frame(bytes.clone())).why();
        let last = match &self.last {
            Some(bytes) => Some(LastFrame {
                image: stage(bytes)?,
                frame: frame(bytes.clone()),
            }),
            None => None,
        };
        let mut references = Vec::new();
        for (job, name, bytes) in &self.references {
            references.push(ClipReference {
                job: *job,
                name: (*name).to_owned(),
                image: stage(bytes)?,
                picture: Some(frame(bytes.clone())),
            });
        }
        Ok(ClipRequest {
            model: self.model.to_owned(),
            prompt: self.prompt.to_owned(),
            image: stage(&self.first)?,
            first_frame: frame(self.first.clone()),
            seconds: self.seconds,
            aspect: AspectRatio::Landscape,
            last,
            references,
            guide: None,
        })
    }

    fn make(&self, run: &Run) -> anyhow::Result<Vec<u8>> {
        let key = run.key(self.by.provider())?;
        let request = self.request(key)?;
        self.by.check_submit(key, &request).why()?;
        let quoted = if self.by.provider() == Provider::Higgsfield {
            let adapter = HiggsfieldClips::new();
            run.affords("a clip", || adapter.price_clip(key, &request).map(usd))?
        } else {
            None
        };
        let sent = self.by.submit(key, &request, &run.tag(self.model)).why()?;
        bill_quoted(
            run,
            self.by.provider(),
            self.model,
            u64::from(self.seconds),
            "one clip",
            quoted,
        );
        finished(run, self.by, &sent.handle)
    }
}

/// Waits for a clip and brings its file.
fn finished(run: &Run, by: &dyn ClipGenerator, handle: &ClipHandle) -> anyhow::Result<Vec<u8>> {
    let key = run.key(by.provider())?;
    run.in_flight(&format!("{:?} clip", by.provider()), &handle.0)?;
    let began = Instant::now();
    for polls in 0.. {
        match run.patiently(began, || by.status(key, handle))? {
            ClipStatus::Done { video } => {
                let made = run.patiently(began, || by.download(key, &video))?.bytes;
                run.landed(&handle.0)?;
                return Ok(made);
            }
            ClipStatus::Queued | ClipStatus::Running => run.wait(began, by.poll_delay(polls))?,
            ClipStatus::Failed(failure) | ClipStatus::Lost(failure) => {
                run.landed(&handle.0)?;
                return Err(failed(&failure));
            }
        }
    }
    unreachable!("the wait gives up first")
}

fn failed(failure: &ProviderFailure) -> anyhow::Error {
    anyhow!("the provider gave up: {:?}", failure.kind)
}

const TALKS: &str = "The presenter talks to the camera and gestures with one hand. Fixed camera, \
     one continuous shot.";

pub fn higgsfield_clip(run: &Run) -> anyhow::Result<()> {
    let adapter = HiggsfieldClips::new();
    // The same type makes takes: as clips, its calls are the clips' own.
    let by: &dyn ClipGenerator = &adapter;
    let key = run.key(Provider::Higgsfield)?;
    let clip = Clip {
        by,
        model: bardo_ai::higgsfield::DEFAULT_MODEL,
        prompt: TALKS,
        first: run.made("presenter.png")?,
        seconds: 5,
        references: Vec::new(),
        last: None,
    };
    // The upload and the price are recordings of their own.
    let image = run.take("higgsfield-picture-upload", || {
        by.stage_image(key, &frame(clip.first.clone())).why()
    })?;
    let request = ClipRequest {
        model: clip.model.into(),
        prompt: clip.prompt.into(),
        image,
        first_frame: frame(clip.first.clone()),
        seconds: clip.seconds,
        aspect: AspectRatio::Landscape,
        last: None,
        references: Vec::new(),
        guide: None,
    };
    let quoted = run.affords("the clip", || adapter.price_clip(key, &request).map(usd))?;
    let video = run.take_apart(
        "higgsfield-clip",
        "/estimate/",
        "higgsfield-clip-estimate",
        || {
            let sent = by.submit(key, &request, &run.tag("clip")).why()?;
            bill_quoted(run, Provider::Higgsfield, clip.model, 5, "one clip", quoted);
            finished(run, by, &sent.handle)
        },
    )?;
    run.keep_made("talks.mp4", &video)
}

pub fn higgsfield_cancelled(run: &Run) -> anyhow::Result<()> {
    let adapter = HiggsfieldClips::new();
    // The same type makes takes: as clips, its calls are the clips' own.
    let by: &dyn ClipGenerator = &adapter;
    let key = run.key(Provider::Higgsfield)?;
    let clip = Clip {
        by,
        model: bardo_ai::higgsfield::DEFAULT_MODEL,
        prompt: "The presenter waves once. Fixed camera.",
        first: run.made("presenter.png")?,
        seconds: 3,
        references: Vec::new(),
        last: None,
    };
    let request = clip.request(key)?;
    let quoted = run.affords("the clip to cancel", || {
        adapter.price_clip(key, &request).map(usd)
    })?;
    run.take_apart("higgsfield-clip-cancelled", "/estimate/", "", || {
        let sent = by.submit(key, &request, &run.tag("cancelled")).why()?;
        run.in_flight("Higgsfield clip to cancel", &sent.handle.0)?;
        // As the app does: it looks once, and it is still in the queue.
        let began = Instant::now();
        run.patiently(began, || by.status(key, &sent.handle))?;
        let cancelled = run.patiently(began, || by.cancel(key, &sent.handle))?;
        let what = match cancelled {
            RequestCancel::Cancelled => "a clip cancelled in the queue: nothing is billed",
            RequestCancel::Kept => "a clip that had started when it was cancelled: billed whole",
        };
        let kept = cancelled == RequestCancel::Kept;
        bill_quoted(
            run,
            Provider::Higgsfield,
            clip.model,
            if kept { 3 } else { 0 },
            what,
            quoted.filter(|_| kept),
        );
        run.patiently(began, || by.status(key, &sent.handle))?;
        run.landed(&sent.handle.0)
    })
}

fn take_request(
    model: &str,
    step: TakeStep,
    resolution: Option<&str>,
    video: StagedFile,
    look: StagedFile,
) -> TakeRequest {
    TakeRequest {
        model: model.into(),
        step,
        resolution: resolution.map(str::to_owned),
        prompt: "The lighthouse keeper of the picture talks to the camera.".into(),
        video,
        look,
        draft_task: None,
        video_link: None,
        look_bytes: None,
    }
}

fn taken(
    run: &Run,
    by: &dyn TakeGenerator,
    request: &TakeRequest,
    seconds: u64,
    what: &str,
    quoted: Option<f64>,
) -> anyhow::Result<Vec<u8>> {
    let key = run.key(by.provider())?;
    let priced = by
        .models()
        .iter()
        .find(|model| model.id.model() == request.model)
        .map(|model| model.priced_model(request.step).to_owned())
        .context("the take's model is not offered")?;
    let handle = by
        .submit(key, request, &run.tag(&format!("{what} {priced}")))
        .why()?;
    bill_quoted(run, by.provider(), &priced, seconds, what, quoted);
    run.in_flight(&format!("{:?} take", by.provider()), &handle.0)?;
    let began = Instant::now();
    for polls in 0.. {
        match run.patiently(began, || by.status(key, &handle))? {
            TakeStatus::Done(done) => {
                let made = run
                    .patiently(began, || by.download(key, &done.video))?
                    .bytes;
                run.landed(&handle.0)?;
                return Ok(made);
            }
            TakeStatus::Queued | TakeStatus::Running => run.wait(began, by.poll_delay(polls))?,
            TakeStatus::Failed(failure) => {
                run.landed(&handle.0)?;
                return Err(failed(&failure));
            }
        }
    }
    unreachable!("the wait gives up first")
}

/// The performance is the run's own clip of the made-up presenter.
fn performance(run: &Run) -> anyhow::Result<Vec<u8>> {
    let talks = run.made("talks.mp4")?;
    run.ffmpeg_bytes(
        &talks,
        "mp4",
        &["-t", "3.2", "-r", "30", "-an", "-pix_fmt", "yuv420p"],
        "mp4",
    )
}

pub fn higgsfield_take(run: &Run) -> anyhow::Result<()> {
    let by = HiggsfieldTakes::new();
    let key = run.key(Provider::Higgsfield)?;
    let performed = performance(run)?;
    let video = run.take("higgsfield-video-upload", || {
        by.stage(
            key,
            TakeInput {
                bytes: &performed,
                mime: "video/mp4",
            },
        )
        .why()
    })?;
    let look = stage_look(run, &by)?;
    let request = take_request(
        bardo_ai::higgsfield::DEFAULT_TAKE_MODEL,
        TakeStep::Final,
        None,
        video,
        look,
    );
    let quote = run.take("higgsfield-take-estimate", || Ok(by.quote(key, &request)))?;
    let quoted = run.affords("the take", || {
        quote.or_else(|| by.quote(key, &request)).map(usd)
    })?;
    let made = run.take("higgsfield-take", || {
        taken(run, &by, &request, 4, "one take", quoted)
    })?;
    run.keep("higgsfield-take.mp4", &made)
}

fn stage_look(run: &Run, by: &dyn TakeGenerator) -> anyhow::Result<StagedFile> {
    by.stage(
        run.key(by.provider())?,
        TakeInput {
            bytes: &run.made("look.png")?,
            mime: "image/png",
        },
    )
    .why()
}

/// A shot fixed on a motion guide: a 480p draft, then its final at 1080p.
pub fn higgsfield_guided(run: &Run) -> anyhow::Result<()> {
    let by = HiggsfieldTakes::new();
    let key = run.key(Provider::Higgsfield)?;
    let guide = run.motion_guide()?;
    let video = by
        .stage(
            key,
            TakeInput {
                bytes: &guide,
                mime: "video/mp4",
            },
        )
        .why()?;
    let look = stage_look(run, &by)?;
    for (step, resolution, name, what) in [
        (
            TakeStep::Draft,
            "480p",
            "guided-draft.mp4",
            "a draft on a guide",
        ),
        (
            TakeStep::Final,
            "1080p",
            "guided-final.mp4",
            "its final, a new take",
        ),
    ] {
        let request = take_request(
            bardo_ai::higgsfield::SEEDANCE_VIDEO_EDIT,
            step,
            Some(resolution),
            video.clone(),
            look.clone(),
        );
        let quoted = run.affords(what, || by.quote(key, &request).map(usd))?;
        let made = taken(run, &by, &request, 4, what, quoted)?;
        run.keep(name, &made)?;
    }
    Ok(())
}

fn references(run: &Run) -> anyhow::Result<Vec<(ClipReferenceJob, &'static str, Vec<u8>)>> {
    Ok(vec![
        (
            ClipReferenceJob::Person,
            "the keeper",
            run.made("look.png")?,
        ),
        (ClipReferenceJob::Object, "the coin", run.made("coin.png")?),
    ])
}

const WITH_REFERENCES: &str = "The keeper of the reference holds up the coin and smiles. Slow \
     push in, one continuous shot.";

fn clip_with(
    run: &Run,
    by: &dyn ClipGenerator,
    model: &str,
    seconds: u32,
    few: usize,
    name: &str,
) -> anyhow::Result<()> {
    let mut references = references(run)?;
    references.truncate(few);
    let made = Clip {
        by,
        model,
        prompt: WITH_REFERENCES,
        first: run.made("coin.png")?,
        seconds,
        references,
        last: None,
    }
    .make(run)?;
    run.keep(name, &made)
}

pub fn higgsfield_references(run: &Run) -> anyhow::Result<()> {
    clip_with(
        run,
        &HiggsfieldClips::new(),
        "kling-video/o3/image-reference",
        3,
        2,
        "o3-references.mp4",
    )
}

pub fn higgsfield_kling4(run: &Run) -> anyhow::Result<()> {
    clip_with(
        run,
        &HiggsfieldClips::new(),
        "kling-video/v4.0/720p",
        3,
        2,
        "higgsfield-kling-4.mp4",
    )
}

pub fn kling_clip(run: &Run) -> anyhow::Result<()> {
    let by = KlingClips::new();
    let made = run.take("kling-clip", || {
        Clip {
            by: &by,
            model: bardo_ai::kling::DEFAULT_MODEL,
            prompt: TALKS,
            first: run.made("presenter.png")?,
            seconds: 5,
            references: Vec::new(),
            last: None,
        }
        .make(run)
    })?;
    run.keep("kling-clip.mp4", &made)
}

pub fn kling_references(run: &Run) -> anyhow::Result<()> {
    let by = KlingClips::new();
    run.take("kling-clip-references", || {
        clip_with(run, &by, "kling-3.0-omni/720p", 5, 1, "omni-720p.mp4")
    })?;
    clip_with(run, &by, "kling-3.0-omni/1080p", 5, 1, "omni-1080p.mp4")
}

pub fn kling_take(run: &Run) -> anyhow::Result<()> {
    let by = KlingTakes::new();
    let performed = performance(run)?;
    // Kling reads the recording by a link: Bardo puts it in Higgsfield's
    // storage, which costs nothing.
    let storage = HiggsfieldTakes::new();
    let store = run.key(Provider::Higgsfield)?;
    let video = storage
        .stage(
            store,
            TakeInput {
                bytes: &performed,
                mime: "video/mp4",
            },
        )
        .why()?;
    let link = storage.link(store, &video).why()?;
    let look = run.made("look.png")?;
    let request = TakeRequest {
        video_link: Some(link),
        look_bytes: Some(look),
        ..take_request(
            bardo_ai::kling_takes::TAKE_MODEL_720P,
            TakeStep::Final,
            None,
            video,
            StagedFile("inline:look".into()),
        )
    };
    let made = run.take("kling-take", || {
        taken(run, &by, &request, 4, "one take", None)
    })?;
    run.keep("kling-take.mp4", &made)
}

/// On the Flagship package, which no other model draws from.
pub fn kling_4(run: &Run) -> anyhow::Result<()> {
    let by = KlingClips::new();
    clip_with(run, &by, "kling-4.0-flash/720p", 3, 1, "kling-4-flash.mp4")?;
    let made = Clip {
        by: &by,
        model: "kling-4.0/720p",
        prompt: "The keeper raises the coin to the camera.",
        first: run.made("look.png")?,
        seconds: 3,
        references: Vec::new(),
        last: Some(run.made("coin.png")?),
    }
    .make(run)?;
    run.keep("kling-4-last-frame.mp4", &made)
}

pub fn omni_clip(run: &Run) -> anyhow::Result<()> {
    let by = GoogleClips::new();
    let made = run.take("omni-clip", || {
        Clip {
            by: &by,
            model: bardo_ai::google_clips::DEFAULT_MODEL,
            prompt: TALKS,
            first: run.made("presenter.png")?,
            seconds: 4,
            references: Vec::new(),
            last: None,
        }
        .make(run)
    })?;
    run.keep_made("omni.mp4", &made)
}

/// The run's own Omni clip, changed and then extended.
pub fn omni_edits(run: &Run) -> anyhow::Result<()> {
    let by = GoogleClips::new();
    let key = run.key(Provider::Gemini)?;
    let model = bardo_ai::google_clips::DEFAULT_MODEL;
    let clip = ClipVideo {
        bytes: run.made("omni.mp4")?,
    };
    let edit = ClipEditRequest {
        model: model.into(),
        instruction: "Make the raincoat red.".into(),
        video: by.stage_video(key, &clip).why()?,
        clip: clip.clone(),
        aspect: AspectRatio::Landscape,
        seconds: 4,
    };
    let sent = by.submit_edit(key, &edit, &run.tag("omni edit")).why()?;
    run.bill(
        Provider::Gemini,
        model,
        Metered::video_seconds(4),
        "a clip changed",
    );
    let made = finished(run, &by, &sent.handle)?;
    run.keep("omni-edit.mp4", &made)?;
    let extend = ClipExtendRequest {
        model: model.into(),
        prompt: "The presenter nods and looks out of the window.".into(),
        video: by.stage_video_to_extend(key, &clip).why()?,
        seconds: 3,
        aspect: AspectRatio::Landscape,
    };
    let sent = by
        .submit_extend(key, &extend, &run.tag("omni extend"))
        .why()?;
    let made = finished(run, &by, &sent.handle)?;
    let billed = by.billed_seconds(key, model, &sent.handle).why()?;
    run.bill(
        Provider::Gemini,
        model,
        Metered::video_seconds(u64::from(billed.unwrap_or(7))),
        "a clip extended by 3 s: Google may bill what it was given too",
    );
    run.keep("omni-extend.mp4", &made)
}
