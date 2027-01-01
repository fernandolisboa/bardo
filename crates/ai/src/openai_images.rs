//! Pictures with OpenAI's Images API (#568, ADR-0061,
//! `docs/spec/openai-and-google.md`).
//!
//! One request per picture, answered with the picture inline (base64). A
//! request without reference pictures goes to `/v1/images/generations`;
//! one with references (a cast member's portrait, a product photo, a style
//! board) to `/v1/images/edits`, with the pictures as data URLs in the
//! order the prompt numbers them. The picture is asked for at the size
//! closest to the frame's shape that OpenAI allows (both sides multiples of
//! 16); Bardo fits the result to the frame as it does every picture.
//!
//! The catalog holds GPT Image 2.6 Sunburst (detailed work, OpenAI's
//! default) and Flare (fast), each at two qualities the catalog fixes: a
//! *standard* entry (`medium`) and a *fine* one (`high`). An entry names
//! its quality after a slash, as `gpt-image-2.6-sunburst/high`; the model
//! OpenAI is asked for is the part before it.
//!
//! A figure with nothing behind it (#828, ADR-0072) is the same request
//! with `background: transparent`, at the size of a pose. [`MODELS`] says
//! in `figures` which entries are offered for one.
//!
//! OpenAI keeps an edit sent as JSON for 30 days unless told not to, so
//! every edit carries `store: false` (read on 2027-01-01).
//!
//! A paid request is sent once (ADR-0030): it goes again only after an
//! answer that says OpenAI started nothing and to come back shortly, never
//! after a used-up credit or spend limit, which more waiting does not lift.
//!
//! OpenAI is not yet a provider the user saves a key for: the adapter
//! implements [`ImageGenerator`] once `Provider::OpenAi` exists (#570),
//! with the key, the rates and the choice of picture model (#573).

use std::time::Duration;

use bardo_domain::{
    ApiKey, FigureRequest, Figures, GeneratedImage, ImageFormat, ImageGenerator, ImageModel,
    ImageModelRef, ImageRequest, ImageShape, Metered, ModelName, POSE_SIZE, Provider,
    ProviderFailure, ProviderFailureKind, ReferenceImage, draws_figure, model_takes,
};
use base64::Engine as _;
use serde_json::{Value, json};

use crate::http::{HttpRequest, HttpResponse, Outgoing, Transport};
use crate::openai::{USED_UP, detail, error_code, own_words, refused};
use crate::retry::{
    Backoff, PaidAnswer, Sleeper, lost_upstream, thread_sleeper, unanswered, unreadable,
};

pub const GENERATIONS_URL: &str = "https://api.openai.com/v1/images/generations";
pub const EDITS_URL: &str = "https://api.openai.com/v1/images/edits";

/// GPT Image 2.6 Sunburst: "detailed visual work"; OpenAI's default.
pub const SUNBURST: &str = "gpt-image-2.6-sunburst";
/// GPT Image 2.6 Flare: "fast iteration".
pub const FLARE: &str = "gpt-image-2.6-flare";
/// The quality of a catalog's *standard* entry.
pub const STANDARD: &str = "medium";
/// The quality of a catalog's *fine* entry.
pub const FINE: &str = "high";
/// OpenAI takes up to 16 input pictures in an edit (read on 2026-12-13).
pub const MAX_REFERENCES: usize = 16;
/// The longest data URL OpenAI takes for one input picture.
pub const MAX_DATA_URL_CHARS: usize = 20_971_520;

/// A picture model of OpenAI's that Bardo offers: a model at a quality.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenAiImageModel {
    /// The catalog's name for it: `model/quality`.
    pub id: &'static str,
    /// The model OpenAI is asked for.
    pub model: &'static str,
    pub quality: &'static str,
    /// How people call it: family, version, variant.
    pub name: (&'static str, &'static str, &'static str),
    pub max_references: usize,
    /// Whether it is offered for the poses of a character, and what is
    /// known of it there. `None` takes it out of the choice.
    pub figures: Option<Figures>,
}

/// The catalog, OpenAI's default first (read on 2026-12-13). Poses are
/// offered at standard quality alone: fine costs a fifth more, and only a
/// comparison can say that it is worth it.
pub const MODELS: [OpenAiImageModel; 4] = [
    OpenAiImageModel {
        id: "gpt-image-2.6-sunburst/medium",
        model: SUNBURST,
        quality: STANDARD,
        name: ("GPT Image", "2.6 Sunburst", "Standard"),
        max_references: MAX_REFERENCES,
        figures: Some(Figures::NotCompared),
    },
    OpenAiImageModel {
        id: "gpt-image-2.6-sunburst/high",
        model: SUNBURST,
        quality: FINE,
        name: ("GPT Image", "2.6 Sunburst", "Fine"),
        max_references: MAX_REFERENCES,
        figures: None,
    },
    OpenAiImageModel {
        id: "gpt-image-2.6-flare/medium",
        model: FLARE,
        quality: STANDARD,
        name: ("GPT Image", "2.6 Flare", "Standard"),
        max_references: MAX_REFERENCES,
        figures: Some(Figures::NotCompared),
    },
    OpenAiImageModel {
        id: "gpt-image-2.6-flare/high",
        model: FLARE,
        quality: FINE,
        name: ("GPT Image", "2.6 Flare", "Fine"),
        max_references: MAX_REFERENCES,
        figures: None,
    },
];

impl OpenAiImageModel {
    /// How people call it: GPT Image · 2.6 Sunburst · Fine.
    pub fn name(&self) -> ModelName {
        let (family, version, variant) = self.name;
        ModelName::new(family, version, variant)
    }
}

/// The catalog as the picture port lists it, the default first.
pub fn image_models() -> Vec<ImageModel> {
    MODELS
        .into_iter()
        .map(|entry| ImageModel {
            id: ImageModelRef::new(Provider::OpenAi, entry.id).expect("catalog models are valid"),
            name: entry.name(),
            max_references: entry.max_references,
            figures: entry.figures,
        })
        .collect()
}

/// The catalog entry `id` names.
pub fn model(id: &str) -> Option<OpenAiImageModel> {
    MODELS.into_iter().find(|model| model.id == id)
}

/// The size to ask for: the shape exactly, at about the size Bardo's other
/// pictures come in, within what OpenAI allows (both sides multiples of
/// 16, sides between 1:3 and 3:1, at most 3840 on a side, 655,360 to
/// 8,294,400 pixels, nothing past 2560 × 1440's pixels, where sizes turn
/// experimental).
pub fn size(shape: ImageShape) -> &'static str {
    match shape {
        ImageShape::Frame(bardo_domain::AspectRatio::Vertical) => "1152x2048",
        ImageShape::Frame(bardo_domain::AspectRatio::Landscape) => "2048x1152",
        ImageShape::Portrait => "1024x1536",
    }
}

fn not_allowed(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::NotAllowed, detail)
}

fn unexpected(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unexpected, detail)
}

/// The prompt with, when references go with it, the line that ties each
/// picture to the number the prompt calls it by: OpenAI takes the pictures
/// as a list and no text between them.
fn numbered(prompt: &str, references: usize) -> String {
    match references {
        0 => prompt.to_owned(),
        1 => format!("{prompt}\n\nThe attached picture is Reference 1."),
        count => format!(
            "{prompt}\n\nThe {count} attached pictures are Reference 1 to Reference {count}, in that order."
        ),
    }
}

fn data_url(reference: &ReferenceImage) -> String {
    format!(
        "data:{};base64,{}",
        reference.format.mime(),
        base64::engine::general_purpose::STANDARD.encode(&reference.bytes)
    )
}

/// The request that draws `request` with the catalog entry it names. A
/// model not in the catalog, too many references or a reference too large
/// fails here, before anything is sent.
pub fn image_request(key: &ApiKey, request: &ImageRequest) -> Result<HttpRequest, ProviderFailure> {
    model_takes(&image_models(), request)?;
    let entry = model(&request.model).expect("model_takes found it in the catalog");
    let body = json!({
        "model": entry.model,
        "prompt": numbered(&request.prompt, request.references.len()),
        "size": size(request.shape),
        "quality": entry.quality,
        "n": 1,
        "output_format": "png",
    });
    posted(key, body, &request.references)
}

/// The request that draws `request` with `entry`: the prompt as it is,
/// since a pose's prompt calls what it is drawn from "the attached
/// picture".
pub fn figure_request(
    key: &ApiKey,
    request: &FigureRequest,
    entry: OpenAiImageModel,
) -> Result<HttpRequest, ProviderFailure> {
    let (width, height) = POSE_SIZE;
    let body = json!({
        "model": entry.model,
        "prompt": request.prompt,
        "size": format!("{width}x{height}"),
        "quality": entry.quality,
        "background": "transparent",
        "n": 1,
        "output_format": "png",
    });
    posted(key, body, &request.references)
}

/// `body` sent as a generation, or as an edit when `references` go with it.
fn posted(
    key: &ApiKey,
    mut body: Value,
    references: &[ReferenceImage],
) -> Result<HttpRequest, ProviderFailure> {
    let url = if references.is_empty() {
        GENERATIONS_URL
    } else {
        let images = references
            .iter()
            .enumerate()
            .map(|(index, reference)| {
                let url = data_url(reference);
                if url.len() > MAX_DATA_URL_CHARS {
                    return Err(not_allowed(format!(
                        "reference picture {} is larger than OpenAI takes",
                        index + 1
                    )));
                }
                Ok(json!({ "image_url": url }))
            })
            .collect::<Result<Vec<_>, _>>()?;
        body["images"] = Value::Array(images);
        body["store"] = Value::Bool(false);
        EDITS_URL
    };
    Ok(HttpRequest::post_json(url, body.to_string())
        .header("authorization", format!("Bearer {}", key.expose())))
}

/// What the answer counted. Input is priced at the picture rate whether
/// it is text or pictures (a prompt is a few hundred tokens): what is
/// recorded is never under the bill. The answer's output is the picture,
/// with any text tokens it reports apart.
fn usage(usage: &Value) -> Metered {
    let count = |value: &Value| value.as_u64().unwrap_or(0);
    let output = count(&usage["output_tokens"]);
    let text_out = count(&usage["output_tokens_details"]["text_tokens"]).min(output);
    Metered {
        input_tokens: count(&usage["input_tokens"]),
        output_tokens: text_out,
        image_tokens: output - text_out,
        ..Metered::default()
    }
}

/// Reads a successful answer: the picture, the model that drew it (OpenAI
/// may name a dated version of the one asked for) and the tokens counted.
pub fn parse_image(
    response: &HttpResponse,
    asked: &str,
) -> Result<GeneratedImage, ProviderFailure> {
    let body: Value = serde_json::from_str(&response.body)
        .map_err(|error| unexpected(format!("unreadable response: {error}")))?;
    let model = body["model"].as_str().unwrap_or(asked).to_owned();
    let usage = usage(&body["usage"]);
    let failed = |failure: ProviderFailure| {
        if usage == Metered::default() {
            failure
        } else {
            failure.billed(model.clone(), usage)
        }
    };
    let Some(data) = body["data"][0]["b64_json"].as_str() else {
        return Err(failed(unexpected("the answer has no picture")));
    };
    let format = match body["output_format"].as_str().unwrap_or("png") {
        "png" => ImageFormat::Png,
        "jpeg" => ImageFormat::Jpeg,
        "webp" => ImageFormat::Webp,
        other => {
            return Err(failed(unexpected(format!(
                "the picture is not a usable format ({other})"
            ))));
        }
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|error| failed(unexpected(format!("unreadable picture: {error}"))))?;
    if bytes.is_empty() {
        return Err(failed(unexpected("the picture is empty")));
    }
    Ok(GeneratedImage {
        bytes,
        format,
        model,
        usage,
    })
}

/// The failure an error answer means, in OpenAI's words: a moderation
/// refusal says so and at which stage; an organization OpenAI has not
/// verified for its picture models says the step to take.
pub fn failure(response: &HttpResponse) -> ProviderFailure {
    let body: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
    let message = body["error"]["message"].as_str().unwrap_or_default();
    if error_code(&body) == "moderation_blocked" {
        let stage = body["error"]["moderation_details"]["moderation_stage"]
            .as_str()
            .filter(|stage| matches!(*stage, "input" | "output"))
            .map_or(String::new(), |stage| format!(" ({stage})"));
        return ProviderFailure::new(
            ProviderFailureKind::Declined,
            format!(
                "OpenAI's moderation blocked the picture{stage}: {}",
                detail(message, || "no reason given".to_owned())
            ),
        );
    }
    // OpenAI's answer has no code for it (`code: null`): its words are the
    // only sign. Reworded, it is still a plain not-allowed failure.
    if response.status == 403 && message.to_ascii_lowercase().contains("verif") {
        return not_allowed(format!(
            "OpenAI draws pictures only for a verified organization: verify it at \
             platform.openai.com › Settings › Organization › General, then try again \
             ({})",
            detail(message, String::new)
        ));
    }
    refused(response)
}

impl<T: Transport> ImageGenerator for OpenAiImages<T> {
    fn provider(&self) -> Provider {
        Provider::OpenAi
    }

    fn models(&self) -> Vec<ImageModel> {
        image_models()
    }

    fn generate(
        &self,
        key: &ApiKey,
        request: &ImageRequest,
    ) -> Result<GeneratedImage, ProviderFailure> {
        self.draw(key, request)
    }

    fn draw_figure(
        &self,
        key: &ApiKey,
        request: &FigureRequest,
    ) -> Result<GeneratedImage, ProviderFailure> {
        draws_figure(&image_models(), request)?;
        self.figure(key, request)
    }
}

/// Draws pictures with OpenAI over HTTPS.
pub struct OpenAiImages<T = Outgoing> {
    transport: T,
    backoff: Backoff,
    sleep: Sleeper,
}

impl OpenAiImages {
    /// A fine picture can take two minutes.
    pub const TIMEOUT: Duration = Duration::from_secs(240);
    /// A 2048-pixel PNG as base64 and headroom.
    pub const MAX_BODY_BYTES: u64 = 48 * 1024 * 1024;

    pub fn new() -> Self {
        Self::with_transport(
            Outgoing::for_paid_calls(Self::TIMEOUT).with_max_body(Self::MAX_BODY_BYTES),
        )
    }
}

impl Default for OpenAiImages {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> OpenAiImages<T> {
    pub fn with_transport(transport: T) -> Self {
        Self {
            transport,
            backoff: Backoff::default(),
            sleep: thread_sleeper(),
        }
    }

    /// Replaces how the adapter waits between retries (tests record the
    /// waits instead).
    pub fn with_sleeper(mut self, sleep: Sleeper) -> Self {
        self.sleep = sleep;
        self
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// Draws `request` with the catalog entry `request.model` names.
    pub fn draw(
        &self,
        key: &ApiKey,
        request: &ImageRequest,
    ) -> Result<GeneratedImage, ProviderFailure> {
        let http = image_request(key, request)?;
        let asked = model(&request.model).map_or(request.model.as_str(), |entry| entry.model);
        self.picture(&http, asked)
    }

    /// Draws a figure. A moderation refusal is not sent again: OpenAI says not to retry one
    /// without changing the request.
    fn figure(
        &self,
        key: &ApiKey,
        request: &FigureRequest,
    ) -> Result<GeneratedImage, ProviderFailure> {
        let entry = model(&request.model)
            .ok_or_else(|| not_allowed(format!("{} is not in the catalog", request.model)))?;
        self.picture(&figure_request(key, request, entry)?, entry.model)
    }

    fn picture(&self, http: &HttpRequest, asked: &str) -> Result<GeneratedImage, ProviderFailure> {
        let response = self.send(http)?;
        if !(200..=299).contains(&response.status) {
            return Err(failure(&response));
        }
        parse_image(&response, asked)
    }

    /// Sends a paid request as [`Backoff::send_paid`] does, except that a
    /// rate limit whose code says credit or spend is used up is answered at
    /// once: OpenAI says sending it again restores nothing.
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, ProviderFailure> {
        let mut retry = 0;
        loop {
            let response = self.transport.send(request).map_err(unanswered)?;
            let used_up = response.status == 429
                && serde_json::from_str::<Value>(&response.body)
                    .is_ok_and(|body| USED_UP.contains(&error_code(&body).as_str()));
            match PaidAnswer::of(response.status, response.body.as_bytes(), own_words) {
                PaidAnswer::StartedNothing if !used_up && retry < self.backoff.retries => {}
                PaidAnswer::Lost => return Err(lost_upstream(response.status)),
                PaidAnswer::StartedNothing | PaidAnswer::Told => {
                    if (200..=299).contains(&response.status)
                        && serde_json::from_str::<Value>(&response.body).is_err()
                    {
                        return Err(unreadable(response.status));
                    }
                    return Ok(response);
                }
            }
            (self.sleep)(self.backoff.delay(retry, &response));
            retry += 1;
        }
    }
}
