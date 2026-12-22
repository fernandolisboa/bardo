//! One picture from Google's image models through the Interactions API,
//! and what it cost at the list prices read on 2026-12-22
//! (https://ai.google.dev/gemini-api/docs/pricing).

use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use serde::Serialize;
use serde_json::{Value, json};

const URL: &str = "https://generativelanguage.googleapis.com/v1beta/interactions";
const API_REVISION: &str = "2026-05-20";

/// A picture model and its list prices, in US dollars per million tokens.
#[derive(Clone, Copy, Debug)]
pub struct Model {
    pub short: &'static str,
    pub id: &'static str,
    input: f64,
    text_out: f64,
    image_out: f64,
    /// Image tokens of one picture at 1K, 2K and 4K.
    image_tokens: [f64; 3],
    /// Only Nano Banana 3 answers with an alpha channel.
    pub transparent: bool,
}

pub const MODELS: [Model; 3] = [
    Model {
        short: "nb3",
        id: "gemini-nano-banana-3",
        input: 1.50,
        text_out: 7.50,
        image_out: 30.0,
        image_tokens: [1120.0, 1680.0, 3780.0],
        transparent: true,
    },
    // The app's default today. US$ 0.067, 0.101 and 0.151 a picture.
    Model {
        short: "nb2",
        id: "gemini-3.1-flash-image",
        input: 0.50,
        text_out: 3.00,
        image_out: 60.0,
        image_tokens: [1116.7, 1683.4, 2516.7],
        transparent: false,
    },
    // US$ 0.134 at 1K and 2K, 0.24 at 4K.
    Model {
        short: "pro",
        id: "gemini-3-pro-image",
        input: 2.00,
        text_out: 12.0,
        image_out: 120.0,
        image_tokens: [1116.7, 1116.7, 2000.0],
        transparent: false,
    },
];

pub fn model(short: &str) -> Result<Model> {
    MODELS
        .into_iter()
        .find(|m| m.short == short)
        .with_context(|| format!("no model called {short}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    K1,
    K2,
    K4,
}

impl Size {
    pub fn code(self) -> &'static str {
        match self {
            Size::K1 => "1K",
            Size::K2 => "2K",
            Size::K4 => "4K",
        }
    }
}

impl Model {
    /// The list price of one picture of this size.
    pub fn picture_usd(self, size: Size) -> f64 {
        self.image_tokens[size as usize] * self.image_out / 1e6
    }

    /// The most a request may plausibly cost: the picture, its reference
    /// pictures and a generous allowance for thinking.
    pub fn reserve_usd(self, size: Size, references: usize) -> f64 {
        self.picture_usd(size) + references as f64 * 1120.0 * self.input / 1e6 + 0.03
    }
}

pub struct Request<'a> {
    pub model: Model,
    pub prompt: &'a str,
    /// PNG pictures sent after the prompt.
    pub references: &'a [Vec<u8>],
    pub aspect: &'a str,
    pub size: Size,
}

#[derive(Debug, Serialize)]
pub struct Answer {
    #[serde(skip)]
    pub picture: Vec<u8>,
    pub mime: String,
    pub seconds: f64,
    /// The usage Google reported, as sent.
    pub usage: Value,
    pub cost_usd: f64,
    /// `usage` when the cost was worked out from the reported tokens,
    /// `list` when the report was missing or came out under the list price
    /// of the picture alone.
    pub cost_basis: &'static str,
}

fn body(request: &Request) -> Value {
    let mut input = vec![json!({ "type": "text", "text": request.prompt })];
    for picture in request.references {
        input.push(json!({
            "type": "image",
            "mime_type": "image/png",
            "data": base64::engine::general_purpose::STANDARD.encode(picture),
        }));
    }
    let mut format = json!({
        "type": "image",
        "aspect_ratio": request.aspect,
        "image_size": request.size.code(),
    });
    if request.model.transparent {
        format["background"] = json!("transparent");
        format["mime_type"] = json!("image/png");
    }
    json!({ "model": request.model.id, "input": input, "response_format": format })
}

/// A number found under any of `names`, at the top of `usage`.
fn tokens(usage: &Value, names: &[&str]) -> Option<f64> {
    names.iter().find_map(|name| usage.get(name)?.as_f64())
}

/// Image tokens among the output, where the usage splits it by modality.
fn image_tokens(usage: &Value) -> Option<f64> {
    let split = usage.get("output_tokens_by_modality")?.as_array()?;
    split.iter().find_map(|part| {
        let modality = part.get("modality")?.as_str()?;
        modality
            .eq_ignore_ascii_case("image")
            .then(|| part.get("tokens")?.as_f64())?
    })
}

fn cost(model: Model, size: Size, references: usize, usage: &Value) -> (f64, &'static str) {
    let list = model.picture_usd(size) + references as f64 * 1120.0 * model.input / 1e6 + 0.01;
    let input = tokens(usage, &["total_input_tokens", "input_tokens"]);
    let output = tokens(usage, &["total_output_tokens", "output_tokens"]);
    let (Some(input), Some(output)) = (input, output) else {
        return (list, "list");
    };
    let thought = tokens(usage, &["total_thought_tokens", "thought_tokens"]).unwrap_or(0.0);
    let image = image_tokens(usage).unwrap_or(model.image_tokens[size as usize]);
    let text = (output - image).max(0.0) + thought;
    let usd = (input * model.input + image * model.image_out + text * model.text_out) / 1e6;
    if usd < model.picture_usd(size) {
        (list, "list")
    } else {
        (usd, "usage")
    }
}

/// Draws one picture. A refusal by the rate limiter or a server fault is
/// tried again, up to three times; nothing is billed for those.
pub fn draw(key: &str, request: &Request) -> Result<Answer> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(360)))
        .http_status_as_error(false)
        .build()
        .into();
    let body = body(request).to_string();
    let started = Instant::now();
    let mut waits = [5, 20, 60].into_iter();
    let text = loop {
        let sent = agent
            .post(URL)
            .header("x-goog-api-key", key)
            .header("Content-Type", "application/json")
            .header("Api-Revision", API_REVISION)
            .send(body.as_str());
        let (status, text) = match sent {
            Ok(mut response) => {
                let status = response.status().as_u16();
                let text = response
                    .body_mut()
                    .with_config()
                    .limit(256 * 1024 * 1024)
                    .read_to_string()
                    .context("reading the answer")?;
                (status, text)
            }
            Err(error) => (0, error.to_string().replace(key, "[key]")),
        };
        if status == 200 {
            break text;
        }
        let brief: String = text.replace(key, "[key]").chars().take(600).collect();
        // The content filter refuses some harmless requests and takes the
        // same request the next time (seen on 2026-12-22).
        let again = matches!(status, 0 | 429 | 500 | 502 | 503 | 504)
            || (status == 400 && text.contains("prohibited_content"));
        match waits.next() {
            Some(wait) if again => {
                eprintln!("  HTTP {status}, again in {wait} s: {brief}");
                std::thread::sleep(Duration::from_secs(wait));
            }
            _ => bail!("HTTP {status}: {brief}"),
        }
    };
    let answer: Value = serde_json::from_str(&text).context("the answer is not JSON")?;
    let usage = answer.get("usage").cloned().unwrap_or(Value::Null);
    let part = answer
        .get("steps")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|step| step.get("type").and_then(Value::as_str) == Some("model_output"))
        .filter_map(|step| step.get("content")?.as_array())
        .flatten()
        .find(|part| part.get("type").and_then(Value::as_str) == Some("image"));
    let (cost_usd, cost_basis) = cost(
        request.model,
        request.size,
        request.references.len(),
        &usage,
    );
    let Some(part) = part else {
        // Billed or not, count it: the answer held no picture.
        let shape = outline(&answer);
        bail!("no picture in the answer (counted as US$ {cost_usd:.4}): {shape}");
    };
    let data = part
        .get("data")
        .and_then(Value::as_str)
        .context("a picture with no data")?;
    Ok(Answer {
        picture: base64::engine::general_purpose::STANDARD
            .decode(data)
            .context("the picture is not base64")?,
        mime: part
            .get("mime_type")
            .and_then(Value::as_str)
            .unwrap_or("image/png")
            .to_owned(),
        seconds: started.elapsed().as_secs_f64(),
        usage,
        cost_usd,
        cost_basis,
    })
}

/// The answer with every long string cut, for a log.
pub fn outline(value: &Value) -> String {
    fn cut(value: &Value) -> Value {
        match value {
            Value::String(text) if text.len() > 200 => {
                Value::String(format!("[{} characters]", text.len()))
            }
            Value::Array(items) => Value::Array(items.iter().map(cut).collect()),
            Value::Object(map) => {
                Value::Object(map.iter().map(|(k, v)| (k.clone(), cut(v))).collect())
            }
            other => other.clone(),
        }
    }
    cut(value).to_string().chars().take(1500).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_prices_match_the_pricing_page() {
        let near = |a: f64, b: f64| (a - b).abs() < 0.0006;
        let nb3 = model("nb3").unwrap();
        assert!(near(nb3.picture_usd(Size::K1), 0.0336));
        assert!(near(nb3.picture_usd(Size::K2), 0.0504));
        assert!(near(nb3.picture_usd(Size::K4), 0.113));
        let nb2 = model("nb2").unwrap();
        assert!(near(nb2.picture_usd(Size::K1), 0.067));
        assert!(near(nb2.picture_usd(Size::K2), 0.101));
        assert!(near(nb2.picture_usd(Size::K4), 0.151));
        let pro = model("pro").unwrap();
        assert!(near(pro.picture_usd(Size::K2), 0.134));
        assert!(near(pro.picture_usd(Size::K4), 0.24));
    }

    #[test]
    fn a_usage_report_is_priced_by_its_tokens() {
        let nb3 = model("nb3").unwrap();
        let usage = json!({
            "total_input_tokens": 1200, "total_output_tokens": 1120, "total_thought_tokens": 400,
            "output_tokens_by_modality": [{ "modality": "image", "tokens": 1120 }],
        });
        let (usd, basis) = cost(nb3, Size::K1, 1, &usage);
        assert_eq!(basis, "usage");
        assert!((usd - (1200.0 * 1.5 + 1120.0 * 30.0 + 400.0 * 7.5) / 1e6).abs() < 1e-9);
    }

    #[test]
    fn a_missing_or_low_usage_report_falls_back_to_the_list_price() {
        let nb3 = model("nb3").unwrap();
        assert_eq!(cost(nb3, Size::K1, 0, &Value::Null).1, "list");
        let low = json!({
            "total_input_tokens": 10, "total_output_tokens": 10,
            "output_tokens_by_modality": [{ "modality": "image", "tokens": 10 }],
        });
        let (usd, basis) = cost(nb3, Size::K1, 0, &low);
        assert_eq!(basis, "list");
        assert!(usd > 0.0336);
    }

    #[test]
    fn only_nano_banana_3_is_asked_for_a_transparent_picture() {
        let ask = |short| {
            body(&Request {
                model: model(short).unwrap(),
                prompt: "x",
                references: &[vec![1, 2, 3]],
                aspect: "1:1",
                size: Size::K1,
            })
        };
        assert_eq!(ask("nb3")["response_format"]["background"], "transparent");
        assert!(ask("nb2")["response_format"].get("background").is_none());
        assert_eq!(ask("nb2")["input"][1]["type"], "image");
    }
}
