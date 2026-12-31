//! The writer of a rehearsal: answers whose content follows the request, as
//! a recording's cannot (`e2e/qa/cassettes/README.md`, *What a recording
//! cannot do*).

use base64::Engine as _;
use bardo_replay::{Answer, Request};
use serde_json::{Value, json};

/// Four seconds of tone.
const SPEECH: &[u8] = include_bytes!("../../../../e2e/qa/cassettes/media/speech-4s.mp3");
const SPEECH_SECONDS: f64 = 4.0;

pub fn answer(request: &Request<'_>) -> Option<Answer> {
    let rest = request.url.strip_prefix("https://")?;
    let (host, path) = rest.split_once('/')?;
    match (request.method, host) {
        ("POST", "api.elevenlabs.io") if path.contains("/with-timestamps") => {
            let asked: Value = serde_json::from_slice(request.body).ok()?;
            Some(spoken(asked["text"].as_str()?))
        }
        _ => None,
    }
}

fn json_answer(body: &Value) -> Answer {
    Answer {
        status: 200,
        headers: vec![("content-type".into(), "application/json".into())],
        body: body.to_string().into_bytes(),
    }
}

/// `text` at some fifteen characters a second, over a tone.
fn spoken(text: &str) -> Answer {
    let characters: Vec<String> = text.chars().map(String::from).collect();
    let count = characters.len();
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let times = ((count as f64 / 15.0) / SPEECH_SECONDS).ceil().max(1.0) as usize;
    #[allow(clippy::cast_precision_loss)]
    let each = (times as f64 * SPEECH_SECONDS - 0.4) / count.max(1) as f64;
    #[allow(clippy::cast_precision_loss)]
    let at = |n: usize| ((0.1 + n as f64 * each) * 1000.0).round() / 1000.0;
    let alignment = json!({
        "characters": characters,
        "character_start_times_seconds": (0..count).map(at).collect::<Vec<_>>(),
        "character_end_times_seconds": (1..=count).map(at).collect::<Vec<_>>(),
    });
    json_answer(&json!({
        "audio_base64": base64::engine::general_purpose::STANDARD.encode(SPEECH.repeat(times)),
        "alignment": alignment,
        "normalized_alignment": alignment,
    }))
}
