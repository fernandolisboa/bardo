//! Video clips through the Higgsfield API, which serves models from several
//! makers (Kling, Seedance, Wan, MiniMax) behind one asynchronous protocol:
//! a submission to a model's endpoint returns a request id at once; the
//! status endpoint says when the clip is ready and where to download it.
//!
//! The scene's image goes first to Higgsfield's storage (a presigned upload
//! URL) and the model reads it from the public URL it gets; so does the
//! frame a clip ends on, for the models that take one. Submissions
//! carry an `Idempotency-Key`, so sending the same request again after a
//! lost answer returns the first request instead of paying for a second.
//! Before submitting, the adapter asks the estimate endpoint what the clip
//! costs, so the cost recorded is Higgsfield's own figure.
//!
//! The same protocol makes takes (#192): a take model gets a take's
//! control video and the persona's look, both staged the same way, and
//! the job asks the estimate before submitting.
//!
//! Credentials are one key `KEY_ID:KEY_SECRET`, sent as
//! `Authorization: Key KEY_ID:KEY_SECRET`.

use std::time::Duration;

use bardo_domain::{
    ApiKey, ClipDurations, ClipGenerator, ClipHandle, ClipImage, ClipModel, ClipModelRef,
    ClipReferenceLimits, ClipRequest, ClipStatus, ClipSubmission, GeneratedClip, Money, Provider,
    ProviderFailure, ProviderFailureKind, RequestCancel, StagedFile, StagedImage, TakeDone,
    TakeGenerator, TakeInput, TakeMode, TakeModel, TakeRequest, TakeStatus, TakeTier,
};
use serde_json::{Map, Value, json};

use crate::http::{HttpRequest, HttpResponse, Method, Outgoing, Transport};
use crate::key_check::failure;
use crate::retry::{Backoff, Sleeper, thread_sleeper};

pub const API_URL: &str = "https://api.higgsfield.ai";

/// The model a channel uses until the user picks another: Kling 3.0
/// Standard takes any length from 3 to 15 seconds, so a clip can match its
/// scene.
pub const DEFAULT_MODEL: &str = "kling-video/v3.0/std/image-to-video";

/// A 15-second 1080p clip is tens of megabytes; this leaves room.
pub const MAX_CLIP_BYTES: u64 = 512 * 1024 * 1024;

/// Longest prompt passed on; Kling truncates past 2,500 characters.
const MAX_PROMPT_CHARS: usize = 2_500;

/// An image-to-video model Bardo offers, and the fixed fields its request
/// needs. Narration is the soundtrack, so models that can make sound are
/// told not to where they can be; the output takes the shape of the request
/// (the image's).
struct Spec {
    /// The model's endpoint, but for Kling 4.0 (`kling_4`).
    model: &'static str,
    /// Model, version and variant.
    name: [&'static str; 3],
    durations: fn() -> ClipDurations,
    fixed: fn() -> Value,
    /// The field that takes the frame the clip ends on, for a model that
    /// takes one (Higgsfield's model pages, checked on 2026-11-28).
    last_frame: Option<&'static str>,
    /// The field that takes the first frame: `image_url` on the
    /// image-to-video models.
    first_frame: &'static str,
    /// The field that takes reference pictures and how many, for a model
    /// whose page documents them (#619).
    references: Option<(&'static str, ClipReferenceLimits)>,
    /// The two endpoints of a Kling 4.0 model (#731), whose id names a
    /// resolution instead.
    kling_4: Option<Kling4>,
}

/// Where a Kling 4.0 model's clips go (#731), from Higgsfield's model
/// pages (open.higgsfield.ai, read on 2026-12-23).
#[derive(Clone, Copy)]
struct Kling4 {
    /// A clip from its frames. The pictures it takes in `image_urls` would
    /// be frames in the middle of the clip, so references never go here.
    frames: &'static str,
    /// A clip with reference pictures (`image_urls`) beside its frames. The
    /// 4.0 page's table leaves the frames out; the input schema it embeds
    /// takes them as `image_url` and `end_image_url`, as Flash's does.
    references: &'static str,
}

const KLING_4: Option<Kling4> = Some(Kling4 {
    frames: "kling-video/v4.0/image-to-video",
    references: "kling-video/v4.0/reference-to-video",
});

const KLING_4_FLASH: Option<Kling4> = Some(Kling4 {
    frames: "kling-video/v4.0-flash/image-to-video",
    references: "kling-video/v4.0-flash/reference-to-video",
});

/// The endpoint `request` goes to: its model's id, or the one of Kling
/// 4.0's two that takes what it carries.
fn endpoint(request: &ClipRequest) -> &str {
    let kling_4 = CATALOG
        .iter()
        .find(|spec| spec.model == request.model)
        .and_then(|spec| spec.kling_4);
    match kling_4 {
        Some(kling) if request.references.is_empty() => kling.frames,
        Some(kling) => kling.references,
        None => &request.model,
    }
}

/// How a model of the catalog takes nothing beside its frames.
const NO_REFERENCES: Option<(&'static str, ClipReferenceLimits)> = None;

const CATALOG: &[Spec] = &[
    Spec {
        model: DEFAULT_MODEL,
        name: ["Kling", "3.0", "Standard"],
        durations: || ClipDurations::Range { min: 3, max: 15 },
        fixed: || json!({ "sound": "off" }),
        last_frame: Some("last_image_url"),
        first_frame: "image_url",
        references: NO_REFERENCES,
        kling_4: None,
    },
    Spec {
        model: "kling-video/v2.6/pro/image-to-video",
        name: ["Kling", "2.6", "Pro"],
        durations: || ClipDurations::Choices(vec![5, 10]),
        fixed: || json!({ "sound": "off", "aspect_ratio": "16:9" }),
        last_frame: None,
        first_frame: "image_url",
        references: NO_REFERENCES,
        kling_4: None,
    },
    Spec {
        model: "kling-video/v2.5-turbo/standard/image-to-video",
        name: ["Kling", "2.5 Turbo", "Standard"],
        durations: || ClipDurations::Choices(vec![5, 10]),
        fixed: || json!({}),
        last_frame: None,
        first_frame: "image_url",
        references: NO_REFERENCES,
        kling_4: None,
    },
    Spec {
        model: "bytedance/seedance-2.0/image-to-video",
        name: ["Seedance", "2.0", ""],
        durations: || ClipDurations::Range { min: 4, max: 15 },
        fixed: || json!({ "resolution": "1080p", "generate_audio": false }),
        last_frame: Some("end_image_url"),
        first_frame: "image_url",
        references: NO_REFERENCES,
        kling_4: None,
    },
    Spec {
        model: "wan/v2.6/image-to-video",
        name: ["Wan", "2.6", ""],
        durations: || ClipDurations::Choices(vec![5, 10, 15]),
        fixed: || json!({ "resolution": "1080p" }),
        last_frame: None,
        first_frame: "image_url",
        references: NO_REFERENCES,
        kling_4: None,
    },
    Spec {
        model: "minimax/h3/image-to-video",
        name: ["MiniMax", "H3", ""],
        durations: || ClipDurations::Range { min: 5, max: 15 },
        fixed: || json!({}),
        last_frame: Some("end_image_url"),
        first_frame: "image_url",
        references: NO_REFERENCES,
        kling_4: None,
    },
    Spec {
        model: "minimax/hailuo-2.3/standard/image-to-video",
        name: ["Hailuo", "2.3", "Standard"],
        durations: || ClipDurations::Choices(vec![6, 10]),
        fixed: || json!({}),
        last_frame: None,
        first_frame: "image_url",
        references: NO_REFERENCES,
        kling_4: None,
    },
    // Kling O3 Image Reference (#619): a first frame, a last frame and
    // reference pictures (`image_urls`) beside them, read on
    // dash.higgsfield.ai's model page on 2026-12-17. The page documents no
    // count, so the limit is Kling's own for its 3.0 Omni model (Kling's
    // API reference, the same day): seven pictures with no reference
    // video, the frames counted among them. The model's own reference
    // ids (@image_1 …) follow `image_urls`; the prompt names the pictures
    // in that order. Standard mode is 720p, without sound.
    Spec {
        model: "kling-video/o3/image-reference",
        name: ["Kling", "O3", "Reference"],
        durations: || ClipDurations::Range { min: 3, max: 15 },
        fixed: || {
            json!({
                "mode": "std",
                "sound": "off",
                "shot_type": "customize",
                "multi_shots": false,
            })
        },
        last_frame: Some("last_frame_url"),
        first_frame: "first_frame_url",
        references: Some((
            "image_urls",
            ClipReferenceLimits {
                images: 7,
                with_frames: true,
            },
        )),
        kling_4: None,
    },
    // Kling 4.0 and 4.0 Flash (#731). They always make sound (no field is
    // against it, and the edit never plays it); Flash takes no last frame.
    Spec {
        model: "kling-video/v4.0/720p",
        name: ["Kling", "4.0", "720p"],
        durations: crate::kling::kling_4,
        fixed: || json!({ "resolution": "720p" }),
        last_frame: Some("end_image_url"),
        first_frame: "image_url",
        references: Some(("image_urls", crate::kling::KLING_4_REFERENCES)),
        kling_4: KLING_4,
    },
    Spec {
        model: "kling-video/v4.0/1080p",
        name: ["Kling", "4.0", "1080p"],
        durations: crate::kling::kling_4,
        fixed: || json!({ "resolution": "1080p" }),
        last_frame: Some("end_image_url"),
        first_frame: "image_url",
        references: Some(("image_urls", crate::kling::KLING_4_REFERENCES)),
        kling_4: KLING_4,
    },
    Spec {
        model: "kling-video/v4.0-flash/720p",
        name: ["Kling", "4.0 Flash", "720p"],
        durations: crate::kling::kling_4_flash,
        fixed: || json!({ "resolution": "720p" }),
        last_frame: None,
        first_frame: "image_url",
        references: Some(("image_urls", crate::kling::KLING_4_REFERENCES)),
        kling_4: KLING_4_FLASH,
    },
];

/// The models Bardo offers through Higgsfield, the default first.
pub fn models() -> Vec<ClipModel> {
    CATALOG
        .iter()
        .map(|spec| ClipModel {
            references: spec.references.map(|(_, limits)| limits),
            id: ClipModelRef::new(Provider::Higgsfield, spec.model)
                .expect("catalog models are valid"),
            name: bardo_domain::ModelName::new(spec.name[0], spec.name[1], spec.name[2]),
            durations: (spec.durations)(),
            ends_on_frame: spec.last_frame.is_some(),
            draft: None,
        })
        .collect()
}

/// The take model a channel uses until the user picks another: Kling 3.0
/// Motion Control at 1080p, the cheapest final (#192). Kling's 720p tier
/// costs three quarters of it, so it makes no draft.
pub const DEFAULT_TAKE_MODEL: &str = "kling-video/v3/motion-control/pro";

/// Seedance 2.5's video edit, for control videos that show no face.
pub const SEEDANCE_VIDEO_EDIT: &str = "bytedance/seedance-2.5/video-edit";

/// What a take model's request looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TakeKind {
    /// Kling's motion control: the look as the character, the control
    /// video as the motion.
    MotionControl,
    /// Seedance's video edit: the control video edited to show the look.
    VideoEdit,
}

/// A take model Bardo offers, with its limits from Higgsfield's model
/// pages (checked on 2026-10-23).
struct TakeSpec {
    model: &'static str,
    /// Model, version and variant.
    name: [&'static str; 3],
    kind: TakeKind,
    modes: &'static [TakeMode],
    /// The draft's resolution, for a model with a cheap tier.
    draft: Option<(&'static str, u32)>,
    /// The final's resolution, when the request names one, and height.
    last: (Option<&'static str>, u32),
    /// Whether its picture keeps the control video's framing.
    keeps_framing: bool,
    seconds: (u64, u64),
    max_video_bytes: u64,
    max_image_bytes: u64,
}

const TAKE_CATALOG: &[TakeSpec] = &[
    TakeSpec {
        model: DEFAULT_TAKE_MODEL,
        name: ["Kling", "3.0", "Motion Control"],
        kind: TakeKind::MotionControl,
        modes: &[TakeMode::Recording],
        draft: None,
        last: (None, 1080),
        // Its picture follows the look's framing.
        keeps_framing: false,
        seconds: (3, 30),
        // Larger videos are compressed before generation.
        max_video_bytes: 100_000_000,
        max_image_bytes: 10_000_000,
    },
    TakeSpec {
        model: SEEDANCE_VIDEO_EDIT,
        name: ["Seedance", "2.5", "Video Edit"],
        kind: TakeKind::VideoEdit,
        modes: &[TakeMode::Mesh, TakeMode::Depth],
        draft: Some(("480p", 480)),
        last: (Some("1080p"), 1080),
        // It edits the control video in place.
        keeps_framing: true,
        // The source is normalized to at least 4 s and trimmed to 30 s.
        seconds: (4, 30),
        max_video_bytes: 100_000_000,
        max_image_bytes: 10_000_000,
    },
];

/// The take models Bardo offers through Higgsfield, the default first.
pub fn take_models() -> Vec<TakeModel> {
    TAKE_CATALOG
        .iter()
        .map(|spec| TakeModel {
            id: ClipModelRef::new(Provider::Higgsfield, spec.model)
                .expect("catalog models are valid"),
            name: bardo_domain::ModelName::new(spec.name[0], spec.name[1], spec.name[2]),
            modes: spec.modes.to_vec(),
            draft: spec.draft.map(|(resolution, height)| TakeTier {
                resolution: Some(resolution.to_owned()),
                height,
                model: None,
            }),
            final_tier: TakeTier {
                resolution: spec.last.0.map(str::to_owned),
                height: spec.last.1,
                model: None,
            },
            // Higgsfield has no draft task or seed for these.
            finishes_draft: false,
            draft_lifetime: None,
            look_assets: false,
            token_frame_rate: None,
            keeps_framing: spec.keeps_framing,
            min_length: Duration::from_secs(spec.seconds.0),
            max_length: Duration::from_secs(spec.seconds.1),
            max_video_bytes: spec.max_video_bytes,
            max_image_bytes: spec.max_image_bytes,
            video_limits: None,
        })
        .collect()
}

/// The JSON body a take model gets. The voice is inside the control
/// video, and the provider's own sound is off: the take's voice is the
/// only sound. The same request always makes the same body.
pub fn take_body(request: &TakeRequest) -> Value {
    let prompt: String = request.prompt.chars().take(MAX_PROMPT_CHARS).collect();
    let kind = TAKE_CATALOG
        .iter()
        .find(|spec| spec.model == request.model)
        .map(|spec| spec.kind);
    match kind {
        Some(TakeKind::MotionControl) | None => json!({
            "prompt": prompt,
            "image_url": request.look.0,
            "video_url": request.video.0,
            // The character moves and faces as the performer does.
            "character_orientation": "video",
            "keep_original_sound": "no",
        }),
        Some(TakeKind::VideoEdit) => {
            let mut body = json!({
                "prompt": prompt,
                "video_url": request.video.0,
                "image_urls": [request.look.0],
                "generate_audio": false,
            });
            if let Some(resolution) = &request.resolution {
                body["resolution"] = json!(resolution);
            }
            body
        }
    }
}

/// The request that starts a take. `submission` is the idempotency key.
pub fn take_submit_request(key: &ApiKey, request: &TakeRequest, submission: &str) -> HttpRequest {
    auth(
        HttpRequest::post_json(
            format!("{API_URL}/{}", request.model),
            take_body(request).to_string(),
        ),
        key,
    )
    .header("idempotency-key", submission.to_owned())
}

/// The request that asks what a take would cost.
pub fn take_estimate_request(key: &ApiKey, request: &TakeRequest) -> HttpRequest {
    auth(
        HttpRequest::post_json(
            format!("{API_URL}/estimate/{}", request.model),
            take_body(request).to_string(),
        ),
        key,
    )
}

fn auth(request: HttpRequest, key: &ApiKey) -> HttpRequest {
    request.header("authorization", format!("Key {}", key.expose()))
}

/// The request that asks for an upload URL for an image of `mime` type.
pub fn upload_url_request(key: &ApiKey, mime: &str) -> HttpRequest {
    auth(
        HttpRequest::post_json(
            format!("{API_URL}/files/generate-upload-url"),
            json!({ "content_type": mime }).to_string(),
        ),
        key,
    )
}

/// The JSON body a model gets: the request's fields and the model's fixed
/// ones. The same request always makes the same body, as idempotent
/// resubmission requires. A last frame goes in the field its model names;
/// to a model that takes none, there is no body (`no_last_frame`), so it is
/// never priced or sent without it.
pub fn clip_body(request: &ClipRequest) -> Result<Value, ProviderFailure> {
    let spec = CATALOG.iter().find(|spec| spec.model == request.model);
    let fixed = spec.map_or_else(|| json!({}), |spec| (spec.fixed)());
    let mut body: Map<String, Value> = fixed.as_object().cloned().unwrap_or_default();
    let kling_4 = spec.is_some_and(|spec| spec.kling_4.is_some());
    let prompt: String = match kling_4 {
        true => crate::kling::kling_4_prompt(&request.prompt, request.references.len()),
        false => request.prompt.chars().take(MAX_PROMPT_CHARS).collect(),
    };
    body.insert("prompt".into(), json!(prompt));
    let first_frame = spec.map_or("image_url", |spec| spec.first_frame);
    body.insert(first_frame.into(), json!(request.image.0));
    body.insert("duration".into(), json!(request.seconds));
    if let Some(last) = &request.last {
        let field = spec
            .and_then(|spec| spec.last_frame)
            .ok_or_else(|| bardo_domain::no_last_frame(&request.model))?;
        body.insert(field.into(), json!(last.image.0));
    }
    if !request.references.is_empty() {
        let (field, limits) = spec
            .and_then(|spec| spec.references)
            .ok_or_else(|| no_references(&request.model, "takes no reference pictures"))?;
        let frames = 1 + usize::from(request.last.is_some());
        if request.references.len() + frames > usize::from(limits.images) {
            return Err(no_references(
                &request.model,
                "takes fewer reference pictures",
            ));
        }
        let pictures: Vec<&str> = request
            .references
            .iter()
            .map(|reference| reference.image.0.as_str())
            .collect();
        body.insert(field.into(), json!(pictures));
        if kling_4 {
            // Only this endpoint takes a frame shape. Left out, a shape named
            // in the prompt would win, and Flash makes 16:9.
            body.insert("aspect_ratio".into(), json!(request.aspect.code()));
        }
    }
    // Models that take a frame shape get the first frame's.
    if !kling_4 && body.contains_key("aspect_ratio") {
        body.insert("aspect_ratio".into(), json!(request.aspect.code()));
    }
    Ok(Value::Object(body))
}

/// Why a request with references goes nowhere: the model takes none, or
/// fewer. Nothing was sent or priced.
fn no_references(model: &str, why: &str) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::NotAllowed, format!("{model} {why}"))
}

/// The request that starts the clip. `submission` is the idempotency key.
pub fn submit_request(
    key: &ApiKey,
    request: &ClipRequest,
    submission: &str,
) -> Result<HttpRequest, ProviderFailure> {
    Ok(auth(
        HttpRequest::post_json(
            format!("{API_URL}/{}", endpoint(request)),
            clip_body(request)?.to_string(),
        ),
        key,
    )
    .header("idempotency-key", submission.to_owned()))
}

/// The request that asks what the clip would cost.
pub fn estimate_request(
    key: &ApiKey,
    request: &ClipRequest,
) -> Result<HttpRequest, ProviderFailure> {
    Ok(auth(
        HttpRequest::post_json(
            format!("{API_URL}/estimate/{}", endpoint(request)),
            clip_body(request)?.to_string(),
        ),
        key,
    ))
}

pub fn status_request(key: &ApiKey, handle: &ClipHandle) -> HttpRequest {
    auth(
        HttpRequest::get(format!("{API_URL}/requests/{}/status", handle.0)),
        key,
    )
}

/// The request that cancels a request still waiting in the queue
/// (docs.higgsfield.ai, "Requests", read on 2026-12-22): 202 with no body
/// when it was cancelled, 400 once processing started. "A successfully
/// canceled queued request is refunded" ("Billing and retention").
pub fn cancel_request(key: &ApiKey, handle: &ClipHandle) -> HttpRequest {
    auth(
        HttpRequest {
            method: Method::Post,
            url: format!("{API_URL}/requests/{}/cancel", handle.0),
            headers: Vec::new(),
            body: None,
        },
        key,
    )
}

fn unexpected(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unexpected, detail)
}

fn json_body(response: &HttpResponse) -> Result<Value, ProviderFailure> {
    serde_json::from_str(&response.body)
        .map_err(|error| unexpected(format!("unreadable response: {error}")))
}

/// What a refused call means. Higgsfield answers 400 when the account's
/// concurrent requests are all taken (they free up in minutes), 423 or 503
/// when a model is paused, 404 when the account cannot use the model, and
/// 422 with a list of problems when the request is invalid.
pub fn higgsfield_failure(response: &HttpResponse) -> ProviderFailure {
    let body: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
    let detail = match &body["detail"] {
        Value::String(text) => Some(text.clone()),
        Value::Array(problems) => Some(
            problems
                .iter()
                .map(|problem| {
                    let place: Vec<String> = problem["loc"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|part| {
                            part.as_str()
                                .map_or_else(|| part.to_string(), str::to_owned)
                        })
                        .collect();
                    let message = problem["msg"].as_str().unwrap_or("invalid");
                    if place.is_empty() {
                        message.to_owned()
                    } else {
                        format!("{}: {message}", place.join("."))
                    }
                })
                .collect::<Vec<_>>()
                .join("; "),
        ),
        _ => None,
    };
    let with = |kind, fallback: &str| {
        ProviderFailure::new(kind, detail.clone().unwrap_or_else(|| fallback.to_owned()))
    };
    match response.status {
        400 if detail
            .as_deref()
            .is_some_and(|text| text.to_ascii_lowercase().contains("concurrent")) =>
        {
            with(
                ProviderFailureKind::ProviderDown,
                "too many requests at once",
            )
        }
        400 | 422 => with(ProviderFailureKind::Unexpected, "the request is invalid"),
        404 => with(
            ProviderFailureKind::NotAllowed,
            "the model is not available to this account",
        ),
        423 => with(ProviderFailureKind::ProviderDown, "the model is paused"),
        _ => failure(Provider::Higgsfield, response),
    }
}

/// Reads the answer to an upload URL request.
pub fn parse_upload_url(
    response: &HttpResponse,
) -> Result<(String, HttpRequest, String), ProviderFailure> {
    let body = json_body(response)?;
    let field = |name: &str| {
        body[name]
            .as_str()
            .filter(|text| !text.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| unexpected(format!("the upload answer has no {name}")))
    };
    let public_url = field("public_url")?;
    let upload_url = field("upload_url")?;
    let content_type = body["content_type"].as_str().unwrap_or_default().to_owned();
    // The upload carries every header Higgsfield asks for, and never the
    // API key.
    let mut upload = HttpRequest::put(upload_url, Vec::new());
    for (name, value) in body["upload_headers"].as_object().into_iter().flatten() {
        let lower = name.to_ascii_lowercase();
        if lower == "authorization" || lower == "host" {
            continue;
        }
        if let Some(value) = value.as_str() {
            upload = upload.header(lower, value.to_owned());
        }
    }
    Ok((public_url, upload, content_type))
}

/// Reads a submission's answer: the request id.
pub fn parse_submission(response: &HttpResponse) -> Result<ClipHandle, ProviderFailure> {
    let body = json_body(response)?;
    body["request_id"]
        .as_str()
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        .map(|id| ClipHandle(id.to_owned()))
        .ok_or_else(|| unexpected("the submission answer has no request id"))
}

/// Reads an estimate's answer: the price in US dollars.
pub fn parse_estimate(response: &HttpResponse) -> Option<Money> {
    let body: Value = serde_json::from_str(&response.body).ok()?;
    match &body["usd"] {
        Value::String(text) => Money::from_decimal(text).ok(),
        Value::Number(number) => Money::from_decimal(&number.to_string()).ok(),
        _ => None,
    }
}

/// Reads a status answer.
pub fn parse_status(response: &HttpResponse) -> Result<ClipStatus, ProviderFailure> {
    let body = json_body(response)?;
    let error = body["error"]
        .as_str()
        .filter(|text| !text.trim().is_empty())
        .map(str::trim);
    match body["status"].as_str() {
        Some("queued") => Ok(ClipStatus::Queued),
        Some("in_progress") => Ok(ClipStatus::Running),
        Some("completed") => body["video"]["url"]
            .as_str()
            .filter(|url| url.starts_with("https://"))
            .map(|url| ClipStatus::Done {
                video: url.to_owned(),
            })
            .ok_or_else(|| unexpected("the finished request has no video")),
        Some("failed") => Ok(ClipStatus::Failed(ProviderFailure::new(
            ProviderFailureKind::ProviderDown,
            match error {
                Some(error) => format!("Higgsfield could not make the clip: {error}"),
                None => "Higgsfield could not make the clip".to_owned(),
            },
        ))),
        Some("nsfw") => Ok(ClipStatus::Failed(ProviderFailure::new(
            ProviderFailureKind::Declined,
            "Higgsfield's moderation declined the image or the clip",
        ))),
        Some("canceled") => Ok(ClipStatus::Failed(unexpected(
            "the request was cancelled on Higgsfield",
        ))),
        Some(other) => Err(unexpected(format!("unknown request status {other}"))),
        None => Err(unexpected("the status answer has no status")),
    }
}

/// Whether `bytes` look like an MP4 file (an `ftyp` box first).
fn is_mp4(bytes: &[u8]) -> bool {
    bytes.get(4..8) == Some(b"ftyp")
}

/// Makes clips with the models Higgsfield serves, over HTTPS.
pub struct HiggsfieldClips<T = Outgoing> {
    transport: T,
    backoff: Backoff,
    sleep: Sleeper,
}

impl HiggsfieldClips {
    /// Uploads and downloads move megabytes.
    pub const TIMEOUT: Duration = Duration::from_secs(300);

    pub fn new() -> Self {
        Self::with_transport(Outgoing::new(Self::TIMEOUT))
    }
}

impl Default for HiggsfieldClips {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> HiggsfieldClips<T> {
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

    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, ProviderFailure> {
        self.backoff
            .send(&self.transport, request, &self.sleep)
            .map_err(|error| ProviderFailure::new(ProviderFailureKind::Unreachable, error.0))
    }

    /// What Higgsfield says `request` would cost.
    pub fn price_clip(&self, key: &ApiKey, request: &ClipRequest) -> Option<Money> {
        self.estimate(&estimate_request(key, request).ok()?)
    }

    fn estimate(&self, request: &HttpRequest) -> Option<Money> {
        let response = self.transport.send(request).ok()?;
        if !(200..=299).contains(&response.status) {
            return None;
        }
        parse_estimate(&response)
    }

    /// Hands `bytes` of `mime` type to Higgsfield's storage: asks for a
    /// presigned upload URL, uploads without the key, and returns the
    /// public URL models read it from.
    fn stage_bytes(
        &self,
        key: &ApiKey,
        bytes: &[u8],
        mime: &str,
    ) -> Result<String, ProviderFailure> {
        let response = self.send(&upload_url_request(key, mime))?;
        if !(200..=299).contains(&response.status) {
            return Err(higgsfield_failure(&response));
        }
        let (public_url, mut upload, content_type) = parse_upload_url(&response)?;
        if upload.header_value("content-type").is_none() {
            let content_type = if content_type.is_empty() {
                mime.to_owned()
            } else {
                content_type
            };
            upload = upload.header("content-type", content_type);
        }
        upload.body = Some(bytes.to_vec());
        let stored = self
            .transport
            .send(&upload)
            .map_err(|error| ProviderFailure::new(ProviderFailureKind::Unreachable, error.0))?;
        if !(200..=299).contains(&stored.status) {
            return Err(ProviderFailure::new(
                ProviderFailureKind::ProviderDown,
                format!("the upload failed (HTTP {})", stored.status),
            ));
        }
        Ok(public_url)
    }

    fn request_status(
        &self,
        key: &ApiKey,
        handle: &ClipHandle,
    ) -> Result<ClipStatus, ProviderFailure> {
        let response = self.send(&status_request(key, handle))?;
        match response.status {
            200..=299 => parse_status(&response),
            // Gone for good, as far as this request goes.
            404 => Ok(ClipStatus::Lost(unexpected(
                "Higgsfield does not know this request",
            ))),
            _ => Err(higgsfield_failure(&response)),
        }
    }

    /// Cancels a request while all of it is still queued. A 400 is what a
    /// started request answers, and also one cancelled already (the first
    /// answer was lost, and this is the second try): its status tells which.
    fn cancel_queued(
        &self,
        key: &ApiKey,
        handle: &ClipHandle,
    ) -> Result<RequestCancel, ProviderFailure> {
        let response = self.send(&cancel_request(key, handle))?;
        match response.status {
            200..=299 => return Ok(RequestCancel::Cancelled),
            400 => {}
            // It knows no such request: there is nothing to cancel, and no
            // word that it was not billed.
            404 => return Ok(RequestCancel::Kept),
            _ => return Err(higgsfield_failure(&response)),
        }
        let status = self.send(&status_request(key, handle))?;
        if !(200..=299).contains(&status.status) {
            return Err(higgsfield_failure(&status));
        }
        Ok(match json_body(&status)?["status"].as_str() {
            Some("canceled") => RequestCancel::Cancelled,
            _ => RequestCancel::Kept,
        })
    }

    /// The CDN gets no key.
    fn fetch(&self, video: &str) -> Result<GeneratedClip, ProviderFailure> {
        let response = self
            .transport
            .send_for_bytes(&HttpRequest::get(video), MAX_CLIP_BYTES)
            .map_err(|error| ProviderFailure::new(ProviderFailureKind::Unreachable, error.0))?;
        match response.status {
            200..=299 if is_mp4(&response.bytes) => Ok(GeneratedClip {
                bytes: response.bytes,
            }),
            200..=299 => Err(unexpected("the download is not an MP4 clip")),
            403 | 404 | 410 => Err(unexpected("the clip is no longer available to download")),
            status => Err(ProviderFailure::new(
                ProviderFailureKind::ProviderDown,
                format!("the download failed (HTTP {status})"),
            )),
        }
    }
}

impl<T: Transport> ClipGenerator for HiggsfieldClips<T> {
    fn provider(&self) -> Provider {
        Provider::Higgsfield
    }

    fn models(&self) -> Vec<ClipModel> {
        models()
    }

    fn stage_image(&self, key: &ApiKey, image: &ClipImage) -> Result<StagedImage, ProviderFailure> {
        self.stage_bytes(key, &image.bytes, image.format.mime())
            .map(StagedImage)
    }

    fn submit(
        &self,
        key: &ApiKey,
        request: &ClipRequest,
        submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure> {
        // Refused before the estimate: a last frame to a model that takes
        // none is never priced or sent.
        let http = submit_request(key, request, submission)?;
        let quote = self.price_clip(key, request);
        let response = self.send(&http)?;
        if !(200..=299).contains(&response.status) {
            return Err(higgsfield_failure(&response));
        }
        Ok(ClipSubmission {
            handle: parse_submission(&response)?,
            quote,
        })
    }

    fn status(&self, key: &ApiKey, handle: &ClipHandle) -> Result<ClipStatus, ProviderFailure> {
        self.request_status(key, handle)
    }

    fn cancels_requests(&self) -> bool {
        true
    }

    fn cancel(&self, key: &ApiKey, handle: &ClipHandle) -> Result<RequestCancel, ProviderFailure> {
        self.cancel_queued(key, handle)
    }

    /// The CDN gets no key.
    fn download(&self, _key: &ApiKey, video: &str) -> Result<GeneratedClip, ProviderFailure> {
        self.fetch(video)
    }
}

/// Makes takes with the take models Higgsfield serves, over HTTPS.
pub type HiggsfieldTakes<T = Outgoing> = HiggsfieldClips<T>;

impl<T: Transport> TakeGenerator for HiggsfieldClips<T> {
    fn provider(&self) -> Provider {
        Provider::Higgsfield
    }

    fn models(&self) -> Vec<TakeModel> {
        take_models()
    }

    fn stage(&self, key: &ApiKey, input: TakeInput<'_>) -> Result<StagedFile, ProviderFailure> {
        self.stage_bytes(key, input.bytes, input.mime)
            .map(StagedFile)
    }

    fn quote(&self, key: &ApiKey, request: &TakeRequest) -> Option<Money> {
        self.estimate(&take_estimate_request(key, request))
    }

    fn submit(
        &self,
        key: &ApiKey,
        request: &TakeRequest,
        submission: &str,
    ) -> Result<ClipHandle, ProviderFailure> {
        let response = self.send(&take_submit_request(key, request, submission))?;
        if !(200..=299).contains(&response.status) {
            return Err(higgsfield_failure(&response));
        }
        parse_submission(&response)
    }

    fn status(&self, key: &ApiKey, handle: &ClipHandle) -> Result<TakeStatus, ProviderFailure> {
        Ok(match self.request_status(key, handle)? {
            ClipStatus::Queued => TakeStatus::Queued,
            ClipStatus::Running => TakeStatus::Running,
            ClipStatus::Done { video } => TakeStatus::Done(TakeDone::at(video)),
            ClipStatus::Failed(failure) | ClipStatus::Lost(failure) => TakeStatus::Failed(failure),
        })
    }

    fn cancels_requests(&self) -> bool {
        true
    }

    fn cancel(&self, key: &ApiKey, handle: &ClipHandle) -> Result<RequestCancel, ProviderFailure> {
        self.cancel_queued(key, handle)
    }

    /// The CDN gets no key.
    fn download(&self, _key: &ApiKey, video: &str) -> Result<GeneratedClip, ProviderFailure> {
        self.fetch(video)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_model_comes_first_and_every_model_is_unique() {
        let models = models();
        assert_eq!(models[0].id.model(), DEFAULT_MODEL);
        let mut ids: Vec<_> = models.iter().map(|model| model.id.model()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len());
        for spec in CATALOG {
            assert!((spec.fixed)().is_object(), "{}", spec.model);
        }
    }

    #[test]
    fn mp4_files_start_with_an_ftyp_box() {
        assert!(is_mp4(b"\0\0\0\x18ftypisom"));
        assert!(!is_mp4(b"<html>"));
        assert!(!is_mp4(b""));
    }
}
