//! The writer of a rehearsal: answers whose content follows the request, as
//! a recording's cannot (`e2e/qa/cassettes/README.md`, *What a recording
//! cannot do*).

use std::sync::{Mutex, PoisonError};

use bardo_replay::{Answer, Request};
use base64::Engine as _;
use serde_json::{Value, json};

/// Four seconds of tone.
const SPEECH: &[u8] = include_bytes!("../../../../e2e/qa/cassettes/media/speech-4s.mp3");
const SPEECH_WAV: &[u8] = include_bytes!("../../../../e2e/qa/cassettes/media/speech-4s.wav");
/// Where its sound starts, after its tag and the frame that tells its
/// length: Bardo reads a file up to the next tag.
const SPEECH_START: usize = 253;
/// How long one is: 26 ms of the four seconds.
const SPEECH_FRAME_BYTES: usize = SPEECH.len() / 153;
const SPEECH_SECONDS: f64 = 4.0;
/// Characters read in a second.
const READING: f64 = 15.0;

/// What Gemini last read aloud, for whoever hears it next.
static READ: Mutex<String> = Mutex::new(String::new());

/// What was last sent to be dubbed.
static DUBBED: Mutex<Vec<u8>> = Mutex::new(Vec::new());

pub fn answer(request: &Request<'_>) -> Option<Answer> {
    let rest = request.url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    match (request.method, host) {
        ("POST", "api.elevenlabs.io") if path.contains("/with-timestamps") => {
            let asked: Value = serde_json::from_slice(request.body).ok()?;
            Some(spoken(asked["text"].as_str()?))
        }
        ("POST", "api.elevenlabs.io") if path.starts_with("v1/speech-to-text") => Some(heard()),
        ("POST", "generativelanguage.googleapis.com") if path == "v1beta/interactions" => {
            let asked: Value = serde_json::from_slice(request.body).ok()?;
            let model = asked["model"].as_str()?;
            if model.ends_with("-tts") {
                let text = asked.pointer("/input/0/content/0/text")?.as_str()?;
                text.clone_into(&mut READ.lock().unwrap_or_else(PoisonError::into_inner));
                return Some(read_by_gemini(model, text));
            }
            if !model.starts_with("gemini-transcribe") {
                return None;
            }
            let read = std::mem::take(&mut *READ.lock().unwrap_or_else(PoisonError::into_inner));
            let words = if read.is_empty() {
                interview()
            } else {
                said_in(&read)
            };
            Some(heard_by_gemini(model, words))
        }
        // What is cleaned, changed or dubbed comes back as it went.
        ("POST", "api.elevenlabs.io")
            if ["v1/audio-isolation", "v1/voice-changer/"]
                .iter()
                .any(|at| path.starts_with(at)) =>
        {
            Some(sound(sent_file(request.body)?.to_vec()))
        }
        ("POST", "api.elevenlabs.io") if path == "v1/dubbing/project" => {
            *DUBBED.lock().unwrap_or_else(PoisonError::into_inner) =
                sent_file(request.body)?.to_vec();
            None
        }
        ("GET", _) if path.starts_with("dub.flac") => {
            let sent = DUBBED
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            (!sent.is_empty()).then(|| sound(sent))
        }
        ("POST", "api.typesafe.ai") => decided(&serde_json::from_slice(request.body).ok()?),
        ("POST", "api.anthropic.com" | "api.openai.com" | "generativelanguage.googleapis.com") => {
            let asked: Value = serde_json::from_slice(request.body).ok()?;
            // Research is a recording's, and so is what a model asks to see
            // of a video before it answers.
            let seen = asked["input"].as_array().is_some_and(|input| {
                input
                    .iter()
                    .any(|item| item["type"] == "video_read_call_output")
            });
            if asked.get("tools").is_some() && !seen {
                return None;
            }
            written(host, path, &asked)
        }
        _ => None,
    }
}

/// Each question answered well above the middle.
fn decided(asked: &Value) -> Option<Answer> {
    let mut answers = serde_json::Map::new();
    for (name, question) in asked["questions"].as_object()? {
        let answer = match question["type"].as_str()? {
            "score" => json!({ "type": "score", "score": 3.1, "confidence": 0.8,
                "probabilities": { "3": 0.9, "4": 0.1 } }),
            "choice" => {
                let first = match &question["criteria"] {
                    Value::Object(all) => all.keys().next()?.clone(),
                    Value::Array(all) => all.first()?.as_str()?.to_owned(),
                    _ => return None,
                };
                json!({ "type": "choice", "choice": first, "confidence": 0.8,
                    "probabilities": { first: 1.0 } })
            }
            _ => json!({ "type": "noul", "noul": 0.9 }),
        };
        answers.insert(name.clone(), answer);
    }
    Some(json_answer(&json!({
        "model": asked["model"],
        "answers": answers,
        "usage": { "input_tokens": 512, "output_tokens": 40 },
    })))
}

/// A text provider's answer, streamed or whole as it was asked for.
fn written(host: &str, path: &str, asked: &Value) -> Option<Answer> {
    let schema = [
        "/output_config/format/schema",
        "/text/format/schema",
        "/generationConfig/responseJsonSchema",
    ]
    .iter()
    .find_map(|at| asked.pointer(at));
    let is_text =
        path == "v1/messages" || path == "v1/responses" || path.contains("enerateContent");
    if !is_text || path.contains("image") {
        return None;
    }
    let mut prompt = format!("{path} {}\n", asked["model"]);
    all_text(asked, &mut prompt);
    let text = super::author::write(&prompt, schema);
    let events: Vec<Value> = match host {
        "api.anthropic.com" => vec![
            json!({ "type": "message_start", "message": {
                "id": "msg_01Rehearsal", "type": "message", "role": "assistant",
                "model": asked["model"], "content": [], "stop_reason": null,
                "stop_sequence": null,
                "usage": { "input_tokens": 3000, "cache_creation_input_tokens": 0,
                    "cache_read_input_tokens": 0, "output_tokens": 1 } } }),
            json!({ "type": "content_block_start", "index": 0,
                "content_block": { "type": "text", "text": "" } }),
            json!({ "type": "content_block_delta", "index": 0,
                "delta": { "type": "text_delta", "text": text } }),
            json!({ "type": "content_block_stop", "index": 0 }),
            json!({ "type": "message_delta",
                "delta": { "stop_reason": "end_turn", "stop_sequence": null },
                "usage": { "output_tokens": 2500 } }),
            json!({ "type": "message_stop" }),
        ],
        "api.openai.com" => {
            let item = json!({ "id": "msg_rehearsal", "type": "message", "status": "completed",
                "role": "assistant", "content": [
                    { "type": "output_text", "text": text, "annotations": [] }] });
            let whole = json!({ "id": "resp_rehearsal", "object": "response",
                "status": "completed", "model": asked["model"], "output": [item],
                "error": null, "incomplete_details": null,
                "usage": { "input_tokens": 3000, "input_tokens_details": { "cached_tokens": 0 },
                    "output_tokens": 2500, "total_tokens": 5500 } });
            vec![
                json!({ "type": "response.created", "response": { "id": "resp_rehearsal",
                    "object": "response", "status": "in_progress", "output": [] } }),
                json!({ "type": "response.output_text.delta", "item_id": "msg_rehearsal",
                    "output_index": 0, "content_index": 0, "delta": text }),
                json!({ "type": "response.completed", "response": whole }),
            ]
        }
        _ => vec![json!({
            "candidates": [{ "content": { "role": "model", "parts": [{ "text": text }] },
                "finishReason": "STOP", "index": 0 }],
            "usageMetadata": { "promptTokenCount": 3000, "candidatesTokenCount": 2500,
                "totalTokenCount": 5500 },
            "modelVersion": "gemini-4-neon", "responseId": "rehearsal" })],
    };
    let streams = asked["stream"] == json!(true) || path.contains("streamGenerateContent");
    if !streams {
        // A picture is asked for with no form to fill.
        return schema
            .filter(|_| host == "generativelanguage.googleapis.com")
            .map(|_| json_answer(&events[0]));
    }
    let body: String = events
        .iter()
        .map(|event| match event["type"].as_str() {
            Some(name) => format!("event: {name}\ndata: {event}\n\n"),
            None => format!("data: {event}\n\n"),
        })
        .collect();
    Some(Answer {
        status: 200,
        headers: vec![("content-type".into(), "text/event-stream".into())],
        body: body.into_bytes(),
    })
}

/// Every text of a request that a person or Bardo wrote.
fn all_text(value: &Value, out: &mut String) {
    match value {
        Value::Object(fields) => {
            for (name, value) in fields {
                match value {
                    Value::String(text)
                        if matches!(
                            name.as_str(),
                            "text" | "system" | "content" | "instructions"
                        ) =>
                    {
                        out.push_str(text);
                        out.push('\n');
                    }
                    _ if name.contains("schema") || name.contains("Schema") => {}
                    _ => all_text(value, out),
                }
            }
        }
        Value::Array(all) => all.iter().for_each(|value| all_text(value, out)),
        _ => {}
    }
}

fn json_answer(body: &Value) -> Answer {
    Answer {
        status: 200,
        headers: vec![("content-type".into(), "application/json".into())],
        body: body.to_string().into_bytes(),
    }
}

/// The first file of a form sent in parts.
fn sent_file(body: &[u8]) -> Option<&[u8]> {
    let find = |within: &[u8], piece: &[u8]| {
        within
            .windows(piece.len())
            .position(|window| window == piece)
    };
    let boundary = &body[..find(body, b"\r\n")?];
    let named = &body[find(body, b"filename=")?..];
    let file = &named[find(named, b"\r\n\r\n")? + 4..];
    let end = find(file, &[b"\r\n", boundary].concat())?;
    Some(&file[..end])
}

fn sound(bytes: Vec<u8>) -> Answer {
    Answer {
        status: 200,
        headers: vec![("content-type".into(), "audio/mpeg".into())],
        body: bytes,
    }
}

/// What two people say in an interview of three minutes: sentences of
/// eight words, each three seconds long, with the word's start and end.
fn interview() -> Vec<(String, u32, f64, f64)> {
    const SAID: [&str; 4] = [
        "We trained for this walk for many years.",
        "What does the Earth look like from there?",
        "It is brighter than any picture you saw.",
        "My hands were cold and I kept working.",
    ];
    let mut words = Vec::new();
    for n in 0..57_u32 {
        for (at, word) in SAID[n as usize % SAID.len()].split(' ').enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let start = f64::from(n) * 3.0 + at as f64 * 0.34 + 0.1;
            words.push((word.to_owned(), n / 4 % 2, start, start + 0.3));
        }
    }
    words
}

/// The interview as ElevenLabs hears it.
fn heard() -> Answer {
    let words: Vec<Value> = interview()
        .into_iter()
        .map(|(text, speaker, start, end)| {
            json!({ "text": text, "start": start, "end": end, "type": "word",
                "speaker_id": format!("speaker_{speaker}"), "logprob": -0.01, "characters": null })
        })
        .collect();
    json_answer(&json!({
        "language_code": "eng", "language_probability": 0.98,
        "text": "", "words": words, "channel_index": null,
    }))
}

/// What was read, as it is heard back: its words at fifteen characters a
/// second.
fn said_in(read: &str) -> Vec<(String, u32, f64, f64)> {
    let mut at = 1.5;
    read.split_whitespace()
        .map(|word| {
            #[allow(clippy::cast_precision_loss)]
            let long = word.chars().count() as f64;
            let start = at / READING;
            at += long + 1.0;
            (word.to_owned(), 0, start, start + long / READING)
        })
        .collect()
}

/// `text` read over a tone, in a WAV file.
fn read_by_gemini(model: &str, text: &str) -> Answer {
    const HEADER: usize = 44;
    let tone = &SPEECH_WAV[HEADER..];
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let times = ((text.chars().count() as f64 / READING + 0.5) / SPEECH_SECONDS).ceil() as usize;
    let sound = tone.repeat(times.max(1));
    let mut wav = SPEECH_WAV[..HEADER].to_vec();
    let size = u32::try_from(sound.len()).unwrap_or(u32::MAX);
    wav[4..8].copy_from_slice(&(size + 36).to_le_bytes());
    wav[40..44].copy_from_slice(&size.to_le_bytes());
    wav.extend(sound);
    json_answer(&json!({
        "id": "v1_rehearsal", "status": "completed", "model": model, "object": "interaction",
        "steps": [{ "type": "model_output", "content": [{ "type": "audio",
            "mime_type": "audio/wav",
            "data": base64::engine::general_purpose::STANDARD.encode(wav) }] }],
        "usage": { "total_input_tokens": 60, "total_output_tokens": 900 },
    }))
}

/// Words as Gemini gives them back.
fn heard_by_gemini(model: &str, said: Vec<(String, u32, f64, f64)>) -> Answer {
    let mut whole = String::new();
    let mut words = Vec::new();
    for (text, speaker, start, end) in said {
        let from = whole.len();
        whole.push_str(&text);
        words.push(json!({ "type": "word_info", "text": text,
            "speaker": format!("spk:{speaker}"), "language_code": "en",
            "start_index": from, "end_index": whole.len(),
            "start_offset": format!("{start:.3}s"), "end_offset": format!("{end:.3}s") }));
        whole.push(' ');
    }
    json_answer(&json!({
        "id": "v1_rehearsal", "status": "completed", "model": model, "object": "interaction",
        "steps": [{ "type": "model_output",
            "content": [{ "type": "text", "text": whole.trim_end(), "annotations": words }] }],
        "usage": { "total_input_tokens": 3000, "total_output_tokens": 900 },
    }))
}

/// Whether a frame starts here: one in two has a byte more, and says so.
fn starts_a_frame(at: &[u8]) -> bool {
    matches!(at, [0xff, 0xfb, 0x50 | 0x52, ..])
}

/// `text` at fifteen characters a second, over a tone as long: no two
/// readings are the same file.
fn spoken(text: &str) -> Answer {
    let characters: Vec<String> = text.chars().map(String::from).collect();
    let count = characters.len();
    #[allow(clippy::cast_precision_loss)]
    let at = |n: usize| ((0.1 + n as f64 / READING) * 1000.0).round() / 1000.0;
    let alignment = json!({
        "characters": characters,
        "character_start_times_seconds": (0..count).map(at).collect::<Vec<_>>(),
        "character_end_times_seconds": (1..=count).map(at).collect::<Vec<_>>(),
    });
    let share = (at(count) + 0.4) / SPEECH_SECONDS;
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    let (times, long) = (
        share.ceil() as usize,
        (share * SPEECH.len() as f64) as usize,
    );
    // No two readings are the same file, even of one text: each is a few
    // frames longer than the one before.
    static READINGS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let nth = READINGS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 16;
    let long = long + nth * SPEECH_FRAME_BYTES;
    let mut sound = SPEECH[SPEECH_START..].repeat(times + 1);
    // Cut where a frame starts.
    let frames = sound[..long].windows(3).rposition(starts_a_frame);
    sound.truncate(frames.unwrap_or(long));
    json_answer(&json!({
        "audio_base64": base64::engine::general_purpose::STANDARD.encode(sound),
        "alignment": alignment,
        "normalized_alignment": alignment,
    }))
}

#[cfg(test)]
#[test]
fn no_two_readings_are_the_same_sound() {
    assert!(starts_a_frame(&SPEECH[SPEECH_START..]));
    let read = |text: &str| {
        let answer: Value = serde_json::from_slice(&spoken(text).body).unwrap();
        base64::engine::general_purpose::STANDARD
            .decode(answer["audio_base64"].as_str().unwrap())
            .unwrap()
    };
    let (one, two) = (read("A penny of 1943."), read("A penny of 1943."));
    assert_ne!(one.len(), two.len());
    // One run of frames: no second tag in the middle.
    let long = read(&"A penny of 1943. ".repeat(20));
    assert!(long.len() > SPEECH.len() * 4);
    assert!(!long.windows(3).any(|three| three == b"ID3"));
}
