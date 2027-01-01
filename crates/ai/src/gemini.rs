//! Images with Nano Banana through Google's Gemini API
//! (`models.generateContent`).
//!
//! One request per image, answered with the image inline (base64), so a
//! large answer is allowed. Images come back in the shape asked for at 2K:
//! enough for a 1080p frame with room for a slow zoom, or a persona's look
//! that take models read in detail. Reference images (a cast member's
//! portrait, #246; other scenes, #258) go inline after the prompt, each
//! after its number. Every image the
//! model draws carries Google's SynthID watermark.
//!
//! The catalog (#568, ADR-0061): Nano Banana 3, the default, and Nano
//! Banana Pro, the costliest, which thinks the most. Both take the same
//! request on `generateContent`; each thinks at its own default level
//! (Google bills thinking as text output). Nano Banana 2, the default until
//! 2026-12-22, is deprecated by Google and reads as Nano Banana 3.
//!
//! A figure with nothing behind it (#823) goes through the Interactions
//! API instead (`gemini_figures`), the only one that gives a see-through
//! ground.

use std::time::Duration;

use bardo_domain::{
    ApiKey, FigureRequest, Figures, GeneratedImage, ImageFormat, ImageGenerator, ImageModel,
    ImageModelRef, ImageRequest, Metered, ModelName, Provider, ProviderFailure,
    ProviderFailureKind, RetiredImageModel, draws_figure, model_takes,
};
use base64::Engine as _;
use serde_json::{Value, json};

use crate::http::{HttpRequest, HttpResponse, Outgoing, Transport};
use crate::key_check::failure;
use crate::retry::{Backoff, Sleeper, thread_sleeper};

pub const MODELS_URL: &str = "https://generativelanguage.googleapis.com/v1beta/models";
/// Nano Banana 3: Google's newest, the one it names for new projects, and
/// Bardo's default (read on 2026-12-22).
pub const IMAGE_MODEL: &str = "gemini-nano-banana-3";
/// Nano Banana Pro: the premium model, at about 2.6 times the default's
/// price for a 2K picture.
pub const NANO_BANANA_PRO: &str = "gemini-3-pro-image";
pub const IMAGE_SIZE: &str = "2K";
/// Google lets every Nano Banana model mix up to 14 reference pictures
/// (objects, characters and, on Pro, styles; read on 2026-12-13).
pub const MAX_REFERENCES: usize = 14;

/// The picture models offered, the default first: model, version, variant.
const CATALOG: [(&str, &str, &str); 2] = [(IMAGE_MODEL, "3", ""), (NANO_BANANA_PRO, "Pro", "")];

/// Picture models Google shut down or deprecated, each with the model its
/// deprecations page names in its place (read on 2026-12-22). Only those
/// whose replacement Bardo offers.
const RETIRED: [(&str, &str, &str); 5] = [
    ("gemini-3.1-flash-image", "Nano Banana 2", IMAGE_MODEL),
    (
        "gemini-3.1-flash-image-preview",
        "Nano Banana 2 Preview",
        IMAGE_MODEL,
    ),
    (
        "gemini-3-pro-image-preview",
        "Nano Banana Pro Preview",
        NANO_BANANA_PRO,
    ),
    (
        "gemini-2.5-flash-image-preview",
        "Nano Banana Preview",
        IMAGE_MODEL,
    ),
    (
        "gemini-2.0-flash-preview-image-generation",
        "Gemini 2.0 Flash image generation",
        IMAGE_MODEL,
    ),
];

fn model_ref(model: &str) -> ImageModelRef {
    ImageModelRef::new(Provider::Gemini, model).expect("catalog models are valid")
}

/// The picture models Bardo offers on the Gemini API, the default first.
pub fn image_models() -> Vec<ImageModel> {
    CATALOG
        .into_iter()
        .map(|(model, version, variant)| ImageModel {
            id: model_ref(model),
            name: ModelName::new("Nano Banana", version, variant),
            max_references: MAX_REFERENCES,
            // Only Nano Banana 3 answers with an alpha channel (Google's
            // image generation page, read on 2026-12-24).
            figures: (model == IMAGE_MODEL).then_some(Figures::Compared),
        })
        .collect()
}

/// The picture models Bardo no longer offers, with their replacements.
pub fn retired_image_models() -> Vec<RetiredImageModel> {
    RETIRED
        .into_iter()
        .map(|(model, name, replacement)| RetiredImageModel {
            id: model_ref(model),
            name: name.to_owned(),
            replacement: model_ref(replacement),
        })
        .collect()
}

/// The request that draws `request.prompt` in `request.shape`, with its
/// reference images after the prompt, in order. Each image follows its
/// number ("Reference 1:"), the name prompts call it by, so the model
/// does not have to count images to tell a portrait from a place.
pub fn image_request(key: &ApiKey, request: &ImageRequest) -> HttpRequest {
    let parts: Vec<Value> = std::iter::once(json!({ "text": request.prompt }))
        .chain(
            request
                .references
                .iter()
                .enumerate()
                .flat_map(|(index, reference)| {
                    [
                        json!({ "text": format!("Reference {}:", index + 1) }),
                        json!({
                            "inlineData": {
                                "mimeType": reference.format.mime(),
                                "data": base64::engine::general_purpose::STANDARD
                                    .encode(&reference.bytes),
                            }
                        }),
                    ]
                }),
        )
        .collect();
    let body = json!({
        "contents": [{ "role": "user", "parts": parts }],
        "generationConfig": {
            "responseModalities": ["IMAGE"],
            "imageConfig": { "aspectRatio": request.shape.code(), "imageSize": IMAGE_SIZE },
        },
    });
    HttpRequest::post_json(
        format!("{MODELS_URL}/{}:generateContent", request.model),
        body.to_string(),
    )
    .header("x-goog-api-key", key.expose())
}

fn unexpected(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unexpected, detail)
}

fn declined(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Declined, detail)
}

/// Whether an error body is the Gemini API's own: `{"error": {"status":
/// ...}}`.
fn own_words(body: &Value) -> bool {
    body["error"]["status"].is_string()
}

/// Reads a successful answer: the first image the model output (images it
/// drew while thinking are drafts), the model and the tokens counted. A
/// blocked prompt or an answer without an image is a failure. `asked` is
/// the model the request named, for an answer that does not say.
pub fn parse_image(
    response: &HttpResponse,
    asked: &str,
) -> Result<GeneratedImage, ProviderFailure> {
    let body: Value = serde_json::from_str(&response.body)
        .map_err(|error| unexpected(format!("unreadable response: {error}")))?;
    let model = body["modelVersion"].as_str().unwrap_or(asked).to_owned();
    let usage = usage(&body["usageMetadata"]);
    // An answer without a usable image still says what it used, and Google
    // bills that.
    let failed = |failure: ProviderFailure| {
        if usage == Metered::default() {
            failure
        } else {
            failure.billed(model.clone(), usage)
        }
    };
    read_image(&body)
        .map(|(bytes, format)| GeneratedImage {
            bytes,
            format,
            model: model.clone(),
            usage,
        })
        .map_err(failed)
}

/// The tokens an answer counted, image tokens apart from text.
fn usage(usage: &Value) -> Metered {
    let count = |name: &str| usage[name].as_u64().unwrap_or(0);
    let candidates = count("candidatesTokenCount");
    // Image tokens are priced apart from text; without a breakdown, the
    // whole answer is the image.
    let image_tokens = usage["candidatesTokensDetails"]
        .as_array()
        .map_or(candidates, |details| {
            details
                .iter()
                .filter(|detail| detail["modality"].as_str() == Some("IMAGE"))
                .filter_map(|detail| detail["tokenCount"].as_u64())
                .sum()
        });
    Metered {
        input_tokens: count("promptTokenCount"),
        // Reasoning and any text are billed as text output.
        output_tokens: candidates.saturating_sub(image_tokens) + count("thoughtsTokenCount"),
        image_tokens,
        ..Metered::default()
    }
}

/// The first image the model output, and its format.
fn read_image(body: &Value) -> Result<(Vec<u8>, ImageFormat), ProviderFailure> {
    if let Some(reason) = body["promptFeedback"]["blockReason"].as_str() {
        return Err(declined(format!("Gemini blocked the prompt ({reason})")));
    }
    let candidate = &body["candidates"][0];
    let parts = candidate["content"]["parts"].as_array();
    let image = parts.into_iter().flatten().find_map(|part| {
        let inline = part.get("inlineData").or_else(|| part.get("inline_data"))?;
        let thought = part["thought"].as_bool().unwrap_or(false);
        let mime = inline
            .get("mimeType")
            .or_else(|| inline.get("mime_type"))?
            .as_str()?;
        (!thought).then(|| (mime, inline["data"].as_str()))
    });
    let Some((mime, data)) = image else {
        let said: String = parts
            .into_iter()
            .flatten()
            .filter(|part| !part["thought"].as_bool().unwrap_or(false))
            .filter_map(|part| part["text"].as_str())
            .collect();
        let finish = candidate["finishReason"].as_str().unwrap_or_default();
        let detail = candidate["finishMessage"]
            .as_str()
            .map(str::to_owned)
            .or_else(|| (!said.trim().is_empty()).then(|| said.trim().to_owned()));
        return Err(match finish {
            "" | "STOP" | "MAX_TOKENS" | "FINISH_REASON_UNSPECIFIED" | "OTHER" => unexpected(
                detail.map_or("the answer has no image".to_owned(), |detail| {
                    format!("the answer has no image: {detail}")
                }),
            ),
            reason => declined(detail.map_or_else(
                || format!("Gemini drew no image ({reason})"),
                |detail| format!("Gemini drew no image ({reason}): {detail}"),
            )),
        });
    };
    let format = ImageFormat::from_mime(mime)
        .ok_or_else(|| unexpected(format!("the image is not a usable format ({mime})")))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data.unwrap_or_default())
        .map_err(|error| unexpected(format!("unreadable image: {error}")))?;
    if bytes.is_empty() {
        return Err(unexpected("the image is empty"));
    }
    Ok((bytes, format))
}

/// Draws images with Nano Banana over HTTPS.
pub struct GeminiImages<T = Outgoing> {
    transport: T,
    backoff: Backoff,
    sleep: Sleeper,
}

impl GeminiImages {
    /// The model thinks before drawing; a 2K image takes up to a minute.
    pub const TIMEOUT: Duration = Duration::from_secs(180);
    /// A 2K image as base64 and headroom.
    pub const MAX_BODY_BYTES: u64 = 32 * 1024 * 1024;

    pub fn new() -> Self {
        Self::with_transport(
            Outgoing::for_paid_calls(Self::TIMEOUT).with_max_body(Self::MAX_BODY_BYTES),
        )
    }
}

impl Default for GeminiImages {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> GeminiImages<T> {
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
}

impl<T: Transport> ImageGenerator for GeminiImages<T> {
    fn provider(&self) -> Provider {
        Provider::Gemini
    }

    fn models(&self) -> Vec<ImageModel> {
        image_models()
    }

    fn retired(&self) -> Vec<RetiredImageModel> {
        retired_image_models()
    }

    fn generate(
        &self,
        key: &ApiKey,
        request: &ImageRequest,
    ) -> Result<GeneratedImage, ProviderFailure> {
        model_takes(&image_models(), request)?;
        // Billed once drawn, read or not: never sent again after an answer
        // that may have been drawn (ADR-0030).
        let response = self.backoff.send_paid(
            &self.transport,
            &image_request(key, request),
            own_words,
            &self.sleep,
        )?;
        if !(200..=299).contains(&response.status) {
            return Err(failure(Provider::Gemini, &response));
        }
        parse_image(&response, &request.model)
    }

    fn draw_figure(
        &self,
        key: &ApiKey,
        request: &FigureRequest,
    ) -> Result<GeneratedImage, ProviderFailure> {
        draws_figure(&image_models(), request)?;
        crate::gemini_figures::draw(
            &self.transport,
            &self.backoff,
            &self.sleep,
            &crate::gemini_figures::figure_request(key, request),
            &request.model,
        )
    }
}
