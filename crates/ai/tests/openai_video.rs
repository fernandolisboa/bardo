//! Video analysis by OpenAI with client reads, against recorded multi-turn
//! answers (see `fixtures/openai/README.md`). No test calls OpenAI or runs
//! ffmpeg: the copy is read by a stand-in reader.

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bardo_ai::OpenAiVideoAnalyst;
use bardo_ai::openai::RESPONSES_URL;
use bardo_ai::openai_video::{MODEL, READ_TURNS, VIDEO_ID, ceiling};
use bardo_domain::{
    AnalysisRequest, AnalysisSource, AnalysisTurns, ApiKey, Excerpt, FramesRead, LocalVideo,
    Metered, Provider, ProviderFailure, ProviderFailureKind, ReadFrame, Stop, VideoAnalyst,
    VideoReadError, VideoReader,
};
use common::{Scripted, fixture, recording_sleeper};
use serde_json::{Value, json};

const KEY: &str = "sk-proj-test-key-0001";
const COPY: &str = "C:/Users/someone/AppData/Local/Temp/bardo-analysis-x/excerpt.mp4";

fn key() -> ApiKey {
    ApiKey::parse(Provider::OpenAi, KEY).unwrap()
}

fn request() -> AnalysisRequest {
    AnalysisRequest {
        source: AnalysisSource::Local(PathBuf::from(COPY)),
        excerpt: Excerpt {
            start: Duration::ZERO,
            length: Duration::from_secs(600),
        },
        instructions: "You watch one video and describe how it is made.".into(),
        schema: r#"{"type":"object","properties":{"subject":{"type":"string"}},"required":["subject"],"additionalProperties":false}"#.into(),
        answer_tokens: 8_000,
    }
}

/// A copy of ten minutes, 640 × 360 at two frames a second, with sound.
#[derive(Default)]
struct StandInReader {
    silent: bool,
    reads: Mutex<Vec<String>>,
}

impl VideoReader for StandInReader {
    fn video(&self, path: &Path) -> Result<LocalVideo, VideoReadError> {
        assert_eq!(path, Path::new(COPY));
        Ok(LocalVideo {
            length: Duration::from_secs(600),
            width: 640,
            height: 360,
            fps: 2.0,
            has_sound: !self.silent,
        })
    }

    fn frames(&self, _path: &Path, read: &FramesRead) -> Result<Vec<ReadFrame>, VideoReadError> {
        self.reads.lock().unwrap().push(format!(
            "frames {}-{} at {} {}x{}",
            read.start.as_secs_f64(),
            read.end.as_secs_f64(),
            read.fps,
            read.width,
            read.height
        ));
        Ok(read
            .times()
            .into_iter()
            .map(|at| ReadFrame {
                at,
                jpeg: vec![0xFF, 0xD8, at.as_secs() as u8, 0xFF, 0xD9],
            })
            .collect())
    }

    fn sound(
        &self,
        _path: &Path,
        start: Duration,
        end: Duration,
    ) -> Result<Vec<u8>, VideoReadError> {
        self.reads
            .lock()
            .unwrap()
            .push(format!("sound {}-{}", start.as_secs(), end.as_secs()));
        Ok(b"RIFF-wav".to_vec())
    }
}

/// What the analysis told of its turns.
#[derive(Default)]
struct Followed {
    kept: Option<String>,
    sending: Vec<Metered>,
    answered: Vec<(String, Metered)>,
    last_kept: Option<String>,
    stop_after: Option<(usize, Arc<AtomicBool>)>,
}

impl AnalysisTurns for Followed {
    fn kept(&self) -> Option<String> {
        self.kept.clone()
    }

    fn sending(&mut self, most: Metered) -> Result<(), ProviderFailure> {
        self.sending.push(most);
        Ok(())
    }

    fn answered(&mut self, model: &str, used: Metered, keep: &str) -> Result<(), ProviderFailure> {
        self.answered.push((model.to_owned(), used));
        self.last_kept = Some(keep.to_owned());
        if let Some((after, stop)) = &self.stop_after
            && self.answered.len() == *after
        {
            stop.store(true, Ordering::SeqCst);
        }
        Ok(())
    }
}

fn analyst(answers: &[&str], reader: Arc<StandInReader>) -> OpenAiVideoAnalyst<Scripted> {
    let answers = answers.iter().map(|name| fixture("openai", name)).collect();
    let (sleeper, _) = recording_sleeper();
    OpenAiVideoAnalyst::with_transport(Scripted::new(answers), reader).with_sleeper(sleeper)
}

fn outputs(body: &Value) -> Vec<Value> {
    body["input"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|item| item["type"] == "video_read_call_output")
        .cloned()
        .collect()
}

#[test]
fn an_analysis_reads_the_copy_turn_by_turn_and_answers() {
    let reader = Arc::new(StandInReader::default());
    let openai = analyst(
        &["video-metadata", "video-read", "video-answer"],
        Arc::clone(&reader),
    );
    let mut turns = Followed::default();
    let answer = openai
        .analyse_in_turns(&key(), &request(), &Stop::never(), &mut turns)
        .unwrap();

    assert_eq!(answer.text, r#"{"subject": "a recorded answer"}"#);
    assert_eq!(answer.model, "gpt-6.3-astra-2026-12-01");
    assert_eq!(
        answer.usage,
        Metered {
            input_tokens: 2100 + 2600 + 4800,
            output_tokens: 180 + 240 + 900,
            ..Metered::default()
        }
    );
    // Each turn was told before the next left, and none passed its most.
    assert_eq!(turns.sending.len(), 3);
    assert_eq!(turns.answered.len(), 3);
    for ((_, used), most) in turns.answered.iter().zip(&turns.sending) {
        assert!(used.input_tokens <= most.input_tokens);
        assert!(used.output_tokens <= most.output_tokens);
    }
    assert_eq!(
        *reader.reads.lock().unwrap(),
        ["frames 0-3 at 1 320x180", "sound 0-3"]
    );

    let sent = openai.transport().sent();
    assert_eq!(sent.len(), 3);
    for (turn, request) in sent.iter().enumerate() {
        assert_eq!(request.url, RESPONSES_URL);
        assert_eq!(
            request.header("authorization"),
            Some(format!("Bearer {KEY}").as_str())
        );
        let body = &request.body;
        // The same model, tools and rules every turn.
        assert_eq!(body["model"], MODEL);
        assert_eq!(
            body["tools"],
            json!([{"type": "video_read", "execution": "client"}])
        );
        assert_eq!(body["tool_choice"], "auto", "turn {turn}");
        assert_eq!(body["parallel_tool_calls"], false);
        assert_eq!(body["store"], false);
        assert_eq!(body["include"], json!(["reasoning.encrypted_content"]));
        assert_eq!(body["max_output_tokens"], 8_000);
        assert_eq!(body["text"]["format"]["type"], "json_schema");
        assert_eq!(
            body["input"][0]["content"][0],
            json!({"type": "input_video_reference", "execution": "client", "video_id": VIDEO_ID})
        );
        // The file's name never leaves.
        assert!(!body.to_string().contains("excerpt.mp4"));
        assert!(!body.to_string().contains("someone"));
    }
    // The second turn carries the first's items verbatim and the
    // metadata, the third the read's frames in order and its sound.
    let second = &sent[1].body;
    assert_eq!(
        second["input"][1]["encrypted_content"],
        "gAAAAB-encrypted-1"
    );
    assert_eq!(second["input"][2]["type"], "video_read_call");
    let metadata = &outputs(second)[0];
    assert_eq!(metadata["call_id"], "call_video1");
    assert_eq!(metadata["execution"], "client");
    assert_eq!(metadata["output"][0]["duration_seconds"], 600.0);
    assert_eq!(metadata["output"][0]["has_audio"], true);
    let third = &sent[2].body;
    let read = &outputs(third)[1];
    assert_eq!(read["call_id"], "call_video2");
    assert_eq!(read["status"], "completed");
    let parts = read["output"].as_array().unwrap();
    let times: Vec<f64> = parts
        .iter()
        .filter(|part| part["type"] == "input_image")
        .map(|part| part["timestamp_seconds"].as_f64().unwrap())
        .collect();
    assert_eq!(times, [0.0, 1.0, 2.0]);
    assert!(
        parts[0]["image_url"]
            .as_str()
            .unwrap()
            .starts_with("data:image/jpeg;base64,")
    );
    assert_eq!(parts[3]["type"], "input_audio");
    assert_eq!(parts[3]["start_seconds"], 0.0);
    assert!(
        parts[3]["audio_url"]
            .as_str()
            .unwrap()
            .starts_with("data:audio/wav;base64,")
    );
    // `compression` and every field of the call are kept on replay.
    assert_eq!(third["input"][5]["compression"], "jpeg");
}

#[test]
fn a_read_past_the_budget_is_refused_in_words_and_the_model_answers() {
    let reader = Arc::new(StandInReader::default());
    let openai = analyst(&["video-greedy", "video-answer"], Arc::clone(&reader));
    openai.analyse(&key(), &request()).unwrap();

    assert!(reader.reads.lock().unwrap().is_empty(), "nothing was read");
    let sent = openai.transport().sent();
    let refused = &outputs(&sent[1].body)[0];
    assert_eq!(refused["call_id"], "call_video3");
    assert_eq!(refused["status"], "completed");
    let why = refused["output"].as_str().unwrap();
    assert!(why.starts_with("Not read:"), "{why}");
    assert!(why.contains("answer from what you have read"));
}

#[test]
fn after_the_turn_cap_the_closing_turn_must_answer() {
    let names: Vec<String> = (11..11 + READ_TURNS)
        .map(|n| format!("video-read-{n}"))
        .chain(["video-answer".to_owned()])
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let openai = analyst(&names, Arc::new(StandInReader::default()));
    let mut turns = Followed::default();
    openai
        .analyse_in_turns(&key(), &request(), &Stop::never(), &mut turns)
        .unwrap();

    let sent = openai.transport().sent();
    assert_eq!(sent.len(), READ_TURNS as usize + 1);
    for read in &sent[..READ_TURNS as usize] {
        assert_eq!(read.body["tool_choice"], "auto");
    }
    let closing = &sent[READ_TURNS as usize].body;
    assert_eq!(closing["tool_choice"], "none");
    // The same tools, so the model can still name them in its history.
    assert_eq!(closing["tools"], sent[0].body["tools"]);
    assert_eq!(closing["max_output_tokens"], 8_000);
    // The last read was served before the closing turn.
    assert_eq!(outputs(closing).len(), READ_TURNS as usize);

    // Everything the run could use is under the estimate's ceiling.
    let most: Metered = turns
        .sending
        .iter()
        .fold(Metered::default(), |mut sum, most| {
            sum.input_tokens += most.input_tokens;
            sum.output_tokens += most.output_tokens;
            sum
        });
    assert_eq!(most, ceiling(&request()));
}

#[test]
fn a_closing_turn_that_reads_again_fails_billed() {
    let names: Vec<String> = (11..=11 + READ_TURNS)
        .map(|n| format!("video-read-{n}"))
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    let openai = analyst(&names, Arc::new(StandInReader::default()));
    let failure = openai.analyse(&key(), &request()).unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unexpected);
    assert!(failure.billed.is_some());
}

#[test]
fn a_stop_before_the_first_turn_sends_nothing() {
    let openai = analyst(&["video-answer"], Arc::new(StandInReader::default()));
    let failure = openai
        .analyse_until(&key(), &request(), &Stop::when(|| true))
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::Unreachable);
    assert!(failure.billed.is_none());
    assert!(openai.transport().sent().is_empty());
}

#[test]
fn a_stop_half_way_closes_the_reading_with_an_answer_that_is_kept() {
    let stop = Arc::new(AtomicBool::new(false));
    let asked = Arc::clone(&stop);
    let openai = analyst(
        &["video-metadata", "video-answer"],
        Arc::new(StandInReader::default()),
    );
    let mut turns = Followed {
        stop_after: Some((1, Arc::clone(&stop))),
        ..Followed::default()
    };
    let answer = openai
        .analyse_in_turns(
            &key(),
            &request(),
            &Stop::when(move || asked.load(Ordering::SeqCst)),
            &mut turns,
        )
        .unwrap();
    assert_eq!(answer.text, r#"{"subject": "a recorded answer"}"#);
    let sent = openai.transport().sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[1].body["tool_choice"], "none");
    // The read asked before the stop is still answered.
    assert_eq!(outputs(&sent[1].body).len(), 1);
}

#[test]
fn a_job_goes_on_from_the_last_answered_turn_and_pays_for_none_twice() {
    // The first run: two turns answered, then the third's answer is lost.
    let reader = Arc::new(StandInReader::default());
    let first = analyst(
        &["video-metadata", "video-read", "video-dropped"],
        Arc::clone(&reader),
    );
    let mut turns = Followed::default();
    let failure = first
        .analyse_in_turns(&key(), &request(), &Stop::never(), &mut turns)
        .unwrap_err();
    assert_eq!(failure.kind, ProviderFailureKind::AnswerLost);
    // Lost on its way: recorded at the most the turn could use.
    let billed = failure.billed.as_ref().unwrap();
    assert_eq!(billed.usage, turns.sending[2]);
    let kept = turns.last_kept.clone().unwrap();

    // The next run is handed what was kept: it reads the copy again for
    // the served read and sends the third turn only.
    let reader = Arc::new(StandInReader::default());
    let again = analyst(&["video-answer"], Arc::clone(&reader));
    let mut turns = Followed {
        kept: Some(kept),
        ..Followed::default()
    };
    let answer = again
        .analyse_in_turns(&key(), &request(), &Stop::never(), &mut turns)
        .unwrap();
    assert_eq!(answer.usage.input_tokens, 4800, "only the new turn");
    let sent = again.transport().sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].body["input"],
        first.transport().sent()[2].body["input"]
    );
    assert_eq!(reader.reads.lock().unwrap().len(), 2);
}

#[test]
fn a_kept_run_after_a_stop_goes_on_with_the_closing_turn() {
    let openai = analyst(
        &["video-metadata", "video-dropped"],
        Arc::new(StandInReader::default()),
    );
    let mut turns = Followed::default();
    // The analysis fails after one turn; what it kept is enough to close
    // it on a stop.
    let _ = openai.analyse_in_turns(&key(), &request(), &Stop::never(), &mut turns);
    let again = analyst(&["video-answer"], Arc::new(StandInReader::default()));
    let mut resumed = Followed {
        kept: turns.last_kept.clone(),
        ..Followed::default()
    };
    again
        .analyse_in_turns(&key(), &request(), &Stop::when(|| true), &mut resumed)
        .unwrap();
    assert_eq!(again.transport().sent()[0].body["tool_choice"], "none");
}

#[test]
fn a_second_call_in_one_turn_is_told_to_wait() {
    let openai = analyst(
        &["video-two-calls", "video-answer"],
        Arc::new(StandInReader::default()),
    );
    openai.analyse(&key(), &request()).unwrap();
    let served = outputs(&openai.transport().sent()[1].body);
    assert_eq!(served.len(), 2);
    assert!(served[0]["output"].is_array());
    assert_eq!(served[1]["call_id"], "call_video5");
    assert!(
        served[1]["output"]
            .as_str()
            .unwrap()
            .contains("one read a turn")
    );
}

#[test]
fn a_silent_copy_answers_a_read_with_frames_only() {
    let reader = Arc::new(StandInReader {
        silent: true,
        ..StandInReader::default()
    });
    let openai = analyst(&["video-read", "video-answer"], Arc::clone(&reader));
    openai.analyse(&key(), &request()).unwrap();
    assert_eq!(*reader.reads.lock().unwrap(), ["frames 0-3 at 1 320x180"]);
}

#[test]
fn each_failure_reads_as_openai_s() {
    let fails = |names: &[&str]| {
        analyst(names, Arc::new(StandInReader::default()))
            .analyse(&key(), &request())
            .unwrap_err()
    };
    let too_large = fails(&["video-read", "video-audio-too-large"]);
    assert_eq!(too_large.kind, ProviderFailureKind::Unexpected);
    assert!(too_large.detail.contains("sound"), "{}", too_large.detail);
    assert!(too_large.billed.is_none());

    let cut = fails(&["video-cut"]);
    assert_eq!(cut.kind, ProviderFailureKind::Unexpected);
    assert_eq!(cut.billed.as_ref().unwrap().usage.output_tokens, 8000);

    assert_eq!(
        fails(&["responses-rejected"]).kind,
        ProviderFailureKind::Rejected
    );
    let credits = fails(&["responses-credit-exhausted"]);
    assert_eq!(credits.kind, ProviderFailureKind::LimitReached);
    assert_eq!(
        fails(&["responses-refusal"]).kind,
        ProviderFailureKind::Declined
    );
}

#[test]
fn only_a_local_source_is_read() {
    let openai = analyst(&[], Arc::new(StandInReader::default()));
    assert!(openai.reads_locally());
    let mut staged = request();
    staged.source = AnalysisSource::Staged(bardo_domain::StagedSource {
        name: "files/abc".into(),
        mime: "video/mp4".into(),
    });
    assert!(openai.analyse(&key(), &staged).is_err());
    assert!(openai.transport().sent().is_empty());
}

#[test]
fn a_read_turn_that_runs_out_of_room_is_paid_and_the_next_turn_closes() {
    let openai = analyst(
        &["video-ran-out", "video-answer"],
        Arc::new(StandInReader::default()),
    );
    let mut turns = Followed::default();
    let answer = openai
        .analyse_in_turns(&key(), &request(), &Stop::never(), &mut turns)
        .unwrap();
    assert_eq!(answer.text, r#"{"subject": "a recorded answer"}"#);
    // Both turns are paid and recorded; the second must answer.
    assert_eq!(turns.answered.len(), 2);
    let sent = openai.transport().sent();
    assert_eq!(sent[1].body["tool_choice"], "none");
    // A read turn has the answer's room too, so it may answer at once.
    assert_eq!(sent[0].body["max_output_tokens"], 8_000);
}

#[test]
fn a_run_whose_answer_was_kept_returns_it_and_sends_nothing() {
    let first = analyst(&["video-answer"], Arc::new(StandInReader::default()));
    let mut turns = Followed::default();
    first
        .analyse_in_turns(&key(), &request(), &Stop::never(), &mut turns)
        .unwrap();
    let again = analyst(&[], Arc::new(StandInReader::default()));
    let mut resumed = Followed {
        kept: turns.last_kept.clone(),
        ..Followed::default()
    };
    let answer = again
        .analyse_in_turns(&key(), &request(), &Stop::never(), &mut resumed)
        .unwrap();
    assert_eq!(answer.text, r#"{"subject": "a recorded answer"}"#);
    assert_eq!(answer.usage, Metered::default());
    assert!(again.transport().sent().is_empty());
    assert!(resumed.sending.is_empty());
}
