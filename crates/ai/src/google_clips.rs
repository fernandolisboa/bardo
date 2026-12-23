//! Video clips through Google's Gemini API, on the same key as Nano Banana:
//! Gemini Omni Flash, through the Interactions API.
//!
//! It works asynchronously: `POST /interactions` with `background: true`
//! returns an interaction id at once (Google documents background runs for
//! its text models and agents, and Bardo has used them for Omni since 1.1;
//! a real-key check confirms it for 1.2); `GET /interactions/{id}` says how it
//! is going and, once completed, carries the clip inline (base64). Google
//! keeps an interaction for 55 days unless the project asks for less.
//!
//! There is no staging step: the scene's image goes inline with the
//! submission. The API takes no idempotency key either, and Google offers
//! no way to list the interactions a key started. So a submission is a paid
//! call sent once (ADR-0030), without the adapter coming back by itself: a
//! refusal in Google's words (429, its own 500 or 503) started nothing and
//! is told as such, for the job and the queue to go again; a submission
//! that was sent and got no answer, or whose answer does not name what it
//! started, is a lost answer, which the job never sends again by itself.
//!
//! Google quotes no price before starting; the rate table prices each clip.
//! Every clip carries Google's SynthID watermark and a soundtrack the
//! model always makes; the narration replaces it in the edit.
//!
//! Omni also edits a clip (#370): the scene's clip goes with the
//! instruction, inline when small and else uploaded first through the Files
//! API (free; Google keeps an upload 48 hours), and the edit is submitted,
//! polled and downloaded as a new clip is, under the same once-only rule.
//! Google does not edit uploaded videos for people in the EEA, Switzerland
//! or the UK; there the submission comes back refused, with Google's words.
//!
//! And it extends one (#494): the end of the clip before goes through the
//! Files API with a prompt that asks to continue it, and the answer is one
//! video, what was sent and the new seconds after it. Google documents
//! which part is new only by that length, and not which part it bills, so
//! `billed_seconds` reads the video tokens its usage reports. The same
//! region limit holds.
//!
//! Google retires models: it shut down Veo 3.1 Preview in this API on
//! 2026-10-22 (its other Veo models answer on another platform, to another
//! kind of key) and serves Omni 1.1 Flash as 1.2 from 2026-12-03. `RETIRED`
//! names each model Bardo offered once with the one that takes its place,
//! so a channel or scene saved with it goes on making clips.

use std::time::Duration;

use bardo_domain::{
    ApiKey, ClipDurations, ClipEditRequest, ClipEditing, ClipExtendRequest, ClipExtending,
    ClipGenerator, ClipHandle, ClipImage, ClipModel, ClipModelRef, ClipRequest, ClipStatus,
    ClipSubmission, ClipVideo, GeneratedClip, Provider, ProviderFailure, ProviderFailureKind,
    RetiredClipModel, StagedImage, StagedVideo,
};
use base64::Engine as _;
use serde_json::{Value, json};

use crate::http::{HttpRequest, HttpResponse, Method, Transport, UreqTransport};
use crate::key_check::failure;
use crate::retry::{Backoff, Sleeper, thread_sleeper};

pub const API_URL: &str = "https://generativelanguage.googleapis.com/v1beta";
/// Only Google's own API host ever gets the key.
pub(crate) const API_HOST: &str = "https://generativelanguage.googleapis.com/";

/// Where the Files API takes an upload (a resumable one, in two calls).
pub const UPLOAD_URL: &str = "https://generativelanguage.googleapis.com/upload/v1beta/files";

/// A clip up to this size goes inline with its edit, base64 in the JSON
/// (a third bigger); a larger one is uploaded first. Google asks for the
/// Files API past 100 MB a request; a 15-second 720p clip is a few MB.
pub const MAX_INLINE_VIDEO_BYTES: usize = 20 * 1024 * 1024;

/// The longest clip Omni edits.
pub const MAX_EDIT_SECONDS: u64 = 15;
/// The shortest clip Omni edits: it makes (and bills) at least 3 seconds.
pub const MIN_EDIT_SECONDS: u64 = 3;

/// The new seconds an extension adds, and how much of the end of a video
/// Omni looks at to go on from (Google's extension guide: up to 10 new
/// seconds, "the last 10 seconds of the input video" as context, 30
/// seconds in all).
pub const MIN_EXTEND_SECONDS: u32 = 3;
pub const MAX_EXTEND_SECONDS: u32 = 10;
pub const EXTEND_CONTEXT_SECONDS: u64 = 10;

/// What every extension ends with: Omni lets people talk unless told
/// otherwise, and the narration plays over the clip.
const EXTEND_FRAMING: &str = "No scene cuts and no dialogue.";

/// Video tokens a second of clip, by resolution (Google's pricing page,
/// read on 2026-12-23): what turns the usage it reports into seconds.
fn video_tokens_per_second(resolution: &str) -> Option<u64> {
    match resolution {
        "720p" => Some(5_792),
        "1080p" => Some(8_688),
        _ => None,
    }
}

/// How many times the edit asks whether Google has processed an uploaded
/// clip, and how long it waits in between: a short clip takes seconds.
const FILE_CHECKS: u32 = 45;
const FILE_CHECK_DELAY: Duration = Duration::from_secs(2);

/// What every clip edit ends with, as Google's editing guide advises, so
/// only what was asked for changes.
const KEEP_THE_REST: &str = "Keep everything else the same.";

/// The model a channel uses until the user picks another: Omni 1.2 Flash
/// at 720p, the resolution it renders (1080p is the same clip, upscaled).
pub const DEFAULT_MODEL: &str = "gemini-omni-1.2-flash/720p";

/// The same model at 1080p.
const MODEL_1080P: &str = "gemini-omni-1.2-flash/1080p";

/// A 15-second 1080p clip is tens of megabytes; this leaves room.
pub const MAX_CLIP_BYTES: u64 = 512 * 1024 * 1024;

/// A clip inline as base64 is a third bigger than the file.
const MAX_ANSWER_BYTES: u64 = MAX_CLIP_BYTES / 3 * 4 + 1024 * 1024;

/// Longest prompt passed on: a motion prompt is a few sentences.
const MAX_PROMPT_CHARS: usize = 2_500;

/// What `stage_image` returns: the image travels with the submission.
const INLINE: &str = "inline";

/// Omni makes a few shots and lets people talk unless told otherwise; a
/// scene needs one shot that starts on its image, under the narration.
const OMNI_FRAMING: &str = "Animate this image, starting on it as the first frame, \
    in a single continuous shot with no scene cuts and no dialogue.";

/// A model at a resolution, as Bardo offers it. The id is the API model
/// and the resolution, `{model}/{resolution}`, so each resolution has its
/// own price in the rate table.
struct Spec {
    id: &'static str,
    /// Model, version and variant.
    name: [&'static str; 3],
}

/// Omni Flash makes any whole number of seconds from 3 to 15.
fn durations() -> ClipDurations {
    ClipDurations::Range { min: 3, max: 15 }
}

/// Left out: 360p (too small to publish) and 4K (upscaled, at three times
/// the price of 720p).
const CATALOG: &[Spec] = &[
    Spec {
        id: DEFAULT_MODEL,
        name: ["Gemini Omni", "1.2 Flash", "720p"],
    },
    Spec {
        id: MODEL_1080P,
        name: ["Gemini Omni", "1.2 Flash", "1080p"],
    },
];

/// A model Google no longer serves, as Bardo offered it, and the catalog
/// model of the same resolution that takes its place.
const RETIRED: &[(&str, &str, &str)] = &[
    (
        "veo-3.1-fast-generate-preview/720p",
        "Veo 3.1 Fast 720p",
        DEFAULT_MODEL,
    ),
    (
        "veo-3.1-fast-generate-preview/1080p",
        "Veo 3.1 Fast 1080p",
        MODEL_1080P,
    ),
    (
        "veo-3.1-generate-preview/720p",
        "Veo 3.1 720p",
        DEFAULT_MODEL,
    ),
    (
        "veo-3.1-generate-preview/1080p",
        "Veo 3.1 1080p",
        MODEL_1080P,
    ),
    (
        "veo-3.1-lite-generate-preview/720p",
        "Veo 3.1 Lite 720p",
        DEFAULT_MODEL,
    ),
    (
        "veo-3.1-lite-generate-preview/1080p",
        "Veo 3.1 Lite 1080p",
        MODEL_1080P,
    ),
    (
        "gemini-omni-1.1-flash/720p",
        "Gemini Omni 1.1 Flash 720p",
        DEFAULT_MODEL,
    ),
    (
        "gemini-omni-1.1-flash/1080p",
        "Gemini Omni 1.1 Flash 1080p",
        MODEL_1080P,
    ),
];

fn model_ref(id: &str) -> ClipModelRef {
    ClipModelRef::new(Provider::Gemini, id).expect("catalog models are valid")
}

/// The models Bardo offers through Google, the default first.
pub fn models() -> Vec<ClipModel> {
    CATALOG
        .iter()
        .map(|spec| ClipModel {
            references: None,
            id: model_ref(spec.id),
            name: bardo_domain::ModelName::new(spec.name[0], spec.name[1], spec.name[2]),
            durations: durations(),
            // Omni takes no frame to end on.
            ends_on_frame: false,
            draft: None,
        })
        .collect()
}

/// The models Bardo offered through Google and Google no longer serves.
pub fn retired() -> Vec<RetiredClipModel> {
    RETIRED
        .iter()
        .map(|&(id, name, replacement)| RetiredClipModel {
            id: model_ref(id),
            name: name.to_owned(),
            replacement: model_ref(replacement),
        })
        .collect()
}

/// The API model and resolution of the catalog entry `id`.
fn spec(id: &str) -> Option<(&'static str, &'static str)> {
    let spec = CATALOG.iter().find(|spec| spec.id == id)?;
    spec.id.split_once('/')
}

pub(crate) fn with_key(request: HttpRequest, key: &ApiKey) -> HttpRequest {
    request.header("x-goog-api-key", key.expose())
}

fn unexpected(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::Unexpected, detail)
}

fn prompt(request: &ClipRequest) -> String {
    request.prompt.chars().take(MAX_PROMPT_CHARS).collect()
}

fn base64(image: &ClipImage) -> String {
    base64::engine::general_purpose::STANDARD.encode(&image.bytes)
}

/// The request body: the image, then what to do with it, run in the
/// background so the answer comes at once with an id to poll.
pub fn omni_body(request: &ClipRequest, model: &str, resolution: &str) -> Value {
    json!({
        "model": model,
        "input": [
            {
                "type": "image",
                "data": base64(&request.first_frame),
                "mime_type": request.first_frame.format.mime(),
            },
            { "type": "text", "text": format!("{OMNI_FRAMING} {}", prompt(request)) },
        ],
        "response_format": {
            "type": "video",
            "aspect_ratio": request.aspect.code(),
            "resolution": resolution,
            "duration": format!("{}s", request.seconds),
        },
        "background": true,
    })
}

/// The request that starts the clip; `None` when the model is not one
/// Bardo offers through Google.
pub fn submit_request(key: &ApiKey, request: &ClipRequest) -> Option<HttpRequest> {
    let (model, resolution) = spec(&request.model)?;
    let http = HttpRequest::post_json(
        format!("{API_URL}/interactions"),
        omni_body(request, model, resolution).to_string(),
    );
    Some(with_key(http, key))
}

/// What the edit asks for: the instruction, ending with what keeps the
/// rest of the clip as it is.
fn edit_text(request: &ClipEditRequest) -> String {
    let instruction: String = request
        .instruction
        .trim()
        .chars()
        .take(MAX_PROMPT_CHARS)
        .collect();
    if instruction
        .to_ascii_lowercase()
        .contains(&KEEP_THE_REST.to_ascii_lowercase())
    {
        instruction
    } else {
        format!("{instruction} {KEEP_THE_REST}")
    }
}

/// The request body of a clip edit: the clip (inline or as the Files API
/// address it was uploaded to), then the change, run in the background.
/// The length is asked for as the clip's, so the edit is billed as long
/// as the clip it replaces.
pub fn omni_edit_body(request: &ClipEditRequest, model: &str, resolution: &str) -> Value {
    let video = if request.video.0 == INLINE {
        json!({
            "type": "video",
            "data": base64::engine::general_purpose::STANDARD.encode(&request.clip.bytes),
            "mime_type": "video/mp4",
        })
    } else {
        json!({ "type": "video", "uri": request.video.0, "mime_type": "video/mp4" })
    };
    json!({
        "model": model,
        "input": [video, { "type": "text", "text": edit_text(request) }],
        "response_format": {
            "type": "video",
            "aspect_ratio": request.aspect.code(),
            "resolution": resolution,
            "duration": format!("{}s", request.seconds.clamp(MIN_EDIT_SECONDS as u32, MAX_EDIT_SECONDS as u32)),
        },
        "background": true,
    })
}

/// The request that starts a clip edit; `None` when the model is not one
/// Bardo offers through Google, or the clip was staged somewhere other
/// than Google's API.
pub fn edit_request(key: &ApiKey, request: &ClipEditRequest) -> Option<HttpRequest> {
    let (model, resolution) = spec(&request.model)?;
    if request.video.0 != INLINE && !request.video.0.starts_with(API_HOST) {
        return None;
    }
    let http = HttpRequest::post_json(
        format!("{API_URL}/interactions"),
        omni_edit_body(request, model, resolution).to_string(),
    );
    Some(with_key(http, key))
}

/// The request body of an extension: the end of the clip before, by the
/// Files API address it was uploaded to, then how it goes on. The length
/// asked for is the new seconds alone.
pub fn omni_extend_body(request: &ClipExtendRequest, model: &str, resolution: &str) -> Value {
    let prompt: String = request.prompt.chars().take(MAX_PROMPT_CHARS).collect();
    json!({
        "model": model,
        "input": [
            { "type": "video", "uri": request.video.0, "mime_type": "video/mp4" },
            { "type": "text", "text": format!("{prompt} {EXTEND_FRAMING}") },
        ],
        "response_format": {
            "type": "video",
            "aspect_ratio": request.aspect.code(),
            "resolution": resolution,
            "duration": format!("{}s", request.seconds.clamp(MIN_EXTEND_SECONDS, MAX_EXTEND_SECONDS)),
        },
        "background": true,
    })
}

/// The request that starts an extension; `None` when the model is not one
/// Bardo offers through Google, or the video is not at Google's API.
pub fn extend_request(key: &ApiKey, request: &ClipExtendRequest) -> Option<HttpRequest> {
    let (model, resolution) = spec(&request.model)?;
    if !request.video.0.starts_with(API_HOST) {
        return None;
    }
    let http = HttpRequest::post_json(
        format!("{API_URL}/interactions"),
        omni_extend_body(request, model, resolution).to_string(),
    );
    Some(with_key(http, key))
}

/// The seconds of video at `resolution` that an interaction's usage says
/// were made, whole seconds up; `None` when it reports no video tokens.
pub fn parse_billed_seconds(
    response: &HttpResponse,
    resolution: &str,
) -> Result<Option<u32>, ProviderFailure> {
    let body = json_body(response)?;
    let tokens = body["usage"]["output_tokens_by_modality"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|entry| {
            entry["modality"]
                .as_str()
                .is_some_and(|modality| modality.eq_ignore_ascii_case("video"))
        })
        .filter_map(|entry| entry["tokens"].as_u64())
        .fold(0u64, u64::saturating_add);
    Ok(video_tokens_per_second(resolution)
        .filter(|_| tokens > 0)
        .and_then(|rate| {
            // A frame over a second is not another second.
            u32::try_from((tokens.saturating_sub(rate / 20)).div_ceil(rate).max(1)).ok()
        }))
}

/// The first call of a resumable upload: what the file is. Google answers
/// with the address to send its bytes to.
pub fn upload_start_request(key: &ApiKey, bytes: usize) -> HttpRequest {
    let body = json!({ "file": { "display_name": "bardo-clip" } }).to_string();
    with_key(HttpRequest::post_json(UPLOAD_URL, body), key)
        .header("x-goog-upload-protocol", "resumable")
        .header("x-goog-upload-command", "start")
        .header("x-goog-upload-header-content-length", bytes.to_string())
        .header("x-goog-upload-header-content-type", "video/mp4")
}

/// The second call: the clip itself, to the address the first gave. The
/// address carries the upload's session, so the key does not go with it.
pub fn upload_bytes_request(url: &str, video: &ClipVideo) -> HttpRequest {
    HttpRequest {
        method: Method::Post,
        url: url.to_owned(),
        headers: Vec::new(),
        body: Some(video.bytes.clone()),
    }
    .header("x-goog-upload-offset", "0")
    .header("x-goog-upload-command", "upload, finalize")
}

/// An uploaded file, as the Files API describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UploadedFile {
    /// `files/{id}`, to ask about it.
    pub name: String,
    /// What a request refers to it by.
    pub uri: String,
    pub state: FileState,
}

/// Where Google's processing of an uploaded file stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileState {
    Processing,
    Active,
    Failed(String),
}

/// Reads a file as the Files API describes it: on its own (`files.get`)
/// or wrapped in `file` (the upload's answer).
pub fn parse_file(response: &HttpResponse) -> Result<UploadedFile, ProviderFailure> {
    let body = json_body(response)?;
    let file = if body["file"].is_object() {
        &body["file"]
    } else {
        &body
    };
    let name = file["name"]
        .as_str()
        .filter(|name| name.starts_with("files/") && is_resource_name(name))
        .ok_or_else(|| unexpected("the uploaded file has no usable name"))?;
    let uri = file["uri"]
        .as_str()
        .filter(|uri| uri.starts_with(API_HOST))
        .ok_or_else(|| unexpected("the uploaded file has no address at Google"))?;
    let state = match file["state"].as_str() {
        Some("ACTIVE") => FileState::Active,
        // Not said yet, or still at work.
        None | Some("PROCESSING" | "STATE_UNSPECIFIED") => FileState::Processing,
        Some("FAILED") => FileState::Failed(
            file["error"]["message"]
                .as_str()
                .unwrap_or("Google could not process the file")
                .to_owned(),
        ),
        Some(other) => return Err(unexpected(format!("unknown file state {other}"))),
    };
    Ok(UploadedFile {
        name: name.to_owned(),
        uri: uri.to_owned(),
        state,
    })
}

/// Whether Google's words say it does not do this where the user is: its
/// API refuses some countries, and Omni edits no uploaded video in the
/// EEA, Switzerland or the UK.
pub(crate) fn region_limited(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    [
        "location is not supported",
        "not supported in your",
        "not available in your",
        "european economic area",
    ]
    .iter()
    .any(|words| text.contains(words))
}

/// What a refused edit means: as any refused submission, except that a
/// refusal for where the user is says so plainly.
fn edit_failure(response: &HttpResponse) -> ProviderFailure {
    let failure = google_failure(response);
    // Only a refusal of the request itself: a limit or an outage keeps its
    // own kind whatever its words mention.
    if matches!(response.status, 400 | 403) && region_limited(&failure.detail) {
        return region_failure(&failure.detail);
    }
    failure
}

fn region_failure(said: &str) -> ProviderFailure {
    ProviderFailure::new(
        ProviderFailureKind::NotAllowed,
        format!(
            "Google does not edit or extend clips for this account's region (no \
             uploaded videos in the EEA, Switzerland or the UK); make a new clip \
             instead, and let a follow-on start from the last frame only ({said})"
        ),
    )
}

/// Whether `name` is safe to put in a URL path: Google's resource name
/// characters (ids may be base64url, padding included), no way up, no
/// query.
pub(crate) fn is_resource_name(name: &str) -> bool {
    !name.is_empty()
        && !name.contains("..")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '-' | '_' | '.' | '=' | '~'))
}

/// Omni's work is an interaction; anything else is an operation of a model
/// Google shut down, saved by a job from before.
fn is_interaction(handle: &ClipHandle) -> bool {
    handle.0.starts_with("interactions/")
}

pub fn status_request(key: &ApiKey, handle: &ClipHandle) -> Option<HttpRequest> {
    is_resource_name(&handle.0)
        .then(|| with_key(HttpRequest::get(format!("{API_URL}/{}", handle.0)), key))
}

fn json_body(response: &HttpResponse) -> Result<Value, ProviderFailure> {
    serde_json::from_str(&response.body)
        .map_err(|error| unexpected(format!("unreadable response: {error}")))
}

/// Whether an error body is the Gemini API's own: an `error` with a
/// message and either a `status` (`UNAVAILABLE`) or a code in snake case
/// (`service_unavailable`, as the Interactions API documents), which that
/// API may wrap in a one-element array.
pub(crate) fn own_words(body: &Value) -> bool {
    let error = &body.get(0).unwrap_or(body)["error"];
    let snake_case =
        |code: &str| !code.is_empty() && code.chars().all(|c| c.is_ascii_lowercase() || c == '_');
    error["message"].is_string()
        && (error["status"].is_string() || error["code"].as_str().is_some_and(snake_case))
}

/// What a refused call means: Google's usual errors, and 404 when the key
/// cannot use the model. The Interactions API wraps its error in a
/// one-element array.
pub fn google_failure(response: &HttpResponse) -> ProviderFailure {
    let body: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
    let body = match body {
        Value::Array(mut errors) if !errors.is_empty() => errors.swap_remove(0),
        body => body,
    };
    if response.status == 404 {
        return ProviderFailure::new(
            ProviderFailureKind::NotAllowed,
            body["error"]["message"]
                .as_str()
                .unwrap_or("the model is not available to this key")
                .to_owned(),
        );
    }
    let mut unwrapped = HttpResponse::new(response.status, body.to_string());
    unwrapped.headers = response.headers.clone();
    failure(Provider::Gemini, &unwrapped)
}

/// Reads a submission's answer: the interaction to poll.
pub fn parse_submission(response: &HttpResponse) -> Result<ClipHandle, ProviderFailure> {
    let body = json_body(response)?;
    let handle = match body["id"].as_str() {
        Some(id) if !id.contains('/') => format!("interactions/{id}"),
        _ => return Err(unexpected("the submission answer has no interaction")),
    };
    if is_resource_name(&handle) {
        Ok(ClipHandle(handle))
    } else {
        Err(unexpected(
            "the submission answer has an unusable interaction",
        ))
    }
}

/// Whether a refusal reads as a safety or policy block.
pub(crate) fn is_safety(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    [
        "safety",
        "policy",
        "policies",
        "blocked",
        "responsible ai",
        "filtered",
    ]
    .iter()
    .any(|word| text.contains(word))
}

/// The error codes the API gives when policy, safety or content rules
/// blocked the output (the API errors page, "Generation blocked codes").
pub(crate) const BLOCKED_CODES: &[&str] = &[
    "safety",
    "recitation",
    "language",
    "prohibited_content",
    "spii",
    "blocklist",
    "image_safety",
    "image_prohibited_content",
    "image_recitation",
    "image_other",
    "content_blocked",
];

/// Work that ended in an error: declined when its code says it was
/// blocked or its message says safety, so the queue does not send (and
/// pay for) it again.
fn ended_with(model: &str, error: &Value) -> ClipStatus {
    let message = error["message"]
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let blocked = error["code"]
        .as_str()
        .is_some_and(|code| BLOCKED_CODES.contains(&code));
    let kind = match message {
        _ if blocked => ProviderFailureKind::Declined,
        Some(text) if is_safety(text) => ProviderFailureKind::Declined,
        // Not where the user is: going again changes nothing, and the
        // words say why.
        Some(text) if region_limited(text) => {
            return ClipStatus::Failed(region_failure(&format!(
                "{model} could not make the clip: {text}"
            )));
        }
        _ => ProviderFailureKind::ProviderDown,
    };
    ClipStatus::Failed(ProviderFailure::new(
        kind,
        match message {
            Some(text) => format!("{model} could not make the clip: {text}"),
            None => format!("{model} could not make the clip"),
        },
    ))
}

/// Every content block of an interaction's output: the model output steps,
/// and `outputs` as answers before the steps shape had it.
pub(crate) fn output_blocks(body: &Value) -> impl Iterator<Item = &Value> {
    let steps = body["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|step| step["type"].as_str() == Some("model_output"))
        .flat_map(|step| step["content"].as_array().into_iter().flatten());
    let outputs = body["outputs"].as_array().into_iter().flatten();
    steps.chain(outputs)
}

fn omni_video(body: &Value) -> Option<&Value> {
    output_blocks(body).find(|block| block["type"].as_str() == Some("video"))
}

/// Reads an Omni interaction. A finished clip comes inline, so `Done`
/// points back at the interaction for the download to read it again.
pub fn parse_omni_status(
    response: &HttpResponse,
    handle: &ClipHandle,
) -> Result<ClipStatus, ProviderFailure> {
    let body = json_body(response)?;
    match body["status"].as_str() {
        Some("queued") => Ok(ClipStatus::Queued),
        Some("in_progress") => Ok(ClipStatus::Running),
        Some("completed") => Ok(match omni_video(&body) {
            Some(video) if video["data"].as_str().is_some_and(|data| !data.is_empty()) => {
                ClipStatus::Done {
                    video: handle.0.clone(),
                }
            }
            Some(video)
                if video["uri"]
                    .as_str()
                    .is_some_and(|uri| uri.starts_with("https://")) =>
            {
                ClipStatus::Done {
                    video: video["uri"].as_str().unwrap_or_default().to_owned(),
                }
            }
            // A refusal comes back as text instead of a clip.
            _ => {
                let said: Vec<&str> = output_blocks(&body)
                    .filter(|block| block["type"].as_str() == Some("text"))
                    .filter_map(|block| block["text"].as_str())
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .collect();
                ClipStatus::Failed(ProviderFailure::new(
                    ProviderFailureKind::Declined,
                    match said.is_empty() {
                        true => "Gemini Omni Flash made no clip".to_owned(),
                        false => format!("Gemini Omni Flash made no clip: {}", said.join(" ")),
                    },
                ))
            }
        }),
        Some("failed") => Ok(ended_with("Gemini Omni Flash", &body["error"])),
        // Google does not say whether work stopped in these ways is
        // charged.
        Some("cancelled") => Ok(ClipStatus::Lost(unexpected(
            "the request was cancelled on Google",
        ))),
        Some("incomplete" | "requires_continuation" | "budget_exceeded") => Ok(ClipStatus::Lost(
            unexpected("Gemini Omni Flash stopped before the clip was done"),
        )),
        Some("requires_action") => Ok(ClipStatus::Lost(unexpected(
            "Gemini Omni Flash asked for more input",
        ))),
        Some(other) => Err(unexpected(format!("unknown interaction status {other}"))),
        None => Err(unexpected("the status answer has no status")),
    }
}

/// The clip inside a completed interaction.
pub fn parse_omni_clip(response: &HttpResponse) -> Result<GeneratedClip, ProviderFailure> {
    let body = json_body(response)?;
    let data = omni_video(&body)
        .and_then(|video| video["data"].as_str())
        .ok_or_else(|| unexpected("the interaction has no clip"))?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|error| unexpected(format!("unreadable clip: {error}")))?;
    mp4(bytes)
}

/// A submission Google took: the interaction to follow. Without it nobody
/// can follow the clip, which may still be made and billed.
fn accepted(response: &HttpResponse) -> Result<ClipSubmission, ProviderFailure> {
    let handle = parse_submission(response).map_err(|failure| {
        ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            format!(
                "Google took the submission and its answer does not say what it started, \
                 so the clip may have been made and billed ({})",
                failure.detail
            ),
        )
    })?;
    Ok(ClipSubmission {
        handle,
        quote: None,
    })
}

/// Whether `bytes` look like an MP4 file (an `ftyp` box first).
fn is_mp4(bytes: &[u8]) -> bool {
    bytes.get(4..8) == Some(b"ftyp")
}

fn mp4(bytes: Vec<u8>) -> Result<GeneratedClip, ProviderFailure> {
    if is_mp4(&bytes) {
        Ok(GeneratedClip { bytes })
    } else {
        Err(unexpected("the download is not an MP4 clip"))
    }
}

/// Makes clips with Gemini Omni Flash, over HTTPS.
pub struct GoogleClips<T = UreqTransport> {
    transport: T,
    backoff: Backoff,
    sleep: Sleeper,
}

impl GoogleClips {
    /// Submissions carry the image and downloads the clip: megabytes.
    pub const TIMEOUT: Duration = Duration::from_secs(300);

    /// A new connection for every request: a submission that fails on a
    /// kept connection that had died would look like one Google may have
    /// taken.
    pub fn new() -> Self {
        Self::with_transport(
            UreqTransport::for_paid_calls(Self::TIMEOUT).with_max_body(MAX_ANSWER_BYTES),
        )
    }
}

impl Default for GoogleClips {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> GoogleClips<T> {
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

    /// Sends a submission: the one call here that starts paid work. It
    /// goes once. The job has noted that it is being sent, and that note
    /// must not outlive a refusal by the seconds of a wait in here: coming
    /// back after "busy" is the job's and the queue's, with the note
    /// cleared.
    fn send_submission(&self, request: &HttpRequest) -> Result<HttpResponse, ProviderFailure> {
        let once = Backoff {
            retries: 0,
            ..self.backoff
        };
        once.send_paid(&self.transport, request, own_words, &self.sleep)
    }

    /// Uploads `video` through the Files API and waits until Google has
    /// processed it. Free: nothing is made yet.
    fn upload(&self, key: &ApiKey, video: &ClipVideo) -> Result<StagedVideo, ProviderFailure> {
        if video.bytes.len() as u64 > MAX_CLIP_BYTES {
            return Err(ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                "the clip is too large to upload",
            ));
        }
        let start = self.send(&upload_start_request(key, video.bytes.len()))?;
        if !(200..=299).contains(&start.status) {
            return Err(edit_failure(&start));
        }
        // Its bytes go only to Google's own API host.
        let url = start
            .header("x-goog-upload-url")
            .filter(|url| url.starts_with(API_HOST))
            .ok_or_else(|| unexpected("Google gave no address to upload the clip to"))?
            .to_owned();
        let uploaded = self.send(&upload_bytes_request(&url, video))?;
        if !(200..=299).contains(&uploaded.status) {
            return Err(edit_failure(&uploaded));
        }
        let mut file = parse_file(&uploaded)?;
        for _ in 0..FILE_CHECKS {
            match file.state {
                FileState::Active => return Ok(StagedVideo(file.uri)),
                FileState::Failed(why) => {
                    return Err(unexpected(format!(
                        "Google could not process the uploaded clip: {why}"
                    )));
                }
                FileState::Processing => {}
            }
            (self.sleep)(FILE_CHECK_DELAY);
            let asked = self.send(&with_key(
                HttpRequest::get(format!("{API_URL}/{}", file.name)),
                key,
            ))?;
            if !(200..=299).contains(&asked.status) {
                return Err(edit_failure(&asked));
            }
            file = parse_file(&asked)?;
        }
        match file.state {
            FileState::Active => Ok(StagedVideo(file.uri)),
            // Uploaded again on the queue's next try: uploads are free.
            _ => Err(ProviderFailure::new(
                ProviderFailureKind::ProviderDown,
                "Google is still processing the uploaded clip",
            )),
        }
    }

    /// Downloads a file Google serves (the key goes only to its API host).
    fn download_file(&self, key: &ApiKey, url: &str) -> Result<GeneratedClip, ProviderFailure> {
        let mut request = HttpRequest::get(url);
        if url.starts_with(API_HOST) {
            request = with_key(request, key);
        }
        let response = self
            .transport
            .send_for_bytes(&request, MAX_CLIP_BYTES)
            .map_err(|error| ProviderFailure::new(ProviderFailureKind::Unreachable, error.0))?;
        match response.status {
            200..=299 => mp4(response.bytes),
            403 | 404 | 410 => Err(unexpected(
                "the clip is no longer available to download (Google keeps it for a while only)",
            )),
            status => Err(ProviderFailure::new(
                ProviderFailureKind::ProviderDown,
                format!("the download failed (HTTP {status})"),
            )),
        }
    }
}

/// Requests are not cancelled at Google (`cancels_requests` stays false):
/// `POST /interactions/{id}/cancel` stops a background interaction, but
/// nothing Google documents says that a video stopped that way is not
/// billed (its background execution and pricing pages, read on
/// 2026-12-22), and stopping it would throw away a clip that may be paid.
impl<T: Transport> ClipGenerator for GoogleClips<T> {
    fn provider(&self) -> Provider {
        Provider::Gemini
    }

    fn models(&self) -> Vec<ClipModel> {
        models()
    }

    fn retired(&self) -> Vec<RetiredClipModel> {
        retired()
    }

    /// Nothing to hand over ahead: the image goes with the submission.
    fn stage_image(
        &self,
        _key: &ApiKey,
        _image: &ClipImage,
    ) -> Result<StagedImage, ProviderFailure> {
        Ok(StagedImage(INLINE.to_owned()))
    }

    /// Google has no idempotency key, so `submission` is not sent. A
    /// failure of kind `AnswerLost` means Google may have started the
    /// clip; any other means it did not.
    fn submit(
        &self,
        key: &ApiKey,
        request: &ClipRequest,
        _submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure> {
        if request.last.is_some() {
            return Err(bardo_domain::no_last_frame(&request.model));
        }
        let http = submit_request(key, request).ok_or_else(|| {
            ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                format!("{} is not a Google video model", request.model),
            )
        })?;
        let response = self.send_submission(&http)?;
        if !(200..=299).contains(&response.status) {
            return Err(google_failure(&response));
        }
        accepted(&response)
    }

    /// Omni edits a clip of 3 to 15 seconds at the resolution of each of
    /// its models, priced per second as a new clip is.
    fn clip_editing(&self) -> Option<ClipEditing> {
        Some(ClipEditing {
            models: CATALOG.iter().map(|spec| model_ref(spec.id)).collect(),
            shortest: Duration::from_secs(MIN_EDIT_SECONDS),
            longest: Duration::from_secs(MAX_EDIT_SECONDS),
        })
    }

    /// A small clip goes inline with the edit; a larger one is uploaded
    /// through the Files API and waited for until Google has processed it.
    /// Free either way: nothing is made yet.
    fn stage_video(&self, key: &ApiKey, video: &ClipVideo) -> Result<StagedVideo, ProviderFailure> {
        if !is_mp4(&video.bytes) {
            return Err(unexpected("the clip to edit is not an MP4 file"));
        }
        if video.bytes.len() <= MAX_INLINE_VIDEO_BYTES {
            return Ok(StagedVideo(INLINE.to_owned()));
        }
        self.upload(key, video)
    }

    /// Omni goes on from a video of any of its models' resolutions.
    fn clip_extending(&self) -> Option<ClipExtending> {
        Some(ClipExtending {
            models: CATALOG.iter().map(|spec| model_ref(spec.id)).collect(),
            durations: ClipDurations::Range {
                min: MIN_EXTEND_SECONDS,
                max: MAX_EXTEND_SECONDS,
            },
            context: Duration::from_secs(EXTEND_CONTEXT_SECONDS),
        })
    }

    /// Always through the Files API, whatever its size: Google documents
    /// extensions of uploaded videos that way only.
    fn stage_video_to_extend(
        &self,
        key: &ApiKey,
        video: &ClipVideo,
    ) -> Result<StagedVideo, ProviderFailure> {
        if !is_mp4(&video.bytes) {
            return Err(unexpected("the clip to extend is not an MP4 file"));
        }
        self.upload(key, video)
    }

    /// Sent once, as a new clip is: Google takes no idempotency key.
    fn submit_extend(
        &self,
        key: &ApiKey,
        request: &ClipExtendRequest,
        _submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure> {
        let http = extend_request(key, request).ok_or_else(|| {
            ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                format!("{} does not extend clips through Google", request.model),
            )
        })?;
        let response = self.send_submission(&http)?;
        if !(200..=299).contains(&response.status) {
            return Err(edit_failure(&response));
        }
        accepted(&response)
    }

    fn billed_seconds(
        &self,
        key: &ApiKey,
        model: &str,
        handle: &ClipHandle,
    ) -> Result<Option<u32>, ProviderFailure> {
        let (Some(http), Some((_, resolution))) = (
            status_request(key, handle).filter(|_| is_interaction(handle)),
            spec(model),
        ) else {
            return Ok(None);
        };
        let response = self.send(&http)?;
        match response.status {
            200..=299 => parse_billed_seconds(&response, resolution),
            _ => Err(google_failure(&response)),
        }
    }

    /// Sent once, as a new clip is: Google takes no idempotency key.
    fn submit_edit(
        &self,
        key: &ApiKey,
        request: &ClipEditRequest,
        _submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure> {
        let http = edit_request(key, request).ok_or_else(|| {
            ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                format!("{} does not edit clips through Google", request.model),
            )
        })?;
        let response = self.send_submission(&http)?;
        if !(200..=299).contains(&response.status) {
            return Err(edit_failure(&response));
        }
        accepted(&response)
    }

    /// A repeated submission starts, and bills, a second clip.
    fn dedupes_submissions(&self) -> bool {
        false
    }

    fn status(&self, key: &ApiKey, handle: &ClipHandle) -> Result<ClipStatus, ProviderFailure> {
        let http = status_request(key, handle)
            .ok_or_else(|| unexpected(format!("{} is not a Google request", handle.0)))?;
        if !is_interaction(handle) {
            // Nothing is left to ask: the clip may have been made, and
            // charged, before the model went away.
            return Ok(ClipStatus::Lost(unexpected(
                "Google no longer serves the model that was making this clip",
            )));
        }
        let response = self.send(&http)?;
        match response.status {
            200..=299 => parse_omni_status(&response, handle),
            // Gone for good: Google keeps work for a while only.
            404 => Ok(ClipStatus::Lost(unexpected(
                "Google does not know this request",
            ))),
            _ => Err(google_failure(&response)),
        }
    }

    fn download(&self, key: &ApiKey, video: &str) -> Result<GeneratedClip, ProviderFailure> {
        if video.starts_with("https://") {
            return self.download_file(key, video);
        }
        let handle = ClipHandle(video.to_owned());
        let http = status_request(key, &handle)
            .filter(|_| is_interaction(&handle))
            .ok_or_else(|| unexpected(format!("{video} is not a Google clip")))?;
        let response = self.send(&http)?;
        match response.status {
            200..=299 => parse_omni_clip(&response),
            404 => Err(unexpected("the clip is no longer available to download")),
            _ => Err(google_failure(&response)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn googles_error_reports_are_told_from_what_stands_in_front_of_it() {
        for own in [
            json!({ "error": { "code": 503, "message": "overloaded", "status": "UNAVAILABLE" } }),
            json!([{ "error": { "code": 503, "message": "overloaded", "status": "UNAVAILABLE" } }]),
            json!({ "error": { "code": "service_unavailable", "message": "overloaded" } }),
        ] {
            assert!(own_words(&own), "{own}");
        }
        for other in [
            json!({ "error": "upstream connect error" }),
            json!({ "error": { "code": 503 } }),
            json!({ "error": { "code": 503, "message": "Service Unavailable" } }),
            json!({ "error": { "code": "E503", "message": "upstream", "type": "proxy" } }),
            json!({ "message": "Service Unavailable" }),
            json!([]),
            json!("Bad Gateway"),
        ] {
            assert!(!own_words(&other), "{other}");
        }
    }

    #[test]
    fn the_default_model_comes_first_and_every_model_is_unique() {
        let models = models();
        assert_eq!(models[0].id.model(), DEFAULT_MODEL);
        let mut ids: Vec<_> = models.iter().map(|model| model.id.model()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len());
        for spec in CATALOG {
            let (model, resolution) = super::spec(spec.id).unwrap();
            assert!(!model.is_empty() && !model.contains('/'), "{}", spec.id);
            assert!(["720p", "1080p"].contains(&resolution), "{}", spec.id);
        }
    }

    #[test]
    fn a_retired_model_is_not_offered_and_its_replacement_is() {
        for &(id, name, replacement) in RETIRED {
            assert!(super::spec(id).is_none(), "{id} is still offered");
            assert!(super::spec(replacement).is_some(), "{id}: {replacement}");
            assert!(!name.is_empty(), "{id}");
            assert_eq!(
                id.rsplit_once('/').map(|(_, resolution)| resolution),
                replacement
                    .rsplit_once('/')
                    .map(|(_, resolution)| resolution),
                "{id} keeps its resolution"
            );
        }
        let mut ids: Vec<_> = RETIRED.iter().map(|(id, ..)| id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), RETIRED.len());
    }

    #[test]
    fn resource_names_cannot_leave_the_api() {
        assert!(is_resource_name(
            "models/veo-3.1-generate-preview/operations/a1b2"
        ));
        assert!(is_resource_name("interactions/v1_ChdBYmNk"));
        assert!(is_resource_name("interactions/v1_ChdBYmNk=="));
        assert!(!is_resource_name("models/../../evil"));
        assert!(!is_resource_name("models/x?key=1"));
        assert!(!is_resource_name("https://example.com/x"));
        assert!(!is_resource_name(""));
    }

    #[test]
    fn mp4_files_start_with_an_ftyp_box() {
        assert!(is_mp4(b"\0\0\0\x18ftypisom"));
        assert!(!is_mp4(b"<html>"));
    }
}
