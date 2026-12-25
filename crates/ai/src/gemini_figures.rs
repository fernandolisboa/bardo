//! Figures with nothing behind them, drawn with Nano Banana 3 through
//! Google's Interactions API (#823, ADR-0072).
//!
//! `generateContent` has no see-through ground; `POST /interactions`,
//! revision 2026-05-20, does: `response_format` with `background:
//! transparent` and `image/png`. Google keeps an interaction for 55 days
//! unless it is told not to, so every request carries `store: false`; an
//! answer comes back whole in the same call, and nothing is polled.
//!
//! The prompt never names what is behind the figure: Google's page says
//! that a plain or checkered ground named there leaves fringes.
//!
//! **A refusal.** Google's filter refuses a harmless request now and then
//! (3 in 95 in the spike) and takes the same one on the next try. An HTTP
//! 400 that names prohibited content and counts no tokens started nothing,
//! so it is sent once more, here alone: an exception to ADR-0030. Any
//! answer that counted tokens is billed, picture or not, and never sent
//! again.

use std::time::Duration;

use bardo_domain::{
    ApiKey, FigureRequest, GeneratedImage, ImageFormat, Metered, Provider, ProviderFailure,
    ProviderFailureKind,
};
use base64::Engine as _;
use serde_json::{Value, json};

use crate::google_clips::own_words;
use crate::http::{HttpRequest, HttpResponse, Transport};
use crate::key_check::failure;
use crate::retry::{Backoff, Sleeper};

pub const INTERACTIONS_URL: &str = "https://generativelanguage.googleapis.com/v1beta/interactions";
/// The API's shape this adapter reads.
pub const API_REVISION: &str = "2026-05-20";
/// Tall, for a figure from the knees up: 864 × 1,152 at 1K.
pub const FIGURE_ASPECT: &str = "3:4";
pub const FIGURE_SIZE: &str = "1K";
/// The wait before a refused request goes again.
const REFUSED_WAIT: Duration = Duration::from_secs(2);

/// The request that draws `request`: its pictures first, then the prompt,
/// as Google's page writes an edit.
pub fn figure_request(key: &ApiKey, request: &FigureRequest) -> HttpRequest {
    let pictures = request.references.iter().map(|reference| {
        json!({
            "type": "image",
            "mime_type": reference.format.mime(),
            "data": base64::engine::general_purpose::STANDARD.encode(&reference.bytes),
        })
    });
    let input: Vec<Value> = pictures
        .chain([json!({ "type": "text", "text": request.prompt })])
        .collect();
    let body = json!({
        "model": request.model,
        "input": input,
        "response_format": {
            "type": "image",
            "background": "transparent",
            "mime_type": "image/png",
            "aspect_ratio": FIGURE_ASPECT,
            "image_size": FIGURE_SIZE,
        },
        "store": false,
    });
    HttpRequest::post_json(INTERACTIONS_URL, body.to_string())
        .header("x-goog-api-key", key.expose())
        .header("Api-Revision", API_REVISION)
}

/// Sends `request`, once more after a refusal that started nothing, and
/// reads the picture. `asked` is the model it names.
pub(crate) fn draw(
    transport: &dyn Transport,
    backoff: &Backoff,
    sleep: &Sleeper,
    request: &HttpRequest,
    asked: &str,
) -> Result<GeneratedImage, ProviderFailure> {
    let send = || backoff.send_paid(transport, request, own_words, sleep);
    let mut response = send()?;
    if refused_unstarted(&response) {
        sleep(REFUSED_WAIT);
        response = send()?;
    }
    read(&response, asked)
}

fn body_of(response: &HttpResponse) -> Value {
    serde_json::from_str(&response.body).unwrap_or(Value::Null)
}

/// Whether the filter refused the request: an HTTP 400 that names
/// prohibited content, in its code or its message.
fn refused(status: u16, body: &Value) -> bool {
    let error = &body.get(0).unwrap_or(body)["error"];
    status == 400
        && [&error["code"], &error["status"], &error["message"]]
            .into_iter()
            .filter_map(Value::as_str)
            .any(|text| {
                let text = text.to_ascii_lowercase();
                text.contains("prohibited_content") || text.contains("prohibited content")
            })
}

fn refused_unstarted(response: &HttpResponse) -> bool {
    let body = body_of(response);
    refused(response.status, &body) && usage(&body) == Metered::default()
}

/// Reads an answer: the picture, or what came instead, with what it
/// counted.
fn read(response: &HttpResponse, asked: &str) -> Result<GeneratedImage, ProviderFailure> {
    let body = body_of(response);
    let usage = usage(&body);
    let model = body["model"].as_str().unwrap_or(asked).to_owned();
    let billed = |failure: ProviderFailure| match usage == Metered::default() {
        true => failure,
        false => failure.billed(model.clone(), usage),
    };
    if !(200..=299).contains(&response.status) {
        let failure = failure(Provider::Gemini, response);
        return Err(billed(match refused(response.status, &body) {
            true => ProviderFailure::new(ProviderFailureKind::Declined, failure.detail),
            false => failure,
        }));
    }
    match picture(&body) {
        Ok((bytes, format)) => Ok(GeneratedImage {
            bytes,
            format,
            model,
            // An answer with a picture and no count is still one picture:
            // it is billed at the list's tokens.
            usage: match usage == Metered::default() {
                true => Metered {
                    image_tokens: LIST_TOKENS,
                    ..usage
                },
                false => usage,
            },
        }),
        Err(failure) => Err(billed(failure)),
    }
}

/// What Google's price list counts for a 1K picture.
pub const LIST_TOKENS: u64 = 1_120;

/// The tokens an answer counted, the picture's apart from text. Thoughts
/// are counted beside the output here, and billed as text.
fn usage(body: &Value) -> Metered {
    let usage = &body["usage"];
    let count = |name: &str| usage[name].as_u64().unwrap_or(0);
    let output = count("total_output_tokens");
    let image_tokens = usage["output_tokens_by_modality"]
        .as_array()
        .map_or(output, |parts| {
            parts
                .iter()
                .filter(|part| part["modality"].as_str() == Some("image"))
                .filter_map(|part| part["tokens"].as_u64())
                .sum()
        });
    Metered {
        input_tokens: count("total_input_tokens"),
        output_tokens: output.saturating_sub(image_tokens) + count("total_thought_tokens"),
        image_tokens,
        ..Metered::default()
    }
}

/// The parts the model answered with; what it thought is in steps of
/// another type.
fn parts(body: &Value) -> impl Iterator<Item = &Value> {
    body["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|step| step["type"].as_str() == Some("model_output"))
        .filter_map(|step| step["content"].as_array())
        .flatten()
}

fn picture(body: &Value) -> Result<(Vec<u8>, ImageFormat), ProviderFailure> {
    let unexpected = |detail: String| ProviderFailure::new(ProviderFailureKind::Unexpected, detail);
    let Some(part) = parts(body).find(|part| part["type"].as_str() == Some("image")) else {
        let said: String = parts(body)
            .filter_map(|part| part["text"].as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let why = body["error"]["message"]
            .as_str()
            .or_else(|| Some(said.trim()).filter(|said| !said.is_empty()));
        return Err(ProviderFailure::new(
            ProviderFailureKind::Declined,
            match why {
                Some(why) => format!("Gemini drew no picture: {why}"),
                None => "Gemini drew no picture".to_owned(),
            },
        ));
    };
    let mime = part["mime_type"].as_str().unwrap_or("image/png");
    let format = ImageFormat::from_mime(mime)
        .ok_or_else(|| unexpected(format!("the picture is not a usable format ({mime})")))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(part["data"].as_str().unwrap_or_default())
        .map_err(|error| unexpected(format!("unreadable picture: {error}")))?;
    match bytes.is_empty() {
        true => Err(unexpected("the picture is empty".into())),
        false => Ok((bytes, format)),
    }
}
