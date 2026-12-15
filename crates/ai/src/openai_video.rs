//! Video analysis by OpenAI's GPT-6.3 Astra with **client reads** (#588,
//! `docs/spec/openai-and-google.md`, *Video analysis by OpenAI*, ADR-0052
//! amendment).
//!
//! Nothing is uploaded. The analysis copy stays on the computer and the
//! model reads it through the `video_read` tool executed by Bardo: each
//! `video_read_call` names a stretch, the kinds wanted (frames, sound) and
//! the frames' rate, size and crop, and Bardo answers it with frames as
//! inline JPEG and sound as inline WAV, read by the [`VideoReader`] it is
//! handed, so this crate never runs ffmpeg.
//!
//! What a read may take is Bardo's to decide: a read is served only within
//! the copy, up to its frame rate and size, and within the **read budget**
//! (input tokens handed over); any other gets OpenAI's documented answer
//! for a read the app cannot fulfil, a plain `output` string saying what
//! it may ask instead. Read turns have a **cap**; the turn after the cap,
//! after the budget is spent, or after a stop is the **closing turn**,
//! with `tool_choice: "none"`, which makes the model answer. So the paid
//! turns always end in an answer, and the most a run can use (the
//! **ceiling**) is a sum known before it starts.
//!
//! Each turn sends the whole history again, with the same model, tools,
//! instructions and format, with `store: false` and the reasoning kept as
//! encrypted content (`include: ["reasoning.encrypted_content"]`), and
//! `parallel_tool_calls: false`, so the budget is checked between reads.
//! A call past the first of a turn is answered with a short refusal.
//!
//! Each answered turn is told to the caller before the next leaves, with
//! what to keep to go on from it ([`AnalysisTurns`]): the model's output
//! items as they came and, for each read served, what was read, never the
//! bytes, which are read again from the copy when a job goes on.
//!
//! The protocol's shapes are those of OpenAI's video understanding guide
//! as read on 2026-12-15; the real-key checks on the QA pass confirm them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    AnalysisAnswer, AnalysisRequest, AnalysisSource, AnalysisTurns, ApiKey, Crop, FramesRead,
    LocalVideo, Metered, Provider, ProviderFailure, ProviderFailureKind, StagedSource, Staging,
    Stop, UnfollowedTurns, VideoAnalyst, VideoFile, VideoReader,
};
use base64::Engine as _;
use serde_json::{Value, json};

use crate::http::{HttpRequest, Transport, UreqTransport};
use crate::idle::Watched;
use crate::openai::{
    Answered, OpenAiTextGenerator, RESPONSES_URL, error_code, read_answer, refused, send_paid,
    unexpected,
};
use crate::openai_stream::{StreamEnd, StreamedAnswer};
use crate::retry::{Backoff, Sleeper, thread_sleeper};

/// The one OpenAI model that reads video.
pub const MODEL: &str = "gpt-6.3-astra";
/// The input tokens of frames and sound one analysis may hand over.
pub const READ_BUDGET_TOKENS: u64 = 56_000;
/// The turns that may read; the one after them answers.
pub const READ_TURNS: u32 = 4;
/// The room of a read turn's output, reasoning included.
pub const READ_TURN_OUTPUT_TOKENS: u64 = 4_000;
/// What a second of sound is billed as (OpenAI's pricing page).
pub const SOUND_TOKENS_PER_SECOND: u64 = 20;
/// The input a request may take before it is billed at the long-context
/// rate (US$ 16 in and 60 out, against 8 and 40).
pub const LONG_CONTEXT_FROM: u64 = 272_000;
/// The most decoded sound a request takes (64 MiB), as seconds of the
/// WAV served, with a margin for the headers.
pub const MAX_SOUND_SECONDS: u64 = 2_000;
/// The guide's count for frames: 1,616 tokens for four 768 × 432 frames.
const REFERENCE_FRAME_TOKENS: u64 = 404;
const REFERENCE_FRAME_PIXELS: u64 = 768 * 432;
/// A frame's item around its picture: its type and time.
const FRAME_ITEM_TOKENS: u64 = 16;
/// The least a frame is counted as, however small: the base an image
/// input is billed.
const MIN_FRAME_TOKENS: u64 = 85;
/// The shortest side a frame may be asked at.
pub const MIN_FRAME_SIDE: u32 = 64;
/// A call's output around what it serves: a metadata answer, a refusal
/// string, or the items' wrapping.
const CALL_TOKENS: u64 = 300;
/// The tool, the video's reference and the task line.
const REQUEST_TOKENS: u64 = 400;
/// Characters per token of the instructions and the schema, counted
/// short so the ceiling stays one.
const CHARS_PER_TOKEN: u64 = 3;
/// The reasoning effort of every turn: the same each time.
const EFFORT: &str = "low";
/// The video's name in the conversation: never the file's.
pub const VIDEO_ID: &str = "video-1";
/// The task the user turn carries beside the video.
const TASK: &str = "Analyse this video as instructed. Read it with the video_read tool: \
ask for the stretches, frame rates and sizes you need, within what each answer says is left.";
/// What a call past the first of a turn is told.
const ONE_A_TURN: &str = "Not read: one read a turn. Ask again in the next turn.";
/// The name of the answer's format.
const FORMAT_NAME: &str = "analysis";

/// The tokens a frame `width` × `height` is counted as: the guide's
/// count for a 768 × 432 frame scaled to its size, rounded up, never
/// under [`MIN_FRAME_TOKENS`] (an image is billed a base however small
/// it is), plus its item.
pub fn frame_tokens(width: u32, height: u32) -> u64 {
    let pixels = u64::from(width) * u64::from(height);
    (REFERENCE_FRAME_TOKENS * pixels)
        .div_ceil(REFERENCE_FRAME_PIXELS)
        .max(MIN_FRAME_TOKENS)
        + FRAME_ITEM_TOKENS
}

/// The output room of every turn: a read turn may answer at once, so it
/// has the answer's room too.
fn turn_output(request: &AnalysisRequest) -> u64 {
    request.answer_tokens.max(READ_TURN_OUTPUT_TOKENS)
}

/// What `request`'s instructions, schema and task are counted as.
fn base_tokens(request: &AnalysisRequest) -> u64 {
    let chars = (request.instructions.len() + request.schema.len() + TASK.len()) as u64;
    chars.div_ceil(CHARS_PER_TOKEN) + REQUEST_TOKENS
}

/// The most turn `index` (from 0) may use, at the long-context rate's
/// share when it may pass it: everything sent before it (the whole
/// budget handed over, every earlier turn's output, the wrapping of its
/// read and an output for each further call it made, which can be no
/// longer than the call itself), none of it counted as cached, and its
/// own output room.
fn turn_most(request: &AnalysisRequest, index: u32) -> Metered {
    let output = turn_output(request);
    let earlier = u64::from(index) * (2 * output + CALL_TOKENS);
    let input = base_tokens(request) + READ_BUDGET_TOKENS + earlier;
    priced(input, output)
}

/// Tokens as the rates price them: a request past
/// [`LONG_CONTEXT_FROM`] is billed at twice the input rate and one and
/// a half times the output rate, so it is counted so.
fn priced(input: u64, output: u64) -> Metered {
    let (input, output) = if input > LONG_CONTEXT_FROM {
        (input * 2, (output * 3).div_ceil(2))
    } else {
        (input, output)
    };
    Metered {
        input_tokens: input,
        output_tokens: output,
        ..Metered::default()
    }
}

fn add(total: &mut Metered, more: Metered) {
    total.input_tokens += more.input_tokens;
    total.output_tokens += more.output_tokens;
    total.cache_read_tokens += more.cache_read_tokens;
}

/// The most a whole analysis can use: every read turn and the closing
/// one at their most.
pub fn ceiling(request: &AnalysisRequest) -> Metered {
    let mut total = Metered::default();
    for index in 0..=READ_TURNS {
        add(&mut total, turn_most(request, index));
    }
    total
}

/// What an answered usage is recorded as, at the long-context share when
/// the turn passed it.
fn used(answer: &StreamedAnswer) -> Metered {
    let usage = answer.usage;
    if usage.input_tokens > LONG_CONTEXT_FROM {
        let mut metered = priced(usage.input_tokens, usage.output_tokens);
        metered.cache_read_tokens = 0;
        metered
    } else {
        usage.into()
    }
}

/// A read the model asked for, as kept: enough to read it again.
#[derive(Debug, Clone, PartialEq)]
enum Served {
    /// Answered with words: why it was not read.
    Refused(String),
    /// The video's length, size, rate and sound.
    Metadata,
    /// Frames, sound, or both.
    Read {
        frames: Option<FramesRead>,
        sound: Option<(Duration, Duration)>,
    },
}

/// Where an analysis is: the turns answered, what was handed over, and
/// the conversation as it stands.
#[derive(Debug, Clone, Default, PartialEq)]
struct Progress {
    turns: u32,
    /// Input tokens of frames and sound handed over.
    spent: u64,
    /// Seconds of sound handed over.
    sound_seconds: u64,
    /// The model's output items, and Bardo's outputs for its calls, in
    /// order.
    entries: Vec<Entry>,
    /// The answer, once a turn gave it: a run picked up again returns it
    /// and sends nothing.
    answer: Option<String>,
    /// A read turn that ran out of room without a call: the next turn is
    /// the closing one.
    close_next: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum Entry {
    Model(Value),
    Output { call_id: String, served: Served },
}

fn secs(at: Duration) -> f64 {
    at.as_secs_f64()
}

fn duration(value: &Value) -> Option<Duration> {
    value
        .as_f64()
        .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
        .map(Duration::from_secs_f64)
}

impl Served {
    fn to_json(&self) -> Value {
        match self {
            Served::Refused(why) => json!({ "refused": why }),
            Served::Metadata => json!({ "metadata": true }),
            Served::Read { frames, sound } => json!({
                "frames": frames.map(|read| json!({
                    "start": secs(read.start),
                    "end": secs(read.end),
                    "fps": read.fps,
                    "width": read.width,
                    "height": read.height,
                    "crop": read.crop.map(|crop| json!([crop.x, crop.y, crop.width, crop.height])),
                })),
                "sound": sound.map(|(start, end)| json!([secs(start), secs(end)])),
            }),
        }
    }

    fn from_json(value: &Value) -> Option<Self> {
        if let Some(why) = value["refused"].as_str() {
            return Some(Served::Refused(why.to_owned()));
        }
        if value["metadata"] == true {
            return Some(Served::Metadata);
        }
        let frames = match &value["frames"] {
            Value::Null => None,
            read => {
                let number = |name: &str| read[name].as_u64().and_then(|n| u32::try_from(n).ok());
                let crop = match &read["crop"] {
                    Value::Null => None,
                    crop => {
                        let part =
                            |index: usize| crop[index].as_u64().and_then(|n| u32::try_from(n).ok());
                        Some(Crop {
                            x: part(0)?,
                            y: part(1)?,
                            width: part(2)?,
                            height: part(3)?,
                        })
                    }
                };
                Some(FramesRead {
                    start: duration(&read["start"])?,
                    end: duration(&read["end"])?,
                    fps: read["fps"].as_f64()?,
                    width: number("width")?,
                    height: number("height")?,
                    crop,
                })
            }
        };
        let sound = match &value["sound"] {
            Value::Null => None,
            sound => Some((duration(&sound[0])?, duration(&sound[1])?)),
        };
        Some(Served::Read { frames, sound })
    }
}

impl Progress {
    fn to_json(&self) -> String {
        let entries: Vec<Value> = self
            .entries
            .iter()
            .map(|entry| match entry {
                Entry::Model(item) => json!({ "model": item }),
                Entry::Output { call_id, served } => {
                    json!({ "call_id": call_id, "served": served.to_json() })
                }
            })
            .collect();
        json!({
            "turns": self.turns,
            "spent": self.spent,
            "sound_seconds": self.sound_seconds,
            "entries": entries,
            "answer": self.answer,
            "close_next": self.close_next,
        })
        .to_string()
    }

    fn from_json(kept: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(kept).ok()?;
        let entries = value["entries"]
            .as_array()?
            .iter()
            .map(|entry| {
                if entry["model"].is_object() {
                    Some(Entry::Model(entry["model"].clone()))
                } else {
                    Some(Entry::Output {
                        call_id: entry["call_id"].as_str()?.to_owned(),
                        served: Served::from_json(&entry["served"])?,
                    })
                }
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Progress {
            turns: u32::try_from(value["turns"].as_u64()?).ok()?,
            spent: value["spent"].as_u64()?,
            sound_seconds: value["sound_seconds"].as_u64()?,
            entries,
            answer: value["answer"].as_str().map(str::to_owned),
            close_next: value["close_next"].as_bool().unwrap_or(false),
        })
    }

    /// The calls of the last turn that have no output yet, in order.
    fn pending(&self) -> Vec<Value> {
        let answered: Vec<&str> = self
            .entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Output { call_id, .. } => Some(call_id.as_str()),
                Entry::Model(_) => None,
            })
            .collect();
        self.entries
            .iter()
            .filter_map(|entry| match entry {
                Entry::Model(item) if is_read_call(item) => Some(item),
                _ => None,
            })
            .filter(|item| !answered.contains(&item["call_id"].as_str().unwrap_or_default()))
            .cloned()
            .collect()
    }
}

fn is_read_call(item: &Value) -> bool {
    item["type"] == "video_read_call"
}

/// What a read call asks, read from its item.
#[derive(Debug, Clone, PartialEq)]
struct Asked {
    metadata: bool,
    start: Option<Duration>,
    end: Option<Duration>,
    frames: bool,
    sound: bool,
    fps: Option<f64>,
    size: Option<(u32, u32)>,
    crop: Option<Crop>,
}

fn asked(call: &Value) -> Result<Asked, String> {
    let kinds: Vec<&str> = call["kinds"]
        .as_array()
        .map(|kinds| kinds.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let frames = &call["frames"];
    let number = |value: &Value| value.as_u64().and_then(|n| u32::try_from(n).ok());
    let size = match &frames["size"] {
        Value::Null => None,
        size => Some((
            number(&size["width"]).ok_or("the size has no width")?,
            number(&size["height"]).ok_or("the size has no height")?,
        )),
    };
    let crop = match &frames["crop"] {
        Value::Null => None,
        crop => Some(Crop {
            x: number(&crop["x"]).ok_or("the crop is not in whole pixels")?,
            y: number(&crop["y"]).ok_or("the crop is not in whole pixels")?,
            width: number(&crop["width"]).ok_or("the crop is not in whole pixels")?,
            height: number(&crop["height"]).ok_or("the crop is not in whole pixels")?,
        }),
    };
    Ok(Asked {
        metadata: call["action"] == "metadata",
        start: duration(&call["start_seconds"]),
        end: duration(&call["end_seconds"]),
        frames: kinds.contains(&"frames") || (kinds.is_empty() && frames.is_object()),
        sound: kinds.contains(&"audio"),
        fps: frames["fps"].as_f64(),
        size,
        crop,
    })
}

/// What a read that cannot be served is told: why, and what it may ask
/// instead. Never a path or a decoder's words.
fn refusal(why: &str, left: u64) -> String {
    format!(
        "Not read: {why}. About {left} tokens of reading are left. You may ask for a shorter \
         stretch, a lower frame rate or a smaller size, or answer from what you have read."
    )
}

/// Decides how a read call is served against the copy and what is left.
fn decide(call: &Value, copy: &LocalVideo, progress: &Progress) -> (Served, u64, u64) {
    let left = READ_BUDGET_TOKENS.saturating_sub(progress.spent);
    let refuse = |why: &str| (Served::Refused(refusal(why, left)), 0, 0);
    let asked = match asked(call) {
        Ok(asked) => asked,
        Err(why) => return refuse(&why),
    };
    if asked.metadata {
        return (Served::Metadata, 0, 0);
    }
    let start = asked.start.unwrap_or_default();
    if start >= copy.length {
        return refuse("the stretch starts past the video's end");
    }
    let end = asked.end.unwrap_or(copy.length).min(copy.length);
    if end <= start {
        return refuse("the stretch ends before it starts");
    }
    let sound = asked.sound && copy.has_sound;
    if !asked.frames && !sound {
        return refuse(if asked.sound {
            "this video has no sound"
        } else {
            "the read asks for neither frames nor sound"
        });
    }
    let frames = if asked.frames {
        let fps = asked.fps.unwrap_or(1.0);
        if !(fps.is_finite() && fps > 0.0) || fps > copy.fps + 1e-6 {
            return refuse(&format!("the frame rate may be at most {}", copy.fps));
        }
        if let Some(crop) = asked.crop
            && !crop.fits(copy.width, copy.height)
        {
            return refuse(&format!(
                "the crop must lie inside the {} × {} picture",
                copy.width, copy.height
            ));
        }
        let (width, height) = asked.size.unwrap_or(match asked.crop {
            Some(crop) => (crop.width, crop.height),
            None => (copy.width, copy.height),
        });
        if width > copy.width || height > copy.height {
            return refuse(&format!(
                "frames may be at most {} × {}",
                copy.width, copy.height
            ));
        }
        if width.min(height) < MIN_FRAME_SIDE.min(copy.width.min(copy.height)) {
            return refuse(&format!(
                "frames may be no smaller than {MIN_FRAME_SIDE} pixels a side"
            ));
        }
        if let Some(crop) = asked.crop
            && (width > crop.width || height > crop.height)
        {
            return refuse(&format!(
                "a cropped frame may be at most the crop's {} × {}",
                crop.width, crop.height
            ));
        }
        Some(FramesRead {
            start,
            end,
            fps,
            width,
            height,
            crop: asked.crop,
        })
    } else {
        None
    };
    let frame_cost = frames.map_or(0, |read| {
        read.times().len() as u64 * frame_tokens(read.width, read.height)
    });
    let sound_seconds = if sound {
        (end - start).as_millis().div_ceil(1000) as u64
    } else {
        0
    };
    if progress.sound_seconds + sound_seconds > MAX_SOUND_SECONDS {
        return refuse("the sound handed over would pass what OpenAI takes in one request");
    }
    let cost = frame_cost + sound_seconds * SOUND_TOKENS_PER_SECOND;
    if cost > left {
        return refuse(&format!("this read would take about {cost} tokens"));
    }
    (
        Served::Read {
            frames,
            sound: sound.then_some((start, end)),
        },
        cost,
        sound_seconds,
    )
}

fn data_url(mime: &str, bytes: &[u8]) -> String {
    format!(
        "data:{mime};base64,{}",
        base64::engine::general_purpose::STANDARD.encode(bytes)
    )
}

/// The input item that answers a call as `served` says, read from the
/// copy.
fn output_item(
    reader: &dyn VideoReader,
    copy_path: &Path,
    copy: &LocalVideo,
    call_id: &str,
    served: &Served,
) -> Result<Value, ProviderFailure> {
    let unreadable = |error: bardo_domain::VideoReadError| {
        unexpected(format!("Bardo could not read the excerpt's copy ({error})"))
    };
    let output = match served {
        Served::Refused(why) => json!(why),
        Served::Metadata => json!([{
            "type": "video_metadata",
            "duration_seconds": secs(copy.length),
            "width": copy.width,
            "height": copy.height,
            "fps": copy.fps,
            "has_audio": copy.has_sound,
        }]),
        Served::Read { frames, sound } => {
            let mut parts = Vec::new();
            if let Some(read) = frames {
                for frame in reader.frames(copy_path, read).map_err(unreadable)? {
                    parts.push(json!({
                        "type": "input_image",
                        "timestamp_seconds": secs(frame.at),
                        "image_url": data_url("image/jpeg", &frame.jpeg),
                    }));
                }
            }
            if let Some((start, end)) = sound {
                let wav = reader.sound(copy_path, *start, *end).map_err(unreadable)?;
                parts.push(json!({
                    "type": "input_audio",
                    "start_seconds": secs(*start),
                    "audio_url": data_url("audio/wav", &wav),
                }));
            }
            Value::Array(parts)
        }
    };
    Ok(json!({
        "type": "video_read_call_output",
        "call_id": call_id,
        "execution": "client",
        "status": "completed",
        "output": output,
    }))
}

/// Analyses video files with GPT-6.3 Astra, reading them locally.
pub struct OpenAiVideoAnalyst<T = Watched<UreqTransport>> {
    transport: T,
    reader: Arc<dyn VideoReader>,
    backoff: Backoff,
    sleep: Sleeper,
}

impl OpenAiVideoAnalyst {
    pub fn new(reader: Arc<dyn VideoReader>) -> Self {
        Self::with_transport(
            Watched::new(
                UreqTransport::for_streams(
                    OpenAiTextGenerator::CONNECT,
                    OpenAiTextGenerator::FIRST_ANSWER,
                    OpenAiTextGenerator::WHOLE_ANSWER,
                ),
                OpenAiTextGenerator::SILENCE,
            ),
            reader,
        )
    }
}

impl<T: Transport> OpenAiVideoAnalyst<T> {
    pub fn with_transport(transport: T, reader: Arc<dyn VideoReader>) -> Self {
        Self {
            transport,
            reader,
            backoff: Backoff::default(),
            sleep: thread_sleeper(),
        }
    }

    /// Replaces how the adapter waits between retries.
    pub fn with_sleeper(mut self, sleep: Sleeper) -> Self {
        self.sleep = sleep;
        self
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// The request of a turn: the whole conversation so far.
    fn turn_request(
        &self,
        key: &ApiKey,
        request: &AnalysisRequest,
        conversation: Vec<Value>,
        closing: bool,
    ) -> Result<HttpRequest, ProviderFailure> {
        let schema: Value = serde_json::from_str(&request.schema)
            .map_err(|error| unexpected(format!("the answer's schema is not JSON: {error}")))?;
        let output_room = turn_output(request);
        let mut input = vec![json!({
            "role": "user",
            "content": [
                {
                    "type": "input_video_reference",
                    "execution": "client",
                    "video_id": VIDEO_ID,
                },
                { "type": "input_text", "text": TASK },
            ],
        })];
        input.extend(conversation);
        let body = json!({
            "model": MODEL,
            "instructions": request.instructions,
            "input": input,
            "tools": [{ "type": "video_read", "execution": "client" }],
            "tool_choice": if closing { "none" } else { "auto" },
            "parallel_tool_calls": false,
            "store": false,
            "include": ["reasoning.encrypted_content"],
            "stream": true,
            "reasoning": { "effort": EFFORT },
            "max_output_tokens": output_room,
            "prompt_cache_options": { "mode": "explicit" },
            "text": { "format": {
                "type": "json_schema",
                "name": FORMAT_NAME,
                "strict": true,
                "schema": schema,
            } },
        });
        Ok(HttpRequest::post_json(RESPONSES_URL, body.to_string())
            .header("authorization", format!("Bearer {}", key.expose())))
    }

    /// The conversation after the user turn, each served read read from
    /// the copy (once: `outputs` keeps what was read).
    fn conversation(
        &self,
        progress: &Progress,
        copy_path: &Path,
        copy: &LocalVideo,
        outputs: &mut HashMap<String, Value>,
    ) -> Result<Vec<Value>, ProviderFailure> {
        let mut items = Vec::with_capacity(progress.entries.len());
        for entry in &progress.entries {
            match entry {
                Entry::Model(item) => items.push(item.clone()),
                Entry::Output { call_id, served } => {
                    if !outputs.contains_key(call_id) {
                        let item = output_item(&*self.reader, copy_path, copy, call_id, served)?;
                        outputs.insert(call_id.clone(), item);
                    }
                    items.push(outputs[call_id].clone());
                }
            }
        }
        Ok(items)
    }

    fn run(
        &self,
        key: &ApiKey,
        request: &AnalysisRequest,
        copy_path: &Path,
        stop: &Stop,
        turns: &mut dyn AnalysisTurns,
    ) -> Result<AnalysisAnswer, ProviderFailure> {
        let mut progress = match turns.kept() {
            Some(kept) => Progress::from_json(&kept)
                .ok_or_else(|| unexpected("what an earlier run kept cannot be read"))?,
            None => Progress::default(),
        };
        // An earlier run was answered and paid for: its answer stands.
        if let Some(text) = progress.answer.clone() {
            return Ok(AnalysisAnswer {
                text,
                model: MODEL.to_owned(),
                usage: Metered::default(),
            });
        }
        // Nothing has left yet: a stop sends nothing.
        if progress.turns == 0 && stop.asked() {
            return Err(ProviderFailure::new(
                ProviderFailureKind::Unreachable,
                crate::http::GIVEN_UP_UNSENT,
            ));
        }
        let copy = self.reader.video(copy_path).map_err(|error| {
            unexpected(format!("Bardo could not read the excerpt's copy ({error})"))
        })?;
        let mut outputs: HashMap<String, Value> = HashMap::new();
        let mut total = Metered::default();
        loop {
            // The calls of the last answered turn, one served a turn.
            for (index, call) in progress.pending().into_iter().enumerate() {
                let call_id = call["call_id"].as_str().unwrap_or_default().to_owned();
                let (served, cost, sound_seconds) = if index == 0 {
                    decide(&call, &copy, &progress)
                } else {
                    (Served::Refused(ONE_A_TURN.to_owned()), 0, 0)
                };
                progress.spent += cost;
                progress.sound_seconds += sound_seconds;
                progress.entries.push(Entry::Output { call_id, served });
            }
            // Closing once the turns or the budget are used up (less left
            // than the smallest frame costs), or when asked to stop.
            let closing = progress.close_next
                || progress.turns >= READ_TURNS
                || READ_BUDGET_TOKENS.saturating_sub(progress.spent)
                    < frame_tokens(MIN_FRAME_SIDE, MIN_FRAME_SIDE)
                || stop.asked();
            let conversation = self.conversation(&progress, copy_path, &copy, &mut outputs)?;
            let http = self.turn_request(key, request, conversation, closing)?;
            let most = turn_most(request, progress.turns);
            turns.sending(most)?;
            // Once the first turn left, every answer is waited for: it is
            // billed whole either way.
            let answer = match send_paid(
                &self.transport,
                &self.backoff,
                &self.sleep,
                &http,
                &Stop::never(),
            ) {
                Ok(Answered::Answer(answer)) => *answer,
                Ok(Answered::Refused(response)) => return Err(refused_turn(&response)),
                Err(failure) => return Err(lost_at(failure, most)),
            };
            let model = answer
                .model
                .clone()
                .filter(|model| !model.is_empty())
                .unwrap_or_else(|| MODEL.to_owned());
            let calls: Vec<Value> = answer
                .output
                .iter()
                .filter(|item| is_read_call(item))
                .cloned()
                .collect();
            let read_turn = matches!(answer.end, StreamEnd::Complete)
                && answer.status.as_deref() == Some("completed")
                && !calls.is_empty();
            // A read turn whose room ran out before it called or
            // answered: paid, and the next turn is the closing one.
            let ran_out = !closing
                && calls.is_empty()
                && matches!(answer.end, StreamEnd::Complete)
                && answer.counted
                && answer.status.as_deref() == Some("incomplete")
                && answer.incomplete_reason.as_deref() == Some("max_output_tokens")
                && answer.text.is_empty();
            if ran_out {
                let turn_used = used(&answer);
                add(&mut total, turn_used);
                progress.turns += 1;
                progress.close_next = true;
                turns.answered(&model, turn_used, &progress.to_json())?;
                continue;
            }
            if !read_turn {
                let counted = answer.counted;
                let turn_used = used(&answer);
                return match read_answer(answer, MODEL) {
                    Ok(generated) => {
                        add(&mut total, turn_used);
                        progress.turns += 1;
                        progress.answer = Some(generated.text.clone());
                        // The answer is paid for: a turn that cannot be
                        // kept does not throw it away.
                        let _ = turns.answered(&model, turn_used, &progress.to_json());
                        Ok(AnalysisAnswer {
                            text: generated.text,
                            model,
                            usage: total,
                        })
                    }
                    Err(failure) if counted && failure.billed.is_some() => {
                        Err(failure.billed(model, turn_used))
                    }
                    Err(failure) => Err(lost_at(failure, most)),
                };
            }
            let turn_used = used(&answer);
            if closing {
                return Err(
                    unexpected("the model asked to read again when asked to answer")
                        .billed(model, turn_used),
                );
            }
            add(&mut total, turn_used);
            progress.turns += 1;
            progress
                .entries
                .extend(answer.output.into_iter().map(Entry::Model));
            turns.answered(&model, turn_used, &progress.to_json())?;
        }
    }
}

/// An error status for a turn: what OpenAI says, and its own words for
/// sound past what a request takes.
fn refused_turn(response: &crate::http::HttpResponse) -> ProviderFailure {
    let body: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
    if error_code(&body) == "audio_too_large" {
        return unexpected("OpenAI refused the sound handed over as larger than it takes");
    }
    refused(response)
}

/// A turn's answer that was lost on its way: recorded at the most the
/// turn could use, as a lost answer is.
fn lost_at(failure: ProviderFailure, most: Metered) -> ProviderFailure {
    if failure.kind == ProviderFailureKind::AnswerLost && failure.billed.is_none() {
        failure.billed(MODEL, most)
    } else {
        failure
    }
}

impl<T: Transport> VideoAnalyst for OpenAiVideoAnalyst<T> {
    fn provider(&self) -> Provider {
        Provider::OpenAi
    }

    fn model(&self) -> &str {
        MODEL
    }

    fn reads_locally(&self) -> bool {
        true
    }

    fn stage_until(
        &self,
        _key: &ApiKey,
        _file: &VideoFile,
        _stop: &Stop,
        _progress: &dyn Fn(Staging),
    ) -> Result<StagedSource, ProviderFailure> {
        Err(unexpected(
            "OpenAI reads the video on the computer: nothing is staged",
        ))
    }

    fn analyse_until(
        &self,
        key: &ApiKey,
        request: &AnalysisRequest,
        stop: &Stop,
    ) -> Result<AnalysisAnswer, ProviderFailure> {
        self.analyse_in_turns(key, request, stop, &mut UnfollowedTurns)
    }

    fn analyse_in_turns(
        &self,
        key: &ApiKey,
        request: &AnalysisRequest,
        stop: &Stop,
        turns: &mut dyn AnalysisTurns,
    ) -> Result<AnalysisAnswer, ProviderFailure> {
        let AnalysisSource::Local(path) = &request.source else {
            return Err(unexpected("OpenAI reads only a video on the computer"));
        };
        let path: PathBuf = path.clone();
        self.run(key, request, &path, stop, turns)
    }

    fn remove(&self, _key: &ApiKey, _staged: &StagedSource) -> Result<(), ProviderFailure> {
        // Nothing is ever staged at OpenAI.
        Ok(())
    }

    fn ceiling(&self, request: &AnalysisRequest) -> Metered {
        ceiling(request)
    }

    fn keeps_for(&self) -> Duration {
        Duration::ZERO
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn copy() -> LocalVideo {
        LocalVideo {
            length: Duration::from_secs(60),
            width: 640,
            height: 360,
            fps: 2.0,
            has_sound: true,
        }
    }

    fn call(fields: Value) -> Value {
        let mut call = json!({
            "type": "video_read_call",
            "call_id": "call_1",
            "execution": "client",
            "video_id": VIDEO_ID,
        });
        for (name, value) in fields.as_object().unwrap() {
            call[name] = value.clone();
        }
        call
    }

    fn request(answer_tokens: u64) -> AnalysisRequest {
        AnalysisRequest {
            source: AnalysisSource::Local(PathBuf::from("copy.mp4")),
            excerpt: bardo_domain::Excerpt {
                start: Duration::ZERO,
                length: Duration::from_secs(600),
            },
            instructions: "x".repeat(3_000),
            schema: "{}".into(),
            answer_tokens,
        }
    }

    #[test]
    fn a_frame_is_counted_at_the_guide_s_rate_for_its_size() {
        assert_eq!(frame_tokens(768, 432), 404 + FRAME_ITEM_TOKENS);
        // 640 × 360 is 0.694 of it: 280.6, rounded up.
        assert_eq!(frame_tokens(640, 360), 281 + FRAME_ITEM_TOKENS);
        // However small, a frame is billed its base.
        assert_eq!(frame_tokens(1, 1), MIN_FRAME_TOKENS + FRAME_ITEM_TOKENS);
        assert_eq!(frame_tokens(64, 64), MIN_FRAME_TOKENS + FRAME_ITEM_TOKENS);
    }

    #[test]
    fn a_read_within_the_copy_and_the_budget_is_served() {
        let asked = call(json!({
            "start_seconds": 10.0, "end_seconds": 20.0,
            "kinds": ["frames", "audio"],
            "frames": { "fps": 1, "size": { "width": 320, "height": 180 } },
        }));
        let (served, cost, sound) = decide(&asked, &copy(), &Progress::default());
        assert_eq!(
            served,
            Served::Read {
                frames: Some(FramesRead {
                    start: Duration::from_secs(10),
                    end: Duration::from_secs(20),
                    fps: 1.0,
                    width: 320,
                    height: 180,
                    crop: None,
                }),
                sound: Some((Duration::from_secs(10), Duration::from_secs(20))),
            }
        );
        assert_eq!(
            cost,
            10 * frame_tokens(320, 180) + 10 * SOUND_TOKENS_PER_SECOND
        );
        assert_eq!(sound, 10);
    }

    #[test]
    fn a_read_past_the_copy_or_its_rate_or_size_is_refused_in_words() {
        let refused = |fields: Value| match decide(&call(fields), &copy(), &Progress::default()) {
            (Served::Refused(why), 0, 0) => why,
            other => panic!("served {other:?}"),
        };
        assert!(refused(json!({"start_seconds": 61, "kinds": ["frames"]})).contains("past"));
        assert!(refused(json!({"kinds": ["frames"], "frames": {"fps": 30}})).contains("at most 2"));
        assert!(
            refused(
                json!({"kinds": ["frames"], "frames": {"size": {"width": 1920, "height": 1080}}})
            )
            .contains("640 × 360")
        );
        assert!(
            refused(json!({"kinds": ["frames"], "frames": {"crop": {"x": 600, "y": 0, "width": 100, "height": 10}}}))
                .contains("crop")
        );
        assert!(
            refused(json!({"kinds": ["frames"], "frames": {"size": {"width": 16, "height": 16}}}))
                .contains("no smaller")
        );
        // A crop is not blown up past its own size.
        assert!(
            refused(json!({"kinds": ["frames"], "frames": {
                "crop": {"x": 0, "y": 0, "width": 100, "height": 100},
                "size": {"width": 200, "height": 200},
            }}))
            .contains("the crop's")
        );
        let why = refused(json!({"kinds": ["frames"], "frames": {"fps": 30}}));
        assert!(why.contains("tokens of reading are left") && why.contains("answer from"));
        assert!(!why.contains("copy.mp4"));
    }

    #[test]
    fn the_end_is_cut_at_the_copy_s_and_a_silent_copy_gives_frames_only() {
        let mut silent = copy();
        silent.has_sound = false;
        let asked = call(json!({
            "start_seconds": 50, "end_seconds": 600, "kinds": ["frames", "audio"],
            "frames": {"fps": 0.5},
        }));
        let (served, _, sound) = decide(&asked, &silent, &Progress::default());
        let Served::Read {
            frames,
            sound: None,
        } = served
        else {
            panic!("{served:?}");
        };
        assert_eq!(frames.unwrap().end, Duration::from_secs(60));
        assert_eq!(sound, 0);
        let only_sound = call(json!({"kinds": ["audio"]}));
        assert!(matches!(
            decide(&only_sound, &silent, &Progress::default()).0,
            Served::Refused(why) if why.contains("no sound")
        ));
    }

    #[test]
    fn a_read_past_the_budget_or_the_sound_cap_is_refused() {
        let spent = Progress {
            spent: READ_BUDGET_TOKENS - 100,
            ..Progress::default()
        };
        let asked = call(json!({"kinds": ["frames"], "frames": {"fps": 1}}));
        assert!(matches!(
            decide(&asked, &copy(), &spent).0,
            Served::Refused(_)
        ));
        let heard = Progress {
            sound_seconds: MAX_SOUND_SECONDS - 5,
            ..Progress::default()
        };
        let sound = call(json!({"kinds": ["audio"], "start_seconds": 0, "end_seconds": 10}));
        assert!(matches!(
            decide(&sound, &copy(), &heard).0,
            Served::Refused(why) if why.contains("one request")
        ));
    }

    #[test]
    fn what_is_kept_reads_back() {
        let progress = Progress {
            turns: 2,
            spent: 1234,
            sound_seconds: 10,
            entries: vec![
                Entry::Model(call(json!({"action": "metadata"}))),
                Entry::Output {
                    call_id: "call_1".into(),
                    served: Served::Metadata,
                },
                Entry::Output {
                    call_id: "call_2".into(),
                    served: Served::Refused("no".into()),
                },
                Entry::Output {
                    call_id: "call_3".into(),
                    served: Served::Read {
                        frames: Some(FramesRead {
                            start: Duration::from_millis(1500),
                            end: Duration::from_secs(9),
                            fps: 0.5,
                            width: 320,
                            height: 180,
                            crop: Some(Crop {
                                x: 1,
                                y: 2,
                                width: 3,
                                height: 4,
                            }),
                        }),
                        sound: Some((Duration::ZERO, Duration::from_secs(9))),
                    },
                },
            ],
            answer: Some("{}".into()),
            close_next: true,
        };
        assert_eq!(Progress::from_json(&progress.to_json()), Some(progress));
        assert_eq!(Progress::from_json("{}"), None);
    }

    #[test]
    fn the_ceiling_covers_every_turn_at_its_most_and_stays_a_few_dollars() {
        let request = request(8_000);
        let ceiling = ceiling(&request);
        let mut sum = Metered::default();
        for index in 0..=READ_TURNS {
            let most = turn_most(&request, index);
            // Every turn takes the whole budget and every earlier output.
            assert!(
                most.input_tokens
                    >= READ_BUDGET_TOKENS + u64::from(index) * READ_TURN_OUTPUT_TOKENS
            );
            add(&mut sum, most);
        }
        assert_eq!(ceiling, sum);
        // At US$ 8 / 40 per million: under US$ 6 for a 10-minute excerpt.
        let dollars = (ceiling.input_tokens * 8 + ceiling.output_tokens * 40) as f64 / 1e6;
        assert!((2.0..6.0).contains(&dollars), "{dollars}");
    }

    #[test]
    fn a_turn_past_the_long_context_threshold_is_counted_at_its_rate() {
        assert_eq!(priced(100, 10).input_tokens, 100);
        let long = priced(LONG_CONTEXT_FROM + 1, 10);
        assert_eq!(
            (long.input_tokens, long.output_tokens),
            ((LONG_CONTEXT_FROM + 1) * 2, 15)
        );
    }
}
