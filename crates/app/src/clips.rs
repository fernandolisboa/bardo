//! Video clip use cases (PRD stories 9, 37-39): a video provider animates a
//! scene's image into a short clip, moved by the scene's motion prompt (the
//! image prompt unless the user writes one). A channel picks the model its
//! clips use; any scene can pick another. The clip is as long as the scene
//! is narrated, within what the model allows. A scene without a clip keeps
//! its still image.
//!
//! Clips are made by a job per run. It hands each scene's image to the
//! provider, submits all of them, then polls them together and saves each
//! clip as it is ready. The provider's request ids are saved before any
//! waiting, so a restart (or a retry of a cancelled job) polls the same
//! requests instead of paying for them twice. A scene that fails does not
//! stop the others. A new clip waits beside the current one until the user
//! accepts it, like a new image.
//!
//! A clip the job saved is delivered for good: the job notes the scene in
//! its saved state, and a retry never fetches or sends that scene again,
//! whatever the user did with the clip since (rejected it, replaced it,
//! went back to the still image). A scene the job has nothing on its way
//! for, and that another job animated after this one was started, is left
//! to that clip.
//!
//! A scene whose request ended without a clip (the provider failed it,
//! declined it or lost it) is sent again only when the user retries the
//! job: a new submission is a new paid request. The job notes the end in
//! its saved state, so neither the queue trying again after an outage nor
//! a run picked up after the app closed sends it, and its failure is
//! never one the queue retries, whatever the provider called it. The
//! queue tells the handler when the user retries (`asked_again`), in the
//! same save as the retry, and only then are the notes dropped.
//!
//! A clip edit (#370) is an order of the same job: the scene's clip goes to
//! a provider that edits clips (Gemini Omni) with an English instruction,
//! under the same once-only, cost and review rules, and the edited clip
//! waits for review beside the current one. The scene's image is left as
//! it is.
//!
//! A follow-on may extend the clip before (#494), with a model that extends
//! clips: the end of that clip, as the cut shows it, is cut out on this
//! computer and handed over instead of its last frame, and only the new
//! seconds of what comes back are the scene's clip. Which seconds the
//! provider bills is not documented, so it is priced, checked against the
//! budgets and recorded at the most it may bill, and the record is put
//! right with what the provider's usage says once the clip is made.
//!
//! A clip is billed when its provider makes it, not when Bardo fetches it,
//! so its cost is recorded when the provider accepts the request: a clip
//! still being made counts against the video's cap and the budgets, and so
//! does one of a run that was cancelled or whose plan was replaced. A
//! request the provider then fails is not billed, and its record is taken
//! back. One the provider no longer knows, or that stopped without the
//! provider saying it made nothing, may have been billed: its record stays.
//!
//! Cancelling a run stops the waiting, not the provider: a request already
//! submitted may still finish and be billed. Retrying the cancelled job
//! picks it up. A finished clip that cannot be downloaded keeps its
//! request, too: retrying fetches it again and never submits the scene
//! again on its own.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use bardo_domain::{
    ApiKey, AspectRatio, ClipDraftOf, ClipEditRequest, ClipExtendRequest, ClipExtending,
    ClipFinalRequest, ClipGenerator, ClipHandle, ClipImage, ClipLength, ClipModel, ClipModelRef,
    ClipReference, ClipReferenceJob, ClipRequest, ClipStatus, ClipStep, ClipSubmission, ClipVideo,
    CostPurpose, CostRecordId, DrawnReference, FrameSource, Generation, GenerationId, ImageFormat,
    Job, JobFailure, JobFailureKind, JobId, JobKind, JobRepository, LastFrame, Metered, Money,
    NarrationRepository, ProductionMode, ProfileId, Progress, ProjectFiles, Provider,
    ProviderFailure, ProviderFailureKind, RepositoryError, RequestCancel, ReviewKind, Scene,
    SceneClip, ScenePlan, ScenePlanId, ScenePlanRepository, ScenePrompt, SecretStore, StagedImage,
    StagedVideo, StretchLimit, TokenUsage, VideoProject, VideoProjectId,
};
use bardo_media::MediaEngine;
use serde::{Deserialize, Serialize};

use crate::Text;
use crate::costs::{BudgetConsent, CostBook, PaidCall, PlannedCall, SpendEstimate};
use crate::jobs::{JobContext, JobHandler};
use crate::production::StepMakes;
use crate::scenes::{Outgoing, id, parse, to_json, unexpected};
use crate::video_models::OwnClip;
use crate::{Bardo, KeyState, SceneError};

mod paid;

pub(crate) use paid::PaidAhead;
pub use paid::{ClipsAsked, PaidClips};
use paid::{Paid, RetryLeft, held_requests};

/// How many rounds of status checks in a row may all fail on the
/// provider's side before the job gives up for now (the queue retries it
/// later, polling the same requests).
pub(crate) const MAX_HICCUPS: u32 = 10;

/// How long after sending a submission whose answer was lost the job
/// keeps looking for it before saying it may have started unseen: the
/// provider's library can take a moment to list a new clip.
/// Tests look at once.
fn lookup_grace_secs() -> u64 {
    if cfg!(test) { 0 } else { 120 }
}

fn now_secs() -> u64 {
    bardo_domain::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// The clips part of a project's scenes panel.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ClipsView {
    /// Every model the user can pick, each provider's default first.
    pub models: Vec<ClipModel>,
    /// The model of scenes without their own: the production mode's, else
    /// the channel's, else the provider's default. `None` when no provider
    /// is set up.
    pub default_model: Option<ClipModel>,
    /// The name of the model the channel was saved with, when its provider
    /// retired it and `default_model` is the one that took its place.
    pub default_replaces: Option<String>,
    /// The video's production mode (#248), which says which scenes
    /// "animate missing" animates.
    pub mode: ProductionMode,
    /// How far the channel's clips are stretched over a scene a little
    /// longer than a length their model makes (#260); `None` when every
    /// clip covers its scene.
    pub stretch: Option<StretchLimit>,
    /// One per scene of the plan, in order.
    pub scenes: Vec<SceneClipView>,
    /// The scenes "animate missing" would animate: the ones the mode
    /// animates with an image, no clip and no clip being made.
    pub missing: Vec<usize>,
    /// How many of them have a clip paid for already, held by a stopped
    /// job (#297): animating them fetches it.
    pub missing_paid: usize,
    /// What animating the others would cost; `None` when none is left to
    /// pay for.
    pub missing_estimate: Option<SpendEstimate>,
    /// What the finals of the drafts among them would cost afterwards
    /// (#617); `None` when none of them is a draft.
    pub missing_finals: Option<SpendEstimate>,
    /// What the AI review that follows one new clip by itself costs
    /// (#792); `None` while none follows. The estimates here hold it, a
    /// scene's own price does not.
    pub check: Option<SpendEstimate>,
}

/// One scene's clip settings and work.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneClipView {
    /// The model its next clip uses; `None` when the model it picked is no
    /// longer offered and nothing took its place.
    pub model: Option<ClipModel>,
    /// The name of the model the scene picked, when its provider retired
    /// it and `model` is the one that took its place.
    pub replaces: Option<String>,
    /// How long its next clip would be.
    pub seconds: Option<u32>,
    /// The seconds its price counts: the clip's, or for one that extends
    /// the clip before (#494) the most its provider may bill.
    pub billed_seconds: Option<u32>,
    /// Whether its next clip extends the clip before: its price is then
    /// the most it may cost.
    pub price_up_to: bool,
    /// Whether that is shorter than the scene on purpose: the clip would
    /// play slowed, to end when the scene does (#260).
    pub stretched: bool,
    /// What its next clip would cost at the rate table's price; `None`
    /// when no rate covers the model.
    pub price: Option<Money>,
    /// Whether a stopped job holds a clip already paid for that is the one
    /// its next clip would be (#297): *Animate* fetches it at no new cost,
    /// and `price` is a new one's.
    pub paid: bool,
    /// The latest clip job that animates it.
    pub job: Option<Job>,
    /// *Start from the previous scene* (#446).
    pub follow_on: FollowOnView,
    /// What its next clip is (#604): a draft when the channel makes drafts
    /// first and the model has a draft tier, else a clip at the model's
    /// own resolution. `price` is that step's.
    pub step: ClipStep,
    /// When the next clip is a draft: what a clip at the model's own
    /// resolution would cost instead, for the user's explicit *Generate
    /// at full resolution*.
    pub full_price: Option<Money>,
    /// When the next clip is a draft: what its final would cost after it
    /// (#617), so a draft is never shown as the whole price of the scene.
    pub draft_final_price: Option<Money>,
    /// When the scene's clip is a draft: how its final is made and what
    /// it costs (#604).
    pub final_offer: Option<FinalOffer>,
}

/// The final a scene's draft clip can have (#604).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalOffer {
    /// The model finishes its draft, or the draft is upscaled.
    pub way: bardo_domain::DraftFinal,
    /// What the final costs at the rate table's price; `None` when no
    /// rate covers it.
    pub price: Option<Money>,
    /// The draft is past the time its model finishes drafts in: only a new
    /// clip at full resolution is left.
    pub expired: bool,
    /// The provider that makes the final is no longer offered.
    pub unavailable: bool,
}

/// A scene's follow-on switches and what the Clips stage says of them
/// (#446).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FollowOnView {
    /// Whether *Start from the previous scene* is offered: a drawn scene
    /// after a scene with a picture.
    pub offered: bool,
    /// Whether it is on.
    pub on: bool,
    /// Whether *and end on this scene's image* is offered: its model ends
    /// on a frame.
    pub ends_offered: bool,
    pub ends_on_image: bool,
    /// Whether *and continue its clip* is offered (#494): its model
    /// extends clips.
    pub extends_offered: bool,
    pub extends_before: bool,
    /// Whether that is on with no clip to go on from: the scene before
    /// ends on a picture and no clip of it is being made.
    pub extends_nothing: bool,
    /// Whether Bardo suggests it: the planner said the scene continues
    /// the one before.
    pub suggested: bool,
    /// Whether its clip is a follow-on the cut no longer plays: the scene
    /// before ends elsewhere now.
    pub stale: bool,
    /// Whether it is stale only because the scene before's new clip,
    /// which it started from, waits for review: using that clip first
    /// puts it back in the cut.
    pub before_pending: bool,
    /// Why the scene before's frame may not go to a video model (#444):
    /// it is not offered then.
    pub refused: Option<bardo_domain::FrameRefusal>,
}

impl SceneClipView {
    /// Whether a clip of the scene is being made.
    pub fn is_busy(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.state().is_active())
    }
}

/// Which scenes a clip job animates, with the model each uses, fixed when
/// the job is queued (the budget was checked against it). The motion prompt
/// and length are read when each scene is submitted, so an edit made before
/// a retry is what gets animated.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ClipsPayload {
    project: String,
    plan: String,
    scenes: Vec<ClipOrder>,
    /// How far a scene a little longer than a length its model makes
    /// stretches a clip of that length, in percent (the channel's
    /// `StretchLimit` when the job was queued: the budget was checked
    /// against it too); 0 covers every scene, as a job queued before
    /// stretching was priced.
    #[serde(default)]
    stretch_percent: u8,
    /// The user asked for new clips at their price, whatever a stopped job
    /// held paid for then: a retry does not fetch one of those instead
    /// (#751).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    anew: bool,
}

impl ClipsPayload {
    fn stretch(&self) -> Option<StretchLimit> {
        (self.stretch_percent > 0).then(|| StretchLimit::new(self.stretch_percent.into()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ClipOrder {
    pub(crate) scene: usize,
    pub(crate) provider: String,
    pub(crate) model: String,
    /// The clips (current and waiting, by generation) the scene held when
    /// the job was started. A clip that is not among them and not this
    /// job's was made by another job since, and a scene the job has
    /// nothing on its way for is left to it. `None` in a job from before
    /// this was kept: nothing is known, and nothing is left.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) had: Option<Vec<String>>,
    /// The motion prompt a scene chat's new clip is made with instead of
    /// the scene's (#369); the scene's own becomes it only when the user
    /// uses the clip.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) motion: Option<String>,
    /// A clip edit (#370): the scene's clip edited as the instruction
    /// says, by the order's model (one that edits clips), instead of its
    /// image animated.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) edit: Option<EditOrder>,
    /// A follow-on clip (#446): it starts from the last frame of the scene
    /// before, read when it is sent, instead of the scene's image, and is
    /// sent only once no clip of the scene before is still being made.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) follows: bool,
    /// The follow-on ends on the scene's image, with a model that ends on
    /// a frame.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) ends_on_image: bool,
    /// The follow-on extends the clip before (#494), with a model that
    /// extends clips: the end of that clip is handed over instead of its
    /// last frame. A scene before that ends on a still leaves an ordinary
    /// follow-on.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) extends: bool,
    /// A draft (#604): asked of the model's draft tier, priced as it, and
    /// saved as a draft that keeps what its final needs.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) draft: bool,
    /// The final of the scene's approved draft (#604): its draft finished
    /// by its model or upscaled, never generated again. The generation of
    /// the draft clip, fixed when it was asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) finish: Option<String>,
    /// The model the request is priced as when it is not `model` (#604):
    /// a draft's tier (also the model it is asked of), a final's finishing
    /// model or upscaler.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) priced_as: Option<String>,
    /// A shot of the scene's motion guide fixed on its own (#645): a clip
    /// of the shot's length, from the scene's clip's frame where the shot
    /// starts and with the shot cut out of the guide, spliced into the
    /// scene's clip in place of the shot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) shot: Option<ShotOrder>,
}

/// What a shot fix replaces, fixed when it is asked for (#645).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ShotOrder {
    /// The generation of the scene's clip it goes into: the scene's clip
    /// then. Once the scene has another clip, there is nothing to fix.
    pub(crate) clip: String,
    /// The fingerprint of the guide it was cut from: once the scene's
    /// guide changed, the shot is not sent.
    pub(crate) guide: String,
    pub(crate) index: usize,
    pub(crate) name: String,
    pub(crate) from_ms: u64,
    pub(crate) to_ms: u64,
}

impl ShotOrder {
    fn span(&self) -> bardo_domain::GuideShotSpan {
        bardo_domain::GuideShotSpan {
            index: self.index,
            name: self.name.clone(),
            from_ms: self.from_ms,
            to_ms: self.to_ms,
        }
    }

    fn length(&self) -> std::time::Duration {
        std::time::Duration::from_millis(self.to_ms.saturating_sub(self.from_ms))
    }
}

/// What a clip edit changes, fixed when it is applied (its price was
/// agreed to for this clip).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EditOrder {
    /// The generation of the clip to edit: the scene's clip then. Another
    /// clip by the time it is sent is not edited.
    pub(crate) clip: String,
    /// What to change, in English.
    pub(crate) instruction: String,
    /// The clip's frame shape, as read from its file.
    pub(crate) aspect: String,
}

impl EditOrder {
    fn aspect(&self) -> AspectRatio {
        self.aspect.parse().unwrap_or(AspectRatio::Landscape)
    }
}

/// How long an uploaded clip is used for an edit after it was handed over:
/// Google keeps an upload 48 hours, and a job retried later hands it over
/// again (uploads are free).
const STAGED_VIDEO_SECS: u64 = 24 * 60 * 60;

impl ClipOrder {
    /// Whether it animates the scene's image, rather than reworking or
    /// finishing a clip: what the user's *Animate* asks for.
    fn animates(&self) -> bool {
        self.edit.is_none() && self.finish.is_none() && self.shot.is_none()
    }

    /// The model the request is priced as.
    pub(crate) fn priced_as(&self) -> &str {
        self.priced_as.as_deref().unwrap_or(&self.model)
    }

    /// The model the request is asked of: a draft's tier, else the order's
    /// model.
    fn asked_of(&self) -> &str {
        match self.draft {
            true => self.priced_as(),
            false => &self.model,
        }
    }

    /// How the order's clip extends the clip before (#494), when it does:
    /// a follow-on asked to, starting now from a video (`start`), with a
    /// model that `generator` extends clips with.
    fn extends_from(
        &self,
        start: Option<&FrameSource>,
        generator: &dyn ClipGenerator,
    ) -> Option<ClipExtending> {
        (self.follows && self.extends && matches!(start, Some(FrameSource::Video { .. })))
            .then(|| generator.clip_extending())
            .flatten()
            .filter(|extending| {
                extending
                    .models
                    .iter()
                    .any(|model| model.model() == self.model)
            })
    }

    /// What the scene's clip is asked to do: the order's motion prompt
    /// when it brings one, else the scene's; as the clip before going on
    /// when it `extends` that (#494).
    fn prompt(&self, scene: &Scene, extends: bool) -> String {
        let prompt = match &self.motion {
            Some(motion) => scene.clip_prompt_with(motion),
            None => scene.clip_prompt(),
        };
        match (&self.shot, self.follows) {
            (Some(shot), _) => bardo_domain::shot_fix_prompt(&shot.name, &prompt),
            (None, true) if extends => bardo_domain::extend_prompt(&prompt),
            (None, true) => bardo_domain::follow_on_prompt(&prompt, self.ends_on_image),
            (None, false) => prompt,
        }
    }

    /// How long its clip covers: the shot of a shot fix (#645), else the
    /// scene.
    fn covers(&self, scene: &Scene) -> std::time::Duration {
        self.shot
            .as_ref()
            .map_or_else(|| scene.duration(), ShotOrder::length)
    }

    /// How far it may stretch: a shot fix plays at its own speed.
    fn stretch(&self, job: Option<StretchLimit>) -> Option<StretchLimit> {
        match self.shot {
            Some(_) => None,
            None => job,
        }
    }
}

/// The frame a follow-on clip starts from (#446), as a job keeps it: a
/// file of the project folder, and where in it for a video.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct FollowStart {
    pub(crate) file: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) at_ns: Option<u64>,
}

impl From<&FrameSource> for FollowStart {
    fn from(source: &FrameSource) -> Self {
        match source {
            FrameSource::Still { file } => FollowStart {
                file: file.clone(),
                at_ns: None,
            },
            FrameSource::Video { file, at } => FollowStart {
                file: file.clone(),
                at_ns: Some(u64::try_from(at.as_nanos()).unwrap_or(u64::MAX)),
            },
        }
    }
}

impl FollowStart {
    fn frame(&self) -> FrameSource {
        match self.at_ns {
            None => FrameSource::Still {
                file: self.file.clone(),
            },
            Some(at) => FrameSource::Video {
                file: self.file.clone(),
                at: std::time::Duration::from_nanos(at),
            },
        }
    }
}

/// A clip's instructions with what its references were (#605), when it
/// had any.
fn with_notes(instructions: String, notes: &str) -> String {
    match notes.is_empty() {
        true => instructions,
        false => format!("{instructions}; {notes}"),
    }
}

/// What a clip job sent, saved as the job's external handle after every
/// change: a restart reads it to poll instead of submitting again.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ClipsState {
    pub(crate) scenes: Vec<ClipRun>,
    /// The scenes whose requests ended without a clip, or that the
    /// provider would not take. While a scene is here the job leaves it
    /// alone: sending it again is a new paid request, which only the user
    /// asks for, by retrying the job (`ClipHandler::asked_again`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) ended: Vec<Ended>,
    /// The scenes the user's last retry asked again for. A run still
    /// stopping then may save its old notes over them; they are dropped
    /// again (`ClipHandler::saved_after_ask`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) asked: Vec<usize>,
    /// The scenes this job saved a clip for. They are done for good: a
    /// retry never asks about, fetches or sends them again, whatever the
    /// user did with the clip since (rejected it, replaced it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) delivered: Vec<usize>,
}

/// One request's submission: a scene's, or a bridge's.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ClipRun {
    pub(crate) scene: usize,
    /// Counts the scene's submissions in this job, from 1. Part of the
    /// idempotency key: resending the same submission (after a crash right
    /// after sending it) returns the first one instead of a second clip,
    /// and a failed submission gets a new number.
    pub(crate) submission: u32,
    pub(crate) prompt: String,
    pub(crate) seconds: u32,
    /// The limit it was asked for shorter than the scene under, to play
    /// slowed, in percent; 0 when it covers the scene.
    #[serde(default)]
    pub(crate) stretch_percent: u8,
    /// The image animated: its generation and file.
    pub(crate) source_image: String,
    pub(crate) image_file: String,
    /// The image as the provider refers to it, once handed over.
    pub(crate) staged: Option<String>,
    /// The frame the clip must end on as the provider refers to it, once
    /// handed over: a bridge's (#363), never a scene's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) staged_last: Option<String>,
    /// The frame a follow-on clip starts from (#446): `image_file` then
    /// holds that frame, read into the project folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) follows: Option<FollowStart>,
    /// The frame a follow-on clip must end on, read into the project
    /// folder from the scene's image at the first frame's size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) last_file: Option<String>,
    /// When a clip to edit was handed over (Unix seconds) (#370): an
    /// upload the provider keeps for a while only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) staged_at: Option<u64>,
    /// The provider's request id, once submitted.
    pub(crate) request: Option<String>,
    /// What the provider said the clip costs, in micro-dollars.
    pub(crate) quote_micros: Option<u64>,
    /// When the submission was sent without an answer yet (Unix seconds).
    /// Written before sending and kept while the answer is lost, so the
    /// job knows a clip of its own may be on its way. For a provider that
    /// would start a second clip if sent the same submission again, the
    /// job then does not pay twice: it looks for the clip where the
    /// provider lists what it started, and ends the scene as one that may
    /// have started where it does not. For one that recognizes the
    /// submission, sending it again finds the first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) sent_at: Option<u64>,
    /// The cost record of the request, written when the provider accepted
    /// it. Saved with the request id before recording, so recording again
    /// after a crash counts the clip once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) cost: Option<String>,
    /// The scene's references handed over with it (#605), in the order
    /// they are sent: what the scene's picture was drawn with, within the
    /// model's limits.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) references: Vec<StagedReference>,
    /// The scene's references not sent, each with why, for the clip's
    /// notes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) left_out: Vec<(String, String)>,
    /// The scene's picture goes as the first reference instead of the
    /// first frame: the model takes references only without frames.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) opens_as_reference: bool,
    /// The scene's approved motion guide, handed over with it (#625).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) guide: Option<StagedGuide>,
    /// Why the scene's motion guide did not go, for the clip's notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) guide_left: Option<String>,
    /// The end of the clip before that it goes on from (#494):
    /// `image_file` then holds that stretch, cut into the project folder.
    /// `None` for a clip that starts from a picture.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) extended: Option<Extended>,
}

/// What an extension handed over, and what it bills for it (#494).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Extended {
    /// Where the stretch is in the file `ClipRun::follows` names.
    pub(crate) from_ns: u64,
    pub(crate) to_ns: u64,
    /// How long the file handed over is: the new seconds come after it.
    pub(crate) sent_ns: u64,
    /// The most seconds of it the provider may bill beside the new ones.
    pub(crate) most: u32,
    /// The frame's shape.
    pub(crate) aspect: String,
    /// What the provider's usage says it billed in all, once it is made.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) billed: Option<u32>,
}

impl Extended {
    fn sent(&self) -> std::time::Duration {
        std::time::Duration::from_nanos(self.sent_ns)
    }

    /// Whether it went on from `tail`.
    fn is_of(&self, tail: &bardo_domain::ClipTail) -> bool {
        (self.from_ns, self.to_ns) == (nanos(tail.from), nanos(tail.to))
    }
}

fn nanos(at: std::time::Duration) -> u64 {
    u64::try_from(at.as_nanos()).unwrap_or(u64::MAX)
}

/// A motion guide handed over with a clip (#625).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StagedGuide {
    pub(crate) fingerprint: String,
    pub(crate) renderer: String,
    /// The guide as the provider refers to it.
    pub(crate) staged: String,
}

/// What [`ClipJob::stage_references`] hands over: the references, the
/// ones left out with why, and whether the picture opens as one.
type StagedReferences = (Vec<StagedReference>, Vec<(String, String)>, bool);

/// A reference handed over with a clip (#605).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct StagedReference {
    /// Its job, by its code.
    pub(crate) job: String,
    pub(crate) name: String,
    pub(crate) file: String,
    /// The picture as the provider refers to it.
    pub(crate) staged: String,
    /// The three-view sheet that would not read, when the portrait went in
    /// its place (#297).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) stands_for: Option<String>,
}

impl StagedReference {
    fn job(&self) -> ClipReferenceJob {
        ClipReferenceJob::from_code(&self.job).unwrap_or(ClipReferenceJob::Object)
    }
}

/// A request's failure, as the job keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Ended {
    pub(crate) scene: usize,
    pub(crate) kind: String,
    pub(crate) detail: String,
}

impl Ended {
    pub(crate) fn failure(&self) -> JobFailure {
        JobFailure::new(
            self.kind.parse().unwrap_or(JobFailureKind::RequestFailed),
            self.detail.clone(),
        )
    }
}

impl ClipRun {
    /// The follow-on frames it read into the project folder (#446).
    fn frames(&self) -> Vec<String> {
        self.follows
            .as_ref()
            .map(|_| self.image_file.clone())
            .into_iter()
            .chain(self.last_file.clone())
            .collect()
    }

    /// Forgets the submission, so the next one is new.
    fn restart(&mut self) {
        self.submission += 1;
        self.staged = None;
        self.staged_last = None;
        self.staged_at = None;
        self.request = None;
        self.quote_micros = None;
        self.sent_at = None;
        self.cost = None;
        self.references.clear();
        self.left_out.clear();
        self.opens_as_reference = false;
        self.guide = None;
        self.guide_left = None;
        self.extended = None;
    }

    /// The seconds it is priced for: the clip's; for an extension (#494),
    /// what the provider said it billed, else the most it may.
    fn billed_seconds(&self) -> u32 {
        match &self.extended {
            None => self.seconds,
            Some(extended) => extended.billed.unwrap_or(self.seconds + extended.most),
        }
    }

    /// The references sent, by job and name.
    fn sent_references(&self) -> Vec<(ClipReferenceJob, &str)> {
        self.references
            .iter()
            .map(|reference| (reference.job(), reference.name.as_str()))
            .collect()
    }

    /// The prompt sent: the scene's, with what each reference defines
    /// (#605).
    fn request_prompt(&self) -> String {
        let prompt = bardo_domain::clip_prompt_with_references(
            &self.prompt,
            &self.sent_references(),
            self.opens_as_reference,
        );
        match &self.guide {
            // The guide's line first: the prompt gives way to it (#625).
            Some(_) => bardo_domain::prompt_with_guide(&prompt, bardo_domain::CLIP_PROMPT_CHARS),
            None => prompt,
        }
    }

    /// What its references were, for the clip's notes: empty when it had
    /// none.
    fn reference_notes(&self) -> String {
        let left: Vec<(&str, &str)> = self
            .left_out
            .iter()
            .map(|(name, why)| (name.as_str(), why.as_str()))
            .collect();
        let references =
            bardo_domain::reference_notes(&self.sent_references(), self.opens_as_reference, &left);
        let guide = match (&self.guide, &self.guide_left) {
            (Some(guide), _) => Some(bardo_domain::GuideNote::Sent {
                fingerprint: guide.fingerprint.clone(),
                renderer: guide.renderer.clone(),
            }),
            (None, Some(why)) => {
                bardo_domain::GuideLeftOut::from_text(why).map(bardo_domain::GuideNote::LeftOut)
            }
            (None, None) => None,
        };
        match guide {
            None => references,
            Some(note) if references.is_empty() => note.to_string(),
            Some(note) => format!("{references}; {note}"),
        }
    }
}

/// Where one request stands after a step.
pub(crate) enum Step {
    /// Submitted, not ready yet.
    Waiting,
    /// Submitted, but the provider did not say how it is going.
    Hiccup(JobFailure),
    /// Could not be submitted for now (the provider is busy or down).
    NotSubmitted(JobFailure),
    /// The clip is saved.
    Saved,
    /// Another job gave the scene a clip since this one took it: there is
    /// nothing left to make.
    Left,
    /// It failed; the others go on.
    Failed(JobFailure),
    /// The job was told to stop before the scene was sent: nothing was
    /// started, and what the scene had reached is saved.
    Stopped,
}

/// The clip file's name in the project folder.
fn clip_file(generation: GenerationId) -> String {
    format!("clip-{generation}.mp4")
}

/// The generation whose clip `file` is, by the name [`clip_file`] gave it.
pub(crate) fn clip_of_file(file: &str) -> Option<GenerationId> {
    let id = file.strip_prefix("clip-")?.strip_suffix(".mp4")?;
    Some(uuid::Uuid::parse_str(id).ok()?.into())
}

/// The format of a scene image, from its file name.
fn image_format(file: &str) -> Option<ImageFormat> {
    let extension = Path::new(file).extension()?.to_str()?;
    [ImageFormat::Png, ImageFormat::Jpeg, ImageFormat::Webp]
        .into_iter()
        .find(|format| format.extension().eq_ignore_ascii_case(extension))
}

/// Failures about one scene (its prompt, its image, its request): the job
/// goes on with the others. Any other failure (key, credits) would hit
/// every scene, so the job stops.
fn is_about_the_scene(kind: JobFailureKind) -> bool {
    matches!(
        kind,
        JobFailureKind::Declined | JobFailureKind::UnexpectedAnswer | JobFailureKind::NotAllowed
    )
}

/// Whether the scene has a clip, current or waiting, made by `job`.
fn animated_by(scene: &Scene, job: JobId) -> bool {
    scene
        .clip()
        .into_iter()
        .chain(scene.pending_clip())
        .any(|clip| clip.generation.job == Some(job))
}

/// Whether the scene has a clip, current or waiting, that another job
/// made after `job` was started, when the scene held the clips `had`.
fn animated_since(scene: &Scene, job: JobId, had: &[String]) -> bool {
    scene
        .clip()
        .into_iter()
        .chain(scene.pending_clip())
        .any(|clip| {
            clip.generation.job != Some(job) && !had.contains(&clip.generation.id.to_string())
        })
}

/// Why a plan gave no access token, as a job failure: signed out or
/// refused is a missing key, the provider unreachable or busy passes.
fn plan_failure(provider: Provider, error: &crate::PlanError) -> JobFailure {
    use crate::PlanError;
    let kind = match error {
        PlanError::NotConnected(_) | PlanError::ReconnectNeeded(_) => JobFailureKind::MissingKey,
        error if error.is_transient() => JobFailureKind::ProviderUnavailable,
        _ => JobFailureKind::Unexpected,
    };
    let detail = match error {
        PlanError::NotConnected(_) => format!("not signed in to the {provider} plan"),
        PlanError::ReconnectNeeded(_) => format!("sign in to the {provider} plan again"),
        error => format!("could not renew the {provider} plan's sign-in: {error}"),
    };
    JobFailure::new(kind, detail)
}

/// Runs clip jobs.
pub(crate) struct ClipHandler {
    pub(crate) owner: ProfileId,
    /// The video's dossier, whose real people no prompt may name (#435).
    pub(crate) dossiers: Arc<dyn bardo_domain::DossierRepository>,
    pub(crate) plans: Arc<dyn ScenePlanRepository>,
    /// Says whether the plan is still on the project's narration.
    pub(crate) narrations: Arc<dyn NarrationRepository>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) generators: Vec<Arc<dyn ClipGenerator>>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    /// Plans signed in to instead of a key (ADR-0028).
    pub(crate) plan_sessions: crate::plans::PlanSessions,
    pub(crate) costs: CostBook,
    /// Says whether another clip job still makes the clip a follow-on
    /// starts from (#446).
    pub(crate) jobs: Arc<dyn JobRepository>,
    /// Reads a follow-on's frames.
    pub(crate) media: Arc<dyn MediaEngine>,
    /// What decides whether a found frame may go to a video model, and
    /// what a follow-on from one is derived from (#446).
    pub(crate) media_assets: Arc<dyn bardo_domain::MediaAssetRepository>,
    pub(crate) media_rights: Arc<dyn bardo_domain::MediaRightsRepository>,
    pub(crate) media_pool: Arc<dyn bardo_domain::MediaPoolRepository>,
}

/// How long a follow-on whose scene before another job still animates
/// waits before its job looks again; the job holds no place in the queue
/// meanwhile.
fn follow_on_wait() -> std::time::Duration {
    std::time::Duration::from_millis(if cfg!(test) { 20 } else { 20_000 })
}

/// How a clip run reaches its providers: their keys, and a plan's access
/// token, asked for on every step instead of kept (it expires within the
/// hour and is renewed while clips run).
pub(crate) struct ClipCalls {
    owner: ProfileId,
    secrets: Arc<dyn SecretStore>,
    plan_sessions: crate::plans::PlanSessions,
    keys: Vec<(Provider, ApiKey)>,
    /// A plan's token was renewed after the provider refused it, and no
    /// call has worked since: a second refusal is final.
    renewed: bool,
}

impl ClipCalls {
    pub(crate) fn new(
        owner: ProfileId,
        secrets: Arc<dyn SecretStore>,
        plan_sessions: crate::plans::PlanSessions,
    ) -> ClipCalls {
        ClipCalls {
            owner,
            secrets,
            plan_sessions,
            keys: Vec::new(),
            renewed: false,
        }
    }

    /// The provider's key, or a plan's access token.
    pub(crate) fn key(&mut self, provider: Provider) -> Result<ApiKey, JobFailure> {
        if provider.signs_in() {
            return self
                .plan_sessions
                .access_token(provider)
                .map_err(|error| plan_failure(provider, &error));
        }
        if let Some((_, key)) = self.keys.iter().find(|(p, _)| *p == provider) {
            return Ok(key.clone());
        }
        let key = self
            .secrets
            .get(self.owner, provider)
            .map_err(|e| JobFailure::unexpected(format!("could not read the key: {e}")))?
            .ok_or_else(|| {
                JobFailure::new(
                    JobFailureKind::MissingKey,
                    format!("no {provider} key is saved"),
                )
            })?;
        self.keys.push((provider, key.clone()));
        Ok(key)
    }

    /// Calls the provider. A token a plan's provider refuses is renewed
    /// and the call made once more: a refusal started nothing.
    fn call<R>(
        &mut self,
        generator: &Arc<dyn ClipGenerator>,
        key: &mut ApiKey,
        call: impl Fn(&ApiKey) -> Result<R, ProviderFailure>,
    ) -> Result<R, ProviderFailure> {
        let provider = generator.provider();
        let answer = match call(key) {
            Err(failure)
                if failure.kind == ProviderFailureKind::Rejected
                    && provider.signs_in()
                    && !self.renewed =>
            {
                self.renewed = true;
                self.plan_sessions.renew(provider);
                match self.key(provider) {
                    Ok(fresh) => {
                        *key = fresh;
                        call(key)
                    }
                    Err(_) => Err(failure),
                }
            }
            answer => answer,
        };
        if answer.is_ok() {
            self.renewed = false;
        }
        answer
    }
}

/// One clip job's run.
struct ClipJob<'a> {
    handler: &'a ClipHandler,
    job: JobId,
    project: VideoProjectId,
    plan: ScenePlanId,
    /// How far a clip of a model of fixed lengths stretches, as queued.
    stretch: Option<StretchLimit>,
    /// The user asked for new clips whatever was paid for then
    /// (`ClipsPayload::anew`).
    anew: bool,
    state: ClipsState,
    calls: ClipCalls,
}

/// The user's retry asks again for the requests that ended: they are no
/// longer left alone. `None` when none ended.
pub(crate) fn ask_again(external_handle: Option<&str>) -> Option<String> {
    let mut state: ClipsState = serde_json::from_str(external_handle?).ok()?;
    if state.ended.is_empty() && state.asked.is_empty() {
        return None;
    }
    state.asked = state.ended.drain(..).map(|ended| ended.scene).collect();
    Some(to_json(&state))
}

/// A run cancelled and retried before it returned may still note an end
/// after the retry: that note stays, since the user has not seen it yet.
/// Only the notes the retry cleared are dropped.
pub(crate) fn saved_after_asking(asked: Option<&str>, saved: String) -> String {
    let asked = asked.and_then(|asked| serde_json::from_str::<ClipsState>(asked).ok());
    let (Some(asked), Ok(mut state)) = (asked, serde_json::from_str::<ClipsState>(&saved)) else {
        return saved;
    };
    state
        .ended
        .retain(|ended| !asked.asked.contains(&ended.scene));
    state.asked = asked.asked;
    to_json(&state)
}

/// Whether a clip job's saved state holds a request the provider took and
/// that the job is not done with.
pub(crate) fn has_requests_out(external_handle: Option<&str>) -> bool {
    external_handle
        .and_then(|saved| serde_json::from_str::<ClipsState>(saved).ok())
        .is_some_and(|state| state.out().any(|run| run.request.is_some()))
}

impl ClipsState {
    /// The requests out: taken by the provider, or perhaps taken (sent with
    /// no answer yet), with no clip saved from them.
    pub(crate) fn out(&self) -> impl Iterator<Item = &ClipRun> {
        self.scenes.iter().filter(|run| {
            (run.request.is_some() || run.sent_at.is_some()) && !self.delivered.contains(&run.scene)
        })
    }
}

/// What cancelling a clip job leaves behind at the providers, for the
/// question asked before it (#291).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipsSent {
    /// The clips sent and not made yet, as far as Bardo knows.
    pub sent: usize,
    /// How many of them their provider can cancel, if it has not started
    /// them.
    pub cancellable: usize,
}

impl JobHandler for ClipHandler {
    /// A job cancelled while it waited (for a retry, say) still asks the
    /// provider to cancel what it sent (#291).
    fn undoes_on_cancel(&self, external_handle: Option<&str>) -> bool {
        has_requests_out(external_handle)
    }

    /// The user's retry is what asks again for the scenes whose requests
    /// ended: they are no longer left alone.
    fn asked_again(&self, external_handle: Option<&str>) -> Option<String> {
        ask_again(external_handle)
    }

    /// A run cancelled and retried before it returned may still note a
    /// scene's end after the retry: that note stays, since the user has
    /// not seen it yet. Only the notes the retry cleared are dropped.
    fn saved_after_ask(&self, asked: Option<&str>, saved: String) -> String {
        saved_after_asking(asked, saved)
    }

    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: ClipsPayload = parse(payload)?;
        let state = match cx.external_handle() {
            Some(saved) => parse(saved)?,
            None => ClipsState::default(),
        };
        let mut run = ClipJob {
            handler: self,
            job: cx.id(),
            project: id(&payload.project)?,
            plan: id(&payload.plan)?,
            stretch: payload.stretch(),
            anew: payload.anew,
            state,
            calls: ClipCalls::new(
                self.owner,
                Arc::clone(&self.secrets),
                self.plan_sessions.clone(),
            ),
        };
        let ended = run.run(&payload.scenes, cx);
        run.cancel_requests(&payload.scenes, &self.generators, cx);
        ended
    }
}

impl ClipHandler {
    /// What an earlier clip job of plan `plan`, queued or at work, does
    /// with scene `scene`: still makes its clip (it has not saved one, nor
    /// ended its request), or ended its request without one. A cancelled job
    /// whose run has yet to return may still save its clip, and counts as
    /// making it until then (#763). Only jobs queued before `job` count, so
    /// two jobs never wait on each other.
    fn made_elsewhere(
        &self,
        job: JobId,
        cx: &JobContext,
        plan: &str,
        scene: usize,
    ) -> Result<Elsewhere, JobFailure> {
        let jobs = self.jobs.list(self.owner).map_err(unexpected)?;
        // Oldest first: the jobs queued before this one.
        let earlier = jobs.iter().take_while(|other| other.id() != job);
        let mut found = Elsewhere::Nothing;
        for other in earlier
            .filter(|other| other.state().is_active() || cx.still_runs(other.id()))
            .filter(|other| {
                clip_payload(other).is_some_and(|payload| {
                    payload.plan == plan && payload.scenes.iter().any(|order| order.scene == scene)
                })
            })
        {
            let state: Option<ClipsState> = other
                .external_handle()
                .and_then(|saved| serde_json::from_str(saved).ok());
            let delivered = state
                .as_ref()
                .is_some_and(|state| state.delivered.contains(&scene));
            let ended = state
                .as_ref()
                .is_some_and(|state| state.ended.iter().any(|ended| ended.scene == scene));
            if delivered || (ended && !other.state().is_active()) {
                continue;
            }
            found = match ended {
                true if found == Elsewhere::Nothing => Elsewhere::Ended,
                true => found,
                false => return Ok(Elsewhere::Making),
            };
        }
        Ok(found)
    }

    fn generator(&self, provider: Provider) -> Option<&Arc<dyn ClipGenerator>> {
        self.generators
            .iter()
            .find(|generator| generator.provider() == provider)
    }
}

/// What a submission asks of the provider: a clip animated from an image,
/// or a clip edited (#370).
#[derive(Debug, Clone, Copy)]
pub(crate) enum Ask<'a> {
    Clip(&'a ClipRequest),
    Edit(&'a ClipEditRequest),
    /// The final of an approved draft (#604).
    Final(&'a ClipFinalRequest),
    /// The clip before, extended (#494).
    Extend(&'a ClipExtendRequest),
}

impl Ask<'_> {
    fn submit(
        self,
        generator: &Arc<dyn ClipGenerator>,
        key: &ApiKey,
        submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure> {
        match self {
            Ask::Clip(request) => generator.submit(key, request, submission),
            Ask::Edit(request) => generator.submit_edit(key, request, submission),
            Ask::Final(request) => generator.submit_final(key, request, submission),
            Ask::Extend(request) => generator.submit_extend(key, request, submission),
        }
    }

    fn check(
        self,
        generator: &Arc<dyn ClipGenerator>,
        key: &ApiKey,
    ) -> Result<(), ProviderFailure> {
        match self {
            Ask::Clip(request) => generator.check_submit(key, request),
            Ask::Edit(_) | Ask::Final(_) | Ask::Extend(_) => Ok(()),
        }
    }

    /// Whether a lost submission can be looked for: an edit, a final or an
    /// extension is listed nowhere Bardo can look, whatever the provider lists of its
    /// clips.
    fn listed(self, generator: &Arc<dyn ClipGenerator>) -> bool {
        match self {
            Ask::Clip(_) => generator.lists_submissions(),
            Ask::Edit(_) | Ask::Final(_) | Ask::Extend(_) => false,
        }
    }

    /// The clip a lost submission started, where the provider lists them;
    /// an edit is listed nowhere Bardo can look.
    fn find(
        self,
        generator: &Arc<dyn ClipGenerator>,
        key: &ApiKey,
    ) -> Result<Option<ClipHandle>, ProviderFailure> {
        match self {
            Ask::Clip(request) => generator.find_submitted(key, request),
            Ask::Edit(_) | Ask::Final(_) | Ask::Extend(_) => Ok(None),
        }
    }
}

/// How one paid clip is asked for, whatever it is for (a scene of the plan,
/// or a bridge over a cut in the editor): sent once (ADR-0030), a lost
/// answer looked for where the provider can and never sent again by
/// itself, its cost recorded when the provider accepts it and taken back
/// when the provider fails it, its end noted so that only the user's retry
/// asks again. Each request is one of the run's `ClipRun`s, by its
/// `ClipOrder::scene`; what it is for says what a clip is saved as, what a
/// failure shows on, and how its submissions are numbered.
pub(crate) trait ClipRequests {
    fn calls(&mut self) -> &mut ClipCalls;

    fn state(&self) -> &ClipsState;

    fn state_mut(&mut self) -> &mut ClipsState;

    fn job(&self) -> JobId;

    fn project(&self) -> VideoProjectId;

    /// The video's dossier, whose real people no prompt may name (#435).
    fn dossiers(&self) -> &dyn bardo_domain::DossierRepository;

    fn costs(&self) -> &CostBook;

    /// What the clip of `order` is paid for.
    fn purpose(&self, order: &ClipOrder) -> CostPurpose;

    /// What a failure of the request names: "Scene 3", "The bridge".
    fn label(&self, order: &ClipOrder) -> String;

    /// The idempotency key of submission number `submission` of the
    /// request: unique to the job, the request and the submission, and
    /// never one another kind of clip could make.
    fn submission_id(&self, order: &ClipOrder, submission: u32) -> String;

    /// Shows where the clip belongs that it failed.
    fn show_failed(&self, order: &ClipOrder, failure: &JobFailure) -> Result<(), JobFailure>;

    /// Saves the made clip for the user to review. Its cost was recorded
    /// when the provider accepted it.
    fn save_clip(&mut self, order: &ClipOrder, bytes: &[u8]) -> Result<(), JobFailure>;

    /// What of the downloaded clip is new: all of it, unless the request
    /// extended another clip (#494). The inner `Err` says why the provider
    /// gave nothing new.
    fn new_part(
        &self,
        _run: &ClipRun,
        bytes: Vec<u8>,
    ) -> Result<Result<Vec<u8>, String>, JobFailure> {
        Ok(Ok(bytes))
    }

    /// Removes frames a request read into the project folder and no
    /// longer sends (a follow-on's, #446).
    fn forget_frames(&self, _names: &[String]) {}

    fn save_state(&self, cx: &mut JobContext) -> Result<(), JobFailure> {
        cx.save_external_handle(to_json(self.state()))
            .map_err(unexpected)
    }

    /// Notes that the request's clip is saved: it is done for good.
    fn delivered(&mut self, scene: usize, cx: &mut JobContext) -> Result<(), JobFailure> {
        if !self.state().delivered.contains(&scene) {
            self.state_mut().delivered.push(scene);
            self.save_state(cx)?;
        }
        Ok(())
    }

    fn run_of(&mut self, scene: usize) -> Option<&mut ClipRun> {
        self.state_mut()
            .scenes
            .iter_mut()
            .find(|run| run.scene == scene)
    }

    fn call<R>(
        &mut self,
        generator: &Arc<dyn ClipGenerator>,
        key: &mut ApiKey,
        call: impl Fn(&ApiKey) -> Result<R, ProviderFailure>,
    ) -> Result<R, ProviderFailure> {
        self.calls().call(generator, key, call)
    }

    /// Whether a submission was noted as sent with no answer, to a provider
    /// that offers no way to look for it (an edit is looked for nowhere): it
    /// ends there (`may_have_started`), before anything is read, checked or
    /// sent.
    fn ends_unseen(&mut self, order: &ClipOrder, generator: &Arc<dyn ClipGenerator>) -> bool {
        self.run_of(order.scene)
            .is_some_and(|run| run.sent_at.is_some())
            && !generator.dedupes_submissions()
            && (order.edit.is_some()
                || order.finish.is_some()
                || self
                    .run_of(order.scene)
                    .is_some_and(|run| run.extended.is_some())
                || !generator.lists_submissions())
    }

    /// Asks how the request `request` is going, and saves the clip when it
    /// is ready.
    fn poll(
        &mut self,
        order: &ClipOrder,
        generator: &Arc<dyn ClipGenerator>,
        key: &mut ApiKey,
        request: String,
        cx: &mut JobContext,
    ) -> Result<Step, JobFailure> {
        let handle = ClipHandle(request);
        match self.call(generator, key, |key| generator.status(key, &handle)) {
            Ok(ClipStatus::Queued | ClipStatus::Running) => Ok(Step::Waiting),
            Ok(ClipStatus::Done { video }) => {
                match self.call(generator, key, |key| generator.download(key, &video)) {
                    Ok(clip) => {
                        let run = self
                            .run_of(order.scene)
                            .expect("a submitted request has its run")
                            .clone();
                        if run.extended.is_some() {
                            self.settle_extension(order, generator, key, &handle, cx)?;
                        }
                        let bytes = match self.new_part(&run, clip.bytes) {
                            Ok(Ok(bytes)) => bytes,
                            // Made, and perhaps billed: its cost stays.
                            Ok(Err(why)) => {
                                let failure = ProviderFailure::new(
                                    ProviderFailureKind::Unexpected,
                                    format!(
                                        "{why} (it may have been charged, so its cost stays \
                                         in Costs)"
                                    ),
                                );
                                return self.request_ended(order, failure, cx);
                            }
                            // Fetched again by a retry, at no new cost.
                            Err(failure) => {
                                let failure = ProviderFailure::new(
                                    ProviderFailureKind::Unexpected,
                                    format!(
                                        "its new seconds could not be cut out: {}",
                                        failure.detail
                                    ),
                                );
                                return self.not_fetched(order, failure);
                            }
                        };
                        self.save_clip(order, &bytes)?;
                        self.delivered(order.scene, cx)?;
                        Ok(Step::Saved)
                    }
                    Err(failure) if JobFailureKind::from(failure.kind).is_transient() => {
                        Ok(Step::Hiccup(self.failure(order, failure)))
                    }
                    Err(failure) => self.not_fetched(order, failure),
                }
            }
            Ok(ClipStatus::Failed(failure)) => {
                // The provider says it made nothing: not billed.
                self.take_back(order.scene);
                self.request_ended(order, failure, cx)
            }
            Ok(ClipStatus::Lost(failure)) => {
                // No clip, and no word that none was made: its cost stays.
                let failure = ProviderFailure::new(
                    failure.kind,
                    format!(
                        "{} (it may have been charged, so its cost stays in Costs)",
                        failure.detail
                    ),
                );
                self.request_ended(order, failure, cx)
            }
            Err(failure) if JobFailureKind::from(failure.kind).is_transient() => {
                Ok(Step::Hiccup(self.failure(order, failure)))
            }
            Err(failure) => Err(self.failure(order, failure)),
        }
    }

    /// Records what the provider's usage says a finished extension billed
    /// (#494), in place of the most it might: whether the part handed over
    /// is billed is not documented. A usage that cannot be read leaves the
    /// record as it is, never lower than the bill.
    fn settle_extension(
        &mut self,
        order: &ClipOrder,
        generator: &Arc<dyn ClipGenerator>,
        key: &mut ApiKey,
        handle: &ClipHandle,
        cx: &mut JobContext,
    ) -> Result<(), JobFailure> {
        let told = self
            .call(generator, key, |key| {
                generator.billed_seconds(key, &order.model, handle)
            })
            .unwrap_or_else(|failure| {
                tracing::warn!(
                    scene = order.scene,
                    "could not read what an extension billed: {}",
                    failure.detail
                );
                None
            });
        // An earlier attempt may have read it and stopped before Costs did.
        let known = self
            .run_of(order.scene)
            .and_then(|run| run.extended.as_ref()?.billed);
        let Some(billed) = told.or(known) else {
            tracing::warn!(
                scene = order.scene,
                "an extension keeps the most it may cost"
            );
            return Ok(());
        };
        let run = self
            .run_of(order.scene)
            .expect("a submitted request has its run");
        if let Some(extended) = &mut run.extended {
            if billed > run.seconds.saturating_add(extended.most) {
                tracing::warn!(scene = order.scene, billed, "more was billed than expected");
            }
            tracing::info!(
                scene = order.scene,
                new = run.seconds,
                handed_over_ns = extended.sent_ns,
                billed,
                "an extension's billed seconds, as the provider reports them"
            );
            extended.billed = Some(billed);
        }
        let run = run.clone();
        // Saved first, so that a record written again after a restart
        // (`record_accepted`) is the settled one.
        self.save_state(cx)?;
        self.record(order)?;
        // The record stays where it is, on the day the clip was paid.
        if let Some(cost) = &run.cost {
            self.costs()
                .settle_request(id(cost)?, &self.paid_call(order, &run)?);
        }
        Ok(())
    }

    /// Sends `request`, whose images are handed over: once. The job may be
    /// told to stop while a call is on its way (cancelled, or the app
    /// closing): it looks again right before the call that starts, and
    /// charges for, the clip.
    fn send(
        &mut self,
        order: &ClipOrder,
        generator: &Arc<dyn ClipGenerator>,
        key: &mut ApiKey,
        request: Ask<'_>,
        cx: &mut JobContext,
    ) -> Result<Step, JobFailure> {
        // A prompt that names a real person of the dossier is not sent
        // (#435): the request fails where it belongs, and nothing is noted
        // as sent, so the user's retry once the name is gone sends it.
        // A request already sent and waiting on a lost answer is looked
        // for, not refused: the clip may be started and charged already.
        let already_sent = self
            .run_of(order.scene)
            .is_some_and(|run| run.sent_at.is_some());
        // A final sends no prompt: it reuses the approved draft's.
        let prompt = match request {
            Ask::Clip(request) => request.prompt.as_str(),
            Ask::Edit(request) => request.instruction.as_str(),
            Ask::Extend(request) => request.prompt.as_str(),
            Ask::Final(_) => "",
        };
        let refused = if already_sent {
            Ok(())
        } else {
            crate::dossiers::refuse_real_person(
                self.dossiers(),
                self.project(),
                prompt,
                &self.label(order),
            )
        };
        if let Err(failure) = refused {
            if failure.kind != JobFailureKind::RealPerson {
                return Err(failure);
            }
            self.show_failed(order, &failure)?;
            return Ok(Step::Failed(failure));
        }
        let number = self
            .run_of(order.scene)
            .expect("staging adds the request's run")
            .submission;
        let submission = self.submission_id(order, number);
        if !generator.dedupes_submissions() {
            return self.submit_once(order, generator, key, request, &submission, cx);
        }
        if cx.should_stop() {
            return Ok(Step::Stopped);
        }
        // Noted before sending and kept while the answer is lost: sending
        // the same submission again finds the clip it may have started.
        self.run_of(order.scene)
            .expect("staging adds the request's run")
            .sent_at = Some(now_secs());
        self.save_state(cx)?;
        match self.call(generator, key, |key| {
            request.submit(generator, key, &submission)
        }) {
            Ok(submitted) => self.submitted(order, submitted, cx),
            Err(failure) => {
                if failure.kind != ProviderFailureKind::AnswerLost {
                    self.run_of(order.scene)
                        .expect("the request's run exists")
                        .sent_at = None;
                    self.save_state(cx)?;
                }
                self.submit_failed(order, failure, cx)
            }
        }
    }

    /// Submits to a provider that would start (and charge for) a second
    /// clip if sent the same submission again. The job writes down that it
    /// sends before sending. With that note and no answer it never sends
    /// again by itself: where the provider lists what it started it looks
    /// for the clip, and where it does not the request ends there, as one
    /// that may have started.
    fn submit_once(
        &mut self,
        order: &ClipOrder,
        generator: &Arc<dyn ClipGenerator>,
        key: &mut ApiKey,
        request: Ask<'_>,
        submission: &str,
        cx: &mut JobContext,
    ) -> Result<Step, JobFailure> {
        let provider = generator.provider();
        if let Some(sent_at) = self.run_of(order.scene).and_then(|run| run.sent_at) {
            return match self.call(generator, key, |key| request.find(generator, key)) {
                Ok(Some(handle)) => {
                    tracing::info!(scene = order.scene, "found the clip a lost answer started");
                    self.submitted(
                        order,
                        ClipSubmission {
                            handle,
                            quote: None,
                        },
                        cx,
                    )
                }
                Ok(None) if now_secs().saturating_sub(sent_at) < lookup_grace_secs() => {
                    Ok(Step::NotSubmitted(self.failure(
                        order,
                        ProviderFailure::new(
                            ProviderFailureKind::ProviderDown,
                            format!(
                                "waiting for {provider} to list the clip sent without an answer"
                            ),
                        ),
                    )))
                }
                Ok(None) => self.scene_failed(
                    order,
                    ProviderFailure::new(
                        ProviderFailureKind::Unexpected,
                        format!(
                            "{provider} did not answer the submission and does not list it; \
                             it may still have started the clip, so check your {provider} \
                             library before asking for this clip again"
                        ),
                    ),
                    cx,
                ),
                Err(failure) if JobFailureKind::from(failure.kind).is_transient() => {
                    Ok(Step::NotSubmitted(self.failure(order, failure)))
                }
                // Stops with the note kept: the next attempt looks again.
                Err(failure) => Err(self.failure(order, failure)),
            };
        }
        if let Err(failure) = self.call(generator, key, |key| request.check(generator, key)) {
            return self.submit_failed(order, failure, cx);
        }
        if cx.should_stop() {
            return Ok(Step::Stopped);
        }
        self.run_of(order.scene)
            .expect("staging adds the request's run")
            .sent_at = Some(now_secs());
        self.save_state(cx)?;
        match self.call(generator, key, |key| {
            request.submit(generator, key, submission)
        }) {
            Ok(submitted) => self.submitted(order, submitted, cx),
            // It may have started. The note stays, and the queue comes
            // back to look for the clip.
            Err(failure)
                if failure.kind == ProviderFailureKind::AnswerLost && request.listed(generator) =>
            {
                let waiting = ProviderFailure::new(
                    ProviderFailureKind::Unreachable,
                    format!(
                        "{}; looking for the clip before sending anything again",
                        failure.detail
                    ),
                );
                Ok(Step::NotSubmitted(self.failure(order, waiting)))
            }
            Err(failure) if failure.kind == ProviderFailureKind::AnswerLost => {
                self.may_have_started(order, &failure.detail, cx)
            }
            // Nothing was started.
            Err(failure) => {
                self.run_of(order.scene)
                    .expect("the request's run exists")
                    .sent_at = None;
                self.save_state(cx)?;
                self.submit_failed(order, failure, cx)
            }
        }
    }

    /// The submission was sent, no answer says what came of it, and the
    /// provider offers no way to look: it may be making the clip, and
    /// billing it. The request ends there, as any request that ended does,
    /// and what the clip costs goes to Costs: a spend that may have
    /// happened counts (ADR-0030). The record's id is saved first, so a
    /// run cut here records it once.
    fn may_have_started(
        &mut self,
        order: &ClipOrder,
        why: &str,
        cx: &mut JobContext,
    ) -> Result<Step, JobFailure> {
        let run = self.run_of(order.scene).expect("the request's run exists");
        let cost = run
            .cost
            .get_or_insert_with(|| CostRecordId::new().to_string())
            .clone();
        let run = run.clone();
        self.save_state(cx)?;
        self.write_cost(order, &run, &cost)?;
        let failure = ProviderFailure::new(
            ProviderFailureKind::AnswerLost,
            format!(
                "the provider did not confirm the submission and has no way to look for it, \
                 so the clip may have been made and charged: its cost is in Costs, and it \
                 is not sent again unless you retry ({why})"
            ),
        );
        let failure = self.failure(order, failure);
        self.note_ended(order, failure, cx)
    }

    /// Keeps the provider's handle and records the clip's cost: from now
    /// on the provider makes it, and bills it, whatever this job does, and
    /// the job asks how it goes.
    fn submitted(
        &mut self,
        order: &ClipOrder,
        submitted: ClipSubmission,
        cx: &mut JobContext,
    ) -> Result<Step, JobFailure> {
        let run = self.run_of(order.scene).expect("the request's run exists");
        run.request = Some(submitted.handle.0);
        run.quote_micros = submitted.quote.map(Money::micros);
        run.sent_at = None;
        run.cost = Some(CostRecordId::new().to_string());
        self.save_state(cx)?;
        self.record(order)?;
        Ok(Step::Waiting)
    }

    /// Writes the cost record of the request the provider accepted, if
    /// there is one: what the provider quoted, else the rate table's
    /// price. Under its own record id, which makes writing it again
    /// harmless.
    fn record(&mut self, order: &ClipOrder) -> Result<(), JobFailure> {
        let Some(run) = self.run_of(order.scene).map(|run| run.clone()) else {
            return Ok(());
        };
        let (Some(_), Some(cost)) = (&run.request, &run.cost) else {
            return Ok(());
        };
        self.write_cost(order, &run, cost)
    }

    /// Writes what the request's clip costs under the record id `cost`.
    fn write_cost(&self, order: &ClipOrder, run: &ClipRun, cost: &str) -> Result<(), JobFailure> {
        self.costs()
            .record_request(id(cost)?, self.paid_call(order, run)?, self.project());
        Ok(())
    }

    /// The paid call the request of `run` is in Costs.
    fn paid_call<'a>(
        &self,
        order: &'a ClipOrder,
        run: &ClipRun,
    ) -> Result<PaidCall<'a>, JobFailure> {
        Ok(PaidCall {
            provider: order.provider.parse().map_err(unexpected)?,
            model: order.priced_as(),
            purpose: self.purpose(order),
            usage: Metered::video_seconds(u64::from(run.billed_seconds())),
            job: Some(self.job()),
            reported: run.quote_micros.map(Money::from_micros),
        })
    }

    /// Takes back the cost record of the request.
    fn take_back(&mut self, scene: usize) {
        let cost = self.run_of(scene).and_then(|run| run.cost.clone());
        if let Some(Ok(record)) = cost.as_deref().map(id::<CostRecordId>) {
            self.costs().take_back(record);
        }
    }

    /// Asks the providers to cancel the requests still out, once the user
    /// cancelled the job (#291); does nothing for a run that ends any other
    /// way. A request its provider confirms as cancelled takes its cost
    /// record back and is forgotten, so a retry sends it anew. Any other
    /// (being made already, at a provider that cancels none or that does
    /// not answer) stays with its record, for a retry to ask about. A
    /// retry given meanwhile leaves the rest as they are.
    fn cancel_requests(
        &mut self,
        orders: &[ClipOrder],
        generators: &[Arc<dyn ClipGenerator>],
        cx: &mut JobContext,
    ) {
        // Providers that did not answer: not asked about their others.
        let mut silent: Vec<Provider> = Vec::new();
        for order in orders {
            let Some(request) = self
                .state()
                .out()
                .find(|run| run.scene == order.scene)
                .and_then(|run| run.request.clone())
            else {
                continue;
            };
            // Asked only with a request out: a run that made them all as
            // the cancel came never learns of it, and ends done.
            if !cx.stays_cancelled() {
                return;
            }
            let Some(generator) = generators.iter().find(|generator| {
                generator.provider().code() == order.provider && generator.cancels_requests()
            }) else {
                continue;
            };
            let provider = generator.provider();
            if silent.contains(&provider) {
                continue;
            }
            let handle = ClipHandle(request);
            let answer = self.calls().key(provider).and_then(|mut key| {
                self.call(generator, &mut key, |key| generator.cancel(key, &handle))
                    .map_err(|failure| self.failure(order, failure))
            });
            match answer {
                Ok(RequestCancel::Cancelled) => {
                    self.take_back(order.scene);
                    // A follow-on's frames are read again by a retry.
                    let frames = self.run_of(order.scene).map(|run| {
                        run.restart();
                        run.frames()
                    });
                    self.forget_frames(&frames.unwrap_or_default());
                    if let Err(failure) = self.save_state(cx) {
                        // The queue closed: a retry asks about this one,
                        // and learns that it was cancelled.
                        tracing::warn!(
                            "could not note a cancelled clip request: {}",
                            failure.detail
                        );
                        return;
                    }
                }
                Ok(RequestCancel::Kept) => {
                    tracing::info!(scene = order.scene, "the provider still makes this clip");
                }
                Err(failure) => {
                    tracing::warn!("could not cancel a clip request: {}", failure.detail);
                    silent.push(provider);
                }
            }
        }
    }

    fn failure(&self, order: &ClipOrder, failure: ProviderFailure) -> JobFailure {
        JobFailure::new(
            failure.kind.into(),
            format!("{}: {}", self.label(order), failure.detail),
        )
    }

    /// A submission that did not go through: the provider is busy (try
    /// again later), the request is at fault (the others go on), or the
    /// key or credits are (stop).
    fn submit_failed(
        &mut self,
        order: &ClipOrder,
        failure: ProviderFailure,
        cx: &mut JobContext,
    ) -> Result<Step, JobFailure> {
        let kind = JobFailureKind::from(failure.kind);
        if kind.is_transient() {
            return Ok(Step::NotSubmitted(self.failure(order, failure)));
        }
        if !is_about_the_scene(kind) {
            return Err(self.failure(order, failure));
        }
        self.scene_failed(order, failure, cx)
    }

    /// The request ended without a clip, or the provider will not take it:
    /// where the clip belongs shows why. Sending it again is a new request,
    /// so the job notes the end and leaves it alone until the user retries
    /// the job; the queue trying again after an outage (of this provider
    /// or another's) never sends it, nor does a run picked up after the
    /// app closed. Whatever the provider called the failure, it is not one
    /// that passes.
    fn scene_failed(
        &mut self,
        order: &ClipOrder,
        failure: ProviderFailure,
        cx: &mut JobContext,
    ) -> Result<Step, JobFailure> {
        let mut failure = self.failure(order, failure);
        if failure.kind.is_transient() {
            failure.kind = JobFailureKind::RequestFailed;
        }
        self.note_ended(order, failure, cx)
    }

    /// The provider took the request and it ended there without a clip:
    /// failed, cancelled or forgotten. It says so as such, unless the
    /// provider's safety rules declined it.
    fn request_ended(
        &mut self,
        order: &ClipOrder,
        failure: ProviderFailure,
        cx: &mut JobContext,
    ) -> Result<Step, JobFailure> {
        let mut failure = self.failure(order, failure);
        if failure.kind != JobFailureKind::Declined {
            failure.kind = JobFailureKind::RequestFailed;
        }
        self.note_ended(order, failure, cx)
    }

    /// Notes the request's end, so only the user's retry sends it again,
    /// and shows it where the clip belongs.
    fn note_ended(
        &mut self,
        order: &ClipOrder,
        failure: JobFailure,
        cx: &mut JobContext,
    ) -> Result<Step, JobFailure> {
        // A follow-on's frames (#446) are not sent any more: a retry reads
        // them again.
        let frames = self.run_of(order.scene).map(|run| {
            run.restart();
            run.frames()
        });
        self.forget_frames(&frames.unwrap_or_default());
        let state = self.state_mut();
        state.ended.retain(|ended| ended.scene != order.scene);
        state.ended.push(Ended {
            scene: order.scene,
            kind: failure.kind.code().to_owned(),
            // Kept in storage like a job's failure: known keys masked.
            detail: cx.redact(&failure.detail),
        });
        self.save_state(cx)?;
        self.show_failed(order, &failure)?;
        Ok(Step::Failed(failure))
    }

    /// Whether animating the scene fetches a clip `order` left behind
    /// (#297), and not only this job's retry.
    fn animate_fetches(&self, order: &ClipOrder) -> bool;

    /// The clip was made, and billed, but could not be downloaded for good
    /// (its link expired, or what came is not a video). It shows the
    /// failure and keeps its request: the next attempt asks the provider
    /// for the clip again, which may give a fresh link, and never submits
    /// it again on its own. A new clip is the user's to ask for.
    fn not_fetched(
        &mut self,
        order: &ClipOrder,
        failure: ProviderFailure,
    ) -> Result<Step, JobFailure> {
        let how = match self.animate_fetches(order) {
            true => "retry, or animate the scene again as it is,",
            false => "retry",
        };
        let failure = JobFailure::new(
            failure.kind.into(),
            format!(
                "{}: the clip was made but could not be downloaded ({}); {how} to \
                 fetch it at no new cost",
                self.label(order),
                failure.detail
            ),
        );
        self.show_failed(order, &failure)?;
        Ok(Step::Failed(failure))
    }
}

impl ClipRequests for ClipJob<'_> {
    fn animate_fetches(&self, order: &ClipOrder) -> bool {
        order.animates() && order.motion.is_none()
    }

    fn new_part(
        &self,
        run: &ClipRun,
        bytes: Vec<u8>,
    ) -> Result<Result<Vec<u8>, String>, JobFailure> {
        match &run.extended {
            Some(extended) => self.new_seconds(run, extended, bytes),
            None => Ok(Ok(bytes)),
        }
    }

    fn forget_frames(&self, names: &[String]) {
        names.iter().for_each(|name| self.remove_frame(name));
    }

    fn calls(&mut self) -> &mut ClipCalls {
        &mut self.calls
    }

    fn state(&self) -> &ClipsState {
        &self.state
    }

    fn state_mut(&mut self) -> &mut ClipsState {
        &mut self.state
    }

    fn job(&self) -> JobId {
        self.job
    }

    fn project(&self) -> VideoProjectId {
        self.project
    }

    fn dossiers(&self) -> &dyn bardo_domain::DossierRepository {
        self.handler.dossiers.as_ref()
    }

    fn costs(&self) -> &CostBook {
        &self.handler.costs
    }

    fn purpose(&self, order: &ClipOrder) -> CostPurpose {
        if order.edit.is_some() {
            CostPurpose::ClipEdit
        } else if order.finish.is_some() {
            CostPurpose::ClipFinal
        } else if order.draft {
            CostPurpose::ClipDraft
        } else {
            CostPurpose::SceneClip
        }
    }

    fn label(&self, order: &ClipOrder) -> String {
        format!("Scene {}", order.scene + 1)
    }

    fn submission_id(&self, order: &ClipOrder, submission: u32) -> String {
        format!("{}-{}-{}", self.job, order.scene, submission)
    }

    /// Shows on the scene that its clip failed.
    fn show_failed(&self, order: &ClipOrder, failure: &JobFailure) -> Result<(), JobFailure> {
        if let Some(mut plan) = self.saved_plan()? {
            plan.scene_mut(order.scene, bardo_domain::now())
                .map_err(unexpected)?
                .fail_clip(failure.kind);
            self.handler
                .plans
                .save_scene(&plan, order.scene)
                .map_err(unexpected)?;
        }
        Ok(())
    }

    /// Saves the clip beside the scene's current clip, for the user to
    /// review. Its cost was recorded when the provider accepted it.
    fn save_clip(&mut self, order: &ClipOrder, bytes: &[u8]) -> Result<(), JobFailure> {
        let provider: Provider = order.provider.parse().map_err(unexpected)?;
        let run = self
            .run_of(order.scene)
            .expect("a submitted scene has its run")
            .clone();
        let Some(mut plan) = self.saved_plan()? else {
            return Ok(());
        };
        if let Some(shot) = &order.shot {
            return self.save_shot_fix(order, shot, provider, &run, plan, bytes);
        }
        // A draft keeps what its final needs (#604): the provider's id of
        // its work and how its model makes the final.
        let draft = match (order.draft, &run.request) {
            (true, Some(handle)) => self
                .generator(order)?
                .models()
                .into_iter()
                .find(|model| model.id.model() == order.model)
                .and_then(|model| model.draft)
                .map(|tier| ClipDraftOf {
                    handle: handle.clone(),
                    model: ClipModelRef::new(provider, &order.model)
                        .expect("an offered model is a valid reference"),
                    final_way: tier.final_way,
                }),
            _ => None,
        };
        let generation = GenerationId::new();
        let file = clip_file(generation);
        self.handler
            .files
            .write(self.project, &file, bytes)
            .map_err(unexpected)?;
        let clip = SceneClip {
            draft,
            follows: run.follows.as_ref().map(FollowStart::frame),
            file: file.clone(),
            seconds: run.seconds,
            stretch: (run.stretch_percent > 0)
                .then(|| StretchLimit::new(run.stretch_percent.into())),
            source_image: id(&run.source_image)?,
            generation: Generation {
                id: generation,
                owner: self.handler.owner,
                project: self.project,
                provider,
                model: order.priced_as().to_owned(),
                template: plan.generation.template,
                instructions: with_notes(
                    match (&order.edit, &run.follows) {
                        (Some(_), _) => SceneClip::edit_notes(run.seconds, &run.image_file),
                        (None, _) if order.finish.is_some() => {
                            SceneClip::final_notes(run.seconds, &run.image_file)
                        }
                        (None, Some(start)) if run.extended.is_some() => format!(
                            "Follow-on, {} s{}, extends the clip of scene {} ({})",
                            run.seconds,
                            if run.stretch_percent > 0 {
                                " (played slowed to fit the scene)"
                            } else {
                                ""
                            },
                            order.scene,
                            start.file,
                        ),
                        (None, Some(start)) => format!(
                            "Follow-on, {} s{}, from the last frame of scene {} ({}){}",
                            run.seconds,
                            if run.stretch_percent > 0 {
                                " (played slowed to fit the scene)"
                            } else {
                                ""
                            },
                            order.scene,
                            start.file,
                            if run.last_file.is_some() {
                                ", ending on the scene's image"
                            } else {
                                ""
                            }
                        ),
                        (None, None) => format!(
                            "Image to video{}, {} s{}, from {}",
                            if order.draft { ", a draft" } else { "" },
                            run.seconds,
                            if run.stretch_percent > 0 {
                                " (played slowed to fit the scene)"
                            } else {
                                ""
                            },
                            run.image_file
                        ),
                    },
                    &run.reference_notes(),
                ),
                prompt: run.request_prompt(),
                output: file.clone(),
                usage: TokenUsage::default(),
                generated_at: bardo_domain::now(),
                job: Some(self.job),
            },
        };
        // A follow-on from a frame of found media is a derived clip
        // (#446): linked to the records it came from before it reaches
        // the plan, so every post that shows it credits them and the
        // reuse share counts it.
        if let Some(start) = &run.follows {
            let (assets, rights, candidates) = self.frame_rights()?;
            let records = bardo_domain::FrameRights {
                assets: &assets,
                rights: &rights,
                candidates: &candidates,
            }
            .records_of_all([start.file.as_str()]);
            if !records.is_empty() {
                self.handler
                    .media_rights
                    .link_derived_clip(self.project, &file, &records)
                    .map_err(unexpected)?;
            }
        }
        let pushed = plan
            .scene_mut(order.scene, bardo_domain::now())
            .map_err(unexpected)?
            .add_clip(clip);
        self.handler
            .plans
            .save_scene(&plan, order.scene)
            .map_err(unexpected)?;
        if let Some(pushed) = pushed {
            crate::proxies::remove_media(self.handler.files.as_ref(), self.project, &pushed.file);
        }
        if run.follows.is_some() {
            for name in run.frames() {
                self.remove_frame(&name);
            }
        }
        // Once more, in case storage refused the record at acceptance.
        self.record(order)
    }
}

impl ClipJob<'_> {
    /// Saves a shot fix (#645): the scene's clip it was asked for, with
    /// the shot replaced by the new clip, waits for review beside it as
    /// every new clip does. Once the scene has another clip, the new clip
    /// has nothing to go into and is not kept.
    fn save_shot_fix(
        &mut self,
        order: &ClipOrder,
        shot: &ShotOrder,
        provider: Provider,
        run: &ClipRun,
        mut plan: ScenePlan,
        bytes: &[u8],
    ) -> Result<(), JobFailure> {
        let scene = plan.scene(order.scene).map_err(unexpected)?;
        let Some(base) = scene
            .clip()
            .filter(|clip| clip.generation.id.to_string() == shot.clip)
            .cloned()
        else {
            for name in run.frames() {
                self.remove_frame(&name);
            }
            return self.record(order);
        };
        let generation = GenerationId::new();
        let file = clip_file(generation);
        self.splice_shot(&base, shot, bytes, &file)?;
        let clip = SceneClip {
            draft: None,
            follows: base.follows.clone(),
            file: file.clone(),
            seconds: base.seconds,
            stretch: base.stretch,
            source_image: base.source_image,
            generation: Generation {
                id: generation,
                owner: self.handler.owner,
                project: self.project,
                provider,
                model: order.priced_as().to_owned(),
                template: plan.generation.template,
                instructions: with_notes(
                    bardo_domain::shot_fix_instructions(&shot.span(), &base.file, run.seconds),
                    &run.reference_notes(),
                ),
                prompt: run.request_prompt(),
                output: file.clone(),
                usage: TokenUsage::default(),
                generated_at: bardo_domain::now(),
                job: Some(self.job),
            },
        };
        let pushed = plan
            .scene_mut(order.scene, bardo_domain::now())
            .map_err(unexpected)?
            .add_clip(clip);
        self.handler
            .plans
            .save_scene(&plan, order.scene)
            .map_err(unexpected)?;
        if let Some(pushed) = pushed {
            crate::proxies::remove_media(self.handler.files.as_ref(), self.project, &pushed.file);
        }
        for name in run.frames() {
            self.remove_frame(&name);
        }
        self.record(order)
    }
}

/// What an earlier clip job does with the scene before a follow-on
/// (#446).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Elsewhere {
    Nothing,
    Making,
    Ended,
}

/// Whether a follow-on may be sent now (#446).
enum Gate {
    Go,
    /// The scene before is animated by this job and not done yet.
    Wait,
    /// Another clip job still makes the scene before's clip.
    Elsewhere,
    /// This job did not make the clip of the scene before (by index).
    NotMade(usize),
}

impl ClipJob<'_> {
    fn run(&mut self, orders: &[ClipOrder], cx: &mut JobContext) -> Result<(), JobFailure> {
        let total = orders.len() as u64;
        self.record_accepted(orders, cx)?;
        // Scenes whose requests ended in an earlier run stay failed, and
        // show it (a run cut right after noting the end had not yet).
        let mut failed: Vec<(usize, JobFailure)> = Vec::new();
        for ended in self.state.ended.clone() {
            let failure = ended.failure();
            if let Some(order) = orders.iter().find(|order| order.scene == ended.scene)
                && let Err(error) = self.show_failed(order, &failure)
            {
                tracing::warn!(
                    "could not show scene {}'s failure: {}",
                    ended.scene,
                    error.detail
                );
            }
            failed.push((ended.scene, failure));
        }
        let mut polls = 0;
        let mut hiccups = 0;
        // The scenes this run is done with though it saved no clip for
        // them (another job animated them, or they are gone): a
        // follow-on after one of them goes ahead (#446).
        let mut settled: Vec<usize> = Vec::new();
        loop {
            if cx.should_stop() {
                return Ok(());
            }
            // A new plan replaced this one: its scenes are gone.
            let Some(plan) = self.saved_plan()? else {
                return Ok(());
            };
            let (mut done, mut waiting) = (0, 0);
            // Follow-ons waiting for a clip another job makes.
            let mut elsewhere = 0;
            let (mut answered, mut hiccup) = (false, None);
            let mut not_submitted = None;
            let mut delay = None;
            for order in orders {
                if failed.iter().any(|(scene, _)| *scene == order.scene) {
                    continue;
                }
                let Ok(scene) = plan.scene(order.scene) else {
                    settled.push(order.scene);
                    done += 1;
                    continue;
                };
                if self.state.delivered.contains(&order.scene) {
                    done += 1;
                    continue;
                }
                // Saved by a run cut before it noted so, or by a job from
                // before deliveries were noted.
                if animated_by(scene, self.job) {
                    self.delivered(order.scene, cx)?;
                    done += 1;
                    continue;
                }
                if cx.should_stop() {
                    return Ok(());
                }
                // A follow-on is sent once the clip it starts from is made
                // (#446): after the scene before in this job, or in another.
                if order.follows && self.unsent(order.scene) {
                    match self.follow_on_gate(order, orders, &settled, &failed, cx)? {
                        Gate::Go => {}
                        Gate::Wait => continue,
                        Gate::Elsewhere => {
                            elsewhere += 1;
                            continue;
                        }
                        Gate::NotMade(before) => {
                            let failure = ProviderFailure::new(
                                ProviderFailureKind::NotAllowed,
                                format!(
                                    "the clip of scene {} it starts from was not made",
                                    before + 1
                                ),
                            );
                            if let Step::Failed(failure) = self.scene_failed(order, failure, cx)? {
                                failed.push((order.scene, failure));
                            }
                            continue;
                        }
                    }
                }
                // A follow-on starts from the plan as saved now: the clip
                // before may have been saved earlier in this pass.
                let fresh = match order.follows && self.unsent(order.scene) {
                    true => match self.saved_plan()? {
                        Some(fresh) => Some(fresh),
                        None => return Ok(()),
                    },
                    false => None,
                };
                let (plan, scene) = match &fresh {
                    Some(fresh) => match fresh.scene(order.scene) {
                        Ok(scene) => (fresh, scene),
                        Err(_) => continue,
                    },
                    None => (&plan, scene),
                };
                let generator = self.generator(order)?;
                delay.get_or_insert_with(|| generator.poll_delay(polls));
                match self.step(order, plan, scene, &generator, cx)? {
                    Step::Waiting => {
                        waiting += 1;
                        answered = true;
                    }
                    Step::Hiccup(failure) => {
                        waiting += 1;
                        hiccup = Some(failure);
                    }
                    Step::NotSubmitted(failure) => not_submitted = Some(failure),
                    Step::Saved => {
                        answered = true;
                        done += 1;
                        cx.save_checkpoint(
                            format!("{done} of {total} clips"),
                            Progress::of(done, total),
                        )
                        .map_err(unexpected)?;
                    }
                    Step::Left => {
                        settled.push(order.scene);
                        done += 1;
                        cx.save_checkpoint(
                            format!("{done} of {total} clips"),
                            Progress::of(done, total),
                        )
                        .map_err(unexpected)?;
                    }
                    Step::Failed(failure) => {
                        answered = true;
                        failed.push((order.scene, failure));
                    }
                    Step::Stopped => return Ok(()),
                }
            }
            if waiting == 0 {
                // Nothing in flight: a scene the provider would not take
                // yet waits for the queue's retry.
                if let Some(failure) = not_submitted {
                    return Err(failure);
                }
                // A follow-on waits for another job's clip without
                // holding a place in the queue.
                if elsewhere > 0 {
                    cx.defer(bardo_domain::now() + follow_on_wait());
                    return Ok(());
                }
                break;
            }
            match hiccup {
                Some(failure) if !answered => {
                    hiccups += 1;
                    if hiccups >= MAX_HICCUPS {
                        return Err(failure);
                    }
                }
                _ => hiccups = 0,
            }
            if !cx.sleep(delay.unwrap_or_default()) {
                return Ok(());
            }
            polls += 1;
        }
        match failed.first() {
            None => Ok(()),
            Some((_, first)) => Err(JobFailure::new(
                first.kind,
                format!(
                    "{} of {} clips were not made. {}",
                    failed.len(),
                    total,
                    failed
                        .iter()
                        .map(|(_, failure)| failure.detail.as_str())
                        .collect::<Vec<_>>()
                        .join(" | ")
                ),
            )),
        }
    }

    /// Whether nothing of scene `scene` was sent yet: no request, and no
    /// submission that may be on its way.
    fn unsent(&mut self, scene: usize) -> bool {
        self.run_of(scene)
            .is_none_or(|run| run.request.is_none() && run.sent_at.is_none())
    }

    /// Whether follow-on `order` may be sent now: once the clip of the
    /// scene before is made, by this job or another (a chain is made in
    /// order); not when this job's request for it ended without a clip.
    fn follow_on_gate(
        &self,
        order: &ClipOrder,
        orders: &[ClipOrder],
        settled: &[usize],
        failed: &[(usize, JobFailure)],
        cx: &JobContext,
    ) -> Result<Gate, JobFailure> {
        let Some(before) = order.scene.checked_sub(1) else {
            return Ok(Gate::Go);
        };
        if orders.iter().any(|other| other.scene == before) {
            if failed.iter().any(|(scene, _)| *scene == before) {
                return Ok(Gate::NotMade(before));
            }
            let done = self.state.delivered.contains(&before) || settled.contains(&before);
            return Ok(if done { Gate::Go } else { Gate::Wait });
        }
        Ok(
            match self
                .handler
                .made_elsewhere(self.job, cx, &self.plan.to_string(), before)?
            {
                Elsewhere::Making => Gate::Elsewhere,
                Elsewhere::Ended => Gate::NotMade(before),
                Elsewhere::Nothing => Gate::Go,
            },
        )
    }

    /// Whether a stopped job holds the very clip follow-on `order` asks for
    /// now, paid for (#763).
    fn follow_on_held(&self, order: &ClipOrder, plan: &ScenePlan) -> Result<bool, JobFailure> {
        let jobs: Vec<(Job, ClipsPayload)> = self
            .handler
            .jobs
            .list(self.handler.owner)
            .map_err(unexpected)?
            .into_iter()
            .filter_map(|job| clip_payload(&job).map(|payload| (job, payload)))
            .collect();
        Ok(paid::follow_on_held(
            &self.handler.generators,
            &jobs,
            self.job,
            order,
            plan,
            (self.stretch, self.anew),
        ))
    }

    fn generator(&self, order: &ClipOrder) -> Result<Arc<dyn ClipGenerator>, JobFailure> {
        let provider: Provider = order.provider.parse().map_err(unexpected)?;
        self.handler
            .generator(provider)
            .cloned()
            .ok_or_else(|| JobFailure::unexpected(format!("{provider} does not make clips")))
    }

    /// The saved plan, if it is still this job's.
    fn saved_plan(&self) -> Result<Option<ScenePlan>, JobFailure> {
        Ok(self
            .handler
            .plans
            .scene_plan(self.project)
            .map_err(unexpected)?
            .filter(|saved| saved.id == self.plan))
    }

    /// Whether the plan is no longer on the project's narration.
    fn out_of_date(&self) -> Result<bool, JobFailure> {
        let narration = self
            .handler
            .narrations
            .narration(self.project)
            .map_err(unexpected)?;
        Ok(self
            .saved_plan()?
            .is_some_and(|plan| plan.is_stale(narration.as_ref())))
    }

    /// Moves one scene along: hands its image over and submits it, or asks
    /// how its request is going and saves the clip when it is ready.
    /// `Err` stops the whole job.
    fn step(
        &mut self,
        order: &ClipOrder,
        plan: &ScenePlan,
        scene: &Scene,
        generator: &Arc<dyn ClipGenerator>,
        cx: &mut JobContext,
    ) -> Result<Step, JobFailure> {
        let mut key = self.calls.key(generator.provider())?;
        let submitted = self.run_of(order.scene).and_then(|run| run.request.clone());
        let Some(request) = submitted else {
            // Nothing is paid for a scene the narration left behind (a job
            // run again after the narration was made again). The requests
            // already sent are paid: those are still waited for and kept,
            // and one sent without an answer is still looked for.
            let maybe_sent = self
                .run_of(order.scene)
                .is_some_and(|run| run.sent_at.is_some());
            if !maybe_sent && self.out_of_date()? {
                return Ok(Step::Failed(crate::scenes::out_of_date("clips")));
            }
            if let Some(edit) = &order.edit {
                return self.submit_edit(order, edit, scene, generator, &mut key, cx);
            }
            if let Some(draft) = &order.finish {
                return self.submit_final(order, draft, scene, generator, &mut key, cx);
            }
            return self.submit(order, plan, scene, generator, &mut key, cx);
        };
        self.poll(order, generator, &mut key, request, cx)
    }

    /// Hands the scene's image over (once per submission) and submits it;
    /// for a follow-on (#446), the last frame of the scene before, and the
    /// scene's image when it ends on it.
    fn submit(
        &mut self,
        order: &ClipOrder,
        plan: &ScenePlan,
        scene: &Scene,
        generator: &Arc<dyn ClipGenerator>,
        key: &mut ApiKey,
        cx: &mut JobContext,
    ) -> Result<Step, JobFailure> {
        // A submission noted as sent, with no answer and nowhere to look
        // for it, ends here: before anything is read, checked or sent.
        if self.ends_unseen(order, generator) {
            return self.may_have_started(
                order,
                "Bardo stopped while the submission was on its way",
                cx,
            );
        }
        let unanswered = self
            .run_of(order.scene)
            .is_some_and(|run| run.sent_at.is_some());
        // Nothing of this job is on its way for the scene, and another job
        // has animated it meanwhile (the user did not wait for a retry):
        // sending it now would pay for a clip nobody is missing. With a
        // submission that may be out, the job first finds out about it.
        let left = order
            .had
            .as_ref()
            .is_some_and(|had| animated_since(scene, self.job, had));
        // Nor is a clip made for a scene that became a composed one since
        // (#278), or a found one (#444): it shows a picture no model drew,
        // which is never animated, and the drawing it still holds is not
        // shown.
        if (left || scene.is_undrawn()) && !unanswered {
            return Ok(Step::Left);
        }
        // The product in use is animated only once the user checked the
        // product in its picture (#279).
        if !scene.product_checked() && !unanswered {
            let failure = ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                "the product in its picture is not checked yet: check it on Scenes first",
            );
            return self.scene_failed(order, failure, cx);
        }
        // A scene handed over and not sent (the provider was busy, the
        // job was stopped) may have changed since: fitted to a new
        // narration, its motion edited, its image replaced. It is handed
        // over again, so what is sent is the scene as it is now.
        // A follow-on starts from the scene before as it is now: once it
        // ends on another frame, what was handed over is handed over again.
        // A shot fix (#645) starts from the scene's clip where the shot
        // starts, the clip it was asked for, cut from the guide it was
        // asked from.
        if let Some(shot) = &order.shot
            && !unanswered
        {
            let guide = scene
                .motion_guide()
                .map(bardo_domain::SceneGuide::fingerprint);
            let clip = scene.clip().map(|clip| clip.generation.id.to_string());
            let changed = match (
                clip.as_deref() == Some(&shot.clip),
                guide.as_deref() == Some(&shot.guide),
            ) {
                (false, _) => Some("the scene's clip changed since the shot fix was asked for"),
                (true, false) => {
                    Some("the scene's motion guide changed since the shot fix was asked for")
                }
                (true, true) => None,
            };
            if let Some(why) = changed {
                let failure = ProviderFailure::new(ProviderFailureKind::NotAllowed, why);
                return self.scene_failed(order, failure, cx);
            }
        }
        let start = match (order.follows, &order.shot) {
            (_, Some(shot)) => scene
                .clip()
                .filter(|clip| clip.generation.id.to_string() == shot.clip)
                .map(|clip| FrameSource::Video {
                    file: clip.file.clone(),
                    at: std::time::Duration::from_millis(shot.from_ms),
                }),
            (false, None) => None,
            (true, None) => match plan.follow_on_from(order.scene) {
                Some(start) => Some(start),
                None if !unanswered => {
                    let failure = ProviderFailure::new(
                        ProviderFailureKind::NotAllowed,
                        "the scene before has no picture to start from",
                    );
                    return self.scene_failed(order, failure, cx);
                }
                None => None,
            },
        };
        if order.follows && !unanswered && self.follow_on_held(order, plan)? {
            let failure = JobFailure::new(
                JobFailureKind::AlreadyPaid,
                format!(
                    "{}: scene {} got no new clip, and the clip from where it ends now is \
                     already paid for in another job; retry to fetch it at no new cost",
                    self.label(order),
                    order.scene
                ),
            );
            return self.note_ended(order, failure, cx);
        }
        let stretch = order.stretch(self.stretch);
        // How it goes on from the clip before, when it extends it (#494).
        let extending = order.extends_from(start.as_ref(), generator.as_ref());
        let tail = extending
            .as_ref()
            .and_then(|extending| plan.follow_on_tail(order.scene, extending.context));
        let length = generator
            .models()
            .into_iter()
            .find(|model| model.id.model() == order.model)
            .map(|model| lengths_of(&model, extending.as_ref()).fit(order.covers(scene), stretch));
        let image = scene.image().map(|image| image.generation.id.to_string());
        if let Some(run) = self.run_of(order.scene)
            && run.sent_at.is_none()
            && run.staged.is_some()
            && (run.prompt != order.prompt(scene, tail.is_some())
                || !same_extension(run, tail.as_ref())
                || (run.extended.is_some() && upload_expired(run))
                || length.as_ref().is_none_or(|length| {
                    run.seconds != length.seconds
                        || run.stretch_percent != length.stretch.map_or(0, StretchLimit::percent)
                })
                || Some(&run.source_image) != image.as_ref()
                || run.follows.as_ref().map(FollowStart::frame) != start)
        {
            run.staged = None;
        }
        let staged = self.run_of(order.scene).and_then(|run| run.staged.clone());
        let staged = match staged {
            Some(staged) => staged,
            None if tail.is_some() => {
                let from = extending.as_ref().zip(tail.as_ref()).zip(start.as_ref());
                let ((extending, tail), start) = from.expect("a tail has where it starts");
                // Counted on the plan's own times, as in the estimate the
                // user saw and the budgets were asked about: the file cut
                // out may run a frame longer.
                let handed = tail.length().min(plan.length_before(order.scene));
                let most = extending.context_seconds(handed);
                match self.stage_extension(
                    (order, scene),
                    (start, tail),
                    (extending, most),
                    generator,
                    key,
                    cx,
                )? {
                    Ok(staged) => staged,
                    Err(step) => return Ok(step),
                }
            }
            None => match self.stage(order, (plan, scene), start.as_ref(), generator, key, cx)? {
                Ok(staged) => staged,
                Err(step) => return Ok(step),
            },
        };
        let run = self
            .run_of(order.scene)
            .expect("staging adds the scene's run")
            .clone();
        // A follow-on handed over earlier is checked again: the found
        // media it starts from may have been warned of since (#446).
        if let Some(start) = run.follows.as_ref().filter(|_| run.sent_at.is_none())
            && let Some(why) = self.found_frame_refusal(&start.file)?
        {
            let failure = ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                format!("the frame of the scene before may not go to a video model ({why:?})"),
            );
            return self.scene_failed(order, failure, cx);
        }
        if let Some(extended) = &run.extended {
            let request = ClipExtendRequest {
                model: order.model.clone(),
                prompt: run.request_prompt(),
                video: StagedVideo(staged),
                seconds: run.seconds,
                aspect: extended.aspect.parse().unwrap_or(AspectRatio::Landscape),
            };
            return self.send(order, generator, key, Ask::Extend(&request), cx);
        }
        let format = image_format(&run.image_file)
            .ok_or_else(|| unexpected(format!("{} is not an image", run.image_file)))?;
        let bytes = self
            .handler
            .files
            .read(self.project, &run.image_file)
            .map_err(unexpected)?;
        let first_frame = ClipImage { bytes, format };
        // A follow-on that ends on the scene's image (#446).
        let last = match (&run.staged_last, &run.last_file) {
            (Some(staged), Some(file)) => Some(LastFrame {
                image: StagedImage(staged.clone()),
                frame: ClipImage {
                    bytes: self
                        .handler
                        .files
                        .read(self.project, file)
                        .map_err(unexpected)?,
                    format: ImageFormat::Jpeg,
                },
            }),
            _ => None,
        };
        let request = ClipRequest {
            references: run
                .references
                .iter()
                .map(|reference| ClipReference {
                    job: reference.job(),
                    name: reference.name.clone(),
                    image: StagedImage(reference.staged.clone()),
                    // The very picture it was staged from, for a provider
                    // that takes it inline (#619).
                    picture: self.reference_picture(&reference.file),
                })
                .collect(),
            model: order.asked_of().to_owned(),
            prompt: run.request_prompt(),
            image: StagedImage(staged),
            aspect: first_frame.aspect(),
            first_frame,
            seconds: run.seconds,
            last,
            guide: run
                .guide
                .as_ref()
                .map(|guide| bardo_domain::StagedVideo(guide.staged.clone())),
        };
        self.send(order, generator, key, Ask::Clip(&request), cx)
    }

    /// Hands the scene's clip over (once per submission) and submits its
    /// edit (#370). The clip edited is the one the edit was applied to:
    /// once the scene has another (or none), there is nothing to edit.
    fn submit_edit(
        &mut self,
        order: &ClipOrder,
        edit: &EditOrder,
        scene: &Scene,
        generator: &Arc<dyn ClipGenerator>,
        key: &mut ApiKey,
        cx: &mut JobContext,
    ) -> Result<Step, JobFailure> {
        if self.ends_unseen(order, generator) {
            return self.may_have_started(
                order,
                "Bardo stopped while the submission was on its way",
                cx,
            );
        }
        let unanswered = self
            .run_of(order.scene)
            .is_some_and(|run| run.sent_at.is_some());
        let left = order
            .had
            .as_ref()
            .is_some_and(|had| animated_since(scene, self.job, had));
        if (left || scene.is_undrawn()) && !unanswered {
            return Ok(Step::Left);
        }
        // The product in use is never edited (ADR-0049): its new clip is
        // made from the checked picture instead.
        if scene.shows_product_in_use() && !unanswered {
            let failure = ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                "a scene of the product in use is not edited: ask for a new clip instead",
            );
            return self.scene_failed(order, failure, cx);
        }
        let Some(clip) = scene
            .clip()
            .filter(|clip| clip.generation.id.to_string() == edit.clip)
            .cloned()
        else {
            // A submission that may be out cannot be sent again as it was.
            if unanswered {
                return self.may_have_started(
                    order,
                    "the clip it edits is no longer the scene's, so it is not sent again",
                    cx,
                );
            }
            let failure = ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                "the scene's clip changed since the edit was asked for: ask for it again",
            );
            return self.scene_failed(order, failure, cx);
        };
        if generator.clip_editing().is_none() {
            return self.scene_failed(order, bardo_domain::no_clip_edit(generator.provider()), cx);
        }
        // A clip handed over and not sent is handed over again when it was
        // another clip, or an upload the provider may no longer keep.
        if let Some(run) = self.run_of(order.scene)
            && run.sent_at.is_none()
            && run.staged.is_some()
            && (run.image_file != clip.file
                || run.prompt != edit.instruction
                || upload_expired(run))
        {
            run.staged = None;
        }
        let bytes = self
            .handler
            .files
            .read(self.project, &clip.file)
            .map_err(unexpected)?;
        let video = ClipVideo { bytes };
        let staged = match self.run_of(order.scene).and_then(|run| run.staged.clone()) {
            Some(staged) => staged,
            None => {
                let staged =
                    match self.call(generator, key, |key| generator.stage_video(key, &video)) {
                        Ok(staged) => staged.0,
                        Err(failure) => return self.submit_failed(order, failure, cx),
                    };
                let fields = ClipRun {
                    scene: order.scene,
                    submission: 1,
                    prompt: edit.instruction.clone(),
                    seconds: clip.seconds,
                    stretch_percent: clip.stretch.map_or(0, StretchLimit::percent),
                    source_image: clip.source_image.to_string(),
                    image_file: clip.file.clone(),
                    staged: Some(staged.clone()),
                    staged_last: None,
                    follows: None,
                    last_file: None,
                    staged_at: Some(now_secs()),
                    request: None,
                    quote_micros: None,
                    sent_at: None,
                    cost: None,
                    references: Vec::new(),
                    left_out: Vec::new(),
                    opens_as_reference: false,
                    guide: None,
                    guide_left: None,
                    extended: None,
                };
                match self.run_of(order.scene) {
                    Some(run) => {
                        *run = ClipRun {
                            submission: run.submission,
                            ..fields
                        };
                    }
                    None => self.state.scenes.push(fields),
                }
                self.save_state(cx)?;
                staged
            }
        };
        let run = self
            .run_of(order.scene)
            .expect("staging adds the scene's run")
            .clone();
        let request = ClipEditRequest {
            model: order.model.clone(),
            instruction: run.prompt.clone(),
            video: StagedVideo(staged),
            clip: video,
            aspect: edit.aspect(),
            seconds: run.seconds,
        };
        self.send(order, generator, key, Ask::Edit(&request), cx)
    }

    /// Submits the final of the scene's approved draft (#604): the draft
    /// finished by its model or upscaled, as the model says. Nothing is
    /// handed over: the provider knows the draft by its own id. The draft
    /// finished is the one the final was asked for: once the scene has
    /// another clip (or none), there is nothing to finish.
    fn submit_final(
        &mut self,
        order: &ClipOrder,
        draft: &str,
        scene: &Scene,
        generator: &Arc<dyn ClipGenerator>,
        key: &mut ApiKey,
        cx: &mut JobContext,
    ) -> Result<Step, JobFailure> {
        if self.ends_unseen(order, generator) {
            return self.may_have_started(
                order,
                "Bardo stopped while the submission was on its way",
                cx,
            );
        }
        let unanswered = self
            .run_of(order.scene)
            .is_some_and(|run| run.sent_at.is_some());
        let left = order
            .had
            .as_ref()
            .is_some_and(|had| animated_since(scene, self.job, had));
        if left && !unanswered {
            return Ok(Step::Left);
        }
        let Some((clip, of)) = scene
            .clip()
            .filter(|clip| clip.generation.id.to_string() == draft)
            .and_then(|clip| Some((clip.clone(), clip.draft.clone()?)))
        else {
            if unanswered {
                return self.may_have_started(
                    order,
                    "the draft it finishes is no longer the scene's, so it is not sent again",
                    cx,
                );
            }
            let failure = ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                "the scene's draft changed since its final was asked for: ask for it again",
            );
            return self.scene_failed(order, failure, cx);
        };
        if self.run_of(order.scene).is_none() {
            self.state.scenes.push(ClipRun {
                scene: order.scene,
                submission: 1,
                prompt: String::new(),
                seconds: clip.seconds,
                stretch_percent: clip.stretch.map_or(0, StretchLimit::percent),
                source_image: clip.source_image.to_string(),
                image_file: clip.file.clone(),
                staged: None,
                staged_last: None,
                follows: None,
                last_file: None,
                staged_at: None,
                request: None,
                quote_micros: None,
                sent_at: None,
                cost: None,
                references: Vec::new(),
                left_out: Vec::new(),
                opens_as_reference: false,
                guide: None,
                guide_left: None,
                extended: None,
            });
            self.save_state(cx)?;
        }
        // The final keeps the draft's frame shape: the scene's image's.
        let aspect = scene
            .image()
            .and_then(|image| {
                let bytes = self.handler.files.read(self.project, &image.file).ok()?;
                let format = image_format(&image.file)?;
                Some(ClipImage { bytes, format }.aspect())
            })
            .unwrap_or(AspectRatio::Landscape);
        let request = ClipFinalRequest {
            model: of.model.model().to_owned(),
            draft: ClipHandle(of.handle),
            seconds: clip.seconds,
            aspect,
        };
        self.send(order, generator, key, Ask::Final(&request), cx)
    }

    /// Records the cost of every request the provider accepted, each
    /// under its own record id, which makes recording again harmless. On
    /// resuming, that covers a run cut right after its request was saved,
    /// and a request from before costs were recorded on acceptance: one
    /// still being made then. A clip this job saved back then has its
    /// record already, written when it was saved.
    fn record_accepted(
        &mut self,
        orders: &[ClipOrder],
        cx: &mut JobContext,
    ) -> Result<(), JobFailure> {
        let plan = self.saved_plan()?;
        let job = self.job;
        // Without the plan (a new one replaced it) there is no telling, and
        // such a request stays as that version left it.
        let delivered = self.state.delivered.clone();
        let saved_before = |scene: usize| {
            delivered.contains(&scene)
                || plan
                    .as_ref()
                    .is_none_or(|plan| plan.scene(scene).is_ok_and(|scene| animated_by(scene, job)))
        };
        let mut unnumbered = false;
        for run in &mut self.state.scenes {
            if run.request.is_some() && run.cost.is_none() && !saved_before(run.scene) {
                run.cost = Some(CostRecordId::new().to_string());
                unnumbered = true;
            }
        }
        if unnumbered {
            self.save_state(cx)?;
        }
        for order in orders {
            self.record(order)?;
        }
        Ok(())
    }

    /// Reads the scene as it is now (image, motion prompt, length) and
    /// hands its image to the provider. The inner `Err` is the scene's
    /// step when that did not work.
    fn stage(
        &mut self,
        order: &ClipOrder,
        (plan, scene): (&ScenePlan, &Scene),
        start: Option<&FrameSource>,
        generator: &Arc<dyn ClipGenerator>,
        key: &mut ApiKey,
        cx: &mut JobContext,
    ) -> Result<Result<String, Step>, JobFailure> {
        let Some(image) = scene.image() else {
            let failure = ProviderFailure::new(
                ProviderFailureKind::Unexpected,
                "the scene has no image to animate",
            );
            return self.scene_failed(order, failure, cx).map(Err);
        };
        let model = generator
            .models()
            .into_iter()
            .find(|model| model.id.model() == order.model);
        let Some(model) = model else {
            let failure = ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                format!("the model {} is no longer offered", order.model),
            );
            return self.scene_failed(order, failure, cx).map(Err);
        };
        // A follow-on (#446) starts from the frame of the scene before,
        // and may end on the scene's image: both read into the project
        // folder once per staging, the last at the first's size.
        let (first_frame, image_file, last) = match start {
            None => {
                let format = image_format(&image.file)
                    .ok_or_else(|| unexpected(format!("{} is not an image", image.file)))?;
                let bytes = self
                    .handler
                    .files
                    .read(self.project, &image.file)
                    .map_err(unexpected)?;
                (ClipImage { bytes, format }, image.file.clone(), None)
            }
            Some(start) => {
                if let Some(why) = self.found_frame_refusal(start.file())? {
                    let failure = ProviderFailure::new(
                        ProviderFailureKind::NotAllowed,
                        format!(
                            "the frame of the scene before may not go to a video model ({why:?})"
                        ),
                    );
                    return self.scene_failed(order, failure, cx).map(Err);
                }
                if order.ends_on_image && !model.ends_on_frame {
                    return self
                        .scene_failed(order, bardo_domain::no_last_frame(&order.model), cx)
                        .map(Err);
                }
                // A frame that cannot be read fails this scene, not the
                // job's others.
                let (name, bytes) = match self.read_frame(start, None) {
                    Ok(read) => read,
                    Err(failure) => return self.frame_failed(order, failure, &[], cx),
                };
                let last = match order.ends_on_image {
                    false => None,
                    true => {
                        let end = FrameSource::Still {
                            file: image.file.clone(),
                        };
                        let read = bardo_domain::image_dimensions(&bytes)
                            .ok_or_else(|| unexpected("the follow-on's frame is not a picture"))
                            .and_then(|size| self.read_frame(&end, Some(size)));
                        match read {
                            Ok(read) => Some(read),
                            Err(failure) => {
                                return self.frame_failed(order, failure, &[name], cx);
                            }
                        }
                    }
                };
                let format = ImageFormat::Jpeg;
                (ClipImage { bytes, format }, name, last)
            }
        };
        // The frames read now, removed again unless they are staged.
        let read: Vec<String> = match start {
            None => Vec::new(),
            Some(_) => std::iter::once(image_file.clone())
                .chain(last.as_ref().map(|(name, _)| name.clone()))
                .collect(),
        };
        let staged = match self.call(generator, key, |key| {
            generator.stage_image(key, &first_frame)
        }) {
            Ok(staged) => staged.0,
            Err(failure) => {
                read.iter().for_each(|name| self.remove_frame(name));
                return self.submit_failed(order, failure, cx).map(Err);
            }
        };
        let staged_last = match &last {
            None => None,
            Some((_, bytes)) => {
                let frame = ClipImage {
                    bytes: bytes.clone(),
                    format: ImageFormat::Jpeg,
                };
                match self.call(generator, key, |key| generator.stage_image(key, &frame)) {
                    Ok(staged) => Some(staged.0),
                    Err(failure) => {
                        read.iter().for_each(|name| self.remove_frame(name));
                        return self.submit_failed(order, failure, cx).map(Err);
                    }
                }
            }
        };
        // The scene's references (#605), for a model that takes them.
        let staged_references = self.stage_references(
            plan,
            scene,
            &model,
            start.is_some(),
            last.is_some(),
            generator,
            key,
        );
        let (references, left_out, mut opens_as_reference) = match staged_references {
            Ok(staged) => staged,
            Err(failure) => {
                read.iter().for_each(|name| self.remove_frame(name));
                return self.submit_failed(order, failure, cx).map(Err);
            }
        };
        // The scene's approved motion guide (#625), for a model that takes
        // reference videos.
        let exact_frames = start.is_some() || last.is_some();
        let (guide, guide_left) = match self.stage_guide(
            scene,
            &model,
            exact_frames,
            order.shot.as_ref(),
            generator,
            key,
        ) {
            Ok(staged) => staged,
            Err(failure) => {
                read.iter().for_each(|name| self.remove_frame(name));
                return self.submit_failed(order, failure, cx).map(Err);
            }
        };
        if guide.is_some() && model.references.is_some_and(|limits| !limits.with_frames) {
            // A model that takes references only without frames opens on
            // the scene's picture given as the first one.
            opens_as_reference = true;
        }
        let prompt = order.prompt(scene, false);
        let ClipLength { seconds, stretch } = model
            .durations
            .fit(order.covers(scene), order.stretch(self.stretch));
        let stretch_percent = stretch.map_or(0, StretchLimit::percent);
        let source_image = image.generation.id.to_string();
        let follows = start.map(FollowStart::from);
        let last_file = last.map(|(name, _)| name);
        let fields = ClipRun {
            scene: order.scene,
            submission: 1,
            prompt,
            seconds,
            stretch_percent,
            source_image,
            image_file,
            staged: Some(staged.clone()),
            staged_last,
            follows,
            last_file,
            staged_at: None,
            request: None,
            quote_micros: None,
            sent_at: None,
            cost: None,
            references,
            left_out,
            opens_as_reference,
            guide,
            guide_left,
            extended: None,
        };
        self.keep_staged(order, fields, cx)?;
        Ok(Ok(staged))
    }

    /// Notes what was handed over for `order` as its run, under the number
    /// it had, and removes the frames an earlier staging had read.
    fn keep_staged(
        &mut self,
        order: &ClipOrder,
        fields: ClipRun,
        cx: &mut JobContext,
    ) -> Result<(), JobFailure> {
        // The frames of an earlier staging are not sent any more.
        let earlier = self.run_of(order.scene).map(|run| run.frames());
        match self.run_of(order.scene) {
            Some(run) => {
                *run = ClipRun {
                    submission: run.submission,
                    ..fields
                }
            }
            None => self.state.scenes.push(fields),
        }
        self.save_state(cx)?;
        let kept = self
            .run_of(order.scene)
            .map(|run| run.frames())
            .unwrap_or_default();
        for name in earlier.unwrap_or_default() {
            if !kept.contains(&name) {
                self.remove_frame(&name);
            }
        }
        Ok(())
    }

    /// Cuts the end of the clip before out on this computer and hands it to
    /// the provider (#494), under the rules of a follow-on's frame (#444).
    /// The inner `Err` is the scene's step when that did not work.
    fn stage_extension(
        &mut self,
        (order, scene): (&ClipOrder, &Scene),
        (start, tail): (&FrameSource, &bardo_domain::ClipTail),
        (extending, most): (&ClipExtending, u32),
        generator: &Arc<dyn ClipGenerator>,
        key: &mut ApiKey,
        cx: &mut JobContext,
    ) -> Result<Result<String, Step>, JobFailure> {
        let models = generator.models();
        let (Some(image), Some(model)) = (
            scene.image(),
            models.iter().find(|model| model.id.model() == order.model),
        ) else {
            let failure = ProviderFailure::new(
                ProviderFailureKind::Unexpected,
                "the scene has no image, or its model is no longer offered",
            );
            return self.scene_failed(order, failure, cx).map(Err);
        };
        if let Some(why) = self.found_frame_refusal(start.file())? {
            let failure = ProviderFailure::new(
                ProviderFailureKind::NotAllowed,
                format!("the clip of the scene before may not go to a video model ({why:?})"),
            );
            return self.scene_failed(order, failure, cx).map(Err);
        }
        // The scene's shape, as for a clip of its image.
        let aspect = self
            .handler
            .files
            .read(self.project, &image.file)
            .ok()
            .and_then(|bytes| bardo_domain::image_dimensions(&bytes))
            .map_or(AspectRatio::Landscape, |(width, height)| {
                bardo_domain::shape_of(width, height)
            });
        let (name, bytes, sent) = match self.cut_tail(tail, aspect) {
            Ok(cut) => cut,
            Err(failure) => {
                let failure = ProviderFailure::new(
                    ProviderFailureKind::Unexpected,
                    format!(
                        "the end of the clip before could not be read: {}",
                        failure.detail
                    ),
                );
                return self.scene_failed(order, failure, cx).map(Err);
            }
        };
        let video = ClipVideo { bytes };
        let staged = match self.call(generator, key, |key| {
            generator.stage_video_to_extend(key, &video)
        }) {
            Ok(staged) => staged.0,
            Err(failure) => {
                self.remove_frame(&name);
                return self.submit_failed(order, failure, cx).map(Err);
            }
        };
        let ClipLength { seconds, stretch } = extending
            .durations
            .fit(order.covers(scene), order.stretch(self.stretch));
        // The scene's motion guide does not go: the clip before says how
        // it starts moving.
        let guide_left = match guide_to_send(scene, model, None, true, None) {
            Some(Err(why)) => Some(why.to_string()),
            _ => None,
        };
        let fields = ClipRun {
            scene: order.scene,
            submission: 1,
            prompt: order.prompt(scene, true),
            seconds,
            stretch_percent: stretch.map_or(0, StretchLimit::percent),
            source_image: image.generation.id.to_string(),
            image_file: name,
            staged: Some(staged.clone()),
            staged_last: None,
            follows: Some(FollowStart::from(start)),
            last_file: None,
            staged_at: Some(now_secs()),
            request: None,
            quote_micros: None,
            sent_at: None,
            cost: None,
            references: Vec::new(),
            left_out: Vec::new(),
            opens_as_reference: false,
            guide: None,
            guide_left,
            extended: Some(Extended {
                from_ns: nanos(tail.from),
                to_ns: nanos(tail.to),
                sent_ns: nanos(sent),
                most,
                aspect: aspect.code().to_owned(),
                billed: None,
            }),
        };
        self.keep_staged(order, fields, cx)?;
        Ok(Ok(staged))
    }

    /// `tail` as a silent MP4 of its own in the project folder, in the
    /// shape `aspect`: its name, bytes and length.
    fn cut_tail(
        &self,
        tail: &bardo_domain::ClipTail,
        aspect: AspectRatio,
    ) -> Result<(String, Vec<u8>, std::time::Duration), JobFailure> {
        let files = &self.handler.files;
        let path = files.path(self.project, &tail.file);
        let failed = |e: bardo_media::ffmpeg::MediaError| {
            JobFailure::new(JobFailureKind::Media, e.to_string())
        };
        let video = self
            .handler
            .media
            .probe(&path)
            .map_err(failed)?
            .video
            .ok_or_else(|| JobFailure::new(JobFailureKind::Media, "it has no picture"))?;
        // At 1080p only when the clip is: larger says nothing more.
        let (long, short) = match video.width.min(video.height) >= 1080 {
            true => (1920, 1080),
            false => (1280, 720),
        };
        let size = match aspect {
            AspectRatio::Vertical => (short, long),
            _ => (long, short),
        };
        let bytes = self.cut_video(&path, (tail.from, tail.to), size, EXTEND_FPS)?;
        let name = format!("follow-on-{}.mp4", uuid::Uuid::new_v4());
        files
            .write(self.project, &name, &bytes)
            .map_err(unexpected)?;
        // As the file came out: a clip may end a little before its length.
        let length = self
            .handler
            .media
            .probe(&files.path(self.project, &name))
            .map_err(failed)
            .inspect_err(|_| self.remove_frame(&name))?
            .duration;
        Ok((name, bytes, length))
    }

    /// The new seconds of what `run`'s provider returned for an extension
    /// (#494): Google gives back one video, what was handed over and the
    /// new part after it, and only the new part is the scene's clip. The
    /// inner `Err` says why there is none.
    fn new_seconds(
        &self,
        run: &ClipRun,
        extended: &Extended,
        bytes: Vec<u8>,
    ) -> Result<Result<Vec<u8>, String>, JobFailure> {
        let files_failed =
            |e: std::io::Error| JobFailure::new(JobFailureKind::Files, e.to_string());
        let folder = tempfile::Builder::new()
            .prefix("bardo-extension-")
            .tempdir()
            .map_err(files_failed)?;
        let whole = folder.path().join("whole.mp4");
        std::fs::write(&whole, &bytes).map_err(files_failed)?;
        let info = self
            .handler
            .media
            .probe(&whole)
            .map_err(|e| JobFailure::new(JobFailureKind::Media, e.to_string()))?;
        let new = std::time::Duration::from_secs(run.seconds.into());
        let Some(from) = bardo_domain::new_seconds_from(info.duration, extended.sent(), new) else {
            return Ok(Err(
                "the provider gave the clip before back with nothing new after it, or too \
                 little to use"
                    .to_owned(),
            ));
        };
        if from.is_zero() {
            return Ok(Ok(bytes));
        }
        let video = info
            .video
            .ok_or_else(|| JobFailure::new(JobFailureKind::Media, "it has no picture"))?;
        self.cut_video(
            &whole,
            (from, info.duration),
            (video.width & !1, video.height & !1),
            whole_fps(video.frame_rate),
        )
        .map(Ok)
    }

    /// The stretch `from` to `to` of the video at `path` as a silent MP4 of
    /// its own, at `size` and `fps`.
    fn cut_video(
        &self,
        path: &Path,
        (from, to): (std::time::Duration, std::time::Duration),
        size: (u32, u32),
        fps: u32,
    ) -> Result<Vec<u8>, JobFailure> {
        let files_failed =
            |e: std::io::Error| JobFailure::new(JobFailureKind::Files, e.to_string());
        let failed = |e: bardo_media::ffmpeg::MediaError| {
            JobFailure::new(JobFailureKind::Media, e.to_string())
        };
        let folder = tempfile::Builder::new()
            .prefix("bardo-extend-")
            .tempdir()
            .map_err(files_failed)?;
        let destination = folder.path().join("cut.mp4");
        let media = self.handler.media.as_ref();
        let encoder = media
            .encoders()
            .and_then(|encoders| encoders.for_drawn_clips())
            .map_err(failed)?;
        let part = bardo_media::ffmpeg::VideoPart {
            path: path.to_path_buf(),
            from,
            to,
        };
        media
            .join_video(&[part], size, fps, encoder, &destination, &())
            .map_err(failed)?;
        std::fs::read(&destination).map_err(files_failed)
    }

    /// Hands the scene's references over (#605): the pictures its image
    /// was drawn with (for an image from before they were recorded, the
    /// portraits it was drawn with that the cast still holds), as many as
    /// the model takes beside a clip of `exact_frames` or an `end_frame`.
    /// Returns them, the ones left out with why, and whether the scene's
    /// picture goes as the first reference.
    #[allow(clippy::too_many_arguments)]
    fn stage_references(
        &mut self,
        plan: &ScenePlan,
        scene: &Scene,
        model: &ClipModel,
        exact_frames: bool,
        end_frame: bool,
        generator: &Arc<dyn ClipGenerator>,
        key: &mut ApiKey,
    ) -> Result<StagedReferences, ProviderFailure> {
        if model.references.is_none() {
            // Nothing to note for a model that never takes references: its
            // request is the one it always got.
            return Ok((Vec::new(), Vec::new(), false));
        }
        let (choice, portraits) = choose_references(plan, scene, model, exact_frames, end_frame);
        let mut left_out: Vec<(String, String)> = choice
            .left_out
            .into_iter()
            .map(|(reference, why)| (reference.name, why.to_string()))
            .collect();
        let mut staged = Vec::new();
        for mut reference in choice.sent {
            let mut picture = self.reference_picture(&reference.file);
            let mut stands_for = None;
            // A sheet that will not read: the person goes as the portrait
            // the scene was drawn with.
            if picture.is_none()
                && let Some(portrait) = portraits.get(&reference.file)
            {
                stands_for = Some(std::mem::replace(&mut reference.file, portrait.clone()));
                reference.job = ClipReferenceJob::Person;
                picture = self.reference_picture(&reference.file);
            }
            let Some(picture) = picture else {
                left_out.push((
                    reference.name,
                    bardo_domain::ReferenceLeftOut::Unreadable.to_string(),
                ));
                continue;
            };
            let handed = self.call(generator, key, |key| generator.stage_image(key, &picture))?;
            staged.push(StagedReference {
                job: reference.job.code().to_owned(),
                name: reference.name,
                file: reference.file,
                staged: handed.0,
                stands_for,
            });
        }
        let opens_as_reference = choice.opening_as_reference && !staged.is_empty();
        Ok((staged, left_out, opens_as_reference))
    }

    /// The picture a reference goes as: its small copy (kept in the
    /// project folder, so reading it again gives the same bytes), or the
    /// file as it is within the size a reference may have. `None` when
    /// neither can be read, or when the file says where it was taken and
    /// will not be rewritten.
    fn reference_picture(&self, file: &str) -> Option<ClipImage> {
        let files = self.handler.files.as_ref();
        match crate::scenes::small_copy(files, self.handler.media.as_ref(), self.project, file) {
            Outgoing::Copy(bytes) => Some(ClipImage {
                bytes,
                format: ImageFormat::Jpeg,
            }),
            Outgoing::AsSaved => {
                let format = crate::scenes::saved_format(file)?;
                let bytes = files.read(self.project, file).ok()?;
                (bytes.len() <= crate::scenes::REFERENCE_BYTES)
                    .then_some(ClipImage { bytes, format })
            }
            Outgoing::Withheld => None,
        }
    }

    /// Hands the scene's approved motion guide over (#625), when the model
    /// takes reference videos of its length and, for a model that takes
    /// references only without frames, the clip starts and ends on no
    /// exact frame. Returns it, or why it stays home (`None` for a scene
    /// without a guide).
    fn stage_guide(
        &mut self,
        scene: &Scene,
        model: &ClipModel,
        exact_frames: bool,
        shot: Option<&ShotOrder>,
        generator: &Arc<dyn ClipGenerator>,
        key: &mut ApiKey,
    ) -> Result<(Option<StagedGuide>, Option<String>), ProviderFailure> {
        use bardo_domain::GuideLeftOut;
        let left = |why: GuideLeftOut| Ok((None, Some(why.to_string())));
        let limits = generator.reference_videos(model.id.model());
        let guide = match guide_to_send(scene, model, limits, exact_frames, shot) {
            None => return Ok((None, None)),
            Some(Err(why)) => return left(why),
            Some(Ok(guide)) => guide,
        };
        let bytes = match shot {
            None => self.handler.files.read(self.project, &guide.file).ok(),
            Some(shot) => self.guide_shot(guide, shot),
        };
        let Some(bytes) = bytes else {
            return left(GuideLeftOut::Unreadable);
        };
        let video = bardo_domain::ClipVideo { bytes };
        let handed = self.call(generator, key, |key| {
            generator.stage_reference_video(key, &video)
        })?;
        Ok((
            Some(StagedGuide {
                fingerprint: guide.fingerprint(),
                renderer: guide.renderer.clone(),
                staged: handed.0,
            }),
            None,
        ))
    }

    /// `shot` of the scene's `guide` as an MP4 of its own (#645): the
    /// guide's frames of the shot, cut out on this computer, for free.
    /// `None` when the guide or its file will not read.
    fn guide_shot(&self, guide: &bardo_domain::SceneGuide, shot: &ShotOrder) -> Option<Vec<u8>> {
        let read = bardo_domain::MotionGuide::parse(&guide.guide).ok()?;
        let shape = bardo_domain::FrameShape::ALL
            .into_iter()
            .find(|shape| shape.code() == guide.shape)?;
        let folder = tempfile::Builder::new()
            .prefix("bardo-guide-shot-")
            .tempdir()
            .ok()?;
        let destination = folder.path().join("shot.mp4");
        let media = self.handler.media.as_ref();
        let encoder = media.encoders().ok()?.for_drawn_clips().ok()?;
        let part = bardo_media::ffmpeg::VideoPart {
            path: self.handler.files.path(self.project, &guide.file),
            from: std::time::Duration::from_millis(shot.from_ms),
            to: std::time::Duration::from_millis(shot.to_ms),
        };
        media
            .join_video(
                &[part],
                shape.size(),
                read.scene().fps,
                encoder,
                &destination,
                &(),
            )
            .inspect_err(|error| tracing::debug!("the guide's shot will not cut: {error}"))
            .ok()?;
        std::fs::read(&destination).ok()
    }

    /// The scene's clip with `shot` replaced by the new clip `bytes`
    /// (#645): its stretches before and after the shot and the new clip's
    /// first stretch of the shot's length, joined at the clip's size and
    /// frame rate into `file` of the project folder.
    fn splice_shot(
        &self,
        base: &SceneClip,
        shot: &ShotOrder,
        bytes: &[u8],
        file: &str,
    ) -> Result<(), JobFailure> {
        let files = &self.handler.files;
        let media = self.handler.media.as_ref();
        let failed = |error: String| JobFailure::new(JobFailureKind::Media, error);
        let base_path = files.path(self.project, &base.file);
        let info = media.probe(&base_path).map_err(|e| failed(e.to_string()))?;
        let video = info
            .video
            .ok_or_else(|| failed("the scene's clip has no picture".to_owned()))?;
        let fps = whole_fps(video.frame_rate);
        let folder = tempfile::Builder::new()
            .prefix("bardo-shot-fix-")
            .tempdir()
            .map_err(|e| JobFailure::new(JobFailureKind::Files, e.to_string()))?;
        let new = folder.path().join("shot.mp4");
        std::fs::write(&new, bytes)
            .map_err(|e| JobFailure::new(JobFailureKind::Files, e.to_string()))?;
        let joined = folder.path().join("joined.mp4");
        let from = std::time::Duration::from_millis(shot.from_ms);
        let to = std::time::Duration::from_millis(shot.to_ms);
        let part = |path: &Path, from, to| bardo_media::ffmpeg::VideoPart {
            path: path.to_path_buf(),
            from,
            to,
        };
        let encoder = media
            .encoders()
            .and_then(|encoders| encoders.for_drawn_clips())
            .map_err(|e| failed(e.to_string()))?;
        media
            .join_video(
                &[
                    part(&base_path, std::time::Duration::ZERO, from),
                    part(&new, std::time::Duration::ZERO, to - from),
                    part(&base_path, to, info.duration.max(to)),
                ],
                (video.width & !1, video.height & !1),
                fps,
                encoder,
                &joined,
                &(),
            )
            .map_err(|e| failed(format!("the shot could not be spliced into the clip: {e}")))?;
        let spliced = std::fs::read(&joined)
            .map_err(|e| JobFailure::new(JobFailureKind::Files, e.to_string()))?;
        files
            .write(self.project, file, &spliced)
            .map_err(unexpected)
    }

    /// A follow-on's frame could not be read (#446): the scene fails, the
    /// job's others go on, and the frames read so far are removed.
    fn frame_failed(
        &mut self,
        order: &ClipOrder,
        failure: JobFailure,
        read: &[String],
        cx: &mut JobContext,
    ) -> Result<Result<String, Step>, JobFailure> {
        read.iter().for_each(|name| self.remove_frame(name));
        let failure = ProviderFailure::new(
            ProviderFailureKind::Unexpected,
            format!(
                "the last frame of the scene before could not be read: {}",
                failure.detail
            ),
        );
        self.scene_failed(order, failure, cx).map(Err)
    }

    /// Why a frame of `file` may not go to a video model (#444): found
    /// media under a licence, review or basis that forbids it.
    fn found_frame_refusal(
        &self,
        file: &str,
    ) -> Result<Option<bardo_domain::FrameRefusal>, JobFailure> {
        let (assets, rights, candidates) = self.frame_rights()?;
        Ok(bardo_domain::FrameRights {
            assets: &assets,
            rights: &rights,
            candidates: &candidates,
        }
        .refusal(file))
    }

    fn frame_rights(
        &self,
    ) -> Result<
        (
            Vec<bardo_domain::MediaAsset>,
            bardo_domain::MediaRights,
            Vec<bardo_domain::MediaCandidate>,
        ),
        JobFailure,
    > {
        let handler = self.handler;
        Ok((
            handler
                .media_assets
                .media_assets(self.project)
                .map_err(unexpected)?,
            handler
                .media_rights
                .media_rights(self.project)
                .map_err(unexpected)?,
            handler
                .media_pool
                .candidates(self.project)
                .map_err(unexpected)?,
        ))
    }

    /// Reads the frame `source` shows into a new JPEG of the project
    /// folder (at `size` when given) and returns its name and bytes.
    fn read_frame(
        &self,
        source: &FrameSource,
        size: Option<(u32, u32)>,
    ) -> Result<(String, Vec<u8>), JobFailure> {
        let files = &self.handler.files;
        let folder = tempfile::Builder::new()
            .prefix("bardo-follow-on-")
            .tempdir()
            .map_err(|e| JobFailure::new(JobFailureKind::Files, e.to_string()))?;
        let destination = folder.path().join("frame.jpg");
        let at = match source {
            FrameSource::Video { at, .. } => Some(*at),
            FrameSource::Still { .. } => None,
        };
        self.handler
            .media
            .bridge_frame(
                &files.path(self.project, source.file()),
                at,
                size,
                &destination,
                crate::bridges::MAX_FRAME_BYTES,
            )
            .map_err(|e| JobFailure::new(JobFailureKind::Media, e.to_string()))?;
        let bytes = std::fs::read(&destination)
            .map_err(|e| JobFailure::new(JobFailureKind::Files, e.to_string()))?;
        let name = format!("follow-on-{}.jpg", uuid::Uuid::new_v4());
        files
            .write(self.project, &name, &bytes)
            .map_err(unexpected)?;
        Ok((name, bytes))
    }

    /// Removes a follow-on's frame from the project folder.
    fn remove_frame(&self, name: &str) {
        let files = &self.handler.files;
        if files.exists(self.project, name) {
            let _ = files.remove(self.project, name);
        }
    }
}

/// The frame rate the end of a clip is handed over at to be extended
/// (#494): what the video models make.
const EXTEND_FPS: u32 = 24;

/// A video's frame rate in whole frames a second.
fn whole_fps((num, den): (u32, u32)) -> u32 {
    match den {
        0 => 24,
        den => u32::try_from((u64::from(num) + u64::from(den) / 2) / u64::from(den))
            .unwrap_or(24)
            .clamp(1, 120),
    }
}

/// The lengths a clip of `model` comes in: those it extends a clip by when
/// it does that (#494).
fn lengths_of<'a>(
    model: &'a ClipModel,
    extending: Option<&'a ClipExtending>,
) -> &'a bardo_domain::ClipDurations {
    extending.map_or(&model.durations, |extending| &extending.durations)
}

/// Whether `run` went on from the very stretch `tail` of the clip before,
/// or from none when there is none.
fn same_extension(run: &ClipRun, tail: Option<&bardo_domain::ClipTail>) -> bool {
    match (&run.extended, tail) {
        (Some(extended), Some(tail)) => extended.is_of(tail),
        (None, None) => true,
        _ => false,
    }
}

/// Whether the clip `run` handed over is one its provider may no longer
/// keep.
fn upload_expired(run: &ClipRun) -> bool {
    run.staged_at
        .is_none_or(|at| now_secs().saturating_sub(at) > STAGED_VIDEO_SECS)
}

/// The references of `scene` that go with a clip of `model`, before any is
/// read or handed over: what `ClipJob::stage_references` sends, and what a
/// request already sent is compared with (#297). Beside them, the portrait
/// each three-view sheet stands for, by the sheet's file.
fn choose_references(
    plan: &ScenePlan,
    scene: &Scene,
    model: &ClipModel,
    exact_frames: bool,
    end_frame: bool,
) -> (
    bardo_domain::ReferenceChoice<DrawnReference>,
    std::collections::HashMap<String, String>,
) {
    let mut candidates: Vec<DrawnReference> = scene.image_references().to_vec();
    if candidates.is_empty() {
        candidates = scene
            .image_portraits()
            .into_iter()
            .flatten()
            .filter_map(|(member, portrait)| {
                let cast = plan.cast_member(*member).ok()?;
                let now = cast.portrait()?;
                (Some(now.generation.id) == *portrait).then(|| DrawnReference {
                    job: crate::scenes::cast_reference_job(cast),
                    name: cast.name.clone(),
                    file: now.file.clone(),
                })
            })
            .collect();
    }
    // A person whose portrait has a three-view sheet goes as the sheet
    // (#680): the picture the scene was drawn with stays the
    // portrait, and the sheet stands for it only here, towards a
    // model that documents reference pictures. The portrait is kept
    // beside it, for a sheet that will not read.
    let mut portraits: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for reference in &mut candidates {
        if reference.job != ClipReferenceJob::Person {
            continue;
        }
        let Some(cast) = plan.cast().iter().find(|cast| {
            cast.portrait()
                .is_some_and(|portrait| portrait.file == reference.file)
        }) else {
            continue;
        };
        // A scene drawn while every member of the cast was noted as a
        // person: a recurring object is sent as what it is.
        reference.job = crate::scenes::cast_reference_job(cast);
        if let Some(sheet) = cast.sheet() {
            let portrait = std::mem::replace(&mut reference.file, sheet.file.clone());
            portraits.insert(sheet.file.clone(), portrait);
            reference.job = ClipReferenceJob::PersonSheet;
        }
    }
    let choice = bardo_domain::choose_clip_references(
        model.references,
        candidates
            .into_iter()
            .map(|reference| (reference.job, reference))
            .collect(),
        exact_frames,
        end_frame,
    );
    (choice, portraits)
}

/// The motion guide of `scene` that goes with its clip (#625), or why it
/// stays home; `None` for a scene without one. `limits` is how the model
/// takes reference videos. A shot fix (#645) sends its shot only.
fn guide_to_send<'a>(
    scene: &'a Scene,
    model: &ClipModel,
    limits: Option<bardo_domain::VideoReferenceLimits>,
    exact_frames: bool,
    shot: Option<&ShotOrder>,
) -> Option<Result<&'a bardo_domain::SceneGuide, bardo_domain::GuideLeftOut>> {
    use bardo_domain::GuideLeftOut;
    let guide = scene.motion_guide()?;
    if !guide.approved {
        return Some(Err(GuideLeftOut::NotApproved));
    }
    let Some(limits) = limits else {
        return Some(Err(GuideLeftOut::NotTaken));
    };
    if exact_frames && model.references.is_some_and(|limits| !limits.with_frames) {
        return Some(Err(GuideLeftOut::ExactFrames));
    }
    let length_ms = shot.map_or(guide.length_ms, |shot| shot.to_ms - shot.from_ms);
    if !limits.takes(length_ms) {
        return Some(Err(GuideLeftOut::Length));
    }
    Some(Ok(guide))
}

/// A clip job's project and scenes, to find a project's clip jobs.
fn clip_payload(job: &Job) -> Option<ClipsPayload> {
    (job.kind() == JobKind::SceneClips)
        .then(|| serde_json::from_str(job.payload()).ok())
        .flatten()
}

/// Whether a clip job makes the finals of drafts (#604) rather than clips.
pub(crate) fn finishes_drafts(job: &Job) -> bool {
    clip_payload(job)
        .is_some_and(|payload| payload.scenes.iter().any(|order| order.finish.is_some()))
}

impl Bardo {
    /// Every model the video providers offer, each provider's default
    /// first, and the providers with a key saved before the others: the
    /// first model is the default of channels that keep it, so it is one
    /// that can run (#251).
    pub fn clip_models(&self) -> Vec<ClipModel> {
        let (keyed, rest): (Vec<_>, Vec<_>) = self.clips.iter().partition(|generator| {
            // A BytePlus key is saved for performed takes as much as
            // for clips: it never puts its models first, so it never
            // becomes the default of a channel without a model (#679).
            generator.provider() != Provider::BytePlus
                && self.work_key_state(generator.provider()) != KeyState::NotSet
        });
        keyed
            .into_iter()
            .chain(rest)
            .flat_map(|generator| generator.models())
            .collect()
    }

    /// Whether `model` is offered.
    pub(crate) fn offers_clip_model(&self, model: &ClipModelRef) -> bool {
        self.clip_models()
            .iter()
            .any(|offered| offered.id == *model)
    }

    /// The models the video providers no longer serve, each with the
    /// offered model that takes its place.
    pub(crate) fn retired_clip_models(&self) -> Vec<bardo_domain::RetiredClipModel> {
        self.clips
            .iter()
            .flat_map(|generator| generator.retired())
            .collect()
    }

    /// The model a saved choice names today: the model that took its place
    /// when its provider retired it, else itself. A form shows it, and
    /// saving a channel saves it.
    pub fn clip_model_now(&self, saved: &ClipModelRef) -> ClipModelRef {
        let (models, retired) = (self.clip_models(), self.retired_clip_models());
        bardo_domain::current_clip_model(&models, &retired, saved)
            .map_or_else(|| saved.clone(), |current| current.model.id.clone())
    }

    /// The model of a channel's scenes without their own: the channel's
    /// when still offered, else the first provider's default.
    pub(crate) fn channel_clip_model(
        &self,
        models: &[ClipModel],
        video: &VideoProject,
    ) -> Result<Option<ClipModel>, RepositoryError> {
        Ok(self
            .channel_clip_choice(models, video)?
            .map(|(model, _)| model))
    }

    /// `channel_clip_model`, with the name of the model the channel was
    /// saved with when its provider retired it and the model returned is
    /// the one that took its place.
    fn channel_clip_choice(
        &self,
        models: &[ClipModel],
        video: &VideoProject,
    ) -> Result<Option<(ClipModel, Option<String>)>, RepositoryError> {
        let chosen = self
            .video_details(video)?
            .and_then(|details| details.clip_model().cloned());
        let retired = self.retired_clip_models();
        Ok(chosen
            .and_then(|chosen| saved_clip_model(models, &retired, &chosen))
            .or_else(|| models.first().cloned().map(|model| (model, None))))
    }

    /// How far `channel`'s clips stretch over a scene a little longer
    /// than a length their model makes; `None` when they cover every
    /// scene (the default limit when the channel is gone).
    pub(crate) fn channel_clip_stretch(
        &self,
        video: &VideoProject,
    ) -> Result<Option<StretchLimit>, RepositoryError> {
        Ok(self
            .video_details(video)?
            .map_or(Some(StretchLimit::DEFAULT), |details| {
                details.clip_stretch()
            }))
    }

    /// Whether `video`'s scene clips start as drafts (#604): its channel's
    /// choice, off when the channel is gone.
    pub(crate) fn channel_clip_drafts(
        &self,
        video: &VideoProject,
    ) -> Result<bool, RepositoryError> {
        Ok(self
            .video_details(video)?
            .is_some_and(|details| details.clip_drafts()))
    }

    /// The model a scene's next clip uses, and the name of the retired
    /// model it takes the place of.
    fn scene_clip_model(
        models: &[ClipModel],
        retired: &[bardo_domain::RetiredClipModel],
        default_model: Option<&ClipModel>,
        scene: &Scene,
    ) -> (Option<ClipModel>, Option<String>) {
        match scene.clip_model() {
            Some(own) => match saved_clip_model(models, retired, own) {
                Some((model, replaces)) => (Some(model), replaces),
                None => (None, None),
            },
            None => (default_model.cloned(), None),
        }
    }

    /// How `model` extends clips (#494), when it does.
    pub(crate) fn extending(&self, model: &ClipModelRef) -> Option<ClipExtending> {
        self.clips
            .iter()
            .find(|generator| generator.provider() == model.provider())?
            .clip_extending()
            .filter(|extending| extending.extends(model))
    }

    /// The project's clip jobs, oldest first.
    fn clip_jobs(&self, project: VideoProjectId) -> Vec<(Job, ClipsPayload)> {
        let project = project.to_string();
        self.jobs()
            .into_iter()
            .filter_map(|job| clip_payload(&job).map(|payload| (job, payload)))
            .filter(|(_, payload)| payload.project == project)
            .collect()
    }

    /// What the clip (or bridge) job `id` has at the providers, to say
    /// before it is cancelled (#291): the clips already sent, which are made
    /// and billed unless their provider cancels them. `None` when nothing
    /// was sent, or the job is not one that can be cancelled.
    pub fn clips_sent(&self, id: JobId) -> Option<ClipsSent> {
        let job = self.jobs().into_iter().find(|job| job.id() == id)?;
        if !job.can_cancel() {
            return None;
        }
        // The provider of each request, by its place in the job.
        let provider_of: Box<dyn Fn(usize) -> Option<String>> = match job.kind() {
            JobKind::SceneClips => {
                let orders = clip_payload(&job)?.scenes;
                Box::new(move |scene| {
                    orders
                        .iter()
                        .find(|order| order.scene == scene)
                        .map(|order| order.provider.clone())
                })
            }
            JobKind::BridgeClip => {
                let provider = crate::bridges::bridge_provider(&job)?;
                Box::new(move |_| Some(provider.clone()))
            }
            _ => return None,
        };
        let state: ClipsState = serde_json::from_str(job.external_handle()?).ok()?;
        let cancels = |code: &str| {
            self.clips.iter().any(|generator| {
                generator.provider().code() == code && generator.cancels_requests()
            })
        };
        let sent = state.out().count();
        let cancellable = state
            .out()
            .filter(|run| run.request.is_some())
            .filter(|run| provider_of(run.scene).is_some_and(|code| cancels(&code)))
            .count();
        (sent > 0).then_some(ClipsSent { sent, cancellable })
    }

    /// The question before a clip job with clips out is cancelled: how many
    /// were sent, and what of them is still made and billed (#291).
    pub fn clips_sent_text(&self, sent: ClipsSent) -> String {
        let text = match sent.cancellable {
            0 => Text::JobCancelSentKept,
            n if n == sent.sent => Text::JobCancelSentQueued,
            _ => Text::JobCancelSentMixed,
        };
        self.text_with(
            text,
            &[
                ("sent", &sent.sent.to_string()),
                ("kept", &(sent.sent - sent.cancellable).to_string()),
            ],
        )
    }

    /// Whether `job` is a clip job with a scene that another clip job,
    /// running or waiting, animates now. Run again meanwhile, it would not
    /// yet see that job's clip and would pay for the scene a second time.
    pub(crate) fn clips_taken(&self, job: JobId) -> bool {
        let jobs = self.jobs();
        let Some(payload) = jobs
            .iter()
            .find(|candidate| candidate.id() == job)
            .and_then(clip_payload)
        else {
            return false;
        };
        jobs.iter()
            .filter(|other| other.id() != job && other.state().is_active())
            .filter_map(clip_payload)
            .filter(|other| other.plan == payload.plan)
            .any(|other| {
                other
                    .scenes
                    .iter()
                    .any(|theirs| payload.scenes.iter().any(|ours| ours.scene == theirs.scene))
            })
    }

    /// The paid calls a retry of the clip job `job` would still make: one
    /// for each scene it would send, at the order's model and the length
    /// the scene takes now. A scene with a request out, or one that may be
    /// out, is asked about and not paid for again; nor is one whose clip
    /// another stopped job holds paid for, which the retry fetches (#751).
    /// `None` when it is no clip job or nothing of it is left to pay for.
    pub(crate) fn clips_left(
        &self,
        job: &Job,
    ) -> Option<(VideoProjectId, Vec<PlannedCall>, StepMakes)> {
        let left = self.retry_left(job)?;
        let paid = self.paid_for_retry(&left);
        let RetryLeft {
            payload,
            plan,
            orders,
            ..
        } = &left;
        let models = self.clip_models();
        let mut makes = StepMakes::default();
        let calls: Vec<PlannedCall> = orders
            .iter()
            .filter(|order| paid.iter().all(|held| held.scene() != order.scene))
            .filter_map(|order| {
                let scene = plan.scene(order.scene).ok()?;
                let provider: Provider = order.provider.parse().ok()?;
                // An edit of the clip it was applied to, as long as that
                // clip; nothing once the scene has another.
                if let Some(edit) = &order.edit {
                    if scene.shows_product_in_use() {
                        return None;
                    }
                    let clip = scene
                        .clip()
                        .filter(|clip| clip.generation.id.to_string() == edit.clip)?;
                    return Some(
                        PlannedCall::new(provider, CostPurpose::ClipEdit, 1)
                            .with_model(&order.model)
                            .with_video_seconds(clip.seconds),
                    );
                }
                // The final of the draft it was asked for, as long as that
                // draft is still the scene's clip (#604).
                if let Some(draft) = &order.finish {
                    let clip = scene.clip().filter(|clip| {
                        clip.generation.id.to_string() == *draft && clip.is_draft()
                    })?;
                    makes.clips.push((order.scene, None));
                    return Some(
                        PlannedCall::new(provider, CostPurpose::ClipFinal, 1)
                            .with_model(order.priced_as())
                            .with_video_seconds(clip.seconds),
                    );
                }
                let model = models.iter().find(|model| {
                    model.id.provider() == provider && model.id.model() == order.model
                })?;
                // An extension at the most it may bill (#494).
                let seconds = match self
                    .extending(&model.id)
                    .filter(|_| order.follows && order.extends)
                {
                    Some(extending) => extending.most_seconds(
                        &model.durations,
                        scene.duration(),
                        plan.length_before(order.scene),
                        payload.stretch(),
                    ),
                    None => {
                        model
                            .durations
                            .fit(scene.duration(), payload.stretch())
                            .seconds
                    }
                };
                let purpose = if order.draft {
                    CostPurpose::ClipDraft
                } else {
                    CostPurpose::SceneClip
                };
                let owed = (model.draft.as_ref().filter(|_| order.draft))
                    .map(|tier| draft_final_call(model, tier, seconds));
                makes.clips.push((order.scene, owed));
                Some(
                    PlannedCall::new(provider, purpose, 1)
                        .with_model(order.priced_as())
                        .with_video_seconds(seconds),
                )
            })
            .collect();
        if calls.is_empty() {
            return None;
        }
        // The review that follows it by itself (#792).
        let review = self.clip_review_after_retry(plan.project, job.id(), orders.len())?;
        let calls = calls.into_iter().chain(review).collect();
        Some((plan.project, calls, makes))
    }

    /// Whether a clip job of the project is running or waiting.
    /// Whether a clip job of `project` is running or queued, or was
    /// cancelled while its handler still collects what it paid for.
    pub(crate) fn clips_running(&self, project: VideoProjectId) -> bool {
        self.clip_jobs(project)
            .iter()
            .any(|(job, _)| job.state().is_active() || self.jobs.runs_here(job.id()))
    }

    pub(crate) fn clips_busy(&self, project: VideoProjectId) -> bool {
        self.clip_jobs(project)
            .iter()
            .any(|(job, _)| job.state().is_active())
    }

    /// The clips part of the scenes panel for `plan`.
    pub(crate) fn clips_view(
        &self,
        project: &VideoProject,
        plan: Option<&ScenePlan>,
    ) -> Result<ClipsView, SceneError> {
        let models = self.clip_models();
        let retired = self.retired_clip_models();
        let (channel_model, channel_replaces) = self.channel_clip_choice(&models, project)?.unzip();
        let mode = self.production_mode(project)?;
        let (default_model, default_replaces) = match self.own_clip(&models, project.id)? {
            OwnClip::Is(model, replaces) => (Some(*model), replaces),
            OwnClip::Gone => (None, None),
            OwnClip::Follows => (
                Self::mode_clip_model(mode, project.hook_model, &models, channel_model.as_ref())
                    .cloned(),
                // Only said when the channel's model is the one in use:
                // the other modes bring their own.
                channel_replaces
                    .flatten()
                    .filter(|_| mode.clip_model(project.hook_model).is_none()),
            ),
        };
        let Some(plan) = plan else {
            return Ok(ClipsView {
                models,
                default_model,
                default_replaces,
                mode,
                ..ClipsView::default()
            });
        };
        let rates = self.cost_book.rates()?;
        let stretch = self.channel_clip_stretch(project)?;
        let drafts = self.channel_clip_drafts(project)?;
        let now = bardo_domain::now();
        let jobs = self.clip_jobs(plan.project);
        let (assets, rights, candidates) = self.frame_rights(plan.project)?;
        let frames = bardo_domain::FrameRights {
            assets: &assets,
            rights: &rights,
            candidates: &candidates,
        };
        let follow_ons = plan.follow_ons();
        let mut scenes: Vec<SceneClipView> = plan
            .scenes()
            .iter()
            .enumerate()
            .map(|(index, scene)| {
                let (model, replaces) =
                    Self::scene_clip_model(&models, &retired, default_model.as_ref(), scene);
                let extends_offered = model.as_ref().and_then(|model| self.extending(&model.id));
                // Its next clip extends the clip before (#494).
                let extending = extends_offered
                    .as_ref()
                    .filter(|_| asks_to_extend(scene, index));
                let length = model
                    .as_ref()
                    .map(|model| lengths_of(model, extending).fit(scene.duration(), stretch));
                // What it is priced for: an extension at the most it may
                // bill, since what its provider bills is not documented.
                let billed = model.as_ref().zip(length).map(|(model, length)| {
                    extending.map_or(length.seconds, |extending| {
                        extending.most_seconds(
                            &model.durations,
                            scene.duration(),
                            plan.length_before(index),
                            stretch,
                        )
                    })
                });
                let step = model
                    .as_ref()
                    .filter(|_| extending.is_none())
                    .map_or(ClipStep::Full, |model| model.step_for(drafts));
                let priced = |model: &ClipModelRef, seconds: u32| {
                    rates.price(
                        model.provider(),
                        model.model(),
                        &Metered::video_seconds(u64::from(seconds)),
                    )
                };
                let full_price = model
                    .as_ref()
                    .zip(billed)
                    .and_then(|(model, billed)| priced(&model.id, billed));
                let price = match step {
                    ClipStep::Draft => model.as_ref().zip(length).and_then(|(model, length)| {
                        priced(&model.draft.as_ref()?.model, length.seconds)
                    }),
                    _ => full_price,
                };
                let full_price = full_price.filter(|_| step == ClipStep::Draft);
                let draft_final_price = match step {
                    ClipStep::Draft => model.as_ref().zip(length).and_then(|(model, length)| {
                        priced(&model.draft.as_ref()?.final_model, length.seconds)
                    }),
                    _ => None,
                };
                // The final the scene's draft can have (#604), from the
                // model it is a draft of, as offered now.
                let final_offer = scene.clip().and_then(|clip| {
                    let of = clip.draft.as_ref()?;
                    let tier = models
                        .iter()
                        .find(|model| model.id == of.model)
                        .and_then(|model| model.draft.as_ref());
                    Some(FinalOffer {
                        way: of.final_way,
                        price: tier.and_then(|tier| priced(&tier.final_model, clip.seconds)),
                        expired: tier.is_some_and(|tier| {
                            !tier.can_finish(clip.generation.generated_at, now)
                        }),
                        unavailable: tier.is_none_or(|tier| tier.final_way != of.final_way),
                    })
                });
                // The job at work on the scene, else the latest: an older
                // job the user retried counts while it runs.
                let covering = |index: usize| {
                    jobs.iter().rev().filter(move |(_, payload)| {
                        payload.plan == plan.id.to_string()
                            && payload.scenes.iter().any(|order| order.scene == index)
                    })
                };
                let animating =
                    |index: usize| covering(index).any(|(job, _)| job.state().is_active());
                let job = covering(index)
                    .find(|(job, _)| job.state().is_active())
                    .or_else(|| covering(index).next())
                    .map(|(job, _)| job.clone());
                // A follow-on (#446): offered on a drawn scene after one
                // with a picture whose frame may go to a video model.
                let (start, stale) = follow_ons[index].clone();
                let start = start.filter(|_| index > 0 && !scene.is_undrawn());
                let refused = start
                    .as_ref()
                    .and_then(|start| frames.refusal(start.file()));
                let ends_offered = model.as_ref().is_some_and(|model| model.ends_on_frame);
                let follow_on = FollowOnView {
                    offered: start.is_some() && refused.is_none(),
                    on: scene.follows_on(),
                    ends_offered,
                    ends_on_image: scene.ends_on_image(),
                    extends_offered: extends_offered.is_some(),
                    extends_before: scene.extends_before(),
                    extends_nothing: extending.is_some()
                        && matches!(start, Some(FrameSource::Still { .. }))
                        && !animating(index - 1),
                    suggested: plan.suggests_follow_on(index) && refused.is_none(),
                    stale,
                    // Stale only because the scene before's new clip, which
                    // it started from, is not in use yet.
                    before_pending: stale
                        && scene
                            .clip()
                            .and_then(|clip| clip.follows.as_ref())
                            .is_some_and(|follows| start.as_ref() == Some(follows)),
                    refused,
                };
                SceneClipView {
                    model,
                    replaces,
                    seconds: length.map(|length| length.seconds),
                    billed_seconds: billed,
                    price_up_to: extending.is_some(),
                    stretched: length.is_some_and(|length| length.stretch.is_some()),
                    price,
                    paid: false,
                    job,
                    follow_on,
                    step,
                    full_price,
                    draft_final_price,
                    final_offer,
                }
            })
            .collect();
        let missing: Vec<usize> = plan
            .missing_clips()
            .into_iter()
            .filter(|&index| {
                mode.animates(plan.scenes()[index].start)
                    && !scenes[index].is_busy()
                    && scenes[index].model.is_some()
            })
            .collect();
        // The clips a stopped job holds paid for (#297): what animating a
        // scene would fetch, on its own and with the others missing.
        let held = held_requests(&jobs, plan);
        let mut to_pay = missing.clone();
        if !held.is_empty() {
            let busy = self.being_animated(plan, |_| true);
            for index in 0..scenes.len() {
                if scenes[index].model.is_none() || scenes[index].is_busy() {
                    continue;
                }
                let orders = Self::clip_orders(plan, &scenes, &[index], None, false)?;
                scenes[index].paid = !self
                    .paid_for(held.clone(), &orders, plan, &models, stretch, &busy)
                    .is_empty();
            }
            let orders = Self::clip_orders(plan, &scenes, &missing, None, false)?;
            let paid = self.paid_for(held, &orders, plan, &models, stretch, &busy);
            to_pay.retain(|index| paid.iter().all(|held| held.scene() != *index));
        }
        let missing_paid = missing.len() - to_pay.len();
        let missing_estimate = match to_pay.is_empty() {
            true => None,
            false => {
                let mut calls = clip_calls(&scenes, &to_pay, false);
                calls.extend(self.clip_review_ahead(project, missing.len())?);
                Some(self.estimate(&calls)?)
            }
        };
        let check = match self.clip_review_ahead(project, 1)? {
            calls if calls.is_empty() => None,
            calls => Some(self.estimate(&calls)?),
        };
        let finals = final_calls(&scenes, &missing);
        let missing_finals = match finals.is_empty() {
            true => None,
            false => Some(self.estimate(&finals)?),
        };
        Ok(ClipsView {
            models,
            default_model,
            default_replaces,
            mode,
            stretch,
            scenes,
            missing,
            missing_paid,
            missing_estimate,
            missing_finals,
            check,
        })
    }

    /// The scenes of `plan` whose clip a provider is making now: accepted,
    /// in a job still under way. Their cost is in Costs already, so what
    /// is left to pay for the video does not count them again.
    pub(crate) fn clips_being_made(&self, plan: &ScenePlan) -> HashSet<usize> {
        let plan = plan.id.to_string();
        self.jobs()
            .iter()
            .filter(|job| job.kind() == JobKind::SceneClips && job.state().is_active())
            .filter(|job| clip_payload(job).is_some_and(|payload| payload.plan == plan))
            .filter_map(|job| serde_json::from_str::<ClipsState>(job.external_handle()?).ok())
            .flat_map(|state| {
                // A clip the job delivered is no longer being made, though
                // its request is kept.
                let delivered = state.delivered;
                state
                    .scenes
                    .into_iter()
                    .filter(move |run| run.request.is_some() && !delivered.contains(&run.scene))
            })
            .map(|run| run.scene)
            .collect()
    }

    /// The finals owed by the drafts a provider is making now for `plan`
    /// (#617), by scene: what each will cost once approved, from the
    /// order's model and the length it asked for.
    pub(crate) fn finals_of_drafts_being_made(
        &self,
        plan: &ScenePlan,
        models: &[ClipModel],
    ) -> std::collections::HashMap<usize, PlannedCall> {
        let being_made = self.clips_being_made(plan);
        let id = plan.id.to_string();
        self.jobs()
            .iter()
            .filter(|job| job.state().is_active())
            .filter_map(clip_payload)
            .filter(|payload| payload.plan == id)
            .flat_map(|payload| {
                let stretch = payload.stretch();
                payload
                    .scenes
                    .into_iter()
                    .map(move |order| (order, stretch))
            })
            .filter(|(order, _)| order.draft && being_made.contains(&order.scene))
            .filter_map(|(order, stretch)| {
                let scene = plan.scene(order.scene).ok()?;
                let provider: Provider = order.provider.parse().ok()?;
                let model = models.iter().find(|model| {
                    model.id.provider() == provider && model.id.model() == order.model
                })?;
                let tier = model.draft.as_ref()?;
                let seconds = model.durations.fit(scene.duration(), stretch).seconds;
                Some((order.scene, draft_final_call(model, tier, seconds)))
            })
            .collect()
    }

    /// The final `clip` still owes when it is a draft its model can finish
    /// or upscale now (#617), as its offer would price it.
    pub(crate) fn final_owed(
        models: &[ClipModel],
        clip: &bardo_domain::SceneClip,
        now: SystemTime,
    ) -> Option<PlannedCall> {
        let of = clip.draft.as_ref()?;
        let model = models.iter().find(|model| model.id == of.model)?;
        let tier = model.draft.as_ref()?;
        (tier.final_way == of.final_way && tier.can_finish(clip.generation.generated_at, now))
            .then(|| draft_final_call(model, tier, clip.seconds))
    }

    /// Starts a job that animates scene `index`'s image into a clip with
    /// the scene's model. Its current clip stays until the user accepts the
    /// new one. A clip a stopped job holds paid for, asked for with what
    /// the scene has now, is fetched instead of paid for again (#297). Past
    /// the provider's budget it needs `consent`.
    pub fn generate_scene_clip(
        &self,
        project: VideoProjectId,
        index: usize,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneError> {
        self.animate_asked(project, ClipsAsked::Scene(index), Paid::Fetched, consent)
    }

    /// Starts a job that animates scene `index`'s image into a clip at its
    /// model's own resolution even where the channel makes drafts first
    /// (#604): the user's explicit *Generate at full resolution*, a new
    /// clip and a new performance. Past the provider's budget it needs
    /// `consent`.
    pub fn generate_scene_clip_full(
        &self,
        project: VideoProjectId,
        index: usize,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneError> {
        self.animate_asked(
            project,
            ClipsAsked::SceneFull(index),
            Paid::Fetched,
            consent,
        )
    }

    /// Starts a job that makes new clips of what is `asked` for, also where
    /// a stopped job holds one paid for (#297): the user's explicit choice.
    /// What that job holds stays there. Past the provider's budget it needs
    /// `consent`.
    pub fn animate_anew(
        &self,
        project: VideoProjectId,
        asked: ClipsAsked,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneError> {
        self.animate_asked(project, asked, Paid::Anew, consent)
    }

    /// Animates what is `asked` for once the user agreed that `paid` of
    /// the clips are fetched at no new cost (#297). `Busy`, with nothing
    /// sent, when that is no longer so.
    pub fn animate_with_paid(
        &self,
        project: VideoProjectId,
        asked: ClipsAsked,
        paid: usize,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneError> {
        self.animate_asked(project, asked, Paid::Agreed(paid), consent)
    }

    fn animate_asked(
        &self,
        project: VideoProjectId,
        asked: ClipsAsked,
        paid: Paid,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneError> {
        let (plan, view) = self.clips_of(project)?;
        let (scenes, full) = Self::scenes_asked(&plan, &view, asked)?;
        self.animate(&plan, &view, scenes, None, (full, paid), consent)
    }

    /// The paid call of the final of scene `index`'s draft (#604); `None`
    /// when it has none to make.
    fn final_call_in(
        view: &ClipsView,
        plan: &ScenePlan,
        index: usize,
    ) -> Result<Option<PlannedCall>, SceneError> {
        let scene = plan.scene(index)?;
        let Some((clip, of)) = scene
            .clip()
            .and_then(|clip| Some((clip, clip.draft.as_ref()?)))
        else {
            return Ok(None);
        };
        let offer = view.scenes[index].final_offer.as_ref();
        if offer.is_none_or(|offer| offer.expired || offer.unavailable) {
            return Ok(None);
        }
        let Some(tier) = view
            .models
            .iter()
            .find(|model| model.id == of.model)
            .and_then(|model| model.draft.as_ref())
        else {
            return Ok(None);
        };
        Ok(Some(
            PlannedCall::new(of.model.provider(), CostPurpose::ClipFinal, 1)
                .with_model(tier.final_model.model())
                .with_video_seconds(clip.seconds),
        ))
    }

    /// Starts a job that makes the final of scene `index`'s approved draft
    /// (#604): the draft finished by its model or upscaled, never a new
    /// generation. The final waits for review beside the draft. Past the
    /// provider's budget it needs `consent`.
    pub fn finish_scene_draft(
        &self,
        project: VideoProjectId,
        index: usize,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneError> {
        self.finish_drafts(project, &[index], consent)
    }

    /// The same for several scenes in one job, held against the budget
    /// together: what a run ahead that carries on to finals asks (#507).
    pub(crate) fn finish_drafts(
        &self,
        project: VideoProjectId,
        scenes: &[usize],
        consent: BudgetConsent,
    ) -> Result<JobId, SceneError> {
        let (plan, view) = self.clips_of(project)?;
        let mut calls = Vec::with_capacity(scenes.len());
        let mut orders = Vec::with_capacity(scenes.len());
        for &index in scenes {
            let scene = plan.scene(index)?;
            // One final at a time: a new clip waiting for review is the
            // final already made, or another clip to decide on first.
            if view.scenes[index].is_busy() || scene.pending_clip().is_some() {
                return Err(SceneError::Busy);
            }
            let call = Self::final_call_in(&view, &plan, index)?.ok_or(SceneError::NoDraftFinal)?;
            let (clip, of) = scene
                .clip()
                .and_then(|clip| Some((clip, clip.draft.as_ref()?)))
                .ok_or(SceneError::NoDraftFinal)?;
            self.require_key(call.provider)?;
            orders.push(ClipOrder {
                scene: index,
                provider: of.model.provider().code().to_owned(),
                model: of.model.model().to_owned(),
                had: Some(vec![clip.generation.id.to_string()]),
                motion: None,
                edit: None,
                follows: false,
                ends_on_image: false,
                extends: false,
                draft: false,
                finish: Some(clip.generation.id.to_string()),
                priced_as: Some(call.model.to_string()),
                shot: None,
            });
            calls.push(call);
        }
        if orders.is_empty() {
            return Err(SceneError::NoDraftFinal);
        }
        let makes = StepMakes {
            clips: orders.iter().map(|order| (order.scene, None)).collect(),
            ..StepMakes::default()
        };
        self.check_step_budget(project, &calls, &makes, consent)?
            .map_err(SceneError::OverBudget)?;
        let payload = ClipsPayload {
            project: plan.project.to_string(),
            plan: plan.id.to_string(),
            scenes: orders,
            stretch_percent: view.stretch.map_or(0, StretchLimit::percent),
            anew: false,
        };
        let job = Job::new(self.profile.id, JobKind::SceneClips, to_json(&payload));
        Ok(self.jobs.enqueue(job)?)
    }

    /// Starts a job that animates scene `index`'s image into a clip moved
    /// by `motion` rather than the scene's motion prompt (a scene chat's
    /// new clip, #369), as *Animate again* does otherwise.
    pub(crate) fn animate_scene_with(
        &self,
        project: VideoProjectId,
        index: usize,
        motion: Option<&str>,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneError> {
        let (plan, view) = self.clips_of(project)?;
        let (scenes, full) = Self::scenes_asked(&plan, &view, ClipsAsked::Scene(index))?;
        self.animate(&plan, &view, scenes, motion, (full, Paid::Anew), consent)
    }

    /// The paid call of scene `index`'s next clip, at its model and the
    /// length it takes now; `None` when no model is offered for it.
    pub(crate) fn scene_clip_call(
        &self,
        project: &VideoProject,
        plan: &ScenePlan,
        index: usize,
    ) -> Result<Option<PlannedCall>, SceneError> {
        let view = self.clips_view(project, Some(plan))?;
        Ok(clip_calls(&view.scenes, &[index], false).pop())
    }

    /// What a step that pays for [`Self::scene_clip_call`] makes.
    pub(crate) fn scene_clip_made(
        &self,
        project: &VideoProject,
        plan: &ScenePlan,
        index: usize,
    ) -> Result<StepMakes, SceneError> {
        let view = self.clips_view(project, Some(plan))?;
        Ok(clips_made(&view.scenes, &[index], false))
    }

    /// How scene `index`'s clip would be edited (#370): by the first
    /// provider that edits clips and has a key saved, at the resolution of
    /// the scene's model when that provider edits at it, for a clip that
    /// provider takes (its length, its shape read from the file). `None`
    /// when it cannot be edited, a draft included.
    pub(crate) fn clip_edit_plan(
        &self,
        project: &VideoProject,
        plan: &ScenePlan,
        index: usize,
    ) -> Result<Option<ClipEditPlan>, SceneError> {
        let scene = plan.scene(index)?;
        // The product in use is never edited: its picture was checked. A
        // composed or found scene has no clip of its own to edit (#444).
        // A draft is not edited either (#617): the edit would be a
        // low-resolution clip with no final, so its final is made first.
        let Some(clip) = scene.clip().filter(|clip| {
            !scene.shows_product_in_use() && !scene.is_undrawn() && !clip.is_draft()
        }) else {
            return Ok(None);
        };
        let Some((generator, editing)) = self.clips.iter().find_map(|generator| {
            let editing = generator.clip_editing()?;
            (self.work_key_state(generator.provider()) != KeyState::NotSet)
                .then_some((generator, editing))
        }) else {
            return Ok(None);
        };
        let view = self.clips_view(project, Some(plan))?;
        let scene_model = view.scenes[index].model.as_ref().map(|model| &model.id);
        let Some(model) = editing.model_for(scene_model).cloned() else {
            return Ok(None);
        };
        // Priced and asked for as the clip's seconds: the provider makes
        // and bills at least `shortest`.
        let seconds = std::time::Duration::from_secs(u64::from(clip.seconds));
        if seconds < editing.shortest || seconds > editing.longest {
            return Ok(None);
        }
        let Some(aspect) = self.editable_shape(&editing, clip) else {
            return Ok(None);
        };
        let call = PlannedCall::new(generator.provider(), CostPurpose::ClipEdit, 1)
            .with_model(model.model())
            .with_video_seconds(clip.seconds);
        Ok(Some(ClipEditPlan {
            clip: clip.generation.id,
            model,
            aspect,
            call,
        }))
    }

    /// The shape of `clip` when `editing` takes it, read from its file:
    /// `None` when it is too long, of another shape, or cannot be read.
    fn editable_shape(
        &self,
        editing: &bardo_domain::ClipEditing,
        clip: &SceneClip,
    ) -> Option<AspectRatio> {
        let path = self.files.path(clip.generation.project, &clip.file);
        let info = self
            .media
            .probe(&path)
            .inspect_err(|error| tracing::debug!("the clip to edit will not read: {error}"))
            .ok()?;
        let video = info.video?;
        editing.takes(video.width, video.height, info.duration)
    }

    /// Starts a job that replaces shot `shot` of scene `index`'s motion
    /// guide in the scene's clip (#645): a clip of the shot's length, from
    /// the clip's frame where the shot starts, made by the scene's model
    /// with the shot cut out of the guide, spliced in place of the shot.
    /// The spliced clip waits for review beside the current one. Past the
    /// provider's budget it needs `consent`.
    pub fn fix_scene_shot(
        &self,
        project: VideoProjectId,
        index: usize,
        shot: usize,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneError> {
        let (plan, view) = self.clips_of(project)?;
        let scene = plan.scene(index)?;
        if !scene.product_checked() {
            return Err(SceneError::ProductUnchecked);
        }
        if view.scenes[index].is_busy() || scene.pending_clip().is_some() {
            return Err(SceneError::Busy);
        }
        let _writing = self.writing_for(project);
        let shots = self
            .shot_fix_views(&plan, &view, index)
            .map_err(|_| SceneError::ShotNotFixable)?;
        let fix = shots
            .into_iter()
            .find(|view| view.fix.span.index == shot)
            .filter(|view| view.fix.refused.is_none())
            .ok_or(SceneError::ShotNotFixable)?
            .fix;
        let (Some(model), Some(clip), Some(guide)) = (
            view.scenes[index].model.as_ref(),
            scene.clip(),
            scene.motion_guide(),
        ) else {
            return Err(SceneError::ShotNotFixable);
        };
        let call = shot_call(model, fix.span.length_ms());
        self.require_key(call.provider)?;
        let video = self.scenes_project(project)?;
        let mut calls = vec![call];
        calls.extend(self.clip_review_ahead(&video, 1)?);
        self.check_video_budget(project, &calls, consent)?
            .map_err(SceneError::OverBudget)?;
        let order = ClipOrder {
            scene: index,
            provider: model.id.provider().code().to_owned(),
            model: model.id.model().to_owned(),
            had: Some(
                scene
                    .clip()
                    .into_iter()
                    .chain(scene.pending_clip())
                    .map(|clip| clip.generation.id.to_string())
                    .collect(),
            ),
            motion: None,
            edit: None,
            follows: false,
            ends_on_image: false,
            extends: false,
            draft: false,
            finish: None,
            priced_as: None,
            shot: Some(ShotOrder {
                clip: clip.generation.id.to_string(),
                guide: guide.fingerprint(),
                index: fix.span.index,
                name: fix.span.name.clone(),
                from_ms: fix.span.from_ms,
                to_ms: fix.span.to_ms,
            }),
        };
        let payload = ClipsPayload {
            project: plan.project.to_string(),
            plan: plan.id.to_string(),
            scenes: vec![order],
            stretch_percent: 0,
            anew: false,
        };
        let job = Job::new(self.profile.id, JobKind::SceneClips, to_json(&payload));
        self.note_due_review(&video, ReviewKind::Clips, job.id(), consent)?;
        Ok(self.jobs.enqueue(job)?)
    }

    /// Starts a job that edits scene `index`'s clip as `instruction` says
    /// (#370), with the provider that edits clips. The edited clip waits
    /// for review beside the current one; the scene's image stays. Past
    /// the provider's budget it needs `consent`.
    pub(crate) fn edit_scene_clip(
        &self,
        project: VideoProjectId,
        index: usize,
        instruction: &str,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneError> {
        let (plan, view) = self.clips_of(project)?;
        let video = self.scenes_project(project)?;
        let scene = plan.scene(index)?;
        if !scene.product_checked() {
            return Err(SceneError::ProductUnchecked);
        }
        if view.scenes[index].is_busy() {
            return Err(SceneError::Busy);
        }
        let edit = self
            .clip_edit_plan(&video, &plan, index)?
            .ok_or(SceneError::ClipNotEditable)?;
        self.require_key(edit.call.provider)?;
        let mut calls = vec![edit.call.clone()];
        calls.extend(self.clip_review_ahead(&video, 1)?);
        self.check_video_budget(project, &calls, consent)?
            .map_err(SceneError::OverBudget)?;
        let order = ClipOrder {
            scene: index,
            provider: edit.call.provider.code().to_owned(),
            model: edit.model.model().to_owned(),
            had: Some(
                scene
                    .clip()
                    .into_iter()
                    .chain(scene.pending_clip())
                    .map(|clip| clip.generation.id.to_string())
                    .collect(),
            ),
            motion: None,
            edit: Some(EditOrder {
                clip: edit.clip.to_string(),
                instruction: instruction.trim().to_owned(),
                aspect: edit.aspect.code().to_owned(),
            }),
            follows: false,
            ends_on_image: false,
            extends: false,
            draft: false,
            finish: None,
            priced_as: None,
            shot: None,
        };
        let payload = ClipsPayload {
            project: plan.project.to_string(),
            plan: plan.id.to_string(),
            scenes: vec![order],
            stretch_percent: view.stretch.map_or(0, StretchLimit::percent),
            anew: false,
        };
        let job = Job::new(self.profile.id, JobKind::SceneClips, to_json(&payload));
        self.note_due_review(&video, ReviewKind::Clips, job.id(), consent)?;
        Ok(self.jobs.enqueue(job)?)
    }

    /// Starts a job that animates every scene with an image and no clip,
    /// fetching the clips a stopped job holds paid for (#297). Past the
    /// provider's budget it needs `consent`.
    pub fn generate_missing_clips(
        &self,
        project: VideoProjectId,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneError> {
        self.animate_asked(project, ClipsAsked::Missing, Paid::Fetched, consent)
    }

    /// The project's plan and its clips, to animate: the plan must be on
    /// the project's narration, with no other narration on its way.
    fn clips_of(&self, project: VideoProjectId) -> Result<(ScenePlan, ClipsView), SceneError> {
        let project = self.scenes_project(project)?;
        let plan = self
            .scene_plans
            .scene_plan(project.id)?
            .ok_or(SceneError::NoPlan)?;
        self.scenes_current(&plan)?;
        let view = self.clips_view(&project, Some(&plan))?;
        Ok((plan, view))
    }

    /// Animates `scenes`: at full resolution when `full`, and paying for
    /// every one of them when `anew`, whatever a stopped job holds.
    fn animate(
        &self,
        plan: &ScenePlan,
        view: &ClipsView,
        scenes: Vec<usize>,
        motion: Option<&str>,
        (full, paid): (bool, Paid),
        consent: BudgetConsent,
    ) -> Result<JobId, SceneError> {
        let views = &view.scenes;
        let stopping = self.clips_stopping(plan, None);
        if scenes.iter().any(|scene| stopping.contains(scene)) {
            return Err(SceneError::Busy);
        }
        for &index in &scenes {
            let model = views[index]
                .model
                .as_ref()
                .ok_or(SceneError::ClipModelNotOffered)?;
            self.require_key(model.id.provider())?;
            // A follow-on (#446) starts from the scene before: one with a
            // picture whose frame may go to a video model.
            if starts_from_before(plan.scene(index)?, index) {
                let start = plan
                    .follow_on_from(index)
                    .ok_or(SceneError::NoFollowOnStart)?;
                if let Some(why) = self.found_frame_refusal(plan.project, &[start.file()])? {
                    return Err(SceneError::FoundFrame(why));
                }
            }
        }
        let orders = Self::clip_orders(plan, views, &scenes, motion, full)?;
        let expected = paid;
        let paid = match expected {
            Paid::Anew => Vec::new(),
            Paid::Fetched | Paid::Agreed(_) => {
                let held = held_requests(&self.clip_jobs(plan.project), plan);
                self.paid_for(
                    held,
                    &orders,
                    plan,
                    &view.models,
                    view.stretch,
                    &self.being_animated(plan, |_| true),
                )
            }
        };
        if matches!(expected, Paid::Agreed(count) if count != paid.len()) {
            return Err(SceneError::Busy);
        }
        let video = self.scenes_project(plan.project)?;
        let asked = scenes.len();
        let to_pay: Vec<usize> = scenes
            .into_iter()
            .filter(|index| paid.iter().all(|held| held.scene() != *index))
            .collect();
        if !to_pay.is_empty() {
            let mut calls = clip_calls(views, &to_pay, full);
            calls.extend(self.clip_review_ahead(&video, asked)?);
            let makes = clips_made(views, &to_pay, full);
            self.check_step_budget(plan.project, &calls, &makes, consent)?
                .map_err(SceneError::OverBudget)?;
        }
        let payload = ClipsPayload {
            project: plan.project.to_string(),
            plan: plan.id.to_string(),
            scenes: orders,
            stretch_percent: view.stretch.map_or(0, StretchLimit::percent),
            anew: expected == Paid::Anew,
        };
        self.enqueue_with_paid(&payload, paid, plan, &view.models, (&video, consent))
    }

    /// What a job asks for each of `scenes`, as they are now.
    fn clip_orders(
        plan: &ScenePlan,
        views: &[SceneClipView],
        scenes: &[usize],
        motion: Option<&str>,
        full: bool,
    ) -> Result<Vec<ClipOrder>, SceneError> {
        scenes
            .iter()
            .map(|&index| {
                let model = views[index]
                    .model
                    .as_ref()
                    .ok_or(SceneError::ClipModelNotOffered)?;
                let scene = plan.scene(index)?;
                let follows = starts_from_before(scene, index);
                // A draft first where the channel asks and the model has a
                // tier, unless the user asked for full resolution (#604).
                let tier = model
                    .draft
                    .as_ref()
                    .filter(|_| !full && views[index].step == ClipStep::Draft);
                Ok(ClipOrder {
                    scene: index,
                    provider: model.id.provider().code().to_owned(),
                    model: model.id.model().to_owned(),
                    had: Some(
                        scene
                            .clip()
                            .into_iter()
                            .chain(scene.pending_clip())
                            .map(|clip| clip.generation.id.to_string())
                            .collect(),
                    ),
                    motion: motion.map(str::to_owned),
                    edit: None,
                    follows,
                    ends_on_image: follows
                        && scene.ends_on_image()
                        && model.ends_on_frame
                        && !views[index].price_up_to,
                    extends: views[index].price_up_to,
                    draft: tier.is_some(),
                    finish: None,
                    priced_as: tier.map(|tier| tier.model.model().to_owned()),
                    shot: None,
                })
            })
            .collect()
    }

    /// Makes scene `index`'s clips use `model`, or the channel's model
    /// with `None`.
    pub fn set_scene_clip_model(
        &self,
        project: VideoProjectId,
        index: usize,
        model: Option<ClipModelRef>,
    ) -> Result<ScenePlan, SceneError> {
        if model
            .as_ref()
            .is_some_and(|model| !self.offers_clip_model(model))
        {
            return Err(SceneError::ClipModelNotOffered);
        }
        let mut plan = self.own_plan(project)?;
        if plan
            .scene_mut(index, bardo_domain::now())?
            .set_clip_model(model)
        {
            self.scene_plans.save_scene(&plan, index)?;
            self.saw_plan(&plan)?;
        }
        Ok(plan)
    }

    /// Turns *Start from the previous scene* (#446) on or off for scene
    /// `index`: its next clip starts from the last frame of the scene
    /// before. Turning it on needs a drawn scene after one with a picture.
    pub fn set_scene_follow_on(
        &self,
        project: VideoProjectId,
        index: usize,
        on: bool,
    ) -> Result<ScenePlan, SceneError> {
        let mut plan = self.own_plan(project)?;
        let scene = plan.scene(index)?;
        if on {
            let start = (index > 0 && !scene.is_undrawn())
                .then(|| plan.follow_on_from(index))
                .flatten()
                .ok_or(SceneError::NoFollowOnStart)?;
            if let Some(why) = self.found_frame_refusal(plan.project, &[start.file()])? {
                return Err(SceneError::FoundFrame(why));
            }
        }
        if plan.set_follow_on(index, on, bardo_domain::now())? {
            self.scene_plans.save_scene(&plan, index)?;
            self.saw_plan(&plan)?;
        }
        Ok(plan)
    }

    /// Turns *and end on this scene's image* (#446) on or off for scene
    /// `index`; it applies with a model that ends on a frame.
    pub fn set_scene_ends_on_image(
        &self,
        project: VideoProjectId,
        index: usize,
        on: bool,
    ) -> Result<ScenePlan, SceneError> {
        let mut plan = self.own_plan(project)?;
        if plan.set_ends_on_image(index, on, bardo_domain::now())? {
            self.scene_plans.save_scene(&plan, index)?;
            self.saw_plan(&plan)?;
        }
        Ok(plan)
    }

    /// Turns *and continue its clip* (#494) on or off for scene
    /// `index`; it applies with a model that extends clips.
    pub fn set_scene_extends_before(
        &self,
        project: VideoProjectId,
        index: usize,
        on: bool,
    ) -> Result<ScenePlan, SceneError> {
        let mut plan = self.own_plan(project)?;
        if plan.set_extends_before(index, on, bardo_domain::now())? {
            self.scene_plans.save_scene(&plan, index)?;
            self.saw_plan(&plan)?;
        }
        Ok(plan)
    }

    /// Replaces scene `index`'s motion prompt with the user's; an empty one
    /// goes back to the image prompt.
    pub fn edit_scene_motion_prompt(
        &self,
        project: VideoProjectId,
        index: usize,
        prompt: &str,
    ) -> Result<ScenePlan, SceneError> {
        let mut plan = self.own_plan(project)?;
        let prompt = match prompt.trim() {
            "" => None,
            text => Some(ScenePrompt::new(text).map_err(SceneError::Invalid)?),
        };
        if plan
            .scene_mut(index, bardo_domain::now())?
            .set_motion_prompt(prompt)
        {
            self.scene_plans.save_scene(&plan, index)?;
            self.saw_plan(&plan)?;
        }
        Ok(plan)
    }

    /// Sets one field of scene `index`'s camera (#605): where it stands,
    /// its lens, how it moves or what the viewer learns. Empty clears it.
    pub fn edit_scene_camera(
        &self,
        project: VideoProjectId,
        index: usize,
        field: bardo_domain::CameraField,
        text: &str,
    ) -> Result<ScenePlan, SceneError> {
        let mut plan = self.own_plan(project)?;
        if plan
            .scene_mut(index, bardo_domain::now())?
            .set_camera(field, text)
        {
            self.scene_plans.save_scene(&plan, index)?;
            self.saw_plan(&plan)?;
        }
        Ok(plan)
    }

    /// Makes scene `index`'s new clip its clip; the replaced file goes.
    pub fn accept_scene_clip(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, SceneError> {
        let plan = self.take_scene_clip(project, index)?;
        if let Some(clip) = plan.scene(index)?.clip() {
            self.saw_made(
                bardo_domain::UnseenKind::Clip,
                &clip.generation,
                bardo_domain::SeenHow::Edited,
            )?;
        }
        Ok(plan)
    }

    /// The same, for a run ahead (#507): the user has yet to look at it.
    pub(crate) fn take_scene_clip(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, SceneError> {
        let mut plan = self.own_plan(project)?;
        let used = plan
            .scene(index)?
            .pending_clip()
            .and_then(|clip| clip.generation.job);
        let replaced = plan.scene_mut(index, bardo_domain::now())?.accept_clip()?;
        self.scene_plans.save_scene(&plan, index)?;
        if let Some(replaced) = replaced {
            crate::proxies::remove_media(self.files.as_ref(), plan.project, &replaced.file);
        }
        self.settle_clips_checked(plan.project);
        // A clip asked for in the scene's chat makes its motion prompt the
        // scene's (#369).
        self.settle_scene_chat(&mut plan, index, used, bardo_domain::ChatOutcome::Used)?;
        Ok(plan)
    }

    /// Drops scene `index`'s new clip and keeps the current one (or the
    /// still image).
    pub fn reject_scene_clip(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, SceneError> {
        let mut plan = self.own_plan(project)?;
        let dropped = plan.scene_mut(index, bardo_domain::now())?.reject_clip()?;
        self.scene_plans.save_scene(&plan, index)?;
        crate::proxies::remove_media(self.files.as_ref(), plan.project, &dropped.file);
        self.settle_clips_checked(plan.project);
        self.settle_scene_chat(
            &mut plan,
            index,
            dropped.generation.job,
            bardo_domain::ChatOutcome::Kept,
        )?;
        Ok(plan)
    }

    /// Drops scene `index`'s clip: the scene shows its still image again.
    pub fn use_scene_still(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, SceneError> {
        let mut plan = self.own_plan(project)?;
        if let Some(removed) = plan.scene_mut(index, bardo_domain::now())?.remove_clip() {
            self.scene_plans.save_scene(&plan, index)?;
            crate::proxies::remove_media(self.files.as_ref(), plan.project, &removed.file);
            self.settle_clips_checked(plan.project);
        }
        Ok(plan)
    }

    /// Where a scene clip is on disk, for the screen to play it.
    pub fn scene_clip_path(&self, clip: &SceneClip) -> PathBuf {
        self.files.path(clip.generation.project, &clip.file)
    }
}

/// How a scene's clip would be edited (#370).
#[derive(Debug, Clone)]
pub(crate) struct ClipEditPlan {
    /// The clip edited: the scene's now.
    pub(crate) clip: GenerationId,
    /// The model that edits it.
    pub(crate) model: ClipModelRef,
    pub(crate) aspect: AspectRatio,
    /// What the edit costs: the clip's seconds at the model's rate.
    pub(crate) call: PlannedCall,
}

/// The offered model a saved choice names today (`current_clip_model`),
/// with the name of the retired model it takes the place of.
pub(crate) fn saved_clip_model(
    models: &[ClipModel],
    retired: &[bardo_domain::RetiredClipModel],
    saved: &ClipModelRef,
) -> Option<(ClipModel, Option<String>)> {
    bardo_domain::current_clip_model(models, retired, saved).map(|current| {
        (
            current.model.clone(),
            current.replaces.map(|gone| gone.name.clone()),
        )
    })
}

/// Whether scene `index` is animated from the scene before (#446).
fn starts_from_before(scene: &Scene, index: usize) -> bool {
    index > 0 && scene.follows_on() && !scene.is_undrawn()
}

/// Whether scene `index`'s next clip is asked to extend the clip before
/// (#494): it does with a model that extends clips.
pub(crate) fn asks_to_extend(scene: &Scene, index: usize) -> bool {
    starts_from_before(scene, index) && scene.extends_before()
}

/// The paid calls that animate `scenes`, one per scene at its model and
/// length.
/// The paid calls of the next clips of `scenes`: each a draft where the
/// scene's next clip is one (#604), unless `full` asks for clips at their
/// models' own resolution.
fn clip_calls(views: &[SceneClipView], scenes: &[usize], full: bool) -> Vec<PlannedCall> {
    scenes
        .iter()
        .filter_map(|&index| {
            let view = &views[index];
            let model = view.model.as_ref()?;
            let call = match (view.step, model.draft.as_ref()) {
                (ClipStep::Draft, Some(tier)) if !full => {
                    PlannedCall::new(model.id.provider(), CostPurpose::ClipDraft, 1)
                        .with_model(tier.model.model())
                }
                _ => PlannedCall::new(model.id.provider(), CostPurpose::SceneClip, 1)
                    .with_model(model.id.model()),
            };
            Some(
                call.with_video_seconds(view.billed_seconds?)
                    .at_most(view.price_up_to),
            )
        })
        .collect()
}

/// What a step that pays for the calls of [`clip_calls`] makes of its
/// video.
fn clips_made(views: &[SceneClipView], scenes: &[usize], full: bool) -> StepMakes {
    let owed = |index: usize| match full {
        true => None,
        false => final_calls(views, &[index]).pop(),
    };
    StepMakes {
        clips: scenes.iter().map(|&index| (index, owed(index))).collect(),
        ..StepMakes::default()
    }
}

/// The paid call of a shot fix's clip (#645): `model` at its own
/// resolution, as long as its shortest length that holds the shot.
pub(crate) fn shot_call(model: &ClipModel, shot_ms: u64) -> PlannedCall {
    let length = model
        .durations
        .fit(std::time::Duration::from_millis(shot_ms), None);
    PlannedCall::new(model.id.provider(), CostPurpose::SceneClip, 1)
        .with_model(model.id.model())
        .with_video_seconds(length.seconds)
}

/// The finals the drafts among `scenes` will need once approved (#617):
/// one for each scene whose next clip is a draft, priced as its tier's
/// final, as long as the draft.
fn final_calls(views: &[SceneClipView], scenes: &[usize]) -> Vec<PlannedCall> {
    scenes
        .iter()
        .filter_map(|&index| {
            let view = &views[index];
            let model = view.model.as_ref()?;
            let tier = model
                .draft
                .as_ref()
                .filter(|_| view.step == ClipStep::Draft)?;
            Some(draft_final_call(model, tier, view.seconds?))
        })
        .collect()
}

/// The paid call of the final of a `seconds` long draft of `model` (#604).
pub(crate) fn draft_final_call(
    model: &ClipModel,
    tier: &bardo_domain::ClipDraftTier,
    seconds: u32,
) -> PlannedCall {
    PlannedCall::new(model.id.provider(), CostPurpose::ClipFinal, 1)
        .with_model(tier.final_model.model())
        .with_video_seconds(seconds)
}

#[cfg(test)]
pub(crate) mod tests {
    mod extend;
    mod paid;

    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use bardo_domain::{
        ChannelDraft, ClipDurations, ClipFit, Cost, CostRepository, FOLLOW_ON_END,
        FOLLOW_ON_PROMPT, JobState, Meter, ProviderFailure, VideoProject,
    };

    use super::*;
    use crate::scenes::tests::{Harness, done, narrate_again, wait_done};
    use crate::testing::{CLIP, ClipCall, SCENE_IMAGE};
    use crate::{Text, testing::FakeClips};

    const PATIENCE: Duration = Duration::from_secs(10);

    pub(crate) fn model(name: &str) -> ClipModelRef {
        ClipModelRef::new(Provider::Higgsfield, name).unwrap()
    }

    fn plan_of(app: &Bardo, project: &VideoProject) -> ScenePlan {
        app.scenes(project.id).unwrap().plan.unwrap()
    }

    /// Waits until `scene` shows that its clip failed.
    fn wait_until_failed(app: &Bardo, project: &VideoProject, scene: usize) {
        let deadline = std::time::Instant::now() + Duration::from_secs(10);
        while plan_of(app, project).scenes()[scene]
            .clip_failure()
            .is_none()
        {
            assert!(
                std::time::Instant::now() < deadline,
                "the scene never failed"
            );
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Waits until `ready` holds for the fake provider.
    fn wait_for(clips: &FakeClips, ready: impl Fn(&FakeClips) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        while !ready(clips) {
            assert!(Instant::now() < deadline, "the provider never got there");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// Gives the project's channel `model` for its clips, in the mode that
    /// animates every scene with it.
    pub(crate) fn channel_uses(app: &Bardo, project: &VideoProject, model: Option<ClipModelRef>) {
        let channel = app
            .channels()
            .unwrap()
            .into_iter()
            .find(|channel| Some(channel.id) == project.channel)
            .unwrap();
        app.update_channel(
            channel.id,
            ChannelDraft {
                clip_model: model,
                production: ProductionMode::ChannelModel,
                ..ChannelDraft::from(&channel.details)
            },
        )
        .unwrap();
    }

    /// The channel's clips use `fake/range` on Higgsfield, drafts first
    /// when `drafts` (#604).
    pub(crate) fn channel_drafts(app: &Bardo, project: &VideoProject, drafts: bool) {
        let channel = app
            .channels()
            .unwrap()
            .into_iter()
            .find(|channel| Some(channel.id) == project.channel)
            .unwrap();
        app.update_channel(
            channel.id,
            ChannelDraft {
                clip_model: Some(model("fake/range")),
                production: ProductionMode::ChannelModel,
                clip_drafts: drafts,
                ..ChannelDraft::from(&channel.details)
            },
        )
        .unwrap();
    }

    fn costs_for(
        h: &Harness,
        project: &VideoProject,
        purpose: CostPurpose,
    ) -> Vec<bardo_domain::CostRecord> {
        h.db.project_costs(project.id)
            .unwrap()
            .into_iter()
            .filter(|record| record.purpose == purpose)
            .collect()
    }

    #[test]
    fn with_drafts_on_a_scene_s_first_clip_is_a_draft_priced_and_recorded_apart() {
        let h = Harness::new();
        h.clips.offer_drafts(false);
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_drafts(&app, &project, true);
        let view = &app.scenes(project.id).unwrap().clips.scenes[0];
        assert_eq!(view.step, ClipStep::Draft);
        let seconds = view.seconds.unwrap();
        // The draft at its tier's rate, the full clip at the model's.
        assert_eq!(
            view.price,
            Some(Money::from_micros(10_000 * u64::from(seconds)))
        );
        assert_eq!(
            view.full_price,
            Some(Money::from_micros(50_000 * u64::from(seconds)))
        );

        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );

        let sent = h.clips.submissions();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].model, "fake/range-draft", "asked of the draft tier");
        let drafts = costs_for(&h, &project, CostPurpose::ClipDraft);
        assert_eq!(drafts.len(), 1);
        assert_eq!(drafts[0].model, "fake/range-draft");
        assert!(costs_for(&h, &project, CostPurpose::SceneClip).is_empty());
        let pending = plan_of(&app, &project).scenes()[0]
            .pending_clip()
            .unwrap()
            .clone();
        let draft = pending.draft.clone().expect("saved as a draft");
        assert_eq!(draft.handle, "req-0");
        assert_eq!(draft.model, model("fake/range"));
        assert_eq!(draft.final_way, bardo_domain::DraftFinal::Upscale);
        // No final is offered until the draft is the scene's clip.
        assert_eq!(
            app.scenes(project.id).unwrap().clips.scenes[0].final_offer,
            None
        );
    }

    #[test]
    fn with_drafts_on_the_whole_video_estimate_counts_each_draft_and_its_final() {
        let h = Harness::new();
        h.clips.offer_drafts(false);
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let remaining = |app: &Bardo| {
            app.production(project.id)
                .unwrap()
                .estimate(ProductionMode::ChannelModel)
                .unwrap()
                .remaining
        };
        let micros = |rate: u64, seconds: u64| Money::from_micros(rate * seconds);
        channel_drafts(&app, &project, false);
        let clips = app.scenes(project.id).unwrap().clips;
        let seconds: u64 = clips
            .scenes
            .iter()
            .map(|scene| u64::from(scene.seconds.unwrap()))
            .sum();
        let first = u64::from(clips.scenes[0].seconds.unwrap());
        // Without drafts every clip is made at full resolution (US$ 0.05
        // a second) and nothing is said of finals.
        assert_eq!(remaining(&app), micros(50_000, seconds));
        assert_eq!(clips.missing_finals, None);
        assert_eq!(clips.scenes[0].draft_final_price, None);

        // Drafts first: each clip is a draft (US$ 0.01) and its upscale
        // (US$ 0.02), in the whole-video estimate and on Clips alike.
        channel_drafts(&app, &project, true);
        assert_eq!(remaining(&app), micros(30_000, seconds));
        let clips = app.scenes(project.id).unwrap().clips;
        assert_eq!(
            clips.missing_estimate.as_ref().unwrap().total(),
            micros(10_000, seconds)
        );
        assert_eq!(
            clips.missing_finals.as_ref().unwrap().total(),
            micros(20_000, seconds)
        );
        assert_eq!(
            clips.scenes[0].draft_final_price,
            Some(micros(20_000, first))
        );
        // The Overview's step says both.
        let (_, estimates) = app.stages_of(project.id).unwrap();
        assert_eq!(estimates.clip_finals, clips.missing_finals);

        // A draft a provider is making, waiting for review, then in use
        // still owes its final.
        h.clips.hold(true);
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Ask)
            .unwrap();
        wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
        let owed = micros(30_000, seconds).saturating_sub(micros(10_000, first));
        assert_eq!(remaining(&app), owed, "being made");
        h.clips.hold(false);
        done(&app, id);
        assert_eq!(remaining(&app), owed, "waiting for review");
        app.accept_scene_clip(project.id, 0).unwrap();
        assert_eq!(remaining(&app), owed, "in use");
        // In a mode that animates nothing, the draft made still owes it.
        app.set_project_production(project.id, Some(ProductionMode::Economy))
            .unwrap();
        assert_eq!(
            app.production(project.id)
                .unwrap()
                .estimate(ProductionMode::Economy)
                .unwrap()
                .remaining,
            micros(20_000, first)
        );
        app.set_project_production(project.id, None).unwrap();

        // Its final made, the scene owes nothing more.
        done(
            &app,
            app.finish_scene_draft(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        assert_eq!(remaining(&app), micros(30_000, seconds - first));
        app.accept_scene_clip(project.id, 0).unwrap();
        assert_eq!(remaining(&app), micros(30_000, seconds - first));
    }

    #[test]
    fn a_draft_past_the_time_its_final_can_be_made_owes_none() {
        let h = Harness::new();
        h.clips.offer_drafts(true);
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_drafts(&app, &project, true);
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let plan = app.accept_scene_clip(project.id, 0).unwrap();
        let clip = plan.scenes()[0].clip().unwrap().clone();
        let models = app.clip_models();
        let made = clip.generation.generated_at;
        // Seedance-like: the model finishes its own draft, at its own
        // rate, within a day.
        let owed = Bardo::final_owed(&models, &clip, made).unwrap();
        assert_eq!(owed.purpose, CostPurpose::ClipFinal);
        assert_eq!(owed.model, "fake/range");
        assert!(Bardo::final_owed(&models, &clip, made + Duration::from_secs(86_400)).is_none());
    }

    #[test]
    fn with_drafts_off_or_a_model_without_a_tier_clips_are_made_as_before() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        // The channel asks for drafts; the model has no tier.
        channel_drafts(&app, &project, true);
        assert_eq!(
            app.scenes(project.id).unwrap().clips.scenes[0].step,
            ClipStep::Full
        );
        // The model gains a tier; the channel turns drafts off.
        h.clips.offer_drafts(false);
        channel_drafts(&app, &project, false);
        let view = &app.scenes(project.id).unwrap().clips.scenes[0];
        assert_eq!(view.step, ClipStep::Full);
        assert_eq!(view.full_price, None);
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        assert_eq!(h.clips.submissions()[0].model, "fake/range");
        assert_eq!(costs_for(&h, &project, CostPurpose::SceneClip).len(), 1);
        assert!(
            plan_of(&app, &project).scenes()[0]
                .pending_clip()
                .unwrap()
                .draft
                .is_none()
        );
    }

    #[test]
    fn an_approved_draft_s_final_is_its_upscale_never_a_new_generation() {
        let h = Harness::new();
        h.clips.offer_drafts(false);
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_drafts(&app, &project, true);
        // Not a draft yet: nothing to finish.
        assert!(matches!(
            app.finish_scene_draft(project.id, 0, BudgetConsent::Ask),
            Err(SceneError::NoDraftFinal)
        ));
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let plan = app.accept_scene_clip(project.id, 0).unwrap();
        let draft = plan.scenes()[0].clip().unwrap().clone();
        let offer = app.scenes(project.id).unwrap().clips.scenes[0]
            .final_offer
            .clone()
            .unwrap();
        assert_eq!(offer.way, bardo_domain::DraftFinal::Upscale);
        assert_eq!(
            offer.price,
            Some(Money::from_micros(20_000 * u64::from(draft.seconds)))
        );
        assert!(!offer.expired && !offer.unavailable);

        done(
            &app,
            app.finish_scene_draft(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );

        let finals = h.clips.finals();
        assert_eq!(finals.len(), 1);
        assert_eq!(finals[0].draft, ClipHandle("req-0".into()));
        assert_eq!(finals[0].model, "fake/range");
        assert_eq!(finals[0].seconds, draft.seconds);
        assert_eq!(
            h.clips.submissions().len(),
            2,
            "one draft, one final; no new clip"
        );
        let recorded = costs_for(&h, &project, CostPurpose::ClipFinal);
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].model, "fake/upscale");
        let plan = plan_of(&app, &project);
        let scene = &plan.scenes()[0];
        assert_eq!(scene.clip().unwrap().generation.id, draft.generation.id);
        let fin = scene.pending_clip().expect("the final waits for review");
        assert!(fin.draft.is_none(), "the final is no draft");
        assert_eq!(fin.seconds, draft.seconds);
        assert_eq!(fin.source_image, draft.source_image);
        // A second final is refused while the first waits for review.
        assert!(matches!(
            app.finish_scene_draft(project.id, 0, BudgetConsent::Ask),
            Err(SceneError::Busy)
        ));

        let plan = app.accept_scene_clip(project.id, 0).unwrap();
        assert!(!plan.scenes()[0].clip().unwrap().is_draft());
        assert_eq!(
            app.scenes(project.id).unwrap().clips.scenes[0].final_offer,
            None
        );
        assert!(matches!(
            app.finish_scene_draft(project.id, 0, BudgetConsent::Ask),
            Err(SceneError::NoDraftFinal)
        ));
    }

    #[test]
    fn a_draft_is_not_edited_until_its_final_is_the_scene_s_clip() {
        let h = Harness::new();
        h.clips.offer_drafts(false);
        h.clips
            .editing
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_drafts(&app, &project, true);
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let plan = app.accept_scene_clip(project.id, 0).unwrap();
        let draft = plan.scenes()[0].clip().unwrap().clone();
        assert!(draft.is_draft());
        clip_reads_as(&h, 1280, 720, draft.recorded());
        // An edit would give a low-resolution clip with no final: the
        // draft's final is made first.
        assert!(matches!(
            app.edit_scene_clip(
                project.id,
                0,
                "Make the cup white",
                BudgetConsent::Confirmed
            ),
            Err(SceneError::ClipNotEditable)
        ));
        assert!(h.clips.edits().is_empty());

        done(
            &app,
            app.finish_scene_draft(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let plan = app.accept_scene_clip(project.id, 0).unwrap();
        let fin = plan.scenes()[0].clip().unwrap().clone();
        assert!(!fin.is_draft());
        clip_reads_as(&h, 1280, 720, fin.recorded());
        done(
            &app,
            app.edit_scene_clip(
                project.id,
                0,
                "Make the cup white",
                BudgetConsent::Confirmed,
            )
            .unwrap(),
        );
        assert_eq!(h.clips.edits().len(), 1, "the final is edited");
    }

    #[test]
    fn a_draft_its_model_finishes_is_finished_only_while_it_is_young_enough() {
        let h = Harness::new();
        h.clips.offer_drafts(true);
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_drafts(&app, &project, true);
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        app.accept_scene_clip(project.id, 0).unwrap();
        let offer = app.scenes(project.id).unwrap().clips.scenes[0]
            .final_offer
            .clone()
            .unwrap();
        assert_eq!(offer.way, bardo_domain::DraftFinal::Finishes);
        assert!(!offer.expired);

        // The draft was made two days ago: past its model's day.
        let mut plan = plan_of(&app, &project);
        let mut clip = plan.scenes()[0].clip().unwrap().clone();
        // Generations never change once saved: the older draft is another.
        clip.generation.id = GenerationId::new();
        clip.generation.generated_at -= Duration::from_secs(2 * 86_400);
        let scene = plan.scene_mut(0, SystemTime::now()).unwrap();
        scene.remove_clip();
        scene.add_clip(clip);
        scene.accept_clip().unwrap();
        h.db.save_scene(&plan, 0).unwrap();

        let offer = app.scenes(project.id).unwrap().clips.scenes[0]
            .final_offer
            .clone()
            .unwrap();
        assert!(offer.expired);
        assert!(matches!(
            app.finish_scene_draft(project.id, 0, BudgetConsent::Ask),
            Err(SceneError::NoDraftFinal)
        ));
        assert!(h.clips.finals().is_empty());
    }

    #[test]
    fn full_resolution_is_a_new_clip_only_when_the_user_asks() {
        let h = Harness::new();
        h.clips.offer_drafts(false);
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_drafts(&app, &project, true);

        done(
            &app,
            app.generate_scene_clip_full(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );

        assert_eq!(h.clips.submissions()[0].model, "fake/range");
        assert_eq!(costs_for(&h, &project, CostPurpose::SceneClip).len(), 1);
        assert!(costs_for(&h, &project, CostPurpose::ClipDraft).is_empty());
        assert!(
            plan_of(&app, &project).scenes()[0]
                .pending_clip()
                .unwrap()
                .draft
                .is_none()
        );
    }

    #[test]
    fn a_clip_animates_the_scene_image_and_waits_for_review() {
        let h = Harness::new();
        let app = h.start();
        let (project, drawn) = h.drawn_project(&app);
        *h.clips.quote.lock().unwrap() = Some(Money::from_cents(56));
        let scene = &drawn.scenes()[0];
        let view = app.scenes(project.id).unwrap().clips;
        assert_eq!(view.default_model.as_ref().unwrap().id, model("fake/range"));
        let seconds = view.scenes[0].seconds.unwrap();
        assert_eq!(
            seconds,
            ClipDurations::Range { min: 3, max: 15 }
                .fit(scene.duration(), Some(StretchLimit::DEFAULT))
                .seconds
        );
        assert!(!view.scenes[0].stretched, "a range is asked for what fits");

        let job = done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );

        let staged = h.clips.staged.lock().unwrap().clone();
        assert_eq!(staged.len(), 1);
        assert_eq!(staged[0].bytes, SCENE_IMAGE);
        assert_eq!(staged[0].format, ImageFormat::Png);
        let sent = h.clips.submissions();
        assert_eq!(
            sent,
            [ClipRequest {
                references: Vec::new(),
                model: "fake/range".into(),
                prompt: scene.prompt().as_str().into(),
                image: StagedImage("https://fake/image-1".into()),
                first_frame: ClipImage {
                    bytes: SCENE_IMAGE.to_vec(),
                    format: ImageFormat::Png,
                },
                seconds,
                aspect: bardo_domain::AspectRatio::Landscape,
                last: None,
                guide: None,
            }],
            "the image prompt moves the image until a motion prompt is written; \
             the image also goes inline for providers that take it so"
        );

        let plan = plan_of(&app, &project);
        let animated = &plan.scenes()[0];
        assert_eq!(animated.clip(), None, "a new clip waits for review");
        let clip = animated.pending_clip().unwrap().clone();
        assert_eq!(h.files.read(project.id, &clip.file).unwrap(), CLIP);
        assert!(clip.file.starts_with("clip-") && clip.file.ends_with(".mp4"));
        assert_eq!(clip.seconds, seconds);
        assert_eq!(clip.source_image, scene.image().unwrap().generation.id);
        let generation = &clip.generation;
        assert_eq!(generation.provider, Provider::Higgsfield);
        assert_eq!(generation.model, "fake/range");
        assert_eq!(generation.prompt, scene.prompt().as_str());
        assert!(
            generation
                .instructions
                .contains(&scene.image().unwrap().file)
        );
        assert_eq!(generation.job, Some(job.id()));
        assert!(
            plan.scenes()[1..]
                .iter()
                .all(|s| s.pending_clip().is_none())
        );

        let record =
            h.db.project_costs(project.id)
                .unwrap()
                .into_iter()
                .find(|record| record.purpose == CostPurpose::SceneClip)
                .unwrap();
        assert_eq!(record.model, "fake/range");
        assert_eq!(record.usage.video_seconds, u64::from(seconds));
        assert_eq!(record.cost, Cost::Reported(Money::from_cents(56)));
        assert_eq!(record.job, Some(job.id()));

        let plan = app.accept_scene_clip(project.id, 0).unwrap();
        assert_eq!(plan.scenes()[0].clip(), Some(&clip));
        assert_eq!(plan.scenes()[0].pending_clip(), None);
    }

    /// One request Google got: URL, key header and body.
    type Sent = (String, Option<String>, Vec<u8>);

    /// Google's API as documented: an Omni Flash interaction that is
    /// completed on the first check, with its clip inline.
    #[derive(Default, Clone)]
    struct GoogleApi {
        sent: Arc<std::sync::Mutex<Vec<Sent>>>,
    }

    impl bardo_ai::http::Transport for GoogleApi {
        fn send(
            &self,
            request: &bardo_ai::http::HttpRequest,
        ) -> Result<bardo_ai::http::HttpResponse, bardo_ai::http::TransportError> {
            use base64::Engine as _;
            self.sent.lock().unwrap().push((
                request.url.clone(),
                request.header_value("x-goog-api-key").map(str::to_owned),
                request.body.clone().unwrap_or_default(),
            ));
            const ID: &str = "v1_ChdCYXJkb1Rlc3Q";
            let body = if request.url.ends_with("/interactions") {
                serde_json::json!({ "id": ID, "status": "in_progress" })
            } else if request.url.ends_with(&format!("/interactions/{ID}")) {
                serde_json::json!({
                    "id": ID,
                    "status": "completed",
                    "steps": [{ "type": "model_output", "content": [{
                        "type": "video",
                        "mime_type": "video/mp4",
                        "data": base64::engine::general_purpose::STANDARD.encode(CLIP),
                    }] }],
                })
            } else {
                return Ok(bardo_ai::http::HttpResponse::new(404, "{}"));
            };
            Ok(bardo_ai::http::HttpResponse::new(200, body.to_string()))
        }
    }

    fn google(id: &str) -> ClipModelRef {
        ClipModelRef::new(Provider::Gemini, id).unwrap()
    }

    /// A harness whose second video provider is Google, over `GoogleApi`.
    fn with_google() -> (Harness, GoogleApi) {
        let mut h = Harness::new();
        let google = GoogleApi::default();
        h.more_clips.push(Arc::new(
            bardo_ai::GoogleClips::with_transport(google.clone()).with_sleeper(Arc::new(|_| {})),
        ));
        (h, google)
    }

    #[test]
    fn a_scene_animated_with_omni_flash_goes_through_google_on_the_gemini_key() {
        let (h, google) = with_google();
        let app = h.start();
        let (project, drawn) = h.drawn_project(&app);
        let omni = self::google("gemini-omni-1.2-flash/720p");
        let models = app.clip_models();
        assert!(
            models.iter().any(|offered| offered.id == omni),
            "Google's models are offered"
        );
        assert_eq!(
            models[0].id,
            model("fake/range"),
            "the first provider's default leads"
        );
        channel_uses(&app, &project, Some(omni.clone()));

        let view = app.scenes(project.id).unwrap().clips;
        let scene = &view.scenes[0];
        assert_eq!(scene.model.as_ref().unwrap().id, omni);
        assert_eq!(scene.replaces, None);
        assert_eq!(view.default_replaces, None);
        let seconds = scene.seconds.unwrap();
        assert!((3..=15).contains(&seconds));
        let price = Money::from_micros(69_504 * u64::from(seconds));
        assert_eq!(
            scene.price,
            Some(price),
            "Omni 1.2 Flash 720p at $0.069504 a second"
        );

        let job = done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );

        assert!(h.clips.submissions().is_empty(), "not the other provider");
        let sent = google.sent.lock().unwrap().clone();
        assert_eq!(sent.len(), 3, "submit, one status check, download");
        assert!(
            sent.iter()
                .all(|(_, key, _)| key.as_deref() == Some(crate::scenes::tests::GEMINI_KEY))
        );
        let body: serde_json::Value = serde_json::from_slice(&sent[0].2).unwrap();
        assert_eq!(body["model"], "gemini-omni-1.2-flash");
        let image = &body["input"][0];
        assert_eq!(image["mime_type"], "image/png");
        assert!(
            !image["data"].as_str().unwrap().is_empty(),
            "the scene image, inline"
        );
        assert_eq!(body["response_format"]["resolution"], "720p");
        assert_eq!(body["response_format"]["duration"], format!("{seconds}s"));
        assert!(
            body["input"][1]["text"]
                .as_str()
                .unwrap()
                .ends_with(drawn.scenes()[0].prompt().as_str())
        );

        let plan = plan_of(&app, &project);
        let clip = plan.scenes()[0].pending_clip().unwrap().clone();
        assert_eq!(h.files.read(project.id, &clip.file).unwrap(), CLIP);
        assert_eq!(clip.generation.provider, Provider::Gemini);
        assert_eq!(clip.generation.model, omni.model());
        let record =
            h.db.project_costs(project.id)
                .unwrap()
                .into_iter()
                .find(|record| record.purpose == CostPurpose::SceneClip)
                .unwrap();
        assert_eq!(record.provider, Provider::Gemini);
        assert_eq!(record.cost, Cost::Estimated(price), "Google quotes nothing");
        assert_eq!(record.job, Some(job.id()));
    }

    /// Saves the project's channel with `model`, as a version of Bardo
    /// that still offered it did.
    fn channel_was_saved_with(h: &Harness, app: &Bardo, project: &VideoProject, model: &str) {
        let mut channel = app
            .channels()
            .unwrap()
            .into_iter()
            .find(|channel| Some(channel.id) == project.channel)
            .unwrap();
        channel.details = bardo_domain::ChannelDetails::validate(ChannelDraft {
            clip_model: Some(google(model)),
            production: ProductionMode::ChannelModel,
            ..ChannelDraft::from(&channel.details)
        })
        .unwrap();
        bardo_domain::ChannelRepository::save(h.db.as_ref(), &channel).unwrap();
    }

    #[test]
    fn a_channel_and_a_scene_saved_with_a_model_google_shut_down_use_what_replaced_it() {
        let (h, google) = with_google();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_was_saved_with(&h, &app, &project, "veo-3.1-fast-generate-preview/720p");
        let mut plan = plan_of(&app, &project);
        plan.scene_mut(1, SystemTime::now())
            .unwrap()
            .set_clip_model(Some(self::google("veo-3.1-lite-generate-preview/1080p")));
        h.db.save_scene(&plan, 1).unwrap();

        let view = app.scenes(project.id).unwrap().clips;
        let used = |index: usize| {
            let scene: &SceneClipView = &view.scenes[index];
            (
                scene.model.as_ref().unwrap().name.to_string(),
                scene.replaces.as_deref(),
            )
        };
        let default = view.default_model.as_ref().unwrap();
        assert_eq!(default.id, self::google("gemini-omni-1.2-flash/720p"));
        assert_eq!(
            view.default_replaces.as_deref(),
            Some("Veo 3.1 Fast 720p"),
            "the panel says which model the channel had"
        );
        assert_eq!(used(0), ("Gemini Omni 1.2 Flash 720p".to_owned(), None));
        assert_eq!(
            used(1),
            (
                "Gemini Omni 1.2 Flash 1080p".to_owned(),
                Some("Veo 3.1 Lite 1080p")
            ),
            "the scene keeps its resolution and says what it had"
        );
        assert_eq!(view.missing, [0, 1, 2], "every scene can be animated");
        let seconds = view.scenes[1].seconds.unwrap();
        assert_eq!(
            view.scenes[1].price,
            Some(Money::from_micros(104_256 * u64::from(seconds))),
            "priced as the model that runs"
        );
        let estimate = app.production(project.id).unwrap();
        assert_eq!(
            estimate
                .estimate(ProductionMode::ChannelModel)
                .unwrap()
                .clips,
            3,
            "the video's estimate counts the scene too"
        );

        done(
            &app,
            app.generate_missing_clips(project.id, BudgetConsent::Ask)
                .unwrap(),
        );

        let sent = google.sent.lock().unwrap().clone();
        let asked: Vec<_> = sent
            .iter()
            .filter(|(url, ..)| url.ends_with("/interactions"))
            .map(|(.., body)| {
                let body: serde_json::Value = serde_json::from_slice(body).unwrap();
                (
                    body["model"].as_str().unwrap().to_owned(),
                    body["response_format"]["resolution"]
                        .as_str()
                        .unwrap()
                        .to_owned(),
                )
            })
            .collect();
        let omni = |resolution: &str| ("gemini-omni-1.2-flash".to_owned(), resolution.to_owned());
        assert_eq!(asked, [omni("720p"), omni("1080p"), omni("720p")]);
        let plan = plan_of(&app, &project);
        let made: Vec<_> = plan
            .scenes()
            .iter()
            .map(|scene| scene.pending_clip().unwrap().generation.model.clone())
            .collect();
        assert_eq!(
            made,
            [
                "gemini-omni-1.2-flash/720p",
                "gemini-omni-1.2-flash/1080p",
                "gemini-omni-1.2-flash/720p"
            ],
            "each clip records the model that made it"
        );
    }

    #[test]
    fn saving_a_channel_with_a_retired_model_saves_what_replaced_it() {
        let (h, _) = with_google();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let veo = self::google("veo-3.1-generate-preview/1080p");
        let omni = self::google("gemini-omni-1.2-flash/1080p");
        assert_eq!(app.clip_model_now(&veo), omni, "what the form shows");
        assert_eq!(app.clip_model_now(&omni), omni);
        let unknown = self::google("never-offered/720p");
        assert_eq!(app.clip_model_now(&unknown), unknown);

        // A settings file exported before the shutdown names the old model.
        channel_uses(&app, &project, Some(veo));
        let saved = app
            .channels()
            .unwrap()
            .into_iter()
            .find(|channel| Some(channel.id) == project.channel)
            .unwrap();
        assert_eq!(saved.details.clip_model(), Some(&omni));
        let view = app.scenes(project.id).unwrap().clips;
        assert_eq!(view.default_model.unwrap().id, omni);
        assert_eq!(view.default_replaces, None, "nothing left to say");
    }

    /// What Google does with one submission.
    #[derive(Clone, Copy)]
    enum GoogleSubmit {
        /// Takes it, and the answer never arrives.
        LosesTheAnswer,
        /// Never gets it: the connection could not be made.
        NeverGetsIt,
        /// Answers that it is overloaded: nothing was started.
        Overloaded,
        /// Answers that the key is over its quota: nothing was started.
        Throttled,
    }

    /// Google's API treating submissions as scripted, then taking them:
    /// work that is done on the first check, and its clip.
    #[derive(Default, Clone)]
    struct GoogleSubmissions {
        script: Arc<Mutex<std::collections::VecDeque<GoogleSubmit>>>,
        /// The submissions that reached Google: each is a clip it makes.
        taken: Arc<Mutex<u32>>,
    }

    impl GoogleSubmissions {
        fn scripted(script: &[GoogleSubmit]) -> Self {
            Self {
                script: Arc::new(Mutex::new(script.iter().copied().collect())),
                ..Self::default()
            }
        }

        fn taken(&self) -> u32 {
            *self.taken.lock().unwrap()
        }
    }

    impl bardo_ai::http::Transport for GoogleSubmissions {
        fn send(
            &self,
            request: &bardo_ai::http::HttpRequest,
        ) -> Result<bardo_ai::http::HttpResponse, bardo_ai::http::TransportError> {
            use bardo_ai::http::{HttpResponse, TransportError};
            use base64::Engine as _;
            let body = if request.url.ends_with("/interactions") {
                let script = self.script.lock().unwrap().pop_front();
                match script {
                    Some(GoogleSubmit::NeverGetsIt) => {
                        return Err(TransportError::not_sent("connection refused"));
                    }
                    Some(GoogleSubmit::Overloaded) => {
                        return Ok(HttpResponse::new(
                            503,
                            r#"{"error":{"code":503,"message":"The model is overloaded.","status":"UNAVAILABLE"}}"#,
                        ));
                    }
                    Some(GoogleSubmit::Throttled) => {
                        return Ok(HttpResponse::new(
                            429,
                            r#"{"error":{"code":429,"message":"You exceeded your current quota.","status":"RESOURCE_EXHAUSTED"}}"#,
                        ));
                    }
                    Some(GoogleSubmit::LosesTheAnswer) | None => {}
                }
                let mut taken = self.taken.lock().unwrap();
                *taken += 1;
                if script.is_some() {
                    return Err(TransportError::unanswered("timed out reading the answer"));
                }
                serde_json::json!({ "id": format!("v1_work{taken}"), "status": "in_progress" })
            } else if request.url.contains("/interactions/v1_work") {
                serde_json::json!({
                    "id": "v1_work",
                    "status": "completed",
                    "steps": [{ "type": "model_output", "content": [{
                        "type": "video",
                        "mime_type": "video/mp4",
                        "data": base64::engine::general_purpose::STANDARD.encode(CLIP),
                    }] }],
                })
            } else {
                return Ok(HttpResponse::new(404, "{}"));
            };
            Ok(HttpResponse::new(200, body.to_string()))
        }
    }

    /// The app with Google's adapter over `google`, and a drawn project
    /// whose channel animates with Google's default model.
    fn animating_with_google(h: &mut Harness, google: &GoogleSubmissions) -> (Bardo, VideoProject) {
        h.more_clips.push(Arc::new(
            bardo_ai::GoogleClips::with_transport(google.clone()).with_sleeper(Arc::new(|_| {})),
        ));
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let model =
            ClipModelRef::new(Provider::Gemini, bardo_ai::google_clips::DEFAULT_MODEL).unwrap();
        channel_uses(&app, &project, Some(model));
        (app, project)
    }

    #[test]
    fn a_google_submission_whose_answer_is_lost_is_sent_once_and_counted() {
        let mut h = Harness::new();
        let google = GoogleSubmissions::scripted(&[GoogleSubmit::LosesTheAnswer]);
        let (app, project) = animating_with_google(&mut h, &google);

        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
            .unwrap();
        let job = wait_done(&app, id);

        // Google may be making the clip, and nobody can ask it: the queue
        // does not send it again, the scene says so, and Costs counts it.
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.attempts(), 1, "the queue went again by itself");
        let failure = job.failure().unwrap();
        assert_eq!(failure.kind, JobFailureKind::AnswerLost);
        assert!(failure.detail.contains("may have"), "{failure:?}");
        assert_eq!(google.taken(), 1, "Google started a second clip");
        assert_eq!(clips_in_costs(&h, &project), 1, "it may have been billed");
        let plan = plan_of(&app, &project);
        assert!(plan.scenes()[0].clip_failure().is_some());

        // Retrying is the user asking for a new clip.
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(google.taken(), 2);
        assert_eq!(clips_in_costs(&h, &project), 2, "the lost one and the new");
        assert!(plan_of(&app, &project).scenes()[0].pending_clip().is_some());
    }

    #[test]
    fn a_google_submission_that_started_nothing_waits_and_goes_again() {
        for refusal in [GoogleSubmit::Overloaded, GoogleSubmit::NeverGetsIt] {
            let mut h = Harness::new();
            let google = GoogleSubmissions::scripted(&[refusal]);
            let (app, project) = animating_with_google(&mut h, &google);

            let job = done(
                &app,
                app.generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
                    .unwrap(),
            );

            assert_eq!(job.attempts(), 2, "the queue waited and went again");
            assert_eq!(google.taken(), 1);
            assert_eq!(clips_in_costs(&h, &project), 1);
            assert!(plan_of(&app, &project).scenes()[0].pending_clip().is_some());
        }
    }

    #[test]
    fn a_google_submission_refused_for_quota_stops_the_job_with_nothing_started() {
        let mut h = Harness::new();
        let google = GoogleSubmissions::scripted(&[GoogleSubmit::Throttled]);
        let (app, project) = animating_with_google(&mut h, &google);

        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
            .unwrap();
        let job = wait_done(&app, id);

        // Google said no: nothing may have started, so nothing is counted
        // and the scene is not marked as one whose request ended.
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::LimitReached);
        assert_eq!(google.taken(), 0);
        assert_eq!(clips_in_costs(&h, &project), 0);
        assert!(plan_of(&app, &project).scenes()[0].clip_failure().is_none());

        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(google.taken(), 1);
        assert_eq!(clips_in_costs(&h, &project), 1);
    }

    /// Kling's API as documented: a task that succeeded on the first
    /// check, and its clip.
    #[derive(Default, Clone)]
    struct KlingApi {
        sent: Arc<std::sync::Mutex<Vec<Sent>>>,
    }

    impl bardo_ai::http::Transport for KlingApi {
        fn send(
            &self,
            request: &bardo_ai::http::HttpRequest,
        ) -> Result<bardo_ai::http::HttpResponse, bardo_ai::http::TransportError> {
            self.sent.lock().unwrap().push((
                request.url.clone(),
                request.header_value("authorization").map(str::to_owned),
                request.body.clone().unwrap_or_default(),
            ));
            const VIDEO: &str = "https://cdn.kling.example/output/7001.mp4";
            let body = if request.url.ends_with("/image-to-video/kling-3.0") {
                serde_json::json!({ "code": 0, "data": { "id": "7001", "status": "submitted" } })
                    .to_string()
            } else if request.url.ends_with("/tasks?task_ids=7001") {
                serde_json::json!({ "code": 0, "data": [{
                    "id": "7001",
                    "status": "succeeded",
                    "outputs": [{ "type": "video", "url": VIDEO }],
                }] })
                .to_string()
            } else if request.url == VIDEO {
                String::from_utf8(CLIP.to_vec()).unwrap()
            } else {
                return Ok(bardo_ai::http::HttpResponse::new(404, "{}"));
            };
            Ok(bardo_ai::http::HttpResponse::new(200, body))
        }
    }

    #[test]
    fn a_channel_on_the_default_model_follows_a_provider_whose_key_is_saved() {
        let mut h = Harness::new();
        h.more_clips.push(Arc::new(bardo_ai::KlingClips::new()));
        h.more_clips.push(Arc::new(bardo_ai::GoogleClips::new()));
        let mut app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_uses(&app, &project, None);
        let default = |app: &Bardo| {
            let model = app
                .channel_clip_model(&app.clip_models(), &project)
                .unwrap()
                .unwrap();
            (model.id.provider(), model.id.model().to_owned())
        };
        let missing_key = |app: &Bardo| {
            app.production(project.id)
                .unwrap()
                .estimate(ProductionMode::ChannelModel)
                .unwrap()
                .missing_key
        };

        // The harness saves Higgsfield's key and Gemini's: Higgsfield, the
        // first provider, stays the default, as before.
        assert_eq!(default(&app).0, Provider::Higgsfield);
        assert_eq!(missing_key(&app), None);

        // Without Higgsfield's key, Omni Flash through the Gemini key
        // already saved for images.
        app.remove_provider_key(Provider::Higgsfield).unwrap();
        assert_eq!(
            default(&app),
            (
                Provider::Gemini,
                bardo_ai::google_clips::DEFAULT_MODEL.to_owned()
            )
        );
        assert_eq!(missing_key(&app), None);

        // Kling comes before Google, as on the list.
        app.save_provider_key(Provider::Kling, "kling-test-key-0001")
            .unwrap();
        assert_eq!(
            default(&app),
            (Provider::Kling, bardo_ai::kling::DEFAULT_MODEL.to_owned())
        );
        assert_eq!(
            app.clip_models().first().map(|model| model.id.provider()),
            Some(Provider::Kling),
            "the menus list a provider with a key first"
        );

        // With no video key at all, the first provider again: it asks for
        // its key.
        app.remove_provider_key(Provider::Kling).unwrap();
        app.remove_provider_key(Provider::Gemini).unwrap();
        assert_eq!(default(&app).0, Provider::Higgsfield);
        assert_eq!(missing_key(&app), Some(Provider::Higgsfield));

        // A channel's own pick stays, whatever keys are saved.
        let omni =
            ClipModelRef::new(Provider::Gemini, bardo_ai::google_clips::DEFAULT_MODEL).unwrap();
        channel_uses(&app, &project, Some(omni.clone()));
        app.save_provider_key(Provider::Kling, "kling-test-key-0001")
            .unwrap();
        assert_eq!(default(&app).0, Provider::Gemini);
    }

    #[test]
    fn a_scene_animated_on_the_higgsfield_plan_asks_for_a_fresh_sign_in_each_step() {
        let mut h = Harness::new();
        let plan = Arc::new(crate::plans::testing::FakePlan::default());
        // Every token is close to expiring: each use renews it.
        *plan.expires_in.lock().unwrap() = Duration::from_secs(60);
        h.plans.push(Arc::clone(&plan) as _);
        let on_plan = Arc::new(FakeClips {
            provider: Some(Provider::HiggsfieldPlan),
            ..FakeClips::default()
        });
        h.more_clips.push(Arc::clone(&on_plan) as _);
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let model = ClipModelRef::new(Provider::HiggsfieldPlan, "fake/range").unwrap();
        channel_uses(&app, &project, Some(model));

        let error = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
            .unwrap_err();
        assert!(matches!(
            error,
            SceneError::MissingKey(Provider::HiggsfieldPlan)
        ));
        assert_eq!(error.message(), Text::ScenesMissingHiggsfieldPlan);

        let tokens = bardo_domain::TokenSet::granted(
            &bardo_domain::TokenGrant {
                access_token: bardo_domain::SecretText::new("stored-access"),
                refresh_token: Some(bardo_domain::SecretText::new("stored-refresh")),
                expires_in: Duration::from_secs(60),
                scopes: Vec::new(),
            },
            std::time::SystemTime::now(),
        );
        bardo_domain::ConnectionSecrets::set_plan_session(
            &*h.connection_secrets,
            app.profile().id,
            Provider::HiggsfieldPlan,
            &bardo_domain::PlanSession::new("client-0001", tokens).unwrap(),
        )
        .unwrap();
        drop(app);
        let app = h.start();
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
                .unwrap(),
        );

        assert!(h.clips.submissions().is_empty(), "not the API's provider");
        assert_eq!(on_plan.submissions().len(), 1);
        let keys = on_plan.keys.lock().unwrap().clone();
        assert_eq!(
            keys,
            [
                "plan-access-0001",
                "plan-access-0001",
                "plan-access-0002",
                "plan-access-0002"
            ],
            "staging and submitting share a step; the status check and the \
             download the next one, on a renewed token"
        );
        let pending = plan_of(&app, &project).scenes()[0].pending_clip().cloned();
        assert_eq!(
            pending.unwrap().generation.provider,
            Provider::HiggsfieldPlan
        );
    }

    /// The app over a plan signed in with a fresh token
    /// (`stored-access`), animating with `clips` on the plan.
    fn on_the_plan(
        h: &mut Harness,
        clips: FakeClips,
    ) -> (
        Arc<crate::plans::testing::FakePlan>,
        Arc<FakeClips>,
        Bardo,
        VideoProject,
    ) {
        let plan = Arc::new(crate::plans::testing::FakePlan::default());
        h.plans.push(Arc::clone(&plan) as _);
        let clips = Arc::new(FakeClips {
            provider: Some(Provider::HiggsfieldPlan),
            ..clips
        });
        h.more_clips.push(Arc::clone(&clips) as _);
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let model = ClipModelRef::new(Provider::HiggsfieldPlan, "fake/range").unwrap();
        channel_uses(&app, &project, Some(model));
        let tokens = bardo_domain::TokenSet::granted(
            &bardo_domain::TokenGrant {
                access_token: bardo_domain::SecretText::new("stored-access"),
                refresh_token: Some(bardo_domain::SecretText::new("stored-refresh")),
                expires_in: Duration::from_secs(3_600),
                scopes: Vec::new(),
            },
            std::time::SystemTime::now(),
        );
        bardo_domain::ConnectionSecrets::set_plan_session(
            &*h.connection_secrets,
            app.profile().id,
            Provider::HiggsfieldPlan,
            &bardo_domain::PlanSession::new("client-0001", tokens).unwrap(),
        )
        .unwrap();
        drop(app);
        let app = h.start();
        (plan, clips, app, project)
    }

    #[test]
    fn a_plan_clip_whose_answer_was_lost_is_found_instead_of_paid_for_twice() {
        let mut h = Harness::new();
        let (_, clips, app, project) = on_the_plan(
            &mut h,
            FakeClips {
                no_idempotency: true,
                lost: Mutex::new(1),
                ..FakeClips::default()
            },
        );
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
                .unwrap(),
        );
        assert_eq!(*clips.sends.lock().unwrap(), 1, "sent once");
        assert_eq!(*clips.checks.lock().unwrap(), 1, "credits checked first");
        assert_eq!(*clips.lookups.lock().unwrap(), 1);
        assert_eq!(clips.submissions().len(), 1);
        assert!(plan_of(&app, &project).scenes()[0].pending_clip().is_some());
    }

    #[test]
    fn a_lost_plan_submission_that_is_not_listed_fails_the_scene_unsent_again() {
        let mut h = Harness::new();
        let (_, clips, app, project) = on_the_plan(
            &mut h,
            FakeClips {
                no_idempotency: true,
                unseen: Mutex::new(1),
                ..FakeClips::default()
            },
        );
        let job = wait_done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
                .unwrap(),
        );
        assert_eq!(job.state(), JobState::Failed);
        let failure = job.failure().unwrap();
        assert!(failure.detail.contains("library"), "{failure:?}");
        assert_eq!(*clips.sends.lock().unwrap(), 1, "never sent again");
        assert_eq!(*clips.lookups.lock().unwrap(), 1);
        let plan = plan_of(&app, &project);
        assert!(plan.scenes()[0].clip_failure().is_some());
        assert!(plan.scenes()[0].pending_clip().is_none());
    }

    #[test]
    fn a_refused_plan_token_is_renewed_once_and_the_call_made_again() {
        let mut h = Harness::new();
        let (plan, clips, app, project) = on_the_plan(
            &mut h,
            FakeClips {
                no_idempotency: true,
                refusals: Mutex::new(1),
                ..FakeClips::default()
            },
        );
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
                .unwrap(),
        );
        let refreshes = plan
            .calls()
            .into_iter()
            .filter(|call| matches!(call, crate::plans::testing::PlanCall::Refresh { .. }))
            .count();
        assert_eq!(refreshes, 1);
        let keys = clips.keys.lock().unwrap().clone();
        // Staged, checked, refused on submit; submitted again renewed.
        assert_eq!(keys[..3], ["stored-access"; 3]);
        assert!(
            keys[3..].iter().all(|key| key == "plan-access-0001"),
            "{keys:?}"
        );
        assert_eq!(*clips.sends.lock().unwrap(), 1);
    }

    #[test]
    fn a_plan_that_refuses_its_renewed_token_too_stops_the_run() {
        let mut h = Harness::new();
        let (plan, clips, app, project) = on_the_plan(
            &mut h,
            FakeClips {
                no_idempotency: true,
                refusals: Mutex::new(2),
                ..FakeClips::default()
            },
        );
        let job = wait_done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
                .unwrap(),
        );
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::KeyRejected);
        assert_eq!(plan.calls().len(), 1, "one renewal");
        assert_eq!(*clips.sends.lock().unwrap(), 0);
    }

    #[test]
    fn a_scene_animated_with_kling_goes_straight_to_kling_on_its_own_key() {
        const KLING_KEY: &str = "kling-test-key-0001";
        let mut h = Harness::new();
        let kling = KlingApi::default();
        h.more_clips.push(Arc::new(
            bardo_ai::KlingClips::with_transport(kling.clone()).with_sleeper(Arc::new(|_| {})),
        ));
        let mut app = h.start();
        let (project, drawn) = h.drawn_project(&app);
        let kling_3 = ClipModelRef::new(Provider::Kling, bardo_ai::kling::DEFAULT_MODEL).unwrap();
        assert!(
            app.clip_models()
                .iter()
                .any(|offered| offered.id == kling_3),
            "Kling's models are offered"
        );
        channel_uses(&app, &project, Some(kling_3.clone()));

        let error = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
            .unwrap_err();
        assert!(matches!(error, SceneError::MissingKey(Provider::Kling)));
        assert_eq!(error.message(), Text::ScenesMissingKlingKey);
        app.save_provider_key(Provider::Kling, KLING_KEY).unwrap();

        let view = app.scenes(project.id).unwrap().clips;
        let seconds = view.scenes[0].seconds.unwrap();
        let price = Money::from_micros(84_000 * u64::from(seconds));
        assert_eq!(
            view.scenes[0].price,
            Some(price),
            "Kling 3.0 720p at $0.084 a second"
        );

        let job = done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );

        assert!(h.clips.submissions().is_empty(), "not the other provider");
        let sent = kling.sent.lock().unwrap().clone();
        assert_eq!(sent.len(), 3, "submit, one status check, download");
        let bearer = format!("Bearer {KLING_KEY}");
        assert!(
            sent[..2]
                .iter()
                .all(|(_, key, _)| key.as_deref() == Some(bearer.as_str()))
        );
        assert_eq!(sent[2].1, None, "the CDN gets no key");
        let body: serde_json::Value = serde_json::from_slice(&sent[0].2).unwrap();
        assert_eq!(
            body["contents"][0]["text"],
            drawn.scenes()[0].prompt().as_str()
        );
        assert!(
            !body["contents"][1]["url"].as_str().unwrap().is_empty(),
            "the scene image, inline"
        );
        assert_eq!(body["settings"]["duration"], seconds);
        assert!(
            body["options"]["external_task_id"]
                .as_str()
                .unwrap()
                .starts_with("bardo-")
        );

        let plan = plan_of(&app, &project);
        let clip = plan.scenes()[0].pending_clip().unwrap().clone();
        assert_eq!(h.files.read(project.id, &clip.file).unwrap(), CLIP);
        assert_eq!(clip.generation.provider, Provider::Kling);
        assert_eq!(clip.generation.model, kling_3.model());
        let record =
            h.db.project_costs(project.id)
                .unwrap()
                .into_iter()
                .find(|record| record.purpose == CostPurpose::SceneClip)
                .unwrap();
        assert_eq!(record.provider, Provider::Kling);
        assert_eq!(record.cost, Cost::Estimated(price), "Kling quotes nothing");
        assert_eq!(record.job, Some(job.id()));
    }

    #[test]
    fn an_animated_hook_asks_kling_for_what_its_estimate_said() {
        let mut h = Harness::new();
        // Three scenes, of which only the ones that start before second ten
        // are the hook's.
        *h.speech.length.lock().unwrap() = Duration::from_secs(30);
        let kling = KlingApi::default();
        h.more_clips.push(Arc::new(
            bardo_ai::KlingClips::with_transport(kling.clone()).with_sleeper(Arc::new(|_| {})),
        ));
        let mut app = h.start();
        app.save_provider_key(Provider::Kling, "kling-test-key-0001")
            .unwrap();
        let (project, _) = h.drawn_project(&app);
        let view = app.production(project.id).unwrap();
        let left = |mode| view.estimate(mode).unwrap().remaining;
        let clips = app.scenes(project.id).unwrap().clips;
        assert!(!clips.missing.is_empty() && clips.missing.len() < clips.scenes.len());

        done(
            &app,
            app.generate_missing_clips(project.id, BudgetConsent::Confirmed)
                .unwrap(),
        );

        let sent = kling.sent.lock().unwrap().clone();
        let asked: Vec<serde_json::Value> = sent
            .iter()
            .filter(|(url, ..)| url.ends_with("/image-to-video/kling-3.0"))
            .map(|(_, _, body)| serde_json::from_slice(body).unwrap())
            .collect();
        assert_eq!(asked.len(), clips.missing.len());
        let mut seconds = 0;
        for body in &asked {
            assert_eq!(body["settings"]["resolution"], "1080p");
            let duration = body["settings"]["duration"].as_u64().unwrap();
            assert!(duration >= 3, "{duration}");
            seconds += duration;
        }
        let hook = Money::from_micros(seconds * 112_000);
        assert_eq!(
            left(ProductionMode::AnimatedHook),
            left(ProductionMode::Economy).saturating_add(hook)
        );
        let paid =
            h.db.project_costs(project.id)
                .unwrap()
                .into_iter()
                .filter(|record| record.purpose == CostPurpose::SceneClip)
                .fold(Money::ZERO, |sum, record| match record.cost {
                    Cost::Estimated(cost) => sum.saturating_add(cost),
                    other => panic!("{other:?}"),
                });
        assert_eq!(paid, hook);
    }

    /// ModelArk's API as documented: a task that succeeded on the first
    /// check, and its clip (#679).
    #[derive(Default, Clone)]
    struct ModelArkApi {
        sent: Arc<std::sync::Mutex<Vec<Sent>>>,
    }

    impl bardo_ai::http::Transport for ModelArkApi {
        fn send(
            &self,
            request: &bardo_ai::http::HttpRequest,
        ) -> Result<bardo_ai::http::HttpResponse, bardo_ai::http::TransportError> {
            self.sent.lock().unwrap().push((
                request.url.clone(),
                request.header_value("authorization").map(str::to_owned),
                request.body.clone().unwrap_or_default(),
            ));
            const TASKS: &str =
                "https://ark.ap-southeast.bytepluses.com/api/v3/contents/generations/tasks";
            const VIDEO: &str = "https://ark-content.example/cgt-7001.mp4";
            let body = if request.url == TASKS {
                serde_json::json!({ "id": "cgt-7001" }).to_string()
            } else if request.url == format!("{TASKS}/cgt-7001") {
                serde_json::json!({
                    "id": "cgt-7001",
                    "status": "succeeded",
                    "content": { "video_url": VIDEO },
                })
                .to_string()
            } else if request.url == VIDEO {
                String::from_utf8(CLIP.to_vec()).unwrap()
            } else {
                return Ok(bardo_ai::http::HttpResponse::new(404, "{}"));
            };
            Ok(bardo_ai::http::HttpResponse::new(200, body))
        }
    }

    #[test]
    fn a_scene_animated_with_seedance_goes_straight_to_byteplus_on_its_key() {
        const API_KEY: &str = "0b6c2f6e-5a1d-4f3e-9d2a-7c8b9e0f1a2b";
        let mut h = Harness::new();
        let modelark = ModelArkApi::default();
        h.more_clips.push(Arc::new(
            bardo_ai::BytePlusClips::with_transport(modelark.clone())
                .with_sleeper(Arc::new(|_| {})),
        ));
        let mut app = h.start();
        let (project, _) = h.drawn_project(&app);
        let flash = ClipModelRef::new(Provider::BytePlus, "seedance-2-5-flash/720p").unwrap();
        assert!(
            app.clip_models().iter().any(|offered| offered.id == flash),
            "BytePlus's models are offered"
        );
        assert_ne!(
            app.clip_models()[0].id.provider(),
            Provider::BytePlus,
            "a provider with a key comes first, BytePlus last of all"
        );
        channel_uses(&app, &project, Some(flash.clone()));

        let error = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
            .unwrap_err();
        assert!(matches!(error, SceneError::MissingKey(Provider::BytePlus)));
        assert_eq!(error.message(), Text::ScenesMissingBytePlusKey);
        app.save_byteplus_key(
            API_KEY,
            "AKLTNjA0ZTVkMmY0YmQ2",
            "TVRWa1pUVTBNRGM9Pz8+/abc=",
            "bardo-takes",
            "ap-southeast-1",
        )
        .unwrap();

        let view = app.scenes(project.id).unwrap().clips;
        let seconds = view.scenes[0].seconds.unwrap();
        let price = Money::from_micros(151_200 * u64::from(seconds));
        assert_eq!(
            view.scenes[0].price,
            Some(price),
            "Seedance 2.5 Flash 720p at $0.1512 a second"
        );

        let job = done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );

        assert!(h.clips.submissions().is_empty(), "not the other provider");
        let sent = modelark.sent.lock().unwrap().clone();
        assert_eq!(sent.len(), 3, "submit, one status check, download");
        let bearer = format!("Bearer {API_KEY}");
        assert!(
            sent[..2]
                .iter()
                .all(|(_, key, _)| key.as_deref() == Some(bearer.as_str())),
            "only the ModelArk key"
        );
        assert_eq!(sent[2].1, None, "the download gets no key");
        let body: serde_json::Value = serde_json::from_slice(&sent[0].2).unwrap();
        assert_eq!(body["model"], "dreamina-seedance-2-5-flash-261115");
        assert_eq!(body["content"][1]["role"], "first_frame");
        assert!(
            body["content"][1]["image_url"]["url"]
                .as_str()
                .unwrap()
                .starts_with("data:image/"),
            "the scene image, inline"
        );
        assert_eq!(body["duration"], seconds);
        assert!(body["seed"].as_u64().is_some());

        let plan = plan_of(&app, &project);
        let clip = plan.scenes()[0].pending_clip().unwrap().clone();
        assert_eq!(h.files.read(project.id, &clip.file).unwrap(), CLIP);
        assert_eq!(clip.generation.provider, Provider::BytePlus);
        assert_eq!(clip.generation.model, flash.model());
        let record =
            h.db.project_costs(project.id)
                .unwrap()
                .into_iter()
                .find(|record| record.purpose == CostPurpose::SceneClip)
                .unwrap();
        assert_eq!(record.provider, Provider::BytePlus);
        assert_eq!(
            record.cost,
            Cost::Estimated(price),
            "ModelArk quotes nothing"
        );
        assert_eq!(record.job, Some(job.id()));
    }

    #[test]
    fn a_byteplus_key_alone_never_makes_seedance_a_channels_default() {
        let mut h = Harness::new();
        h.more_clips.push(Arc::new(bardo_ai::BytePlusClips::new()));
        let mut app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_uses(&app, &project, None);
        app.remove_provider_key(Provider::Higgsfield).unwrap();
        app.remove_provider_key(Provider::Gemini).unwrap();
        app.save_byteplus_key(
            "0b6c2f6e-5a1d-4f3e-9d2a-7c8b9e0f1a2b",
            "AKLTNjA0ZTVkMmY0YmQ2",
            "TVRWa1pUVTBNRGM9Pz8+/abc=",
            "bardo-takes",
            "ap-southeast-1",
        )
        .unwrap();
        let model = app
            .channel_clip_model(&app.clip_models(), &project)
            .unwrap()
            .unwrap();
        assert_ne!(
            model.id.provider(),
            Provider::BytePlus,
            "saved for takes, the key does not pick the clips' model"
        );
        assert_eq!(
            app.clip_models().last().map(|model| model.id.provider()),
            Some(Provider::BytePlus)
        );
    }

    #[test]
    fn the_channel_model_applies_unless_the_scene_picks_its_own() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_uses(&app, &project, Some(model("fake/choices")));
        app.set_scene_clip_model(project.id, 1, Some(model("fake/range")))
            .unwrap();
        assert!(matches!(
            app.set_scene_clip_model(project.id, 2, Some(model("retired/model"))),
            Err(SceneError::ClipModelNotOffered)
        ));

        let view = app.scenes(project.id).unwrap().clips;
        let models: Vec<_> = view
            .scenes
            .iter()
            .map(|scene| scene.model.as_ref().unwrap().id.model().to_owned())
            .collect();
        assert_eq!(models, ["fake/choices", "fake/range", "fake/choices"]);
        assert_eq!(view.missing, [0, 1, 2]);
        done(
            &app,
            app.generate_missing_clips(project.id, BudgetConsent::Ask)
                .unwrap(),
        );

        let sent = h.clips.submissions();
        let sent: Vec<_> = sent.iter().map(|r| (r.model.as_str(), r.seconds)).collect();
        assert!(matches!(sent[0], ("fake/choices", 5 | 10)));
        assert_eq!(sent[1].0, "fake/range");
        assert!(matches!(sent[2], ("fake/choices", 5 | 10)));
        let plan = plan_of(&app, &project);
        assert!(plan.scenes().iter().all(|s| s.pending_clip().is_some()));
        assert!(matches!(
            app.generate_missing_clips(project.id, BudgetConsent::Ask),
            Err(SceneError::NothingToAnimate)
        ));

        // Back to the channel's model.
        let plan = app.set_scene_clip_model(project.id, 1, None).unwrap();
        assert_eq!(plan.scenes()[1].clip_model(), None);
    }

    /// Gives the plan's scenes these lengths, back to back, as a
    /// narration of ordinary pace would (the fake one speaks each scene in
    /// under a second).
    pub(crate) fn scenes_last(
        h: &Harness,
        app: &Bardo,
        project: &VideoProject,
        millis: &[u64],
    ) -> ScenePlan {
        let mut plan = plan_of(app, project);
        let mut start = Duration::ZERO;
        for (index, &millis) in millis.iter().enumerate() {
            let scene = plan.scene_mut(index, SystemTime::now()).unwrap();
            scene.start = start;
            start += Duration::from_millis(millis);
            scene.end = start;
        }
        h.db.save_scene_plan(&plan).unwrap();
        plan
    }

    fn channel_fits(app: &Bardo, project: &VideoProject, fit: ClipFit, percent: u32) {
        let channel = app
            .channels()
            .unwrap()
            .into_iter()
            .find(|channel| Some(channel.id) == project.channel)
            .unwrap();
        app.update_channel(
            channel.id,
            ChannelDraft {
                clip_fit: fit,
                stretch_limit: StretchLimit::new(percent),
                research_depth: None,
                ..ChannelDraft::from(&channel.details)
            },
        )
        .unwrap();
    }

    #[test]
    fn a_scene_a_little_over_a_length_pays_for_it_and_its_clip_is_stretched() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_uses(&app, &project, Some(model("fake/choices")));
        scenes_last(&h, &app, &project, &[6_500, 8_000, 4_000]);
        app.save_rate(Provider::Higgsfield, "fake/", Meter::VideoSeconds, "0.10")
            .unwrap();

        let view = app.scenes(project.id).unwrap().clips;
        assert_eq!(view.stretch, Some(StretchLimit::DEFAULT));
        let asked: Vec<_> = view
            .scenes
            .iter()
            .map(|scene| (scene.seconds.unwrap(), scene.stretched))
            .collect();
        // 6.5 s plays a 5 s clip slowed; 8 s is past what 5 s stretches
        // to and 4 s fits in 5.
        assert_eq!(asked, [(5, true), (10, false), (5, false)]);
        assert_eq!(view.scenes[0].price, Some(Money::from_cents(50)));
        assert_eq!(
            view.missing_estimate.as_ref().unwrap().total(),
            Money::from_cents(200),
            "20 seconds of clips, where covering every scene buys 25"
        );

        done(
            &app,
            app.generate_missing_clips(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let sent: Vec<_> = h.clips.submissions().iter().map(|r| r.seconds).collect();
        assert_eq!(sent, [5, 10, 5]);
        let plan = plan_of(&app, &project);
        let clips: Vec<_> = plan
            .scenes()
            .iter()
            .map(|scene| scene.pending_clip().unwrap())
            .map(|clip| (clip.seconds, clip.stretch))
            .collect();
        assert_eq!(
            clips,
            [(5, Some(StretchLimit::DEFAULT)), (10, None), (5, None)]
        );
        assert_eq!(
            plan.scenes()[0]
                .pending_clip()
                .unwrap()
                .generation
                .instructions,
            format!(
                "Image to video, 5 s (played slowed to fit the scene), from {}",
                plan.scenes()[0].image().unwrap().file
            )
        );
        let recorded: u64 =
            h.db.project_costs(project.id)
                .unwrap()
                .into_iter()
                .filter(|record| record.purpose == CostPurpose::SceneClip)
                .map(|record| record.usage.video_seconds)
                .sum();
        assert_eq!(recorded, 20, "what is recorded is what was estimated");
    }

    #[test]
    fn the_editor_plays_a_stretched_clip_over_its_scene_and_the_others_as_made() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_uses(&app, &project, Some(model("fake/choices")));
        scenes_last(&h, &app, &project, &[6_500, 8_000, 4_000]);
        done(
            &app,
            app.generate_missing_clips(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        for index in 0..3 {
            app.accept_scene_clip(project.id, index).unwrap();
        }

        let editor = app.open_editor(project.id).unwrap();
        let view = editor.view();
        let slowed: Vec<_> = view.clips.iter().map(|clip| clip.slowed).collect();
        // Five seconds of clip over the scene's 6.5 and the half second a
        // transition out of it may show: as far as 40% goes.
        let over_its_scene = crate::SlowedClip {
            recorded: Duration::from_secs(5),
            played: Duration::from_secs(7),
        };
        assert_eq!(slowed, [Some(over_its_scene), None, None]);
        // The cut gives each clip its scene's time, so the narration
        // stays in sync; what plays it reads the first one's file slower.
        let plan = editor.preview_plan().unwrap();
        assert_eq!(plan.video[0].duration, Duration::from_millis(6_500));
        assert_eq!(
            plan.video[0].slowed.map(|s| (s.recorded, s.played)),
            Some((Duration::from_secs(5), Duration::from_secs(7)))
        );
        assert!(plan.video[1..].iter().all(|clip| clip.slowed.is_none()));
    }

    #[test]
    fn a_channel_that_covers_every_scene_asks_for_the_longer_clip() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_uses(&app, &project, Some(model("fake/choices")));
        channel_fits(&app, &project, ClipFit::Cover, 40);
        scenes_last(&h, &app, &project, &[6_500, 8_000, 4_000]);

        let view = app.scenes(project.id).unwrap().clips;
        assert_eq!(view.stretch, None);
        let asked: Vec<_> = view
            .scenes
            .iter()
            .map(|scene| (scene.seconds.unwrap(), scene.stretched))
            .collect();
        assert_eq!(asked, [(10, false), (10, false), (5, false)]);

        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        assert_eq!(h.clips.submissions()[0].seconds, 10);
        let plan = plan_of(&app, &project);
        assert_eq!(plan.scenes()[0].pending_clip().unwrap().stretch, None);
    }

    #[test]
    fn the_channel_says_how_far_a_clip_stretches() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_uses(&app, &project, Some(model("fake/choices")));
        scenes_last(&h, &app, &project, &[6_500, 8_000, 4_000]);
        let asked = |app: &Bardo| -> Vec<(u32, bool)> {
            let view = app.scenes(project.id).unwrap().clips;
            view.scenes
                .iter()
                .map(|scene| (scene.seconds.unwrap(), scene.stretched))
                .collect()
        };

        // At 20%, five seconds cover six: 6.5 pays for ten again.
        channel_fits(&app, &project, ClipFit::Stretch, 20);
        assert_eq!(asked(&app), [(10, false), (10, false), (5, false)]);
        // At 60%, five seconds cover eight.
        channel_fits(&app, &project, ClipFit::Stretch, 60);
        assert_eq!(asked(&app), [(5, true), (5, true), (5, false)]);

        done(
            &app,
            app.generate_scene_clip(project.id, 1, BudgetConsent::Ask)
                .unwrap(),
        );
        assert_eq!(h.clips.submissions()[0].seconds, 5);
        let clip = plan_of(&app, &project).scenes()[1]
            .pending_clip()
            .unwrap()
            .clone();
        assert_eq!(clip.stretch, Some(StretchLimit::new(60)));
        // It plays over its whole scene, as far as its own 60% goes,
        // whatever the channel says later.
        channel_fits(&app, &project, ClipFit::Stretch, 20);
        assert_eq!(
            clip.played_over(Duration::from_secs(8)),
            Duration::from_secs(8)
        );
    }

    #[test]
    fn a_clip_job_keeps_the_fit_it_was_queued_with() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        channel_uses(&app, &project, Some(model("fake/choices")));
        scenes_last(&h, &app, &project, &[6_500, 8_000, 4_000]);
        // Queued while the channel stretches and held at the provider's
        // door: what the budget was checked against is what is asked for.
        *h.clips.submit_failure.lock().unwrap() = Some(ProviderFailure::new(
            ProviderFailureKind::Rejected,
            "invalid credentials",
        ));
        let job = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Ask)
            .unwrap();
        wait_done(&app, job);
        channel_fits(&app, &project, ClipFit::Cover, 40);
        *h.clips.submit_failure.lock().unwrap() = None;
        app.retry_job(job).unwrap();
        done(&app, job);
        assert_eq!(h.clips.submissions().last().unwrap().seconds, 5);
        assert_eq!(
            plan_of(&app, &project).scenes()[0]
                .pending_clip()
                .unwrap()
                .stretch,
            Some(StretchLimit::DEFAULT)
        );

        // A job queued before clips were stretched covers its scenes.
        let before: ClipsPayload =
            serde_json::from_str(r#"{"project": "p", "plan": "s", "scenes": []}"#).unwrap();
        assert_eq!(before.stretch(), None);
    }

    #[test]
    fn a_restart_while_a_clip_is_made_polls_the_same_request() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.hold(true);
        let id = app
            .generate_scene_clip(project.id, 2, BudgetConsent::Ask)
            .unwrap();
        wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
        drop(app);

        h.clips.hold(false);
        let app = h.start();
        done(&app, id);

        assert_eq!(h.clips.submissions().len(), 1, "submitted once");
        assert_eq!(h.clips.staged.lock().unwrap().len(), 1, "staged once");
        let polls = h.clips.polls.lock().unwrap().clone();
        assert!(polls.iter().all(|request| request == "req-0"));
        assert!(plan_of(&app, &project).scenes()[2].pending_clip().is_some());
    }

    /// The app with `clips` as a second video provider (in Kling's place)
    /// that starts, and charges for, a new clip every time it is sent a
    /// submission, and a drawn project whose channel animates with it.
    fn charged_on_every_send(
        h: &mut Harness,
        clips: FakeClips,
    ) -> (Arc<FakeClips>, Bardo, VideoProject) {
        let clips = Arc::new(FakeClips {
            provider: Some(Provider::Kling),
            no_idempotency: true,
            ..clips
        });
        h.more_clips.push(Arc::clone(&clips) as _);
        let mut app = h.start();
        app.save_provider_key(Provider::Kling, "kling-test-key-0001")
            .unwrap();
        let (project, _) = h.drawn_project(&app);
        let model = ClipModelRef::new(Provider::Kling, "fake/range").unwrap();
        channel_uses(&app, &project, Some(model));
        (clips, app, project)
    }

    /// Waits for a cancelled job's handler to return.
    fn returned(app: &Bardo, id: JobId) {
        let deadline = Instant::now() + PATIENCE;
        while app.job_runs_here(id) {
            assert!(Instant::now() < deadline, "the handler never returned");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn sends(clips: &FakeClips) -> u32 {
        *clips.sends.lock().unwrap()
    }

    fn clips_in_costs(h: &Harness, project: &VideoProject) -> usize {
        h.db.project_costs(project.id)
            .unwrap()
            .into_iter()
            .filter(|record| record.purpose == CostPurpose::SceneClip)
            .count()
    }

    /// A harness whose app, when closing, waits for its handlers however
    /// slow the machine is.
    fn closing_patiently() -> Harness {
        Harness {
            closing_wait: Some(PATIENCE),
            ..Harness::new()
        }
    }

    /// Closes the app, and lets the call held open go on once the app has
    /// told its jobs to stop.
    fn close_with_a_call_open(app: Bardo, clips: &Arc<FakeClips>) {
        let resumer = {
            let (clips, queue) = (Arc::clone(clips), app.queue_probe());
            std::thread::spawn(move || {
                while !queue.closing() {
                    std::thread::sleep(Duration::from_millis(1));
                }
                clips.resume();
            })
        };
        drop(app);
        resumer.join().unwrap();
    }

    #[test]
    fn a_job_cancelled_while_an_image_is_handed_over_sends_no_clip() {
        let mut h = Harness::new();
        let (clips, app, project) = charged_on_every_send(&mut h, FakeClips::default());
        clips.pause_at(ClipCall::StageImage);
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
            .unwrap();
        wait_for(&clips, FakeClips::paused);

        app.cancel_job(id).unwrap();
        clips.resume();
        returned(&app, id);

        assert_eq!(sends(&clips), 0, "a cancelled job still sent a clip");
        assert_eq!(clips_in_costs(&h, &project), 0);

        // Started again by hand, it sends the clip once, with the image the
        // cancelled run handed over.
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(sends(&clips), 1);
        assert_eq!(clips.staged.lock().unwrap().len(), 1, "handed over once");
        assert_eq!(clips_in_costs(&h, &project), 1);
        assert!(plan_of(&app, &project).scenes()[0].pending_clip().is_some());
    }

    #[test]
    fn a_job_cancelled_while_an_image_is_handed_over_sends_no_clip_with_a_submission_id_either() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.pause_at(ClipCall::StageImage);
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Ask)
            .unwrap();
        wait_for(&h.clips, FakeClips::paused);

        app.cancel_job(id).unwrap();
        h.clips.resume();
        returned(&app, id);
        assert_eq!(sends(&h.clips), 0, "a cancelled job still sent a clip");

        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(sends(&h.clips), 1);
        assert_eq!(h.clips.staged.lock().unwrap().len(), 1, "handed over once");
        assert!(plan_of(&app, &project).scenes()[0].pending_clip().is_some());
    }

    #[test]
    fn a_clip_sent_as_its_job_is_cancelled_is_kept_for_the_retry() {
        let mut h = Harness::new();
        let (clips, app, project) = charged_on_every_send(&mut h, FakeClips::default());
        clips.pause_at(ClipCall::Submit);
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
            .unwrap();
        wait_for(&clips, FakeClips::paused);

        // The submission is on its way: the provider starts the clip.
        app.cancel_job(id).unwrap();
        clips.resume();
        returned(&app, id);

        let cancelled = wait_done(&app, id);
        assert_eq!(cancelled.state(), JobState::Cancelled);
        let kept = cancelled.external_handle().expect("the request is kept");
        assert!(kept.contains("req-0"), "{kept}");
        assert_eq!(
            clips_in_costs(&h, &project),
            1,
            "it is being made, and billed"
        );

        // The retry asks for that clip instead of paying for another.
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(sends(&clips), 1, "the scene was sent, and paid for, twice");
        assert_eq!(clips.submissions().len(), 1);
        assert_eq!(*clips.lookups.lock().unwrap(), 0, "nothing to look for");
        assert_eq!(clips_in_costs(&h, &project), 1);
        assert!(plan_of(&app, &project).scenes()[0].pending_clip().is_some());
    }

    #[test]
    fn closing_while_an_image_is_handed_over_sends_the_clip_once_after_the_restart() {
        let mut h = closing_patiently();
        let (clips, app, project) = charged_on_every_send(&mut h, FakeClips::default());
        clips.pause_at(ClipCall::StageImage);
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
            .unwrap();
        wait_for(&clips, FakeClips::paused);

        close_with_a_call_open(app, &clips);
        assert_eq!(sends(&clips), 0, "a closing app still sent a clip");

        let app = h.start();
        done(&app, id);
        assert_eq!(sends(&clips), 1);
        assert_eq!(clips.staged.lock().unwrap().len(), 1, "handed over once");
        assert_eq!(clips_in_costs(&h, &project), 1);
        assert!(plan_of(&app, &project).scenes()[0].pending_clip().is_some());
    }

    #[test]
    fn a_clip_sent_as_the_app_closes_is_kept_for_the_next_start() {
        let mut h = closing_patiently();
        let (clips, app, project) = charged_on_every_send(&mut h, FakeClips::default());
        clips.pause_at(ClipCall::Submit);
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
            .unwrap();
        wait_for(&clips, FakeClips::paused);

        close_with_a_call_open(app, &clips);

        let app = h.start();
        done(&app, id);
        assert_eq!(sends(&clips), 1, "the scene was sent, and paid for, twice");
        assert_eq!(clips.submissions().len(), 1);
        assert_eq!(*clips.lookups.lock().unwrap(), 0, "nothing to look for");
        assert_eq!(clips_in_costs(&h, &project), 1);
        assert!(plan_of(&app, &project).scenes()[0].pending_clip().is_some());
    }

    #[test]
    fn a_run_refused_its_save_after_the_app_closed_sends_no_clip() {
        let mut h = Harness {
            closing_wait: Some(Duration::from_millis(20)),
            ..Harness::new()
        };
        let (clips, app, project) = charged_on_every_send(&mut h, FakeClips::default());
        clips.pause_at(ClipCall::StageImage);
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
            .unwrap();
        wait_for(&clips, FakeClips::paused);

        // The app closes without the run, whose upload ends only later:
        // its note of the staged image is refused, so it stops there.
        let closed = app.queue_probe();
        drop(app);
        clips.resume();
        wait_for(&clips, |_| !closed.runs(id));
        assert_eq!(sends(&clips), 0, "the run that lost its job still paid");

        // The next start runs the job from what was saved: nothing staged.
        let app = h.start();
        done(&app, id);
        assert_eq!(sends(&clips), 1);
        assert_eq!(clips.staged.lock().unwrap().len(), 2, "handed over again");
        assert_eq!(clips_in_costs(&h, &project), 1);
    }

    /// `charged_on_every_send`, with a provider that cannot list what it
    /// started either (as Google's video API).
    fn sent_blind(h: &mut Harness, clips: FakeClips) -> (Arc<FakeClips>, Bardo, VideoProject) {
        charged_on_every_send(
            h,
            FakeClips {
                no_lookup: true,
                ..clips
            },
        )
    }

    #[test]
    fn a_lost_answer_nobody_can_look_for_ends_the_scene_at_once() {
        let mut h = Harness::new();
        let (clips, app, project) = sent_blind(
            &mut h,
            FakeClips {
                lost: Mutex::new(1),
                ..FakeClips::default()
            },
        );
        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Confirmed)
            .unwrap();
        let job = wait_done(&app, id);

        // Scene 0 may have started; the others are made as usual.
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.attempts(), 1, "the queue went again by itself");
        let failure = job.failure().unwrap();
        assert_eq!(failure.kind, JobFailureKind::AnswerLost);
        assert!(
            failure.detail.contains("1 of 3 clips") && failure.detail.contains("may have"),
            "{failure:?}"
        );
        assert_eq!(sends(&clips), 3, "each scene once");
        assert_eq!(*clips.lookups.lock().unwrap(), 0, "nowhere to look");
        assert_eq!(
            clips_in_costs(&h, &project),
            3,
            "the one that may have been made counts too"
        );
        let plan = plan_of(&app, &project);
        assert!(plan.scenes()[0].clip_failure().is_some());
        assert!(
            plan.scenes()[1..]
                .iter()
                .all(|s| s.pending_clip().is_some())
        );

        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(sends(&clips), 4, "scene 0, asked for again");
        assert_eq!(clips_in_costs(&h, &project), 4);
    }

    #[test]
    fn a_run_cut_while_sending_what_nobody_can_look_for_does_not_send_it_again() {
        let mut h = Harness {
            closing_wait: Some(Duration::from_millis(20)),
            ..Harness::new()
        };
        let (clips, app, project) = sent_blind(&mut h, FakeClips::default());
        clips.pause_at(ClipCall::Submit);
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
            .unwrap();
        wait_for(&clips, FakeClips::paused);

        // The app goes away with the submission on its way: the next start
        // finds the note that it was sent, and no answer.
        let closed = app.queue_probe();
        drop(app);
        let app = h.start();
        let job = wait_done(&app, id);

        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::AnswerLost);
        assert_eq!(sends(&clips), 1, "sent again without knowing");
        assert_eq!(clips_in_costs(&h, &project), 1, "it may have been billed");
        assert!(plan_of(&app, &project).scenes()[0].clip_failure().is_some());

        // The run that lost its job ends without leaving anything.
        clips.resume();
        wait_for(&clips, |_| !closed.runs(id));
        assert_eq!(clips_in_costs(&h, &project), 1);
        assert!(plan_of(&app, &project).scenes()[0].pending_clip().is_none());
    }

    #[test]
    fn a_clip_is_in_costs_from_the_moment_its_provider_accepts_it() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let before = app.production(project.id).unwrap().spent;
        *h.clips.quote.lock().unwrap() = Some(Money::from_micros(250_000));
        h.clips.hold(true);

        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Ask)
            .unwrap();
        wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());

        // Still being made, and already counted: Costs, and with it the
        // video's cap and the budgets, see work in flight.
        assert_eq!(clips_in_costs(&h, &project), 1);
        let spent = app.production(project.id).unwrap().spent;
        assert_eq!(spent, before.saturating_add(Money::from_micros(250_000)));

        h.clips.hold(false);
        done(&app, id);
        assert_eq!(clips_in_costs(&h, &project), 1, "recorded once");
        assert_eq!(app.production(project.id).unwrap().spent, spent);
    }

    #[test]
    fn the_clips_of_a_cancelled_run_stay_in_costs() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.hold(true);
        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Confirmed)
            .unwrap();
        wait_for(&h.clips, |clips| {
            clips.submissions().len() == 3 && clips.polls.lock().unwrap().len() >= 3
        });

        // The provider goes on making, and billing, the three clips.
        app.cancel_job(id).unwrap();
        returned(&app, id);
        assert_eq!(clips_in_costs(&h, &project), 3);

        // Picked up again, they are not counted a second time.
        h.clips.hold(false);
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(h.clips.submissions().len(), 3);
        assert_eq!(clips_in_costs(&h, &project), 3);
    }

    /// Every scene's clip sent and being made, at a provider that cancels
    /// the ones whose prompt has none of the words `started` (#291).
    fn all_sent(h: &Harness, app: &Bardo, started: &[&str]) -> (VideoProject, JobId) {
        let (project, _) = h.drawn_project(app);
        h.clips.cancel_unless(started);
        h.clips.hold(true);
        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Confirmed)
            .unwrap();
        wait_for(&h.clips, |clips| {
            clips.submissions().len() == 3 && clips.polls.lock().unwrap().len() >= 3
        });
        (project, id)
    }

    #[test]
    fn cancelling_a_job_cancels_its_queued_requests_and_they_cost_nothing() {
        let h = Harness::new();
        let app = h.start();
        let (project, id) = all_sent(&h, &app, &[]);
        assert_eq!(clips_in_costs(&h, &project), 3);
        assert_eq!(
            app.clips_sent(id),
            Some(ClipsSent {
                sent: 3,
                cancellable: 3
            })
        );

        app.cancel_job(id).unwrap();
        returned(&app, id);
        assert_eq!(h.clips.cancel_asks(), ["req-0", "req-1", "req-2"]);
        assert_eq!(clips_in_costs(&h, &project), 0, "none is made or billed");
        assert_eq!(wait_done(&app, id).state(), JobState::Cancelled);
        assert_eq!(app.clips_sent(id), None);

        // Nothing is left to ask about: a retry sends each scene anew.
        h.clips.hold(false);
        app.retry_job_with(id, BudgetConsent::Confirmed).unwrap();
        done(&app, id);
        assert_eq!(h.clips.submissions().len(), 6);
        assert_eq!(clips_in_costs(&h, &project), 3);
        let plan = plan_of(&app, &project);
        assert!(plan.scenes().iter().all(|s| s.pending_clip().is_some()));
    }

    #[test]
    fn a_request_too_late_to_cancel_keeps_its_cost_and_is_picked_up_by_the_retry() {
        let h = Harness::new();
        let app = h.start();
        let (project, id) = all_sent(&h, &app, &["launch pad"]);

        app.cancel_job(id).unwrap();
        returned(&app, id);
        assert_eq!(h.clips.cancel_asks().len(), 3);
        assert_eq!(clips_in_costs(&h, &project), 1, "the one being made");

        h.clips.polls.lock().unwrap().clear();
        h.clips.hold(false);
        app.retry_job_with(id, BudgetConsent::Confirmed).unwrap();
        done(&app, id);
        assert_eq!(h.clips.submissions().len(), 5, "scene 0 is not sent again");
        assert!(h.clips.polls.lock().unwrap().contains(&"req-0".to_owned()));
        assert_eq!(clips_in_costs(&h, &project), 3);
    }

    #[test]
    fn a_provider_that_does_not_answer_a_cancel_is_asked_once_and_nothing_is_forgotten() {
        let h = Harness::new();
        let app = h.start();
        let (project, id) = all_sent(&h, &app, &[]);
        *h.clips.cancel_failure.lock().unwrap() = Some(ProviderFailure::new(
            ProviderFailureKind::ProviderDown,
            "HTTP 503",
        ));

        app.cancel_job(id).unwrap();
        returned(&app, id);
        assert_eq!(h.clips.cancel_asks().len(), 1);
        assert_eq!(clips_in_costs(&h, &project), 3);

        h.clips.hold(false);
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(h.clips.submissions().len(), 3);
        assert_eq!(clips_in_costs(&h, &project), 3);
    }

    #[test]
    fn a_job_cancelled_while_it_waits_to_retry_cancels_what_it_sent() {
        let h = Harness {
            retry_delay: Some(Duration::from_secs(600)),
            ..Harness::new()
        };
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.cancel_unless(&[]);
        *h.clips.status_outages.lock().unwrap() = 1_000;
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Ask)
            .unwrap();
        crate::testing::arriving::wait_until("the job waits to retry", || {
            let job = app.jobs().into_iter().find(|job| job.id() == id).unwrap();
            job.retry_at().is_some() && !app.job_runs_here(id)
        });
        assert_eq!(app.clips_sent(id).unwrap().sent, 1);
        let polls = h.clips.polls.lock().unwrap().len();

        app.cancel_job(id).unwrap();
        returned(&app, id);
        assert_eq!(h.clips.cancel_asks(), ["req-0"]);
        assert_eq!(h.clips.polls.lock().unwrap().len(), polls, "only cancelled");
        assert_eq!(clips_in_costs(&h, &project), 0);
        let job = app.jobs().into_iter().find(|job| job.id() == id).unwrap();
        assert_eq!(job.state(), JobState::Cancelled);
    }

    #[test]
    fn a_clip_sent_as_its_job_is_cancelled_is_cancelled_at_the_provider() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.cancel_unless(&[]);
        h.clips.pause_at(ClipCall::Submit);
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Ask)
            .unwrap();
        wait_for(&h.clips, FakeClips::paused);
        // On its way, with no request to name yet: nothing says that it
        // can be cancelled.
        assert_eq!(
            app.clips_sent(id),
            Some(ClipsSent {
                sent: 1,
                cancellable: 0
            })
        );

        app.cancel_job(id).unwrap();
        h.clips.resume();
        returned(&app, id);
        assert_eq!(h.clips.cancel_asks(), ["req-0"]);
        assert_eq!(clips_in_costs(&h, &project), 0);
    }

    #[test]
    fn a_retry_while_the_cancels_go_out_keeps_the_requests_not_asked_about() {
        let h = Harness::new();
        let app = h.start();
        let (project, id) = all_sent(&h, &app, &[]);
        h.clips.pause_at(ClipCall::Cancel);
        app.cancel_job(id).unwrap();
        wait_for(&h.clips, FakeClips::paused);

        app.retry_job_with(id, BudgetConsent::Confirmed).unwrap();
        h.clips.hold(false);
        h.clips.resume();
        done(&app, id);
        assert_eq!(h.clips.cancel_asks(), ["req-0"], "the others go on");
        assert_eq!(h.clips.submissions().len(), 4, "only scene 0 is sent again");
        assert_eq!(clips_in_costs(&h, &project), 3);
        let plan = plan_of(&app, &project);
        assert!(plan.scenes().iter().all(|s| s.pending_clip().is_some()));
    }

    #[test]
    fn a_run_that_ends_without_a_cancel_cancels_nothing() {
        let h = Harness::new();
        let app = h.start();
        let (project, id) = all_sent(&h, &app, &[]);
        drop(app);
        assert!(
            h.clips.cancel_asks().is_empty(),
            "closing is not cancelling"
        );

        h.clips.hold(false);
        let app = h.start();
        done(&app, id);
        assert!(h.clips.cancel_asks().is_empty());
        assert_eq!(clips_in_costs(&h, &project), 3);
    }

    #[test]
    fn a_provider_that_cancels_none_is_not_asked_and_the_question_says_so() {
        let h = Harness::new();
        let app = h.start();
        let (project, id) = all_sent(&h, &app, &[]);
        h.clips
            .cancels
            .store(false, std::sync::atomic::Ordering::SeqCst);
        let sent = app.clips_sent(id).unwrap();
        assert_eq!((sent.sent, sent.cancellable), (3, 0));
        let text = app.clips_sent_text(sent);
        assert!(
            text.contains(": 3.") && text.contains("cannot cancel"),
            "{text}"
        );

        app.cancel_job(id).unwrap();
        returned(&app, id);
        assert!(h.clips.cancel_asks().is_empty());
        assert_eq!(clips_in_costs(&h, &project), 3);
    }

    #[test]
    fn the_cancel_question_tells_what_can_still_be_cancelled() {
        let h = Harness::new();
        let app = h.start();
        let all = app.clips_sent_text(ClipsSent {
            sent: 2,
            cancellable: 2,
        });
        assert!(
            all.contains(": 2.") && all.contains("cost nothing"),
            "{all}"
        );
        let some = app.clips_sent_text(ClipsSent {
            sent: 5,
            cancellable: 3,
        });
        assert!(some.contains(": 5 (cannot be cancelled: 2)"), "{some}");
        assert_eq!(app.clips_sent(JobId::new()), None);
    }

    #[test]
    fn a_clip_being_made_across_a_restart_is_in_costs_once() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.hold(true);
        let id = app
            .generate_scene_clip(project.id, 1, BudgetConsent::Ask)
            .unwrap();
        wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
        drop(app);
        assert_eq!(clips_in_costs(&h, &project), 1);

        h.clips.hold(false);
        let app = h.start();
        done(&app, id);
        assert_eq!(clips_in_costs(&h, &project), 1);
    }

    #[test]
    fn a_clip_submitted_before_costs_were_recorded_on_acceptance_is_recorded_on_resume() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.hold(true);
        let id = app
            .generate_scene_clip(project.id, 1, BudgetConsent::Ask)
            .unwrap();
        wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
        drop(app);
        // As an earlier version left it: the request saved, no cost yet.
        let mut job = bardo_domain::JobRepository::job(&*h.db, id)
            .unwrap()
            .unwrap();
        let mut state: ClipsState = parse(job.external_handle().unwrap()).unwrap();
        let record = state.scenes[0].cost.take().expect("a cost record");
        h.db.remove_cost(crate::scenes::id(&record).unwrap())
            .unwrap();
        job.record_external_handle(to_json(&state)).unwrap();
        bardo_domain::JobRepository::save(&*h.db, &job).unwrap();
        assert_eq!(clips_in_costs(&h, &project), 0);

        h.clips.hold(false);
        let app = h.start();
        done(&app, id);
        assert_eq!(clips_in_costs(&h, &project), 1);
    }

    #[test]
    fn a_clip_its_provider_failed_leaves_no_cost() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.fail("launch pad");
        h.clips.hold(true);
        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap();
        wait_for(&h.clips, |clips| clips.polls.lock().unwrap().len() >= 3);
        assert_eq!(clips_in_costs(&h, &project), 3, "three accepted");

        h.clips.hold(false);
        assert_eq!(wait_done(&app, id).state(), JobState::Failed);
        assert_eq!(
            clips_in_costs(&h, &project),
            2,
            "the failed one is not billed"
        );
    }

    #[test]
    fn a_clip_its_provider_failed_is_not_sent_again_until_the_user_retries() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        // The provider reports the request as failed, in an outage's words.
        *h.clips.provider_failures.lock().unwrap() = 1;

        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Ask)
            .unwrap();
        let job = wait_done(&app, id);

        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.attempts(), 1, "the queue did not try again");
        assert_eq!(
            job.failure().unwrap().kind,
            JobFailureKind::RequestFailed,
            "a request that ended is not an outage that passes"
        );
        assert_eq!(h.clips.submissions().len(), 1, "one click, one request");
        assert_eq!(
            plan_of(&app, &project).scenes()[0].clip_failure(),
            Some(JobFailureKind::RequestFailed)
        );

        // The user's retry is the one that asks for a new request.
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(h.clips.submissions().len(), 2);
        assert!(plan_of(&app, &project).scenes()[0].pending_clip().is_some());
    }

    #[test]
    fn the_queue_trying_again_after_an_outage_leaves_a_failed_scene_alone() {
        let mut h = Harness::new();
        // Scene 1 is made by a second provider, which is down.
        let down = Arc::new(FakeClips {
            provider: Some(Provider::Kling),
            submit_failure: Mutex::new(Some(ProviderFailure::new(
                ProviderFailureKind::ProviderDown,
                "HTTP 503",
            ))),
            ..FakeClips::default()
        });
        h.more_clips.push(Arc::clone(&down) as _);
        let mut app = h.start();
        app.save_provider_key(Provider::Kling, "kling-test-key-0001")
            .unwrap();
        let (project, _) = h.drawn_project(&app);
        let kling = ClipModelRef::new(Provider::Kling, "fake/range").unwrap();
        app.set_scene_clip_model(project.id, 1, Some(kling))
            .unwrap();
        h.clips.fail("launch pad");

        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap();
        let job = wait_done(&app, id);

        // The outage is waited out by the queue, attempt after attempt,
        // and none of them sends scene 0 again: its request ended.
        assert_eq!(job.state(), JobState::Failed);
        assert!(job.attempts() > 1, "the queue tried again for scene 1");
        let failure = job.failure().unwrap();
        assert_eq!(failure.kind, JobFailureKind::ProviderUnavailable);
        assert_eq!(
            h.clips.submissions().len(),
            2,
            "scenes 0 and 2, once each: {failure:?}"
        );
        let plan = plan_of(&app, &project);
        assert!(plan.scenes()[0].clip_failure().is_some());
        assert!(plan.scenes()[2].pending_clip().is_some());

        // The provider is back and the user retries: both missing scenes go.
        *down.submit_failure.lock().unwrap() = None;
        h.clips.succeed_all();
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(h.clips.submissions().len(), 3, "scene 0, asked for again");
        assert_eq!(down.submissions().len(), 1);
        let plan = plan_of(&app, &project);
        assert!(plan.scenes().iter().all(|s| s.pending_clip().is_some()));
    }

    #[test]
    fn retrying_a_cancelled_job_sends_again_the_scene_whose_request_ended() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.fail("launch pad");
        h.clips.hold_unless(&["launch pad"]);
        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap();
        wait_until_failed(&app, &project, 0);

        // Cancelled with scene 0 failed and the others being made.
        app.cancel_job(id).unwrap();
        wait_done(&app, id);
        assert_eq!(h.clips.submissions().len(), 3);

        // The retry is the user asking: scene 0 goes again, the others are
        // picked up where they were.
        h.clips.succeed_all();
        h.clips.hold(false);
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(h.clips.submissions().len(), 4);
        let plan = plan_of(&app, &project);
        assert!(plan.scenes().iter().all(|s| s.pending_clip().is_some()));
    }

    /// Scene 0 refused by its provider (`refuse` sets how), and scenes 1
    /// and 2 on a second provider that is down, so the queue goes again
    /// until its attempts run out. How many calls scene 0's provider got.
    fn refused_while_another_provider_is_down(refuse: impl Fn(&FakeClips)) -> usize {
        let mut h = Harness::new();
        let down = Arc::new(FakeClips {
            provider: Some(Provider::Kling),
            submit_failure: Mutex::new(Some(ProviderFailure::new(
                ProviderFailureKind::ProviderDown,
                "HTTP 503",
            ))),
            ..FakeClips::default()
        });
        h.more_clips.push(Arc::clone(&down) as _);
        let mut app = h.start();
        app.save_provider_key(Provider::Kling, "kling-test-key-0001")
            .unwrap();
        let (project, _) = h.drawn_project(&app);
        let kling = ClipModelRef::new(Provider::Kling, "fake/range").unwrap();
        for scene in [1, 2] {
            app.set_scene_clip_model(project.id, scene, Some(kling.clone()))
                .unwrap();
        }
        refuse(&h.clips);

        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap();
        let job = wait_done(&app, id);

        assert_eq!(job.state(), JobState::Failed);
        assert!(job.attempts() > 1, "the queue tried again for the outage");
        assert_eq!(
            plan_of(&app, &project).scenes()[0].clip_failure(),
            Some(JobFailureKind::Declined)
        );
        h.clips.keys.lock().unwrap().len()
    }

    #[test]
    fn a_scene_declined_at_submission_is_left_alone_by_the_queue_too() {
        let calls = refused_while_another_provider_is_down(|clips| {
            *clips.submit_failure.lock().unwrap() = Some(ProviderFailure::new(
                ProviderFailureKind::Declined,
                "the prompt was declined",
            ));
        });
        assert_eq!(
            calls, 2,
            "handed over and submitted once, on the first attempt"
        );
    }

    #[test]
    fn a_scene_whose_image_is_declined_is_left_alone_by_the_queue_too() {
        // Declined before the scene was ever submitted.
        let calls = refused_while_another_provider_is_down(|clips| {
            *clips.stage_failure.lock().unwrap() = Some(ProviderFailure::new(
                ProviderFailureKind::Declined,
                "the image was declined",
            ));
        });
        assert_eq!(calls, 1, "handed over once, on the first attempt");
    }

    #[test]
    fn a_scene_that_ends_after_its_cancelled_job_was_retried_waits_for_the_next_retry() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        // Scene 0 fails and scene 2 is made at once; scene 1 is held.
        h.clips.fail("launch pad");
        h.clips.hold_unless(&["launch pad", "control room"]);
        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap();
        wait_until_failed(&app, &project, 0);
        while plan_of(&app, &project).scenes()[2].pending_clip().is_none() {
            std::thread::sleep(Duration::from_millis(2));
        }

        // Scene 1's status call is on its way when the user cancels and
        // retries; it then answers that the request failed.
        h.clips.pause_at(ClipCall::Status);
        wait_for(&h.clips, FakeClips::paused);
        app.cancel_job(id).unwrap();
        app.retry_job(id).unwrap();
        h.clips.succeed_all();
        h.clips.fail("drifting");
        h.clips.hold(false);
        h.clips.resume();
        let job = wait_done(&app, id);

        // The retry asked again for scene 0, which the user had seen fail;
        // scene 1's failure came after it and is shown, not paid again.
        assert_eq!(job.state(), JobState::Failed);
        assert!(job.failure().unwrap().detail.contains("drifting"));
        assert_eq!(h.clips.submissions().len(), 4, "3, then scene 0 again");
        let plan = plan_of(&app, &project);
        assert!(plan.scenes()[0].pending_clip().is_some());
        assert_eq!(
            plan.scenes()[1].clip_failure(),
            Some(JobFailureKind::RequestFailed)
        );

        // The next retry is the user asking for scene 1.
        h.clips.succeed_all();
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(h.clips.submissions().len(), 5);
    }

    #[test]
    fn a_run_picked_up_after_the_app_closed_leaves_a_failed_scene_alone() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.fail("launch pad");
        // Scene 0's request ends at once; the others are held.
        h.clips.hold_unless(&["launch pad"]);
        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap();
        wait_until_failed(&app, &project, 0);
        assert_eq!(h.clips.submissions().len(), 3);

        // The app closes with the run under way, and opens again.
        drop(app);
        h.clips.hold(false);
        let app = h.start();
        let job = wait_done(&app, id);

        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(
            h.clips.submissions().len(),
            3,
            "nobody asked for scene 0 again"
        );
        let failure = job.failure().unwrap();
        assert!(
            failure.detail.contains("1 of 3 clips") && failure.detail.contains("launch pad"),
            "{failure:?}"
        );
        let plan = plan_of(&app, &project);
        assert!(
            plan.scenes()[1..]
                .iter()
                .all(|s| s.pending_clip().is_some())
        );
    }

    #[test]
    fn a_clip_its_provider_no_longer_knows_keeps_its_cost() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.hold(true);
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Ask)
            .unwrap();
        wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
        assert_eq!(clips_in_costs(&h, &project), 1);

        // No clip, and no word that none was made: it may have been billed.
        h.clips
            .forgot
            .store(true, std::sync::atomic::Ordering::SeqCst);
        h.clips.hold(false);
        let job = wait_done(&app, id);
        assert_eq!(job.state(), JobState::Failed);
        let failure = job.failure().unwrap();
        assert!(
            failure.detail.contains("may have been charged"),
            "{}",
            failure.detail
        );
        assert_eq!(clips_in_costs(&h, &project), 1);

        // Asked for again, the scene is a new clip with a cost of its own.
        h.clips
            .forgot
            .store(false, std::sync::atomic::Ordering::SeqCst);
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(h.clips.submissions().len(), 2);
        assert_eq!(clips_in_costs(&h, &project), 2);
    }

    #[test]
    fn clips_saved_before_costs_were_recorded_on_acceptance_are_not_recorded_again() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        // The first scene's clip is made and cannot be fetched; the other
        // two are saved.
        *h.clips.gone.lock().unwrap() = 1;
        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap();
        assert_eq!(wait_done(&app, id).state(), JobState::Failed);
        assert_eq!(clips_in_costs(&h, &project), 3);
        drop(app);
        // As an earlier version left it: no request has a cost record of
        // its own, and Costs holds the two clips that were saved.
        let mut job = bardo_domain::JobRepository::job(&*h.db, id)
            .unwrap()
            .unwrap();
        let mut state: ClipsState = parse(job.external_handle().unwrap()).unwrap();
        assert_eq!(state.scenes.len(), 3);
        for run in &mut state.scenes {
            let record = run.cost.take().expect("a cost record");
            if run.scene == 0 {
                h.db.remove_cost(crate::scenes::id(&record).unwrap())
                    .unwrap();
            }
        }
        job.retry().unwrap();
        job.keep_from_stopping_run(None, Some(to_json(&state)))
            .unwrap();
        bardo_domain::JobRepository::save(&*h.db, &job).unwrap();
        assert_eq!(clips_in_costs(&h, &project), 2);

        let app = h.start();
        done(&app, id);
        assert_eq!(h.clips.submissions().len(), 3, "nothing is sent again");
        assert_eq!(
            clips_in_costs(&h, &project),
            3,
            "the two saved clips keep their one record, the third gets its own"
        );
    }

    #[test]
    fn a_clip_being_made_is_not_counted_again_in_what_is_left_to_pay() {
        let h = Harness::new();
        let app = h.start();
        let (project, plan) = h.drawn_project(&app);
        app.set_project_production(project.id, Some(ProductionMode::ChannelModel))
            .unwrap();
        let left = |app: &Bardo| {
            app.production(project.id)
                .unwrap()
                .estimate(ProductionMode::ChannelModel)
                .unwrap()
                .clips
        };
        assert_eq!(left(&app), plan.scenes().len());
        h.clips.hold(true);
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Ask)
            .unwrap();
        wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());

        // Accepted: its cost is in what was spent, so it is out of what
        // is left.
        assert_eq!(clips_in_costs(&h, &project), 1);
        assert_eq!(left(&app), plan.scenes().len() - 1);
        h.clips.hold(false);
        done(&app, id);
        assert_eq!(left(&app), plan.scenes().len() - 1);
    }

    #[test]
    fn a_finished_clip_that_cannot_be_downloaded_is_fetched_again_not_made_again() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        *h.clips.gone.lock().unwrap() = 2;

        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Ask)
            .unwrap();
        let job = wait_done(&app, id);

        // The clip was made and is billed; the scene says it failed.
        assert_eq!(job.state(), JobState::Failed);
        let failure = job.failure().unwrap();
        assert!(failure.detail.contains("was made"), "{}", failure.detail);
        assert!(plan_of(&app, &project).scenes()[0].clip_failure().is_some());
        assert_eq!(clips_in_costs(&h, &project), 1);

        // Retrying asks for the same clip, however often the link fails.
        app.retry_job(id).unwrap();
        assert_eq!(wait_done(&app, id).state(), JobState::Failed);
        app.retry_job(id).unwrap();
        done(&app, id);

        assert_eq!(
            sends(&h.clips),
            1,
            "the scene was sent, and paid for, again"
        );
        assert_eq!(h.clips.submissions().len(), 1);
        assert_eq!(clips_in_costs(&h, &project), 1);
        let plan = plan_of(&app, &project);
        assert!(plan.scenes()[0].pending_clip().is_some());
        assert_eq!(plan.scenes()[0].clip_failure(), None);
    }

    /// A job of three scenes whose first failed at the provider, done
    /// for the other two.
    fn partly_failed(h: &Harness, app: &Bardo, project: &VideoProject) -> JobId {
        h.clips.fail("launch pad");
        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Confirmed)
            .unwrap();
        assert_eq!(wait_done(app, id).state(), JobState::Failed);
        assert_eq!(clips_in_costs(h, project), 2);
        h.clips.succeed_all();
        id
    }

    #[test]
    fn a_retry_does_not_bring_back_a_clip_the_user_rejected() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let id = partly_failed(&h, &app, &project);

        app.reject_scene_clip(project.id, 1).unwrap();
        let asked = h.clips.polls.lock().unwrap().len();
        app.retry_job(id).unwrap();
        done(&app, id);

        // Only the scene that failed goes to the provider: scene 1's
        // request is not asked about, fetched or counted again.
        assert_eq!(h.clips.submissions().len(), 4, "scene 0, sent again");
        let polls = h.clips.polls.lock().unwrap()[asked..].to_vec();
        assert!(polls.iter().all(|request| request == "req-3"), "{polls:?}");
        assert_eq!(clips_in_costs(&h, &project), 3);
        let plan = plan_of(&app, &project);
        assert!(plan.scenes()[0].pending_clip().is_some());
        assert!(plan.scenes()[1].pending_clip().is_none(), "it came back");
        assert!(plan.scenes()[2].pending_clip().is_some());
    }

    #[test]
    fn a_retry_leaves_a_clip_another_job_replaced() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let id = partly_failed(&h, &app, &project);

        // The user animates scene 1 again: that job's clip takes the place
        // of the first job's.
        done(
            &app,
            app.generate_scene_clip(project.id, 1, BudgetConsent::Confirmed)
                .unwrap(),
        );
        let theirs = plan_of(&app, &project).scenes()[1]
            .pending_clip()
            .unwrap()
            .clone();
        let asked = h.clips.polls.lock().unwrap().len();
        app.retry_job(id).unwrap();
        done(&app, id);

        assert_eq!(h.clips.submissions().len(), 5, "scene 0, sent again");
        let polls = h.clips.polls.lock().unwrap()[asked..].to_vec();
        assert!(polls.iter().all(|request| request == "req-4"), "{polls:?}");
        assert_eq!(clips_in_costs(&h, &project), 4);
        assert_eq!(
            plan_of(&app, &project).scenes()[1].pending_clip(),
            Some(&theirs)
        );
    }

    #[test]
    fn a_retry_does_not_send_a_scene_another_job_animated_since() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let id = partly_failed(&h, &app, &project);

        // The user animates the failed scene by itself, then retries the
        // first job: there is nothing left for it to make.
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
                .unwrap(),
        );
        let theirs = plan_of(&app, &project).scenes()[0]
            .pending_clip()
            .unwrap()
            .clone();
        app.retry_job(id).unwrap();
        let job = done(&app, id);

        assert_eq!(job.state(), JobState::Done);
        assert_eq!(h.clips.submissions().len(), 4, "scene 0 was paid for twice");
        assert_eq!(clips_in_costs(&h, &project), 3);
        assert_eq!(
            plan_of(&app, &project).scenes()[0].pending_clip(),
            Some(&theirs)
        );
    }

    #[test]
    fn a_retry_does_not_send_a_scene_the_job_never_reached_that_another_job_animated() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        // The key is rejected at the first scene: the others never start.
        *h.clips.submit_failure.lock().unwrap() = Some(ProviderFailure::new(
            ProviderFailureKind::Rejected,
            "invalid credentials",
        ));
        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Confirmed)
            .unwrap();
        assert_eq!(wait_done(&app, id).state(), JobState::Failed);
        *h.clips.submit_failure.lock().unwrap() = None;

        // The user animates the last scene by itself, then retries.
        done(
            &app,
            app.generate_scene_clip(project.id, 2, BudgetConsent::Confirmed)
                .unwrap(),
        );
        let theirs = plan_of(&app, &project).scenes()[2]
            .pending_clip()
            .unwrap()
            .clone();
        app.retry_job(id).unwrap();
        let job = done(&app, id);

        assert_eq!(job.state(), JobState::Done);
        assert_eq!(h.clips.submissions().len(), 3, "scene 2 was paid for twice");
        assert_eq!(clips_in_costs(&h, &project), 3);
        let plan = plan_of(&app, &project);
        assert!(plan.scenes()[0].pending_clip().is_some());
        assert!(plan.scenes()[1].pending_clip().is_some());
        assert_eq!(plan.scenes()[2].pending_clip(), Some(&theirs));
    }

    #[test]
    fn a_retry_finds_the_clip_a_lost_answer_started_though_another_job_animated_the_scene() {
        let mut h = Harness::new();
        let (clips, app, project) = charged_on_every_send(
            &mut h,
            FakeClips {
                lost: Mutex::new(1),
                lookup_failure: Mutex::new(Some(ProviderFailure::new(
                    ProviderFailureKind::Rejected,
                    "invalid credentials",
                ))),
                ..FakeClips::default()
            },
        );
        // The answer is lost, and looking for the clip stops the job.
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
            .unwrap();
        assert_eq!(wait_done(&app, id).state(), JobState::Failed);
        assert_eq!(clips_in_costs(&h, &project), 0);
        *clips.lookup_failure.lock().unwrap() = None;

        // The user animates the scene with another job, then retries the
        // first: its clip may be out there, so it is looked for, counted
        // and fetched, and nothing is sent again.
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
                .unwrap(),
        );
        assert_eq!(sends(&clips), 2);
        let looked = *clips.lookups.lock().unwrap();
        app.retry_job(id).unwrap();
        let job = done(&app, id);

        assert_eq!(job.state(), JobState::Done);
        assert!(*clips.lookups.lock().unwrap() > looked, "never looked for");
        assert_eq!(sends(&clips), 2, "sent again");
        assert_eq!(clips_in_costs(&h, &project), 2, "the lost one counts");
    }

    #[test]
    fn a_retry_waits_for_another_job_at_work_on_its_scenes() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let id = partly_failed(&h, &app, &project);

        // The failed scene is being animated by another job: retried now,
        // the first would not see that clip yet and would pay for another.
        h.clips.hold(true);
        let other = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
            .unwrap();
        let refused = app.retry_job(id).unwrap_err();
        assert!(matches!(refused, crate::jobs::JobActionError::ScenesTaken));
        assert_eq!(refused.message(), Text::JobScenesTaken);

        h.clips.hold(false);
        done(&app, other);
        app.retry_job(id).unwrap();
        assert_eq!(done(&app, id).state(), JobState::Done);
        assert_eq!(h.clips.submissions().len(), 4, "scene 0 was paid for twice");
    }

    #[test]
    fn a_scene_an_older_job_is_animating_again_takes_no_other_job() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let id = partly_failed(&h, &app, &project);
        // A newer job animated the failed scene, and its clip was rejected.
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
                .unwrap(),
        );
        app.reject_scene_clip(project.id, 0).unwrap();

        // The first job, retried, is at work on the scene: the newer job
        // being over does not free it.
        h.clips.hold(true);
        app.retry_job(id).unwrap();
        wait_for(&h.clips, |clips| clips.submissions().len() == 5);
        assert!(matches!(
            app.generate_scene_clip(project.id, 0, BudgetConsent::Confirmed),
            Err(SceneError::Busy)
        ));

        h.clips.hold(false);
        done(&app, id);
        assert_eq!(h.clips.submissions().len(), 5);
    }

    #[test]
    fn a_retry_does_not_bring_back_a_clip_the_user_took_off_the_scene() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let id = partly_failed(&h, &app, &project);

        // The user takes scene 1's clip, then goes back to the still image.
        app.accept_scene_clip(project.id, 1).unwrap();
        app.use_scene_still(project.id, 1).unwrap();
        let asked = h.clips.polls.lock().unwrap().len();
        app.retry_job(id).unwrap();
        done(&app, id);

        assert_eq!(h.clips.submissions().len(), 4, "scene 0, sent again");
        let polls = h.clips.polls.lock().unwrap()[asked..].to_vec();
        assert!(polls.iter().all(|request| request == "req-3"), "{polls:?}");
        let plan = plan_of(&app, &project);
        let scene = &plan.scenes()[1];
        assert!(scene.clip().is_none() && scene.pending_clip().is_none());
    }

    #[test]
    fn a_retry_sends_again_a_scene_that_had_a_clip_before_its_job_started() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
                .unwrap(),
        );
        app.accept_scene_clip(project.id, 0).unwrap();

        // Animating it again fails; the clip it already had is no reason
        // to leave the scene alone when the user retries.
        h.clips.fail("launch pad");
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
            .unwrap();
        assert_eq!(wait_done(&app, id).state(), JobState::Failed);
        h.clips.succeed_all();
        app.retry_job(id).unwrap();
        done(&app, id);

        assert_eq!(h.clips.submissions().len(), 3);
        assert!(plan_of(&app, &project).scenes()[0].pending_clip().is_some());
    }

    #[test]
    fn a_retry_asks_again_about_the_clips_it_still_has_to_pay_for() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.fail("launch pad");
        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap();
        assert_eq!(wait_done(&app, id).state(), JobState::Failed);
        h.clips.succeed_all();

        // The video's cap is lower now than what it has cost: the retry
        // is asked about like a new job, for the one scene left to send.
        app.set_spend_cap(project.id, "0.01").unwrap();
        let view = app.scenes(project.id).unwrap().clips;
        let refused = app.retry_job(id).unwrap_err();
        let crate::jobs::JobActionError::OverBudget(estimate) = refused else {
            panic!("{refused:?}");
        };
        let one = app
            .estimate(&clip_calls(&view.scenes, &[0], false))
            .unwrap();
        assert_eq!(estimate.total(), one.total());
        assert!(estimate.total() > Money::ZERO);
        assert_eq!(estimate.cap.unwrap().cap, Money::from_cents(1));
        assert_eq!(h.clips.submissions().len(), 3, "sent before the answer");

        app.retry_job_with(id, BudgetConsent::Confirmed).unwrap();
        assert_eq!(done(&app, id).state(), JobState::Done);
        assert_eq!(h.clips.submissions().len(), 4);
    }

    #[test]
    fn a_retry_that_only_waits_for_clips_already_sent_asks_nothing() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap();
        done(&app, id);

        // Every scene has its clip: run again, the job pays for nothing.
        app.set_spend_cap(project.id, "0.01").unwrap();
        let job = app.jobs().into_iter().find(|job| job.id() == id).unwrap();
        assert!(app.clips_left(&job).is_none());
    }

    #[test]
    fn a_failed_clip_shows_on_its_scene_and_a_retry_submits_only_it() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.fail("launch pad");

        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap();
        let job = wait_done(&app, id);

        assert_eq!(job.state(), JobState::Failed);
        let failure = job.failure().unwrap();
        assert_eq!(failure.kind, JobFailureKind::RequestFailed);
        assert!(
            failure.detail.contains("1 of 3 clips"),
            "{}",
            failure.detail
        );
        assert!(failure.detail.contains("launch pad"), "{}", failure.detail);
        let plan = plan_of(&app, &project);
        assert_eq!(
            plan.scenes()[0].clip_failure(),
            Some(JobFailureKind::RequestFailed)
        );
        assert!(plan.scenes()[0].pending_clip().is_none());
        assert!(
            plan.scenes()[1..]
                .iter()
                .all(|s| s.pending_clip().is_some())
        );
        let view = app.scenes(project.id).unwrap().clips;
        assert_eq!(view.scenes[0].job.as_ref().map(Job::id), Some(id));
        assert_eq!(view.missing, [0]);

        // A softer motion prompt, and the retry submits only that scene.
        app.edit_scene_motion_prompt(project.id, 0, "Slow push in on the rocket")
            .unwrap();
        h.clips.succeed_all();
        app.retry_job(id).unwrap();
        done(&app, id);

        let sent = h.clips.submissions();
        assert_eq!(sent.len(), 4);
        assert_eq!(sent[3].prompt, "Slow push in on the rocket");
        let plan = plan_of(&app, &project);
        assert_eq!(plan.scenes()[0].clip_failure(), None);
        assert!(plan.scenes().iter().all(|s| s.pending_clip().is_some()));
    }

    #[test]
    fn provider_outages_while_polling_wait_instead_of_resubmitting() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        // Short outages are waited out; a long one ends the attempt, and the
        // queue's retry polls the same request again.
        *h.clips.status_outages.lock().unwrap() = MAX_HICCUPS + 2;

        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );

        assert_eq!(h.clips.submissions().len(), 1);
        assert!(plan_of(&app, &project).scenes()[0].pending_clip().is_some());
    }

    #[test]
    fn a_rejected_key_stops_the_run_and_keeps_its_requests() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        *h.clips.submit_failure.lock().unwrap() = Some(ProviderFailure::new(
            ProviderFailureKind::Rejected,
            "invalid credentials",
        ));

        let job = wait_done(
            &app,
            app.generate_missing_clips(project.id, BudgetConsent::Ask)
                .unwrap(),
        );

        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::KeyRejected);
        assert_eq!(h.clips.staged.lock().unwrap().len(), 1, "stopped at once");
        let plan = plan_of(&app, &project);
        assert!(plan.scenes().iter().all(|s| s.clip_failure().is_none()));
    }

    #[test]
    fn clips_of_a_model_without_a_rate_ask_before_anything_is_sent() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.planned_project(&app);
        done(
            &app,
            app.generate_scene_images(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        h.clips
            .nameless
            .store(true, std::sync::atomic::Ordering::SeqCst);
        channel_uses(&app, &project, Some(model("nameless/one")));
        // No cap and no budget: only the unknown price asks.
        app.set_spend_cap(project.id, "").unwrap();

        let error = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap_err();
        let SceneError::OverBudget(estimate) = error else {
            panic!("expected the question, got {error:?}");
        };
        assert_eq!(
            estimate.unpriced,
            [(Provider::Higgsfield, "nameless/one".to_owned())]
        );
        assert_eq!(estimate.cap, None);
        assert_eq!(estimate.over_budget().count(), 0);
        assert!(h.clips.submissions().is_empty());

        // One clip asks the same, and "continue anyway" sends it.
        assert!(matches!(
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask),
            Err(SceneError::OverBudget(_))
        ));
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
                .unwrap(),
        );
        assert_eq!(h.clips.submissions().len(), 1);
    }

    #[test]
    fn animating_waits_for_an_image_a_key_and_the_budget() {
        let h = Harness::new();
        let mut app = h.start();
        let (project, _) = h.planned_project(&app);
        assert!(matches!(
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask),
            Err(SceneError::NoImageToAnimate)
        ));
        assert_eq!(
            SceneError::NoImageToAnimate.message(),
            Text::SceneNoImageToAnimate
        );
        assert!(matches!(
            app.generate_missing_clips(project.id, BudgetConsent::Ask),
            Err(SceneError::NothingToAnimate)
        ));

        done(
            &app,
            app.generate_scene_images(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        app.save_rate(Provider::Higgsfield, "fake/", Meter::VideoSeconds, "0.10")
            .unwrap();
        let view = app.scenes(project.id).unwrap().clips;
        let seconds = view.scenes[0].seconds.unwrap();
        assert_eq!(
            view.scenes[0].price,
            Some(Money::from_cents(10).times(u64::from(seconds)))
        );
        let all: u64 = view
            .scenes
            .iter()
            .map(|s| u64::from(s.seconds.unwrap()))
            .sum();
        assert_eq!(
            view.missing_estimate.unwrap().total(),
            Money::from_cents(10).times(all)
        );

        app.set_budget(Provider::Higgsfield, "0.20").unwrap();
        let error = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap_err();
        let SceneError::OverBudget(estimate) = error else {
            panic!("expected the budget question, got {error:?}");
        };
        assert_eq!(estimate.over_budget().count(), 1);
        assert!(h.clips.submissions().is_empty());
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Confirmed)
                .unwrap(),
        );

        app.remove_provider_key(Provider::Higgsfield).unwrap();
        let error = app
            .generate_scene_clip(project.id, 1, BudgetConsent::Confirmed)
            .unwrap_err();
        assert!(matches!(
            error,
            SceneError::MissingKey(Provider::Higgsfield)
        ));
        assert_eq!(error.message(), Text::ScenesMissingHiggsfieldKey);
    }

    #[test]
    fn a_scene_being_animated_holds_its_clip_and_the_plan() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.hold(true);
        let id = app
            .generate_scene_clip(project.id, 1, BudgetConsent::Ask)
            .unwrap();

        let view = app.scenes(project.id).unwrap();
        assert!(view.is_animating());
        assert!(view.clips.scenes[1].is_busy());
        assert_eq!(view.clips.missing, [0, 2], "the busy scene is left out");
        assert!(matches!(
            app.generate_scene_clip(project.id, 1, BudgetConsent::Ask),
            Err(SceneError::Busy)
        ));
        assert!(matches!(
            app.plan_scenes(project.id, true, BudgetConsent::Ask),
            Err(SceneError::Busy)
        ));
        app.cancel_job(id).unwrap();
        wait_done(&app, id);
        h.clips.hold(false);

        // Retrying the cancelled job picks up the request it sent.
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(h.clips.submissions().len(), 1);
    }

    #[test]
    fn a_clip_job_run_again_after_a_new_narration_sends_nothing_new() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.fail("launch pad");
        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap();
        wait_done(&app, id);
        h.clips.succeed_all();
        let sent = h.clips.submissions().len();
        narrate_again(&h, &app, &project, Duration::from_secs(4));

        // The scene that failed is not sent for a plan the narration left.
        app.retry_job(id).unwrap();
        let job = wait_done(&app, id);

        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::OutOfDate);
        assert_eq!(h.clips.submissions().len(), sent, "nothing new is paid");

        // Fitted to the narration, the same job sends it.
        app.fit_scenes(project.id).unwrap();
        app.retry_job(id).unwrap();
        done(&app, id);
        assert_eq!(h.clips.submissions().len(), sent + 1);
        let plan = plan_of(&app, &project);
        assert!(plan.scenes().iter().all(|s| s.pending_clip().is_some()));
    }

    #[test]
    fn a_clip_already_sent_is_collected_after_a_new_narration() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        h.clips.hold(true);
        let id = app
            .generate_scene_clip(project.id, 1, BudgetConsent::Ask)
            .unwrap();
        wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
        app.cancel_job(id).unwrap();
        wait_done(&app, id);
        narrate_again(&h, &app, &project, Duration::from_secs(4));

        // The request is paid: run again, the job waits for it, and the plan
        // is not fitted under it.
        app.retry_job(id).unwrap();
        assert!(matches!(app.fit_scenes(project.id), Err(SceneError::Busy)));
        h.clips.hold(false);
        done(&app, id);

        assert_eq!(h.clips.submissions().len(), 1, "sent once");
        assert!(plan_of(&app, &project).scenes()[1].pending_clip().is_some());
        let fitted = app.fit_scenes(project.id).unwrap();
        assert!(fitted.scenes()[1].pending_clip().is_some());
    }

    #[test]
    fn a_scene_handed_over_before_the_scenes_were_fitted_is_sent_as_it_is_now() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        // The scene's image is handed over, and then the key is refused.
        *h.clips.submit_failure.lock().unwrap() = Some(ProviderFailure::new(
            ProviderFailureKind::Rejected,
            "invalid credentials",
        ));
        let id = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Ask)
            .unwrap();
        assert_eq!(wait_done(&app, id).state(), JobState::Failed);
        *h.clips.submit_failure.lock().unwrap() = None;
        let short = app.scenes(project.id).unwrap().clips.scenes[0].seconds;

        // The narration is read forty times slower and the scenes fitted.
        narrate_again(&h, &app, &project, Duration::from_secs(40));
        app.fit_scenes(project.id).unwrap();
        let long = app.scenes(project.id).unwrap().clips.scenes[0].seconds;
        assert_ne!(long, short);

        app.retry_job(id).unwrap();
        done(&app, id);
        let sent = h.clips.submissions();
        assert_eq!(sent.len(), 1);
        assert_eq!(Some(sent[0].seconds), long, "as long as the scene is now");
    }

    #[test]
    fn the_still_image_can_replace_a_clip_and_a_new_clip_can_be_discarded() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let first = app.accept_scene_clip(project.id, 0).unwrap().scenes()[0]
            .clip()
            .unwrap()
            .clone();
        assert!(matches!(
            app.accept_scene_clip(project.id, 0),
            Err(SceneError::NoClipToReview(_))
        ));

        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let second = plan_of(&app, &project).scenes()[0]
            .pending_clip()
            .unwrap()
            .clone();
        let plan = app.reject_scene_clip(project.id, 0).unwrap();
        assert_eq!(plan.scenes()[0].clip(), Some(&first));
        assert!(!h.files.exists(project.id, &second.file));

        let plan = app.use_scene_still(project.id, 0).unwrap();
        assert_eq!(plan.scenes()[0].clip(), None);
        assert!(plan.scenes()[0].image().is_some());
        assert!(!h.files.exists(project.id, &first.file));
        assert_eq!(plan_of(&app, &project).scenes()[0].clip(), None);
    }

    #[test]
    fn a_new_image_marks_the_clip_stale() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        app.accept_scene_clip(project.id, 0).unwrap();
        done(
            &app,
            app.regenerate_scene_image(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        assert!(!plan_of(&app, &project).scenes()[0].is_clip_stale());

        let plan = app.accept_scene_image(project.id, 0).unwrap();

        assert!(plan.scenes()[0].is_clip_stale());
    }

    #[test]
    fn motion_prompts_fall_back_to_the_image_prompt() {
        let h = Harness::new();
        let app = h.start();
        let (project, planned) = h.drawn_project(&app);
        let image_prompt = planned.scenes()[0].prompt().clone();

        let plan = app
            .edit_scene_motion_prompt(project.id, 0, "  Slow push in  ")
            .unwrap();
        assert_eq!(plan.scenes()[0].motion_prompt().as_str(), "Slow push in");
        let plan = app.edit_scene_motion_prompt(project.id, 0, "   ").unwrap();
        assert_eq!(plan.scenes()[0].own_motion_prompt(), None);
        assert_eq!(plan.scenes()[0].motion_prompt(), &image_prompt);
        let too_long = "x".repeat(10_000);
        assert!(matches!(
            app.edit_scene_motion_prompt(project.id, 0, &too_long),
            Err(SceneError::Invalid(_))
        ));
    }

    /// The probe of a clip made by the fake providers: `width` by
    /// `height`, `length` long.
    pub(crate) fn clip_reads_as(h: &Harness, width: u32, height: u32, length: Duration) {
        use bardo_media::ffmpeg::{MediaInfo, VideoStream};
        h.media.probes.lock().unwrap().insert(
            String::from_utf8_lossy(CLIP).into_owned(),
            MediaInfo {
                duration: length,
                video: Some(VideoStream {
                    codec: "h264".into(),
                    width,
                    height,
                    frame_rate: (24, 1),
                }),
                audio: None,
            },
        );
    }

    /// `sent_blind` with a provider that edits clips too (as Google's), and
    /// scene 2's clip made with it, in use, and a 16:9 clip of its seconds.
    pub(crate) fn edit_ready(h: &mut Harness) -> (Arc<FakeClips>, Bardo, VideoProject, SceneClip) {
        let (clips, app, project) = sent_blind(
            h,
            FakeClips {
                editing: std::sync::atomic::AtomicBool::new(true),
                ..FakeClips::default()
            },
        );
        done(
            &app,
            app.generate_scene_clip(project.id, 2, BudgetConsent::Confirmed)
                .unwrap(),
        );
        let plan = app.accept_scene_clip(project.id, 2).unwrap();
        let clip = plan.scenes()[2].clip().unwrap().clone();
        clip_reads_as(h, 1280, 720, clip.recorded());
        (clips, app, project, clip)
    }

    fn edits_in_costs(h: &Harness, project: &VideoProject) -> usize {
        h.db.project_costs(project.id)
            .unwrap()
            .into_iter()
            .filter(|record| record.purpose == CostPurpose::ClipEdit)
            .count()
    }

    #[test]
    fn an_edit_hands_the_clip_over_and_its_result_waits_beside_it() {
        let mut h = Harness::new();
        let (clips, app, project, clip) = edit_ready(&mut h);
        let image = plan_of(&app, &project).scenes()[2].image().unwrap().clone();

        done(
            &app,
            app.edit_scene_clip(
                project.id,
                2,
                " Make the cup white ",
                BudgetConsent::Confirmed,
            )
            .unwrap(),
        );

        let edits = clips.edits();
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].instruction, "Make the cup white");
        assert_eq!(edits[0].aspect, AspectRatio::Landscape);
        assert_eq!(edits[0].seconds, clip.seconds);
        assert_eq!(edits[0].model, "fake/range");
        assert_eq!(edits[0].clip.bytes, CLIP);
        assert_eq!(clips.staged_videos.lock().unwrap().len(), 1);
        assert_eq!(edits_in_costs(&h, &project), 1);
        let plan = plan_of(&app, &project);
        let scene = &plan.scenes()[2];
        assert_eq!(scene.clip().unwrap().generation.id, clip.generation.id);
        let pending = scene.pending_clip().expect("the edit waits for review");
        assert_eq!(pending.seconds, clip.seconds);
        assert_eq!(scene.image().unwrap().generation.id, image.generation.id);
    }

    #[test]
    fn an_edit_whose_answer_is_lost_may_have_started_and_is_not_sent_again() {
        let mut h = Harness::new();
        let (clips, app, project, clip) = edit_ready(&mut h);
        *clips.lost.lock().unwrap() = 1;
        let sent = sends(&clips);

        let job = wait_done(
            &app,
            app.edit_scene_clip(
                project.id,
                2,
                "Make the cup white",
                BudgetConsent::Confirmed,
            )
            .unwrap(),
        );

        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::AnswerLost);
        assert_eq!(sends(&clips), sent + 1, "sent once");
        assert_eq!(
            *clips.lookups.lock().unwrap(),
            0,
            "an edit is listed nowhere"
        );
        assert_eq!(edits_in_costs(&h, &project), 1, "it may have been made");
        let plan = plan_of(&app, &project);
        assert!(plan.scenes()[2].clip_failure().is_some());
        assert!(plan.scenes()[2].pending_clip().is_none());
        assert_eq!(
            plan.scenes()[2].clip().unwrap().generation.id,
            clip.generation.id
        );
    }

    #[test]
    fn an_edit_that_could_not_be_handed_over_is_not_sent_after_the_clip_changed() {
        let mut h = Harness::new();
        let (clips, app, project, _) = edit_ready(&mut h);
        *clips.stage_failure.lock().unwrap() = Some(ProviderFailure::new(
            ProviderFailureKind::NotAllowed,
            "HTTP 400: the video could not be read",
        ));
        let id = app
            .edit_scene_clip(
                project.id,
                2,
                "Make the cup white",
                BudgetConsent::Confirmed,
            )
            .unwrap();
        assert_eq!(wait_done(&app, id).state(), JobState::Failed);
        assert!(clips.edits().is_empty());

        // Another clip is used meanwhile: the edit was of the one before.
        *clips.stage_failure.lock().unwrap() = None;
        done(
            &app,
            app.generate_scene_clip(project.id, 2, BudgetConsent::Confirmed)
                .unwrap(),
        );
        app.accept_scene_clip(project.id, 2).unwrap();
        let sent = sends(&clips);
        app.retry_job(id).unwrap();
        wait_done(&app, id);
        assert_eq!(sends(&clips), sent, "nothing sent");
        assert!(clips.edits().is_empty());
        assert_eq!(edits_in_costs(&h, &project), 0);
        assert!(plan_of(&app, &project).scenes()[2].pending_clip().is_none());
    }

    #[test]
    fn a_square_short_long_or_unreadable_clip_is_not_edited() {
        let mut h = Harness::new();
        let (clips, app, project, clip) = edit_ready(&mut h);
        let refused = |app: &Bardo| {
            matches!(
                app.edit_scene_clip(
                    project.id,
                    2,
                    "Make the cup white",
                    BudgetConsent::Confirmed
                ),
                Err(SceneError::ClipNotEditable)
            )
        };
        clip_reads_as(&h, 1000, 1000, clip.recorded());
        assert!(refused(&app), "square");
        clip_reads_as(&h, 720, 1280, Duration::from_secs(16));
        assert!(refused(&app), "longer than 15 seconds");
        clip_reads_as(&h, 720, 1280, Duration::from_secs(2));
        assert!(refused(&app), "shorter than 3 seconds");
        h.media.probes.lock().unwrap().clear();
        assert!(refused(&app), "unreadable");
        clip_reads_as(&h, 720, 1280, clip.recorded());
        done(
            &app,
            app.edit_scene_clip(
                project.id,
                2,
                "Make the cup white",
                BudgetConsent::Confirmed,
            )
            .unwrap(),
        );
        assert_eq!(clips.edits()[0].aspect, AspectRatio::Vertical, "9:16");
    }

    /// A drawn project whose second scene follows on from the first, and
    /// may end on its own image.
    pub(crate) fn following_on(h: &Harness, app: &Bardo, ends: bool) -> VideoProject {
        let (project, _) = h.drawn_project(app);
        channel_uses(app, &project, Some(model("fake/range")));
        app.set_scene_follow_on(project.id, 1, true).unwrap();
        app.set_scene_ends_on_image(project.id, 1, ends).unwrap();
        project
    }

    #[test]
    fn a_follow_on_waits_for_the_clip_before_and_starts_from_its_last_frame() {
        let h = Harness::new();
        let app = h.start();
        let project = following_on(&h, &app, true);
        let view = app.scenes(project.id).unwrap().clips;
        let follow = &view.scenes[1].follow_on;
        assert!(follow.offered && follow.on && follow.ends_offered && follow.ends_on_image);
        assert!(
            !view.scenes[0].follow_on.offered,
            "the first scene has none before it"
        );

        done(
            &app,
            app.generate_missing_clips(project.id, BudgetConsent::Ask)
                .unwrap(),
        );

        let plan = plan_of(&app, &project);
        let before = plan.scenes()[0].pending_clip().unwrap().clone();
        let sent = h.clips.submissions();
        assert_eq!(sent.len(), 3);
        let follow_on = sent
            .iter()
            .find(|request| request.prompt.starts_with(FOLLOW_ON_PROMPT))
            .expect("the second scene follows on");
        assert!(follow_on.prompt.contains(FOLLOW_ON_END));
        assert!(follow_on.prompt.contains("drifting away"));
        assert!(follow_on.last.is_some(), "it ends on the scene's image");
        assert_eq!(
            follow_on.first_frame.format,
            ImageFormat::Jpeg,
            "a frame of the clip before"
        );
        let frames = h.media.bridge_frames.lock().unwrap().clone();
        assert_eq!(frames.len(), 2, "{frames:?}");
        assert_eq!(frames[0].0, h.files.path(project.id, &before.file));
        assert!(
            frames[0].1.is_some(),
            "a frame of a clip is taken at a time"
        );
        let image = plan.scenes()[1].image().unwrap().file.clone();
        assert_eq!(frames[1].0, h.files.path(project.id, &image));
        assert_eq!(
            frames[1].2,
            Some((1280, 720)),
            "the end at the start's size"
        );

        let clip = plan.scenes()[1].pending_clip().unwrap();
        assert!(matches!(
            &clip.follows,
            Some(FrameSource::Video { file, .. }) if *file == before.file
        ));
        assert!(clip.generation.instructions.contains("Follow-on"));
        assert_eq!(plan.scenes()[2].pending_clip().unwrap().follows, None);
        let left: Vec<_> = h
            .files
            .names(project.id)
            .into_iter()
            .filter(|name| name.starts_with("follow-on-"))
            .collect();
        assert!(left.is_empty(), "the frames are not kept: {left:?}");
    }

    #[test]
    fn a_follow_on_with_a_model_that_cannot_end_on_a_frame_starts_from_it_only() {
        let h = Harness::new();
        let app = h.start();
        let project = following_on(&h, &app, true);
        app.set_scene_clip_model(project.id, 1, Some(model("fake/choices")))
            .unwrap();
        let view = app.scenes(project.id).unwrap().clips;
        assert!(!view.scenes[1].follow_on.ends_offered);
        done(
            &app,
            app.generate_scene_clip(project.id, 1, BudgetConsent::Ask)
                .unwrap(),
        );
        let sent = h.clips.submissions();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].prompt.starts_with(FOLLOW_ON_PROMPT));
        assert!(!sent[0].prompt.contains(FOLLOW_ON_END));
        assert_eq!(sent[0].last, None);
        let frames = h.media.bridge_frames.lock().unwrap().clone();
        let still = plan_of(&app, &project).scenes()[0]
            .image()
            .unwrap()
            .file
            .clone();
        assert_eq!(frames, [(h.files.path(project.id, &still), None, None)]);
        assert!(matches!(
            &plan_of(&app, &project).scenes()[1].pending_clip().unwrap().follows,
            Some(FrameSource::Still { file }) if *file == still
        ));
    }

    #[test]
    fn a_follow_on_after_a_clip_another_job_makes_waits_for_it() {
        let h = Harness::new();
        let app = h.start();
        let project = following_on(&h, &app, false);
        h.clips.hold(true);
        let first = app
            .generate_scene_clip(project.id, 0, BudgetConsent::Ask)
            .unwrap();
        wait_for(&h.clips, |clips| !clips.polls.lock().unwrap().is_empty());
        let second = app
            .generate_scene_clip(project.id, 1, BudgetConsent::Ask)
            .unwrap();
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(h.clips.submissions().len(), 1, "the follow-on waits");
        h.clips.hold(false);
        done(&app, first);
        done(&app, second);
        let plan = plan_of(&app, &project);
        let before = plan.scenes()[0].pending_clip().unwrap();
        assert!(matches!(
            &plan.scenes()[1].pending_clip().unwrap().follows,
            Some(FrameSource::Video { file, .. }) if *file == before.file
        ));
    }

    #[test]
    fn a_follow_on_whose_clip_before_was_not_made_is_not_sent() {
        let h = Harness::new();
        let app = h.start();
        let project = following_on(&h, &app, false);
        h.clips.fail("launch pad");
        let id = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap();
        let job = wait_done(&app, id);
        assert_eq!(job.state(), JobState::Failed);
        let failure = job.failure().unwrap().detail.clone();
        assert!(failure.contains("2 of 3 clips"), "{failure}");
        assert!(
            failure.contains("scene 1 it starts from was not made"),
            "{failure}"
        );
        let sent = h.clips.submissions();
        assert_eq!(sent.len(), 2, "the first and the third");
        assert!(sent.iter().all(|r| !r.prompt.starts_with(FOLLOW_ON_PROMPT)));
        assert!(plan_of(&app, &project).scenes()[2].pending_clip().is_some());
    }

    #[test]
    fn a_follow_on_goes_stale_once_the_clip_before_changes() {
        let h = Harness::new();
        let app = h.start();
        let project = following_on(&h, &app, false);
        done(
            &app,
            app.generate_missing_clips(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        app.accept_scene_clip(project.id, 0).unwrap();
        app.accept_scene_clip(project.id, 1).unwrap();
        let view = app.scenes(project.id).unwrap().clips;
        assert!(!view.scenes[1].follow_on.stale);

        // The first scene goes back to its still: the follow-on no longer
        // joins what the cut shows.
        app.use_scene_still(project.id, 0).unwrap();
        let view = app.scenes(project.id).unwrap().clips;
        assert!(view.scenes[1].follow_on.stale);
        assert!(!view.missing.contains(&1), "a stale clip is not missing");
    }

    #[test]
    fn the_follow_on_switch_needs_a_scene_before_with_a_picture() {
        let h = Harness::new();
        let app = h.start();
        let (project, _) = h.drawn_project(&app);
        assert!(matches!(
            app.set_scene_follow_on(project.id, 0, true),
            Err(SceneError::NoFollowOnStart)
        ));
        let plan = app.set_scene_follow_on(project.id, 2, true).unwrap();
        assert!(plan.scenes()[2].follows_on());
        let plan = app.set_scene_follow_on(project.id, 2, false).unwrap();
        assert!(!plan.scenes()[2].follows_on());
        let plan = app.set_scene_follow_on(project.id, 0, false).unwrap();
        assert!(
            !plan.scenes()[0].follows_on(),
            "turning off is always allowed"
        );
    }

    #[test]
    fn a_follow_on_used_before_the_clip_it_started_from_says_so() {
        let h = Harness::new();
        let app = h.start();
        let project = following_on(&h, &app, false);
        done(
            &app,
            app.generate_missing_clips(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        app.accept_scene_clip(project.id, 1).unwrap();
        let follow = app.scenes(project.id).unwrap().clips.scenes[1]
            .follow_on
            .clone();
        assert!(follow.stale && follow.before_pending, "{follow:?}");
        app.accept_scene_clip(project.id, 0).unwrap();
        let follow = app.scenes(project.id).unwrap().clips.scenes[1]
            .follow_on
            .clone();
        assert!(!follow.stale && !follow.before_pending, "{follow:?}");
    }

    #[test]
    fn a_follow_on_after_a_clip_an_earlier_job_could_not_make_is_not_sent() {
        let h = Harness::new();
        let app = h.start();
        let project = following_on(&h, &app, false);
        done(
            &app,
            app.generate_scene_clip(project.id, 1, BudgetConsent::Ask)
                .unwrap(),
        );
        app.accept_scene_clip(project.id, 1).unwrap();
        // The first scene fails while the third keeps its job at work.
        h.clips.fail("launch pad");
        h.clips.hold_unless(&["launch pad"]);
        let earlier = app
            .generate_missing_clips(project.id, BudgetConsent::Ask)
            .unwrap();
        wait_until_failed(&app, &project, 0);
        let later = app
            .generate_scene_clip(project.id, 1, BudgetConsent::Ask)
            .unwrap();
        let job = wait_done(&app, later);
        assert_eq!(job.state(), JobState::Failed);
        let failure = job.failure().unwrap().detail.clone();
        assert!(failure.contains("was not made"), "{failure}");
        h.clips.hold(false);
        wait_done(&app, earlier);
        let follow_ons = h
            .clips
            .submissions()
            .iter()
            .filter(|request| request.prompt.starts_with(FOLLOW_ON_PROMPT))
            .count();
        assert_eq!(follow_ons, 1, "only the first one, from the still");
    }

    /// A project whose one scene shows the chef, drawn with their
    /// portrait, with `fake/range` taking `limits` of references (#605).
    fn chef_drawn(
        limits: Option<bardo_domain::ClipReferenceLimits>,
    ) -> (Harness, Bardo, VideoProject) {
        let h = Harness::new();
        *h.clips.references.lock().unwrap() = limits;
        let app = h.start();
        let project = crate::scenes::tests::cast_project(&h, &app);
        done(
            &app,
            app.generate_scene_images(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        (h, app, project)
    }

    fn clip_instructions(app: &Bardo, project: &VideoProject) -> String {
        plan_of(app, project).scenes()[0]
            .pending_clip()
            .or(plan_of(app, project).scenes()[0].clip())
            .unwrap()
            .generation
            .instructions
            .clone()
    }

    #[test]
    fn a_person_with_a_three_view_sheet_goes_as_the_sheet_where_references_are_taken() {
        let (h, app, project) = chef_drawn(Some(bardo_domain::ClipReferenceLimits {
            images: 3,
            with_frames: true,
        }));
        done(
            &app,
            app.draw_cast_sheet(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let plan = plan_of(&app, &project);
        let sheet = plan.cast()[0].sheet().unwrap().clone();
        // The scene's picture was drawn with the portrait, and stays so.
        let drawn = plan.scenes()[0].image_references().to_vec();
        assert_eq!(drawn[0].job, ClipReferenceJob::Person);
        assert_eq!(drawn[0].file, plan.cast()[0].portrait().unwrap().file);
        // The fake draws every picture alike: tell the sheet apart.
        h.files
            .write(project.id, &sheet.file, b"three views")
            .unwrap();

        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let sent = &h.clips.submissions()[0];
        assert_eq!(sent.references.len(), 1);
        assert_eq!(sent.references[0].job, ClipReferenceJob::PersonSheet);
        assert_eq!(sent.references[0].name, "the chef");
        let staged = h.clips.staged.lock().unwrap().clone();
        assert_eq!(staged.len(), 2, "the scene's picture, then the sheet");
        assert_eq!(staged[1].bytes, b"three views");
        assert!(
            sent.prompt
                .contains("Reference 1, the chef: who this person is, drawn three times"),
            "{}",
            sent.prompt
        );
        assert!(
            clip_instructions(&app, &project)
                .contains("references: 1 the chef (person on a three-view sheet)"),
            "{}",
            clip_instructions(&app, &project)
        );
    }

    #[test]
    fn a_sheet_never_goes_to_a_model_that_documents_no_references() {
        let (h, app, project) = chef_drawn(None);
        done(
            &app,
            app.draw_cast_sheet(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let sent = &h.clips.submissions()[0];
        assert!(sent.references.is_empty());
        assert_eq!(
            h.clips.staged.lock().unwrap().len(),
            1,
            "the scene's picture alone"
        );
        let plan = plan_of(&app, &project);
        assert_eq!(sent.prompt, plan.scenes()[0].clip_prompt());
    }

    #[test]
    fn a_sheet_that_will_not_read_gives_way_to_the_portrait() {
        let (h, app, project) = chef_drawn(Some(bardo_domain::ClipReferenceLimits {
            images: 3,
            with_frames: true,
        }));
        done(
            &app,
            app.draw_cast_sheet(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let plan = plan_of(&app, &project);
        let sheet = plan.cast()[0].sheet().unwrap().clone();
        let portrait = plan.cast()[0].portrait().unwrap().clone();
        h.files.remove(project.id, &sheet.file).unwrap();
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let sent = &h.clips.submissions()[0];
        assert_eq!(sent.references.len(), 1);
        assert_eq!(sent.references[0].job, ClipReferenceJob::Person);
        let staged = h.clips.staged.lock().unwrap().clone();
        assert_eq!(
            staged[1].bytes,
            h.files.read(project.id, &portrait.file).unwrap()
        );
    }

    #[test]
    fn a_clip_sees_the_pictures_its_scene_was_drawn_with_each_with_its_job() {
        let (h, app, project) = chef_drawn(Some(bardo_domain::ClipReferenceLimits {
            images: 3,
            with_frames: true,
        }));
        let plan = plan_of(&app, &project);
        let drawn = plan.scenes()[0].image_references().to_vec();
        assert_eq!(drawn.len(), 1, "{drawn:?}");
        assert_eq!(drawn[0].job, ClipReferenceJob::Person);
        assert_eq!(drawn[0].name, "the chef");
        let portrait = h.files.read(project.id, &drawn[0].file).unwrap();

        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let sent = &h.clips.submissions()[0];
        assert_eq!(sent.references.len(), 1);
        assert_eq!(sent.references[0].job, ClipReferenceJob::Person);
        assert_eq!(sent.references[0].name, "the chef");
        let staged = h.clips.staged.lock().unwrap().clone();
        assert_eq!(staged.len(), 2, "the scene's picture, then the portrait");
        assert_eq!(staged[1].bytes, portrait);
        assert_eq!(
            sent.references[0].image,
            StagedImage("https://fake/image-2".into())
        );
        assert_eq!(
            sent.references[0].picture.as_ref().unwrap().bytes,
            staged[1].bytes,
            "the very picture staged goes with the request, for a provider that takes it inline"
        );
        assert!(sent.prompt.starts_with(&plan.scenes()[0].clip_prompt()));
        assert!(
            sent.prompt
                .contains("Reference 1, the chef: who this person is"),
            "{}",
            sent.prompt
        );
        assert!(sent.prompt.contains("Consistency:"));
        let notes = clip_instructions(&app, &project);
        assert!(
            notes.ends_with("; references: 1 the chef (person)"),
            "{notes}"
        );
        let saved = plan_of(&app, &project).scenes()[0]
            .pending_clip()
            .unwrap()
            .clone();
        assert_eq!(
            saved.generation.prompt, sent.prompt,
            "the prompt sent is the one kept"
        );
    }

    /// A scene drawn before objects were told from people kept each of its
    /// pictures as a person's.
    #[test]
    fn a_recurring_object_goes_with_a_clip_as_an_object_however_it_was_noted() {
        let h = Harness::new();
        *h.clips.references.lock().unwrap() = Some(bardo_domain::ClipReferenceLimits {
            images: 9,
            with_frames: true,
        });
        let app = h.start();
        let project = h.narrated_project(&app);
        h.answer(crate::scenes::tests::props_answer());
        done(
            &app,
            app.plan_scenes(project.id, false, BudgetConsent::Ask)
                .unwrap(),
        );
        done(
            &app,
            app.generate_scene_images(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let plan = plan_of(&app, &project);
        let mut noted = plan.scenes()[0].image_references().to_vec();
        for reference in &mut noted {
            reference.job = ClipReferenceJob::Person;
        }
        let scene = plan.scenes()[0]
            .clone()
            .with_drawn_references(noted, Vec::new());
        let models = h.clips.models();
        let model = models.iter().find(|model| model.references.is_some());
        let model = model.expect("the fake takes references");
        let (choice, _) = choose_references(&plan, &scene, model, false, false);
        let sent: Vec<(&str, ClipReferenceJob)> = choice
            .sent
            .iter()
            .map(|reference| (reference.name.as_str(), reference.job))
            .collect();
        assert_eq!(
            sent,
            [
                ("the chef", ClipReferenceJob::Person),
                ("the cup", ClipReferenceJob::Object),
                ("the brass lamp", ClipReferenceJob::Object)
            ]
        );
    }

    /// Gives scene 0 a motion guide (#625), approved or not, and lets
    /// `fake/range` take reference videos when `videos`.
    fn guided(h: &Harness, app: &Bardo, project: &VideoProject, approved: bool, videos: bool) {
        if videos {
            *h.clips.video_references.lock().unwrap() = Some(bardo_domain::VideoReferenceLimits {
                shortest_ms: 0,
                longest_ms: 600_000,
            });
        }
        h.files.write(project.id, "guide-0.mp4", b"guide").unwrap();
        let mut plan = plan_of(app, project);
        let scene = plan.scene_mut(0, std::time::SystemTime::now()).unwrap();
        scene.set_motion_guide(bardo_domain::SceneGuide {
            guide: "{}".into(),
            renderer: "rust".into(),
            device: "cpu".into(),
            file: "guide-0.mp4".into(),
            sheet: "guide-0-sheet.png".into(),
            check: String::new(),
            shape: "landscape".into(),
            length_ms: scene.duration().as_millis() as u64,
            approved: false,
            job: None,
        });
        if approved {
            scene.approve_motion_guide();
        }
        h.db.save_scene(&plan, 0).unwrap();
    }

    /// Scene 0 animated and its clip used, the clips reading as 1280 ×
    /// 720 at 24 fps, and an approved guide of two shots that splits the
    /// clip at 2 s (#645). Returns the clip.
    fn shot_fix_ready(h: &Harness, app: &Bardo, project: &VideoProject) -> SceneClip {
        use bardo_media::ffmpeg::{MediaInfo, VideoStream};
        done(
            app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let plan = app.accept_scene_clip(project.id, 0).unwrap();
        let clip = plan.scenes()[0].clip().unwrap().clone();
        h.media.probes.lock().unwrap().insert(
            String::from_utf8_lossy(crate::testing::CLIP).into_owned(),
            MediaInfo {
                duration: clip.recorded(),
                video: Some(VideoStream {
                    codec: "h264".into(),
                    width: 1280,
                    height: 720,
                    frame_rate: (24, 1),
                }),
                audio: None,
            },
        );
        *h.clips.video_references.lock().unwrap() = Some(bardo_domain::VideoReferenceLimits {
            shortest_ms: 1000,
            longest_ms: 600_000,
        });
        let rest = (clip.recorded().as_millis() as u32 - 2000) * 24 / 1000;
        let shot = |name: &str, frames: u32| {
            serde_json::json!({"name": name, "frames": frames,
                "camera": [{"at": 0, "position": [0, 1.6, 6], "target": [0, 1, 0], "lens": 35}]})
        };
        let guide = serde_json::json!({
            "format": "bardo.motion-guide/1",
            "fps": 24,
            "shots": [shot("Wide", 48), shot("Close on the chef", rest)],
        })
        .to_string();
        h.files.write(project.id, "guide-0.mp4", b"guide").unwrap();
        let mut plan = plan_of(app, project);
        let scene = plan.scene_mut(0, std::time::SystemTime::now()).unwrap();
        scene.set_motion_guide(bardo_domain::SceneGuide {
            guide: bardo_domain::MotionGuide::parse(&guide).unwrap().to_json(),
            renderer: "rust".into(),
            device: "cpu".into(),
            file: "guide-0.mp4".into(),
            sheet: "guide-0-sheet.png".into(),
            check: String::new(),
            shape: "16:9".into(),
            length_ms: scene.duration().as_millis() as u64,
            approved: false,
            job: None,
        });
        h.db.save_scene(&plan, 0).unwrap();
        clip
    }

    #[test]
    fn a_shot_of_the_guide_replaces_only_its_part_of_the_clip_and_waits_for_review() {
        let (h, app, project) = chef_drawn(Some(bardo_domain::ClipReferenceLimits {
            images: 3,
            with_frames: true,
        }));
        let base = shot_fix_ready(&h, &app, &project);
        // Not approved yet: no shot is fixed.
        let view = app.scene_guide(project.id, 0).unwrap();
        assert_eq!(view.shots.len(), 2);
        assert_eq!(
            view.shots[1].fix.refused,
            Some(bardo_domain::ShotFixRefused::NotApproved)
        );
        assert!(matches!(
            app.fix_scene_shot(project.id, 0, 1, BudgetConsent::Ask),
            Err(SceneError::ShotNotFixable)
        ));
        app.approve_scene_guide(project.id, 0).unwrap();
        let view = app.scene_guide(project.id, 0).unwrap();
        assert_eq!(view.shots[1].fix.refused, None);
        assert!(view.shots[1].estimate.is_some());
        let guide = view.guide.unwrap();

        let sent_before = h.clips.submissions().len();
        done(
            &app,
            app.fix_scene_shot(project.id, 0, 1, BudgetConsent::Ask)
                .unwrap(),
        );
        let sent = h.clips.submissions()[sent_before].clone();
        // It starts on the clip's frame where the shot starts, with the
        // shot cut out of the guide.
        let frames = h.media.bridge_frames.lock().unwrap().clone();
        let (from, at, _) = frames.last().unwrap();
        assert!(from.ends_with(&base.file));
        assert_eq!(*at, Some(std::time::Duration::from_secs(2)));
        assert!(sent.prompt.starts_with(bardo_domain::GUIDE_PROMPT_LINE));
        assert!(sent.prompt.contains(bardo_domain::SHOT_FIX_PROMPT));
        assert!(sent.prompt.contains("Close on the chef"));
        assert_eq!(
            h.clips.staged_guides.lock().unwrap().last().unwrap().bytes,
            b"joined 1",
            "the guide's shot, cut on this computer"
        );
        let joins = h.media.joins.lock().unwrap().clone();
        assert_eq!(joins.len(), 2, "the guide's shot, then the clip");
        let (shot_part, _, fps) = &joins[0];
        assert_eq!(*fps, 24);
        assert_eq!(shot_part[0].from, std::time::Duration::from_secs(2));
        let (spliced, size, _) = &joins[1];
        assert_eq!(*size, (1280, 720));
        assert_eq!(spliced.len(), 3, "before, the new shot, after");
        assert_eq!(spliced[0].to, std::time::Duration::from_secs(2));
        assert_eq!(spliced[1].from, std::time::Duration::ZERO);
        assert_eq!(spliced[2].from, base.recorded().min(spliced[2].from));

        // The spliced clip waits for review; the clip it fixes stays.
        let plan = plan_of(&app, &project);
        let scene = &plan.scenes()[0];
        assert_eq!(scene.clip().unwrap().generation.id, base.generation.id);
        let fixed = scene.pending_clip().unwrap();
        assert_eq!(fixed.seconds, base.seconds);
        assert_eq!(fixed.source_image, base.source_image);
        let notes = &fixed.generation.instructions;
        assert!(
            notes.starts_with("Shot fix of shot 2 \"Close on the chef\" (2.00–"),
            "{notes}"
        );
        assert!(notes.contains(&base.file));
        assert!(
            notes.contains(&format!(
                "motion guide {} drawn by rust",
                guide.fingerprint()
            )),
            "{notes}"
        );
        assert_eq!(h.files.read(project.id, &fixed.file).unwrap(), b"joined 3");
    }

    #[test]
    fn a_shot_is_not_fixed_on_a_model_that_cannot_start_on_a_frame_beside_a_guide() {
        let (h, app, project) = chef_drawn(Some(bardo_domain::ClipReferenceLimits {
            images: 3,
            with_frames: false,
        }));
        shot_fix_ready(&h, &app, &project);
        app.approve_scene_guide(project.id, 0).unwrap();
        let view = app.scene_guide(project.id, 0).unwrap();
        assert_eq!(
            view.shots[0].fix.refused,
            Some(bardo_domain::ShotFixRefused::NoFrames)
        );
        assert!(view.shots[0].estimate.is_none());
        assert!(matches!(
            app.fix_scene_shot(project.id, 0, 0, BudgetConsent::Ask),
            Err(SceneError::ShotNotFixable)
        ));
    }

    #[test]
    fn an_approved_guide_goes_as_the_first_reference_video_and_its_notes_name_it() {
        let (h, app, project) = chef_drawn(Some(bardo_domain::ClipReferenceLimits {
            images: 3,
            with_frames: true,
        }));
        guided(&h, &app, &project, true, true);
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let sent = &h.clips.submissions()[0];
        assert_eq!(
            sent.guide,
            Some(bardo_domain::StagedVideo("https://fake/guide-1".into()))
        );
        assert_eq!(h.clips.staged_guides.lock().unwrap()[0].bytes, b"guide");
        assert!(sent.prompt.starts_with(bardo_domain::GUIDE_PROMPT_LINE));
        assert!(sent.prompt.contains("Reference 1, the chef"));
        let notes = clip_instructions(&app, &project);
        let fingerprint = bardo_domain::guide_fingerprint("{}");
        assert!(
            notes.ends_with(&format!(
                "; references: 1 the chef (person); motion guide {fingerprint} drawn by rust"
            )),
            "{notes}"
        );
        assert_eq!(
            bardo_domain::GuideNote::find_in(&notes),
            Some(bardo_domain::GuideNote::Sent {
                fingerprint,
                renderer: "rust".into()
            })
        );
    }

    #[test]
    fn a_guide_not_approved_or_to_a_model_without_reference_videos_stays_home() {
        let (h, app, project) = chef_drawn(None);
        guided(&h, &app, &project, false, true);
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        assert_eq!(h.clips.submissions()[0].guide, None);
        assert!(h.clips.staged_guides.lock().unwrap().is_empty());
        assert!(
            clip_instructions(&app, &project)
                .ends_with("; motion guide left out: the motion guide is not approved")
        );

        let (h, app, project) = chef_drawn(None);
        guided(&h, &app, &project, true, false);
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        assert_eq!(h.clips.submissions()[0].guide, None);
        assert!(
            clip_instructions(&app, &project)
                .ends_with("; motion guide left out: the model takes no reference videos")
        );
    }

    #[test]
    fn a_guide_on_a_model_without_frames_beside_references_opens_on_the_picture() {
        let (h, app, project) = chef_drawn(Some(bardo_domain::ClipReferenceLimits {
            images: 5,
            with_frames: false,
        }));
        guided(&h, &app, &project, true, true);
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let sent = &h.clips.submissions()[0];
        assert!(sent.guide.is_some());
        assert!(sent.prompt.contains("Reference 1, the scene's picture"));
    }

    #[test]
    fn a_model_without_references_gets_the_request_it_always_got() {
        let (h, app, project) = chef_drawn(None);
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let sent = &h.clips.submissions()[0];
        assert!(sent.references.is_empty());
        assert_eq!(
            sent.prompt,
            plan_of(&app, &project).scenes()[0].clip_prompt()
        );
        assert_eq!(h.clips.staged.lock().unwrap().len(), 1);
        assert!(!clip_instructions(&app, &project).contains("reference"));
    }

    #[test]
    fn a_reference_past_the_model_s_limit_is_left_out_with_a_line_in_the_notes() {
        // One picture: the scene's own, as the first frame.
        let (h, app, project) = chef_drawn(Some(bardo_domain::ClipReferenceLimits {
            images: 1,
            with_frames: true,
        }));
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        assert!(h.clips.submissions()[0].references.is_empty());
        let notes = clip_instructions(&app, &project);
        assert!(
            notes.ends_with("; left out: the chef (past the model's limit)"),
            "{notes}"
        );
    }

    #[test]
    fn a_model_without_frames_beside_references_opens_on_the_picture_as_the_first() {
        let (h, app, project) = chef_drawn(Some(bardo_domain::ClipReferenceLimits {
            images: 5,
            with_frames: false,
        }));
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let sent = &h.clips.submissions()[0];
        assert_eq!(sent.references.len(), 1);
        assert!(
            sent.prompt
                .contains("Reference 1, the scene's picture: the opening frame")
        );
        assert!(sent.prompt.contains("Reference 2, the chef"));
        assert!(
            clip_instructions(&app, &project)
                .contains("references: 1 the scene's picture (the opening frame), 2 the chef")
        );
    }

    #[test]
    fn an_image_drawn_before_references_were_recorded_sends_the_portraits_it_was_drawn_with() {
        let (h, app, project) = chef_drawn(Some(bardo_domain::ClipReferenceLimits {
            images: 3,
            with_frames: true,
        }));
        let mut plan = plan_of(&app, &project);
        let scene = plan.scene_mut(0, std::time::SystemTime::now()).unwrap();
        *scene = scene.clone().with_drawn_references(Vec::new(), Vec::new());
        h.db.save_scene(&plan, 0).unwrap();
        assert!(
            plan_of(&app, &project).scenes()[0]
                .image_references()
                .is_empty()
        );
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        let sent = &h.clips.submissions()[0];
        assert_eq!(sent.references.len(), 1);
        assert_eq!(sent.references[0].name, "the chef");
    }

    #[test]
    fn the_planner_s_camera_is_kept_edited_and_follows_the_motion_in_the_clip() {
        let h = Harness::new();
        let app = h.start();
        let project = h.narrated_project(&app);
        h.answer(
            serde_json::json!({"scenes": [
                {"first_sentence": 0, "prompt": "A probe on the launch pad",
                 "motion": "Slow push in",
                 "camera": {"position": "low, by the pad", "lens": "35 mm", "move": "",
                            "learns": "the probe is ready"}},
            ]})
            .to_string(),
        );
        done(
            &app,
            app.plan_scenes(project.id, false, BudgetConsent::Ask)
                .unwrap(),
        );
        let camera = plan_of(&app, &project).scenes()[0].camera().clone();
        assert_eq!(
            camera,
            bardo_domain::SceneCamera::new("low, by the pad", "35 mm", "", "the probe is ready")
        );
        let plan = app
            .edit_scene_camera(
                project.id,
                0,
                bardo_domain::CameraField::Movement,
                "slow tilt up",
            )
            .unwrap();
        assert_eq!(plan.scenes()[0].camera().movement, "slow tilt up");
        assert_eq!(plan_of(&app, &project).scenes(), plan.scenes(), "saved");
        assert!(
            plan.scenes()[0]
                .clip_prompt()
                .ends_with("Camera move: slow tilt up. The viewer learns: the probe is ready."),
            "{}",
            plan.scenes()[0].clip_prompt()
        );
        // An answer from before cameras plans as before.
        h.answer(crate::scenes::tests::plan_answer());
        done(
            &app,
            app.plan_scenes(project.id, false, BudgetConsent::Ask)
                .unwrap(),
        );
        assert!(plan_of(&app, &project).scenes()[0].camera().is_empty());
    }
}
