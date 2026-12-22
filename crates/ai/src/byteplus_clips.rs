//! Scene clips straight from BytePlus ModelArk (#679): Seedance 2.6 and
//! 2.6 Flash (#730), 2.5, 2.5 Flash and 2.0, with the BytePlus key the
//! performed takes already use (ADR-0025).
//!
//! ModelArk makes a clip either from frames (`first_frame`, and
//! `last_frame` for a clip that ends on one) or from reference pictures
//! (`reference_image`), never both in one request (its API reference,
//! "Create a video generation task", read on 2026-12-18). So these models
//! take references only without frames, as Happy Wan does: with
//! references, the scene's picture goes as the first of them and the
//! prompt names each picture by its place, `@Image1` onward; a clip that
//! must start or end on an exact frame keeps its frames and goes without
//! references.
//!
//! Every picture goes inline, as a `data:` URI, so a scene clip needs
//! nothing of the bucket the takes stage their files in. ModelArk takes no
//! idempotency key: a submission is sent once, and when its answer is
//! lost the job looks for it in the task list by its seed, which Bardo
//! picks from the submission's own staging (`seed_of`), so no other
//! request has it.
//!
//! Seedance 2.5 has a draft mode (#604): a 480p draft made with
//! `draft: true`, whose final names only the draft's task and is made at
//! 1080p from the draft's own prompt, pictures and seed. The 2.6 series
//! and 2.5 Flash have none (the 2.6 and 2.5 series tutorial, read on
//! 2026-12-22), so they make full clips.
//!
//! ModelArk quotes nothing before a clip: the rate table prices it, per
//! second at the clip's resolution, from ModelArk's token rates without
//! a video in.

use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    ApiKey, ClipDraftTier, ClipDurations, ClipFinalRequest, ClipGenerator, ClipHandle, ClipImage,
    ClipModel, ClipModelRef, ClipReferenceLimits, ClipRequest, ClipStatus, ClipSubmission,
    DraftFinal, GeneratedClip, Provider, ProviderFailure, ProviderFailureKind, RequestCancel,
    StagedImage,
};
use base64::Engine as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::byteplus::{
    API_URL, bearer, cancel_queued, credentials, error_text, is_mp4, is_task_id, joined, json_body,
    modelark_failure, refused, status_request, unexpected,
};
use crate::http::{HttpRequest, HttpResponse, Transport, UreqTransport};
use crate::retry::{Backoff, Sleeper, thread_sleeper};

/// The longest prompt passed on: the clip's own prompt is held to this
/// length (`CLIP_PROMPT_CHARS`), and ModelArk advises a short one.
const MAX_PROMPT_CHARS: usize = 2_500;

/// The largest request body ModelArk takes (64 MB), less room for the
/// JSON around the pictures.
pub const MAX_BODY_BYTES: usize = 60_000_000;

/// A 30-second 1080p clip with 10-bit color is tens of megabytes.
pub const MAX_CLIP_BYTES: u64 = 512 * 1024 * 1024;

/// A draft of Seedance 2.5 can be finished within 14 days of its making
/// (for drafts made since 2026-10-28; the API reference, read on
/// 2026-12-18).
pub const DRAFT_LIFETIME: Duration = Duration::from_secs(14 * 24 * 60 * 60);

/// The largest picture ModelArk takes.
pub const MAX_IMAGE_BYTES: usize = 30_000_000;

/// What a staged picture starts with: it travels with the submission, and
/// what follows names the submission's staging.
const INLINE: &str = "inline-";

/// How many of the account's latest tasks a lost answer is looked for in.
const LIST_PAGE: u32 = 500;

/// A clip model Bardo offers on ModelArk, as `{name}/{resolution}`: its
/// own id, not ModelArk's, so it never meets a take model in the rate
/// table.
struct Spec {
    id: &'static str,
    /// The model as ModelArk names it.
    model: &'static str,
    resolution: &'static str,
    name: [&'static str; 3],
    durations: fn() -> ClipDurations,
    references: ClipReferenceLimits,
    /// Whether it states its task type (`omni_reference_task_type`): the
    /// 2.6 and 2.5 series only.
    task_type: bool,
    /// Its 480p draft tier, by Bardo's id, for a model with draft mode.
    draft: Option<&'static str>,
}

const SEEDANCE_2_5: &str = "dreamina-seedance-2-5-260628";
const SEEDANCE_2_6: &str = "dreamina-seedance-2-6-261215";
const SEEDANCE_2_6_FLASH: &str = "dreamina-seedance-2-6-flash-261215";

/// The provider's default first: Seedance 2.6 Flash at 720p, the
/// cheapest of them (US$ 0.10 a second). The 2.6 series was added on
/// 2026-12-22 (#730) without its 4K, which Bardo renders nothing at.
/// Seedance 2.5 stays for its drafts, and 2.5 Flash because ModelArk
/// still serves it to the channels and scenes that chose it.
const CATALOG: &[Spec] = &[
    Spec {
        id: "seedance-2-6-flash/720p",
        model: SEEDANCE_2_6_FLASH,
        resolution: "720p",
        name: ["Seedance", "2.6 Flash", "720p"],
        durations: || ClipDurations::Range { min: 4, max: 30 },
        references: ClipReferenceLimits {
            images: 10,
            with_frames: false,
        },
        task_type: true,
        draft: None,
    },
    Spec {
        id: "seedance-2-6-flash/1080p",
        model: SEEDANCE_2_6_FLASH,
        resolution: "1080p",
        name: ["Seedance", "2.6 Flash", "1080p"],
        durations: || ClipDurations::Range { min: 4, max: 30 },
        references: ClipReferenceLimits {
            images: 10,
            with_frames: false,
        },
        task_type: true,
        draft: None,
    },
    Spec {
        id: "seedance-2-6/720p",
        model: SEEDANCE_2_6,
        resolution: "720p",
        name: ["Seedance", "2.6", "720p"],
        durations: || ClipDurations::Range { min: 4, max: 30 },
        references: ClipReferenceLimits {
            images: 30,
            with_frames: false,
        },
        task_type: true,
        draft: None,
    },
    Spec {
        id: "seedance-2-6/1080p",
        model: SEEDANCE_2_6,
        resolution: "1080p",
        name: ["Seedance", "2.6", "1080p"],
        durations: || ClipDurations::Range { min: 4, max: 30 },
        references: ClipReferenceLimits {
            images: 30,
            with_frames: false,
        },
        task_type: true,
        draft: None,
    },
    Spec {
        id: "seedance-2-5-flash/720p",
        model: "dreamina-seedance-2-5-flash-261115",
        resolution: "720p",
        name: ["Seedance", "2.5 Flash", "720p"],
        durations: || ClipDurations::Range { min: 4, max: 30 },
        // Omni reference: at most 10 pictures.
        references: ClipReferenceLimits {
            images: 10,
            with_frames: false,
        },
        task_type: true,
        draft: None,
    },
    Spec {
        id: "seedance-2-5/1080p",
        model: SEEDANCE_2_5,
        resolution: "1080p",
        name: ["Seedance", "2.5", "1080p"],
        durations: || ClipDurations::Range { min: 4, max: 30 },
        references: ClipReferenceLimits {
            images: 30,
            with_frames: false,
        },
        task_type: true,
        draft: Some(DRAFT_ID),
    },
    Spec {
        id: "seedance-2-0/1080p",
        model: "dreamina-seedance-2-0-260128",
        resolution: "1080p",
        name: ["Seedance", "2.0", "1080p"],
        durations: || ClipDurations::Range { min: 4, max: 15 },
        references: ClipReferenceLimits {
            images: 9,
            with_frames: false,
        },
        task_type: false,
        draft: None,
    },
];

/// Seedance 2.5's draft tier: the same model at 480p with `draft: true`.
pub const DRAFT_ID: &str = "seedance-2-5/480p";

fn model_ref(id: &str) -> ClipModelRef {
    ClipModelRef::new(Provider::BytePlus, id).expect("catalog models are valid")
}

/// The models Bardo offers through ModelArk, the default first.
pub fn models() -> Vec<ClipModel> {
    CATALOG
        .iter()
        .map(|spec| ClipModel {
            id: model_ref(spec.id),
            name: bardo_domain::ModelName::new(spec.name[0], spec.name[1], spec.name[2]),
            durations: (spec.durations)(),
            ends_on_frame: true,
            draft: spec.draft.map(|draft| ClipDraftTier {
                model: model_ref(draft),
                resolution: "480p",
                final_way: DraftFinal::Finishes,
                final_model: model_ref(spec.id),
                lifetime: Some(DRAFT_LIFETIME),
            }),
            references: Some(spec.references),
        })
        .collect()
}

/// The catalog entry a request names, and whether it is its draft tier.
fn spec(id: &str) -> Option<(&'static Spec, bool)> {
    if let Some(spec) = CATALOG.iter().find(|spec| spec.id == id) {
        return Some((spec, false));
    }
    CATALOG
        .iter()
        .find(|spec| spec.draft == Some(id))
        .map(|spec| (spec, true))
}

/// The seed a submission goes with: from its staging, which is new for
/// every submission the job makes and the same when it looks for it, so
/// the task list shows which task is this submission's. ModelArk takes
/// 0 to 2,147,483,647.
pub fn seed_of(request: &ClipRequest) -> u32 {
    let digest = Sha256::digest(request.image.0.as_bytes());
    u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) & 0x7fff_ffff
}

fn data_uri(image: &ClipImage) -> String {
    format!(
        "data:{};base64,{}",
        image.format.mime(),
        base64::engine::general_purpose::STANDARD.encode(&image.bytes)
    )
}

/// The clip's prompt with each of its first `count` pictures named as
/// ModelArk's prompts name them: "Reference 2, Ana:" becomes
/// "Reference 2 (@Image2), Ana:". Every other prompt is left as it is.
pub fn with_image_names(prompt: &str, count: usize) -> String {
    // Only the references block names pictures: a line of the motion
    // that happens to read alike is left as it is.
    let Some(start) = prompt.find(REFERENCES_BLOCK) else {
        return prompt.to_owned();
    };
    let (motion, block) = prompt.split_at(start);
    let mut block = block.to_owned();
    for n in (1..=count).rev() {
        let line = format!("\nReference {n}, ");
        let named = format!("\nReference {n} (@Image{n}), ");
        block = block.replacen(&line, &named, 1);
    }
    // The names lengthen the prompt: the motion gives way, as it does for
    // the references themselves, so the rules at the end always fit.
    let room = MAX_PROMPT_CHARS.saturating_sub(block.chars().count());
    let motion = match motion.chars().count() > room {
        true => {
            let mut cut: String = motion.chars().take(room.saturating_sub(1)).collect();
            cut.push('…');
            cut
        }
        false => motion.to_owned(),
    };
    format!("{motion}{block}")
}

/// Where the clip's references block starts
/// (`clip_prompt_with_references`).
const REFERENCES_BLOCK: &str = "\n\nReferences (";

/// Why a request goes nowhere, nothing sent.
fn not_allowed(detail: impl Into<String>) -> ProviderFailure {
    ProviderFailure::new(ProviderFailureKind::NotAllowed, detail)
}

/// The JSON body that starts a clip or its draft. With references the
/// scene's picture goes as the first of them and the clip keeps the
/// scene's shape; without, it starts on the scene's picture (and ends on
/// the last frame, when there is one) at the picture's own shape.
pub fn clip_body(request: &ClipRequest) -> Result<Value, ProviderFailure> {
    let (spec, draft) = spec(&request.model)
        .ok_or_else(|| not_allowed(format!("{} is not a ModelArk video model", request.model)))?;
    if request.guide.is_some() {
        return Err(not_allowed(format!(
            "{} takes no reference videos from Bardo",
            request.model
        )));
    }
    let references = &request.references;
    if !references.is_empty() {
        if request.last.is_some() {
            return Err(not_allowed(format!(
                "{} takes references only without frames",
                request.model
            )));
        }
        // The scene's picture goes as the first reference.
        if references.len() + 1 > usize::from(spec.references.images) {
            return Err(not_allowed(format!(
                "{} takes fewer reference pictures",
                request.model
            )));
        }
    }
    let pictures = match references.is_empty() {
        true => 0,
        false => references.len() + 1,
    };
    let prompt: String = with_image_names(&request.prompt, pictures)
        .chars()
        .take(MAX_PROMPT_CHARS)
        .collect();
    let mut content = vec![json!({ "type": "text", "text": prompt })];
    let all = std::iter::once(&request.first_frame)
        .chain(request.last.as_ref().map(|last| &last.frame))
        .chain(references.iter().filter_map(|r| r.picture.as_ref()));
    for image in all {
        if image.bytes.len() >= MAX_IMAGE_BYTES {
            return Err(not_allowed(
                "a picture is too large for ModelArk (30 MB each)",
            ));
        }
    }
    let picture = |image: &ClipImage, role: &str| json!({ "type": "image_url", "image_url": { "url": data_uri(image) }, "role": role });
    if references.is_empty() {
        content.push(picture(&request.first_frame, "first_frame"));
        if let Some(last) = &request.last {
            content.push(picture(&last.frame, "last_frame"));
        }
    } else {
        content.push(picture(&request.first_frame, "reference_image"));
        for reference in references {
            // A picture that can no longer be read is never replaced by
            // another: the request is not sent.
            let image = reference
                .picture
                .as_ref()
                .ok_or_else(|| not_allowed("a reference picture could not be read"))?;
            content.push(picture(image, "reference_image"));
        }
    }
    let mut body = json!({
        "model": spec.model,
        "content": content,
        "resolution": if draft { "480p" } else { spec.resolution },
        // With frames, the clip keeps the first frame's shape (Seedance
        // 2.5 takes nothing else); with references, the scene's.
        "ratio": if references.is_empty() { "adaptive" } else { request.aspect.code() },
        "duration": request.seconds,
        "seed": seed_of(request),
        // The narration is the soundtrack.
        "generate_audio": false,
        "watermark": false,
    });
    if spec.task_type && !references.is_empty() {
        body["omni_reference_task_type"] = json!("reference");
    }
    if draft {
        body["draft"] = json!(true);
    }
    Ok(body)
}

/// The JSON body of a draft's final: only the draft's task, at 1080p.
/// ModelArk reuses the draft's prompt, pictures, length, shape and seed,
/// and refuses them sent again.
pub fn final_body(request: &ClipFinalRequest) -> Result<Value, ProviderFailure> {
    let (spec, draft) = spec(&request.model)
        .ok_or_else(|| not_allowed(format!("{} is not a ModelArk video model", request.model)))?;
    if draft || spec.draft.is_none() || !is_task_id(&request.draft.0) {
        return Err(bardo_domain::no_draft_final(Provider::BytePlus));
    }
    Ok(json!({
        "model": spec.model,
        "content": [{ "type": "draft_task", "draft_task": { "id": request.draft.0 } }],
        "resolution": spec.resolution,
        "watermark": false,
    }))
}

fn tasks_url() -> String {
    format!("{API_URL}/contents/generations/tasks")
}

/// The account's latest tasks, for finding a submission whose answer was
/// lost.
pub fn list_request(key: &ApiKey, model: &str) -> Result<HttpRequest, ProviderFailure> {
    let credentials = credentials(key)?;
    Ok(bearer(
        HttpRequest::get(format!(
            "{}?page_num=1&page_size={LIST_PAGE}&filter.model={model}",
            tasks_url()
        )),
        &credentials,
    ))
}

/// Reads a submission's answer: the task id.
pub fn parse_submission(response: &HttpResponse) -> Result<ClipHandle, ProviderFailure> {
    // ModelArk took it: an answer that cannot be read is a lost one.
    let body = json_body(response).map_err(|failure| {
        ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            format!("{}; the clip may have started", failure.detail),
        )
    })?;
    body["id"]
        .as_str()
        .filter(|id| is_task_id(id))
        .map(|id| ClipHandle(id.to_owned()))
        .ok_or_else(|| {
            ProviderFailure::new(
                ProviderFailureKind::AnswerLost,
                "the submission's answer has no task id; the clip may have started",
            )
        })
}

/// Reads the task list: the task of `model` with `seed` (a draft when
/// `draft`), the newest first; `None` when there is none.
pub fn parse_list(
    response: &HttpResponse,
    model: &str,
    seed: u32,
    draft: bool,
) -> Result<Option<ClipHandle>, ProviderFailure> {
    let body = json_body(response)?;
    let items = body["items"]
        .as_array()
        .ok_or_else(|| unexpected("the task list has no items"))?;
    let mut found: Vec<(u64, &str)> = items
        .iter()
        .filter(|item| item["model"].as_str().is_none_or(|named| named == model))
        .filter(|item| item["seed"].as_u64() == Some(u64::from(seed)))
        .filter(|item| item["draft"].as_bool().unwrap_or(false) == draft)
        .filter(|item| item["draft_task_id"].as_str().is_none_or(str::is_empty))
        .filter_map(|item| {
            let id = item["id"].as_str().filter(|id| is_task_id(id))?;
            Some((item["created_at"].as_u64().unwrap_or(0), id))
        })
        .collect();
    found.sort_by_key(|item| std::cmp::Reverse(item.0));
    Ok(found.first().map(|(_, id)| ClipHandle((*id).to_owned())))
}

/// Reads a task's status.
pub fn parse_status(response: &HttpResponse) -> Result<ClipStatus, ProviderFailure> {
    let task = json_body(response)?;
    match task["status"].as_str() {
        Some("queued") => Ok(ClipStatus::Queued),
        Some("running") => Ok(ClipStatus::Running),
        Some("succeeded") => task["content"]["video_url"]
            .as_str()
            .filter(|url| url.starts_with("https://"))
            .map(|video| ClipStatus::Done {
                video: video.to_owned(),
            })
            // Billed, and nothing to fetch.
            .map_or_else(
                || {
                    Ok(ClipStatus::Lost(unexpected(
                        "the finished task has no video",
                    )))
                },
                Ok,
            ),
        Some("failed") => {
            let (code, message) = error_text(&task["error"]).unwrap_or_default();
            let text = joined(&code, &message);
            let failure = if refused(&code) {
                ProviderFailure::new(ProviderFailureKind::Declined, text)
            } else if code.starts_with("InvalidParameter") {
                unexpected(format!("BytePlus could not make the clip: {text}"))
            } else if text.is_empty() {
                ProviderFailure::new(
                    ProviderFailureKind::ProviderDown,
                    "BytePlus could not make the clip",
                )
            } else {
                ProviderFailure::new(
                    ProviderFailureKind::ProviderDown,
                    format!("BytePlus could not make the clip: {text}"),
                )
            };
            Ok(ClipStatus::Failed(failure))
        }
        Some("expired") => Ok(ClipStatus::Failed(ProviderFailure::new(
            ProviderFailureKind::ProviderDown,
            "the clip ran out of time on BytePlus",
        ))),
        Some("cancelled") => Ok(ClipStatus::Failed(unexpected(
            "the task was cancelled on BytePlus",
        ))),
        Some(other) => Err(unexpected(format!("unknown task status {other}"))),
        None => Err(unexpected("the status answer has no status")),
    }
}

/// Names a submission's staging: random, so nothing in it names the user.
pub type Namer = Arc<dyn Fn() -> String + Send + Sync>;

/// Makes scene clips with Seedance on ModelArk, over HTTPS.
pub struct BytePlusClips<T = UreqTransport> {
    transport: T,
    backoff: Backoff,
    sleep: Sleeper,
    names: Namer,
}

impl BytePlusClips {
    /// The pictures go up inline and the clip comes down: megabytes.
    pub const TIMEOUT: Duration = Duration::from_secs(300);

    pub fn new() -> Self {
        Self::with_transport(UreqTransport::for_paid_calls(Self::TIMEOUT))
    }
}

impl Default for BytePlusClips {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> BytePlusClips<T> {
    pub fn with_transport(transport: T) -> Self {
        Self {
            transport,
            backoff: Backoff::default(),
            sleep: thread_sleeper(),
            names: Arc::new(|| uuid::Uuid::new_v4().to_string()),
        }
    }

    /// Replaces how the adapter waits between retries.
    pub fn with_sleeper(mut self, sleep: Sleeper) -> Self {
        self.sleep = sleep;
        self
    }

    /// Replaces how stagings are named.
    pub fn with_names(mut self, names: Namer) -> Self {
        self.names = names;
        self
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    /// A free call (a status, the task list), retried on a hiccup.
    fn send(&self, request: &HttpRequest) -> Result<HttpResponse, ProviderFailure> {
        self.backoff
            .send(&self.transport, request, &self.sleep)
            .map_err(|error| ProviderFailure::new(ProviderFailureKind::Unreachable, error.0))
    }

    /// A paid call: sent once. No answer is a lost answer unless the
    /// request never left.
    fn send_once(&self, request: &HttpRequest) -> Result<ClipSubmission, ProviderFailure> {
        let response = self.transport.send(request).map_err(|error| {
            let kind = match error.never_left() {
                true => ProviderFailureKind::Unreachable,
                false => ProviderFailureKind::AnswerLost,
            };
            ProviderFailure::new(kind, error.0)
        })?;
        if !(200..=299).contains(&response.status) {
            let failure = modelark_failure(&response);
            // A server error may come after the task was made (a gateway's
            // 502 or 504): it is looked for, never sent again. ModelArk
            // busy (429) started nothing.
            if response.status >= 500 {
                return Err(ProviderFailure::new(
                    ProviderFailureKind::AnswerLost,
                    format!("{}; the clip may have started", failure.detail),
                ));
            }
            return Err(failure);
        }
        Ok(ClipSubmission {
            handle: parse_submission(&response)?,
            quote: None,
        })
    }
}

impl<T: Transport> ClipGenerator for BytePlusClips<T> {
    fn provider(&self) -> Provider {
        Provider::BytePlus
    }

    fn models(&self) -> Vec<ClipModel> {
        models()
    }

    /// Nothing to hand over ahead: the picture goes with the submission.
    /// The name it gets picks the submission's seed (`seed_of`).
    fn stage_image(
        &self,
        _key: &ApiKey,
        _image: &ClipImage,
    ) -> Result<StagedImage, ProviderFailure> {
        Ok(StagedImage(format!("{INLINE}{}", (self.names)())))
    }

    /// ModelArk takes no idempotency key.
    fn dedupes_submissions(&self) -> bool {
        false
    }

    /// The task list shows each task's seed.
    fn lists_submissions(&self) -> bool {
        true
    }

    /// Refuses, nothing sent, a request ModelArk would refuse for its
    /// size or shape.
    fn check_submit(&self, key: &ApiKey, request: &ClipRequest) -> Result<(), ProviderFailure> {
        credentials(key)?;
        let body = clip_body(request)?.to_string();
        if body.len() > MAX_BODY_BYTES {
            return Err(not_allowed(
                "the pictures are too large for one ModelArk request (64 MB)",
            ));
        }
        Ok(())
    }

    fn find_submitted(
        &self,
        key: &ApiKey,
        request: &ClipRequest,
    ) -> Result<Option<ClipHandle>, ProviderFailure> {
        let (spec, draft) = spec(&request.model).ok_or_else(|| {
            not_allowed(format!("{} is not a ModelArk video model", request.model))
        })?;
        let response = self.send(&list_request(key, spec.model)?)?;
        if !(200..=299).contains(&response.status) {
            return Err(modelark_failure(&response));
        }
        parse_list(&response, spec.model, seed_of(request), draft)
    }

    fn submit(
        &self,
        key: &ApiKey,
        request: &ClipRequest,
        _submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure> {
        let credentials = credentials(key)?;
        let body = clip_body(request)?.to_string();
        if body.len() > MAX_BODY_BYTES {
            return Err(not_allowed(
                "the pictures are too large for one ModelArk request (64 MB)",
            ));
        }
        self.send_once(&bearer(
            HttpRequest::post_json(tasks_url(), body),
            &credentials,
        ))
    }

    /// Starts the final of an approved draft of Seedance 2.5: sent once,
    /// like a clip.
    fn submit_final(
        &self,
        key: &ApiKey,
        request: &ClipFinalRequest,
        _submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure> {
        let credentials = credentials(key)?;
        let body = final_body(request)?.to_string();
        self.send_once(&bearer(
            HttpRequest::post_json(tasks_url(), body),
            &credentials,
        ))
    }

    fn status(&self, key: &ApiKey, handle: &ClipHandle) -> Result<ClipStatus, ProviderFailure> {
        if !is_task_id(&handle.0) {
            return Err(unexpected(format!("{} is not a ModelArk task", handle.0)));
        }
        let credentials = credentials(key)?;
        let response = self.send(&status_request(&credentials, handle))?;
        match response.status {
            200..=299 => parse_status(&response),
            // Tasks are kept seven days; it may have been billed.
            404 => Ok(ClipStatus::Lost(unexpected(
                "BytePlus no longer knows this task",
            ))),
            _ => Err(modelark_failure(&response)),
        }
    }

    fn cancels_requests(&self) -> bool {
        true
    }

    fn cancel(&self, key: &ApiKey, handle: &ClipHandle) -> Result<RequestCancel, ProviderFailure> {
        if !is_task_id(&handle.0) {
            return Ok(RequestCancel::Kept);
        }
        cancel_queued(
            &credentials(key)?,
            handle,
            |request| self.send(request),
            |request| {
                self.transport.send(request).map_err(|error| {
                    ProviderFailure::new(ProviderFailureKind::Unreachable, error.0)
                })
            },
        )
    }

    /// The video link takes no key, and lasts 24 hours.
    fn download(&self, _key: &ApiKey, video: &str) -> Result<GeneratedClip, ProviderFailure> {
        if !video.starts_with("https://") {
            return Err(unexpected("the clip's address is not HTTPS"));
        }
        let response = self
            .transport
            .send_for_bytes(&HttpRequest::get(video), MAX_CLIP_BYTES)
            .map_err(|error| ProviderFailure::new(ProviderFailureKind::Unreachable, error.0))?;
        match response.status {
            200..=299 if is_mp4(&response.bytes) => Ok(GeneratedClip {
                bytes: response.bytes,
            }),
            200..=299 => Err(unexpected("the download is not an MP4 clip")),
            403 | 404 | 410 => Err(unexpected(
                "the clip is no longer available to download (ModelArk keeps it for 24 hours)",
            )),
            status => Err(ProviderFailure::new(
                ProviderFailureKind::ProviderDown,
                format!("the download failed (HTTP {status})"),
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_is_unique_and_the_draft_tier_is_its_own_id() {
        let models = models();
        let mut ids: Vec<&str> = models.iter().map(|model| model.id.model()).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), CATALOG.len());
        assert!(!ids.contains(&DRAFT_ID));
        // Never one of ModelArk's names, which the take models use.
        assert!(ids.iter().all(|id| !id.starts_with("dreamina-")));
    }
}
