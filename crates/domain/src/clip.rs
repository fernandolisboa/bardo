//! Video clips (PRD stories 9, 37-39): a video provider animates a scene's
//! image into a short clip, moved by a prompt. Providers work asynchronously:
//! a submission returns a handle at once and the clip is ready minutes
//! later, so the interface is submit and poll. The job running it saves the
//! handle before waiting, so a restart polls the same work instead of
//! paying for it again.
//!
//! A channel picks the provider and model its clips use; any scene can pick
//! another. Each provider adapter lists the models it offers and the clip
//! lengths each allows.
//!
//! A provider may also edit a clip (#370): the scene's clip goes to it with
//! an English instruction, and the clip it makes keeps the rest of the
//! picture and the motion. It is submitted and polled like any clip.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use crate::{
    ApiKey, AspectRatio, ImageFormat, ModelName, Money, Provider, ProviderFailure,
    image_dimensions, shape_of,
};

/// Why a model reference is not valid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, thiserror::Error)]
pub enum ClipModelError {
    #[error("the model is empty")]
    Required,
    #[error("the model name is too long")]
    TooLong,
    #[error("the model name has spaces")]
    HasSpaces,
}

/// A video model of a provider, as the provider names it (Higgsfield names
/// a model by its endpoint, e.g. `kling-video/v3.0/std/image-to-video`).
/// Always valid: present, no spaces, within limits.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ClipModelRef {
    provider: Provider,
    model: String,
}

impl ClipModelRef {
    pub const MAX_MODEL_CHARS: usize = 100;

    pub fn new(provider: Provider, model: &str) -> Result<Self, ClipModelError> {
        let model = model.trim();
        if model.is_empty() {
            Err(ClipModelError::Required)
        } else if model.chars().count() > Self::MAX_MODEL_CHARS {
            Err(ClipModelError::TooLong)
        } else if model.chars().any(char::is_whitespace) {
            Err(ClipModelError::HasSpaces)
        } else {
            Ok(Self {
                provider,
                model: model.to_owned(),
            })
        }
    }

    pub fn provider(&self) -> Provider {
        self.provider
    }

    pub fn model(&self) -> &str {
        &self.model
    }
}

impl fmt::Display for ClipModelRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.provider, self.model)
    }
}

/// How clips are asked of a model that only makes fixed lengths (5 or 10
/// seconds, say), when a scene falls between two of them (#260).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ClipFit {
    /// The shorter length when the scene is only a little longer (within
    /// the channel's [`StretchLimit`]), played slowed to end with the
    /// scene: a 6 second scene pays for 5.
    #[default]
    Stretch,
    /// Always a length that covers the scene, the rest trimmed: a 6
    /// second scene pays for 10. For clips with fast action, where slow
    /// motion shows.
    Cover,
}

impl ClipFit {
    pub const ALL: [ClipFit; 2] = [ClipFit::Stretch, ClipFit::Cover];

    /// The stable name it is stored under.
    pub fn code(self) -> &'static str {
        match self {
            ClipFit::Stretch => "stretch",
            ClipFit::Cover => "cover",
        }
    }

    /// The fit stored as `code`; one this version does not know reads as
    /// the default.
    pub fn from_code(code: &str) -> ClipFit {
        Self::ALL
            .into_iter()
            .find(|fit| fit.code() == code)
            .unwrap_or_default()
    }
}

/// How much longer than itself a stretched clip may play, in percent: at
/// 40, a 5 second clip covers a scene of up to 7 and plays no slower than
/// five sevenths of its speed. Always within [`StretchLimit::MIN`] and
/// [`StretchLimit::MAX`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct StretchLimit(u8);

impl StretchLimit {
    pub const MIN: u8 = 5;
    /// Twice its length: the clip at half speed.
    pub const MAX: u8 = 100;
    /// The limits a form offers are this far apart.
    pub const STEP: u8 = 5;
    /// A clip at 71% of its speed or faster: on the cautious side of
    /// where slow motion starts to show on ordinary movement.
    pub const DEFAULT: StretchLimit = StretchLimit(40);

    /// The limit nearest `percent`: within the range and on a step, so
    /// what is stored is always a limit the form can show.
    pub fn new(percent: u32) -> StretchLimit {
        let step = u32::from(Self::STEP);
        let nearest = (percent.min(Self::MAX.into()) + step / 2) / step * step;
        StretchLimit(nearest.clamp(Self::MIN.into(), Self::MAX.into()) as u8)
    }

    pub fn percent(self) -> u8 {
        self.0
    }

    /// The limits a form offers, lowest first.
    pub fn choices() -> impl Iterator<Item = StretchLimit> {
        (Self::MIN..=Self::MAX)
            .step_by(Self::STEP.into())
            .map(StretchLimit)
    }

    /// The longest a clip of `seconds` plays when stretched.
    pub fn longest(self, seconds: u32) -> Duration {
        Duration::from_secs(seconds.into()) * (100 + u32::from(self.0)) / 100
    }

    /// The longest `length` of footage plays when stretched (#444).
    pub fn longest_of(self, length: Duration) -> Duration {
        length * (100 + u32::from(self.0)) / 100
    }

    /// Whether a clip of `seconds`, played slowed, covers a scene of
    /// `scene` within the limit.
    pub fn covers(self, seconds: u32, scene: Duration) -> bool {
        scene <= self.longest(seconds)
    }
}

impl Default for StretchLimit {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The length to ask a model for, for one scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipLength {
    pub seconds: u32,
    /// Set when that is shorter than the scene on purpose: the clip plays
    /// slowed, to end when the scene does, within this limit.
    pub stretch: Option<StretchLimit>,
}

/// The clip lengths a model accepts, in whole seconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipDurations {
    /// Any length from `min` to `max`.
    Range { min: u32, max: u32 },
    /// Only these lengths, shortest first.
    Choices(Vec<u32>),
}

impl ClipDurations {
    /// The length to ask for to cover `wanted`: the shortest allowed one
    /// that is at least as long (the rough cut trims the rest), else the
    /// longest allowed (the still image covers the rest).
    ///
    /// With a `stretch` limit, a model of fixed lengths gives the longest
    /// one short of `wanted` instead, when playing it slowed covers the
    /// scene within the limit: a scene a little over one length does not
    /// pay for the next. A model of any length in a range is asked for
    /// what the scene needs either way.
    pub fn fit(&self, wanted: Duration, stretch: Option<StretchLimit>) -> ClipLength {
        let whole = u32::try_from(wanted.as_millis().div_ceil(1000)).unwrap_or(u32::MAX);
        let exact = |seconds| ClipLength {
            seconds,
            stretch: None,
        };
        match self {
            ClipDurations::Range { min, max } => exact(whole.clamp(*min, (*max).max(*min))),
            ClipDurations::Choices(choices) => {
                let slowed = stretch.and_then(|limit| {
                    choices
                        .iter()
                        .copied()
                        .filter(|&choice| {
                            Duration::from_secs(choice.into()) < wanted
                                && limit.covers(choice, wanted)
                        })
                        .max()
                });
                if let Some(seconds) = slowed {
                    return ClipLength { seconds, stretch };
                }
                if let Some(seconds) = choices.iter().copied().filter(|c| *c >= whole).min() {
                    return exact(seconds);
                }
                // Longer than every length: the longest one, which covers
                // more of the scene slowed than at its own speed, for the
                // same price. It holds its last frame for the rest.
                match choices.iter().copied().max() {
                    Some(seconds) => ClipLength { seconds, stretch },
                    None => exact(whole),
                }
            }
        }
    }

    /// The longest length the model accepts.
    pub fn longest(&self) -> u32 {
        match self {
            ClipDurations::Range { min, max } => (*max).max(*min),
            ClipDurations::Choices(choices) => choices.iter().copied().max().unwrap_or(0),
        }
    }
}

/// A model a provider offers for clips.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipModel {
    pub id: ClipModelRef,
    /// How people call it, in parts: Kling · 3.0 · Standard.
    pub name: ModelName,
    pub durations: ClipDurations,
    /// Whether it can end the clip on a given frame as well as start it on
    /// one ([`ClipRequest::last`]): what a bridge between two clips needs.
    pub ends_on_frame: bool,
    /// Its cheap draft tier (#604), where the provider offers one: a scene
    /// whose channel makes drafts first gets this, and pays for the final
    /// only once the user approved it.
    pub draft: Option<ClipDraftTier>,
    /// How it takes reference pictures (#605), where its provider documents
    /// them; `None`: it takes none, and gets the first frame alone.
    pub references: Option<crate::ClipReferenceLimits>,
}

impl ClipModel {
    /// What a scene's next clip of this model is: a draft when the
    /// channel asks for drafts and the model has a tier for them, else a
    /// clip at the model's own resolution, as before drafts.
    pub fn step_for(&self, drafts_first: bool) -> ClipStep {
        if drafts_first && self.draft.is_some() {
            ClipStep::Draft
        } else {
            ClipStep::Full
        }
    }
}

/// Which kind of paid clip a request is (#604).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClipStep {
    /// A clip at the model's own resolution, made from the scene's image:
    /// what every clip was before drafts, and what the user's explicit
    /// *Generate again at full resolution* asks for.
    Full,
    /// A cheap draft at the model's draft tier, to approve before paying
    /// for the final.
    Draft,
    /// The final of an approved draft: the model finishing its own draft,
    /// or the draft upscaled. Never a new generation.
    Final,
}

/// How the final of an approved draft is made (#604). Neither generates
/// the clip again: a new generation at a higher resolution changes the
/// performance the user approved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DraftFinal {
    /// The model finalises its own draft from the draft's own request
    /// (Seedance 2.5's `draft_job_id`): the same performance at 1080p.
    Finishes,
    /// The approved draft is upscaled to 1080p by an upscaler (Topaz):
    /// the very frames, sharper.
    Upscale,
}

impl DraftFinal {
    pub const ALL: [DraftFinal; 2] = [DraftFinal::Finishes, DraftFinal::Upscale];

    /// The stable name it is stored under.
    pub fn code(self) -> &'static str {
        match self {
            DraftFinal::Finishes => "finishes",
            DraftFinal::Upscale => "upscale",
        }
    }

    pub fn from_code(code: &str) -> Option<DraftFinal> {
        Self::ALL.into_iter().find(|way| way.code() == code)
    }
}

/// A model's draft tier (#604).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipDraftTier {
    /// The model a draft is asked of and priced as, as the provider names
    /// it: the same model at its cheap resolution. Not offered for
    /// choosing; only drafts of its model use it.
    pub model: ClipModelRef,
    /// What the draft is made at, as people say it: "480p".
    pub resolution: &'static str,
    pub final_way: DraftFinal,
    /// The model the final is priced as: the model itself when it
    /// finishes its draft, the upscaler when it is upscaled.
    pub final_model: ClipModelRef,
    /// How long after it was made a draft can still be finished, for a
    /// model whose final finishes it (Seedance 2.5: seven days).
    pub lifetime: Option<Duration>,
}

impl ClipDraftTier {
    /// Whether a draft made at `made` can still have its final at `now`.
    pub fn can_finish(&self, made: std::time::SystemTime, now: std::time::SystemTime) -> bool {
        match self.lifetime {
            Some(lifetime) => now.duration_since(made).is_ok_and(|age| age < lifetime),
            None => true,
        }
    }
}

/// The final of an approved draft (#604): the draft named by its
/// provider's id, finished by its model or upscaled, as the model's
/// [`ClipDraftTier::final_way`] says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipFinalRequest {
    /// The model whose draft it is (the scene's, not the draft tier's), as
    /// the provider names it.
    pub model: String,
    /// The provider's id of the approved draft's work.
    pub draft: ClipHandle,
    /// The draft's length, which the final keeps.
    pub seconds: u32,
    /// The draft's frame shape, which the final keeps.
    pub aspect: AspectRatio,
}

/// Why a final goes nowhere: the provider makes no finals of drafts.
/// Nothing was sent.
pub fn no_draft_final(provider: Provider) -> ProviderFailure {
    ProviderFailure::new(
        crate::ProviderFailureKind::NotAllowed,
        format!("{provider} makes no finals of drafts"),
    )
}

/// A model a provider stopped serving, and the one it offers in its place.
/// A channel or scene saved with `id` uses `replacement` from then on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetiredClipModel {
    pub id: ClipModelRef,
    /// How people called it, e.g. "Veo 3.1 Fast 720p".
    pub name: String,
    /// One of the provider's `models`.
    pub replacement: ClipModelRef,
}

/// The offered model a saved choice names today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrentClipModel<'a> {
    pub model: &'a ClipModel,
    /// The retired model that was saved, when `model` takes its place.
    pub replaces: Option<&'a RetiredClipModel>,
}

/// What `saved` names among `models` today: itself while it is offered,
/// else the model its provider serves in its place. `None` when neither is
/// offered.
pub fn current_clip_model<'a>(
    models: &'a [ClipModel],
    retired: &'a [RetiredClipModel],
    saved: &ClipModelRef,
) -> Option<CurrentClipModel<'a>> {
    let offered = |id: &ClipModelRef| models.iter().find(|model| model.id == *id);
    if let Some(model) = offered(saved) {
        return Some(CurrentClipModel {
            model,
            replaces: None,
        });
    }
    let gone = retired.iter().find(|gone| gone.id == *saved)?;
    Some(CurrentClipModel {
        model: offered(&gone.replacement)?,
        replaces: Some(gone),
    })
}

/// The first frame of a clip: the scene's image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipImage {
    pub bytes: Vec<u8>,
    pub format: ImageFormat,
}

impl ClipImage {
    /// The frame shape of the image, which the clip keeps: landscape when
    /// its header cannot be read.
    pub fn aspect(&self) -> AspectRatio {
        image_dimensions(&self.bytes).map_or(AspectRatio::Landscape, |(width, height)| {
            shape_of(width, height)
        })
    }
}

/// An image handed to the provider ahead of a submission (Higgsfield reads
/// it from a URL it gives out), as the provider refers to it. Saved with
/// the job, so a resubmission sends the very same request. Providers that
/// take the image inline with the submission (Google) stage nothing and
/// read `ClipRequest::first_frame` instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedImage(pub String);

/// The frame a clip must end on, for a model that can
/// ([`ClipModel::ends_on_frame`]): staged and inline like the first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastFrame {
    pub image: StagedImage,
    pub frame: ClipImage,
}

/// What to animate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipRequest {
    /// The model, as the provider names it.
    pub model: String,
    /// How the image moves: subject, action, camera.
    pub prompt: String,
    pub image: StagedImage,
    /// The image itself, for providers that take it inline.
    pub first_frame: ClipImage,
    pub seconds: u32,
    /// The clip's frame shape: its first frame's (#179).
    pub aspect: AspectRatio,
    /// The frame the clip ends on; `None` lets the model end where the
    /// motion takes it. A scene's clip has none.
    pub last: Option<LastFrame>,
    /// The scene's references (#605), each with its job, for a model that
    /// takes them ([`ClipModel::references`]); empty for every other. When
    /// the model takes references only without frames, `image` goes as
    /// the first reference instead of the first frame.
    pub references: Vec<crate::ClipReference>,
    /// The scene's approved motion guide (#625), handed over ahead like a
    /// reference, for a model that takes reference videos
    /// ([`ClipGenerator::reference_videos`]): the first reference video,
    /// whose job the prompt states. `None` for every other request.
    pub guide: Option<StagedVideo>,
}

/// Why a request with a last frame goes nowhere: the model cannot end on
/// a given frame. Nothing was sent.
pub fn no_last_frame(model: &str) -> ProviderFailure {
    ProviderFailure::new(
        crate::ProviderFailureKind::NotAllowed,
        format!("{model} cannot end a clip on a given frame"),
    )
}

/// A clip to edit (#370): the scene's clip as Bardo saved it, an MP4 file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipVideo {
    pub bytes: Vec<u8>,
}

/// A clip handed to the provider ahead of an edit, as the provider refers
/// to it (Google's Files API gives an address). Saved with the job, so a
/// resubmission sends the very same request. A provider that takes a small
/// clip inline with the submission stages nothing and reads
/// [`ClipEditRequest::clip`] instead.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedVideo(pub String);

/// What to change in a clip (#370).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipEditRequest {
    /// The model that edits, as the provider names it: one of
    /// [`ClipEditing::models`].
    pub model: String,
    /// What to change, in English: "Make the cup on the table white."
    pub instruction: String,
    pub video: StagedVideo,
    /// The clip itself, for providers that take it inline.
    pub clip: ClipVideo,
    /// The clip's frame shape, which the edit keeps.
    pub aspect: AspectRatio,
    /// The clip's length in whole seconds, which the edit keeps.
    pub seconds: u32,
}

/// How far a clip's frame may be from 16:9 or 9:16 and still be taken for
/// it: a clip of a 1344 × 768 image (1.75) is a 16:9 clip.
const SHAPE_TOLERANCE: f64 = 0.03;

/// The frame shape of a clip `width` × `height`: 16:9 or 9:16 within a few
/// percent; `None` for any other (square, 4:3).
pub fn clip_shape(width: u32, height: u32) -> Option<AspectRatio> {
    if width == 0 || height == 0 {
        return None;
    }
    let ratio = f64::from(width.max(height)) / f64::from(width.min(height));
    let wide = 16.0 / 9.0;
    if (ratio - wide).abs() / wide > SHAPE_TOLERANCE {
        return None;
    }
    Some(shape_of(width, height))
}

/// The clips a provider edits (#370).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipEditing {
    /// The models that edit, the provider's default first: each at its
    /// own resolution and price.
    pub models: Vec<ClipModelRef>,
    /// The shortest clip it takes: it makes and bills at least that much.
    pub shortest: Duration,
    /// The longest clip it takes.
    pub longest: Duration,
}

impl ClipEditing {
    /// A clip whose length a container states a little over its seconds
    /// (a 15-second clip read as 15.04) is still that long.
    const LENGTH_SLACK: Duration = Duration::from_millis(250);

    /// The model that edits a clip of a scene whose clips use `scene`:
    /// that one when it edits too (the same resolution, the same price
    /// per second), else the default.
    pub fn model_for(&self, scene: Option<&ClipModelRef>) -> Option<&ClipModelRef> {
        scene
            .and_then(|scene| self.models.iter().find(|model| *model == scene))
            .or_else(|| self.models.first())
    }

    /// The shape of a clip `width` × `height` and `length` long, when the
    /// provider edits it; `None` when it is too short, too long or of
    /// another shape.
    pub fn takes(&self, width: u32, height: u32, length: Duration) -> Option<AspectRatio> {
        if length.is_zero()
            || length + Self::LENGTH_SLACK < self.shortest
            || length > self.longest + Self::LENGTH_SLACK
        {
            return None;
        }
        clip_shape(width, height)
    }
}

/// Why a clip edit goes nowhere: the provider edits no clips. Nothing was
/// sent.
pub fn no_clip_edit(provider: Provider) -> ProviderFailure {
    ProviderFailure::new(
        crate::ProviderFailureKind::NotAllowed,
        format!("{provider} does not edit clips"),
    )
}

/// The clips a provider goes on from: handed the end of a video, it gives
/// that video back with new seconds after it (#494).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipExtending {
    /// The models that extend, each at its own resolution and price.
    pub models: Vec<ClipModelRef>,
    /// The new seconds one request adds.
    pub durations: ClipDurations,
    /// How much of the end of a video it looks at to go on from: nothing
    /// longer is handed over, since the whole returned video may be
    /// billed.
    pub context: Duration,
}

impl ClipExtending {
    /// Whether `model` goes on from a video.
    pub fn extends(&self, model: &ClipModelRef) -> bool {
        self.models.contains(model)
    }

    /// The most seconds a clip of a `scene` may bill (#494), going on from
    /// at most `before` of the clip before: the new seconds and what was
    /// handed over, or the whole of an ordinary follow-on of `durations`,
    /// made when the scene before ends on a still after all.
    pub fn most_seconds(
        &self,
        durations: &ClipDurations,
        scene: Duration,
        before: Duration,
        stretch: Option<StretchLimit>,
    ) -> u32 {
        (self.durations.fit(scene, stretch).seconds + self.context_seconds(before))
            .max(durations.fit(scene, stretch).seconds)
    }

    /// The most seconds of the clip before that a request may bill, for a
    /// stretch of it `length` long: that stretch, whole seconds up, and
    /// never more than what is handed over.
    pub fn context_seconds(&self, length: Duration) -> u32 {
        let handed = length.min(self.context);
        // A length a frame over its seconds is still that long.
        u32::try_from(handed.as_millis().saturating_sub(40).div_ceil(1000)).unwrap_or(u32::MAX)
    }
}

/// What to add after a video (#494).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipExtendRequest {
    /// The model that extends, as the provider names it: one of
    /// [`ClipExtending::models`].
    pub model: String,
    /// How it goes on, in English.
    pub prompt: String,
    /// The end of the clip before, as [`ClipGenerator::stage_video_to_extend`]
    /// handed it over.
    pub video: StagedVideo,
    /// The new seconds.
    pub seconds: u32,
    /// The frame shape, which is the video's.
    pub aspect: AspectRatio,
}

/// Why an extension goes nowhere: the provider extends no clips. Nothing
/// was sent.
pub fn no_clip_extend(provider: Provider) -> ProviderFailure {
    ProviderFailure::new(
        crate::ProviderFailureKind::NotAllowed,
        format!("{provider} does not extend clips"),
    )
}

/// The provider's id for submitted work.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipHandle(pub String);

/// A submission the provider accepted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipSubmission {
    pub handle: ClipHandle,
    /// What the provider said the clip costs, when it said so before
    /// starting; the rate table prices it otherwise.
    pub quote: Option<Money>,
}

/// Where submitted work stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipStatus {
    /// Waiting for the provider to start it.
    Queued,
    /// Being generated.
    Running,
    /// Ready to download from `video`.
    Done { video: String },
    /// It ended without a clip, and the provider said so: failed, declined
    /// by moderation or cancelled there. Providers do not charge for these.
    Failed(ProviderFailure),
    /// No clip can be had from it, and the provider did not say it made
    /// none: it no longer knows the request (results are kept for a while
    /// only), or it stopped part-way. It may have been charged.
    Lost(ProviderFailure),
}

/// What came of asking a provider to cancel a request it took (#291).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RequestCancel {
    /// The provider says the request is cancelled: it makes nothing for it
    /// and bills nothing.
    Cancelled,
    /// It goes on: its making started already, or it is over. It is still
    /// made and billed, and still there to ask about.
    Kept,
}

/// A downloaded clip, an MP4 file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedClip {
    pub bytes: Vec<u8>,
}

/// Animates images into clips. Calls the network and blocks, so it runs
/// inside a job.
pub trait ClipGenerator: Send + Sync {
    fn provider(&self) -> Provider;

    /// The models it offers, the provider's default first.
    fn models(&self) -> Vec<ClipModel>;

    /// The models it offered once and the provider no longer serves, each
    /// with the offered model that takes its place.
    fn retired(&self) -> Vec<RetiredClipModel> {
        Vec::new()
    }

    /// Hands the first frame to the provider.
    fn stage_image(&self, key: &ApiKey, image: &ClipImage) -> Result<StagedImage, ProviderFailure>;

    /// Starts the clip. Submitting the same request again with the same
    /// `submission` id returns the first submission instead of starting
    /// (and charging for) another clip.
    fn submit(
        &self,
        key: &ApiKey,
        request: &ClipRequest,
        submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure>;

    /// Whether `submit` keeps its promise above. A provider without an
    /// idempotency key cannot: the job then writes down that it sent a
    /// request before sending it, and never sends it again by itself once
    /// the request may have reached the provider. `submit` says so with a
    /// failure of kind `AnswerLost`; any other failure means nothing was
    /// started.
    fn dedupes_submissions(&self) -> bool {
        true
    }

    /// Whether `find_submitted` can look for the clip a lost answer
    /// started. Where it cannot, such a submission ends there: it may have
    /// started, and nobody can tell. Only asked when `dedupes_submissions`
    /// is false.
    fn lists_submissions(&self) -> bool {
        false
    }

    /// Free checks before a submission that cannot be repeated safely
    /// (credits, for one). Only asked when `dedupes_submissions` is false.
    fn check_submit(&self, _key: &ApiKey, _request: &ClipRequest) -> Result<(), ProviderFailure> {
        Ok(())
    }

    /// The clip an earlier `submit` of this request started, when its
    /// answer was lost. `Ok(None)` means the provider shows none. Only
    /// asked when `lists_submissions` is true.
    fn find_submitted(
        &self,
        _key: &ApiKey,
        _request: &ClipRequest,
    ) -> Result<Option<ClipHandle>, ProviderFailure> {
        Ok(None)
    }

    /// The clips it edits (#370); `None` when it edits none.
    fn clip_editing(&self) -> Option<ClipEditing> {
        None
    }

    /// How `model` takes reference videos (#625); `None` when it takes
    /// none, which is every model unless its provider says otherwise.
    fn reference_videos(&self, _model: &str) -> Option<crate::VideoReferenceLimits> {
        None
    }

    /// Hands a reference video (a motion guide, #625) to the provider.
    /// Free: an upload, not work. Refused with nothing sent by a provider
    /// that takes none.
    fn stage_reference_video(
        &self,
        _key: &ApiKey,
        _video: &ClipVideo,
    ) -> Result<StagedVideo, ProviderFailure> {
        Err(ProviderFailure::new(
            crate::ProviderFailureKind::NotAllowed,
            format!("{} takes no reference videos", self.provider()),
        ))
    }

    /// Hands a clip to edit to the provider. Free: an upload, not work.
    fn stage_video(
        &self,
        _key: &ApiKey,
        _video: &ClipVideo,
    ) -> Result<StagedVideo, ProviderFailure> {
        Err(no_clip_edit(self.provider()))
    }

    /// Starts a clip edit, under the same promise as `submit` (a provider
    /// that does not keep it says so with `dedupes_submissions`). A
    /// provider that edits no clips refuses it with nothing sent.
    fn submit_edit(
        &self,
        _key: &ApiKey,
        _request: &ClipEditRequest,
        _submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure> {
        Err(no_clip_edit(self.provider()))
    }

    /// How it extends clips (#494); `None` when it extends none.
    fn clip_extending(&self) -> Option<ClipExtending> {
        None
    }

    /// Hands the end of a clip to the provider, to go on from. Free: an
    /// upload, not work.
    fn stage_video_to_extend(
        &self,
        _key: &ApiKey,
        _video: &ClipVideo,
    ) -> Result<StagedVideo, ProviderFailure> {
        Err(no_clip_extend(self.provider()))
    }

    /// Starts an extension, under the same promise as `submit` (a provider
    /// that does not keep it says so with `dedupes_submissions`). A
    /// provider that extends no clips refuses it with nothing sent.
    fn submit_extend(
        &self,
        _key: &ApiKey,
        _request: &ClipExtendRequest,
        _submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure> {
        Err(no_clip_extend(self.provider()))
    }

    /// The seconds of `model`'s video the provider says it billed for a
    /// finished request, whole seconds up; `None` when it does not say.
    /// Asked for an extension (#494), whose billed length is not
    /// documented.
    fn billed_seconds(
        &self,
        _key: &ApiKey,
        _model: &str,
        _handle: &ClipHandle,
    ) -> Result<Option<u32>, ProviderFailure> {
        Ok(None)
    }

    /// Starts the final of an approved draft (#604), under the same
    /// promise as `submit` (a provider that does not keep it says so with
    /// `dedupes_submissions`). A provider that makes no finals refuses it
    /// with nothing sent.
    fn submit_final(
        &self,
        _key: &ApiKey,
        _request: &ClipFinalRequest,
        _submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure> {
        Err(no_draft_final(self.provider()))
    }

    fn status(&self, key: &ApiKey, handle: &ClipHandle) -> Result<ClipStatus, ProviderFailure>;

    /// Whether `cancel` can stop a request at the provider: only where its
    /// documentation says that a request cancelled in time is not billed.
    fn cancels_requests(&self) -> bool {
        false
    }

    /// Asks the provider to cancel a request it has not started (#291).
    /// `Cancelled` only when the provider confirms it; an error means
    /// nobody can tell, and the request is asked about as before.
    fn cancel(
        &self,
        _key: &ApiKey,
        _handle: &ClipHandle,
    ) -> Result<RequestCancel, ProviderFailure> {
        Ok(RequestCancel::Kept)
    }

    /// Downloads a finished clip from where `ClipStatus::Done` said. Some
    /// providers serve it only with the key (Google); others must never
    /// see it (Higgsfield's CDN).
    fn download(&self, key: &ApiKey, video: &str) -> Result<GeneratedClip, ProviderFailure>;

    /// How long to wait before status check number `polls` (from 0).
    fn poll_delay(&self, polls: u32) -> Duration {
        // Two seconds, growing by half each time up to ten.
        let millis = 2_000.0 * 1.5_f64.powi(polls.min(10) as i32);
        Duration::from_millis(millis.min(10_000.0) as u64)
    }
}

impl<T: ClipGenerator + ?Sized> ClipGenerator for Arc<T> {
    fn provider(&self) -> Provider {
        (**self).provider()
    }

    fn models(&self) -> Vec<ClipModel> {
        (**self).models()
    }

    fn retired(&self) -> Vec<RetiredClipModel> {
        (**self).retired()
    }

    fn stage_image(&self, key: &ApiKey, image: &ClipImage) -> Result<StagedImage, ProviderFailure> {
        (**self).stage_image(key, image)
    }

    fn submit(
        &self,
        key: &ApiKey,
        request: &ClipRequest,
        submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure> {
        (**self).submit(key, request, submission)
    }

    fn dedupes_submissions(&self) -> bool {
        (**self).dedupes_submissions()
    }

    fn lists_submissions(&self) -> bool {
        (**self).lists_submissions()
    }

    fn check_submit(&self, key: &ApiKey, request: &ClipRequest) -> Result<(), ProviderFailure> {
        (**self).check_submit(key, request)
    }

    fn find_submitted(
        &self,
        key: &ApiKey,
        request: &ClipRequest,
    ) -> Result<Option<ClipHandle>, ProviderFailure> {
        (**self).find_submitted(key, request)
    }

    fn clip_editing(&self) -> Option<ClipEditing> {
        (**self).clip_editing()
    }

    fn stage_video(&self, key: &ApiKey, video: &ClipVideo) -> Result<StagedVideo, ProviderFailure> {
        (**self).stage_video(key, video)
    }

    fn reference_videos(&self, model: &str) -> Option<crate::VideoReferenceLimits> {
        (**self).reference_videos(model)
    }

    fn stage_reference_video(
        &self,
        key: &ApiKey,
        video: &ClipVideo,
    ) -> Result<StagedVideo, ProviderFailure> {
        (**self).stage_reference_video(key, video)
    }

    fn submit_edit(
        &self,
        key: &ApiKey,
        request: &ClipEditRequest,
        submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure> {
        (**self).submit_edit(key, request, submission)
    }

    fn clip_extending(&self) -> Option<ClipExtending> {
        (**self).clip_extending()
    }

    fn stage_video_to_extend(
        &self,
        key: &ApiKey,
        video: &ClipVideo,
    ) -> Result<StagedVideo, ProviderFailure> {
        (**self).stage_video_to_extend(key, video)
    }

    fn submit_extend(
        &self,
        key: &ApiKey,
        request: &ClipExtendRequest,
        submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure> {
        (**self).submit_extend(key, request, submission)
    }

    fn billed_seconds(
        &self,
        key: &ApiKey,
        model: &str,
        handle: &ClipHandle,
    ) -> Result<Option<u32>, ProviderFailure> {
        (**self).billed_seconds(key, model, handle)
    }

    fn submit_final(
        &self,
        key: &ApiKey,
        request: &ClipFinalRequest,
        submission: &str,
    ) -> Result<ClipSubmission, ProviderFailure> {
        (**self).submit_final(key, request, submission)
    }

    fn status(&self, key: &ApiKey, handle: &ClipHandle) -> Result<ClipStatus, ProviderFailure> {
        (**self).status(key, handle)
    }

    fn cancels_requests(&self) -> bool {
        (**self).cancels_requests()
    }

    fn cancel(&self, key: &ApiKey, handle: &ClipHandle) -> Result<RequestCancel, ProviderFailure> {
        (**self).cancel(key, handle)
    }

    fn download(&self, key: &ApiKey, video: &str) -> Result<GeneratedClip, ProviderFailure> {
        (**self).download(key, video)
    }

    fn poll_delay(&self, polls: u32) -> Duration {
        (**self).poll_delay(polls)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn drafted(way: DraftFinal, lifetime: Option<Duration>) -> ClipModel {
        let model = |id: &str| ClipModelRef::new(Provider::HiggsfieldPlan, id).unwrap();
        ClipModel {
            references: None,
            id: model("seedance/1080p"),
            name: ModelName::new("Seedance", "2", ""),
            durations: ClipDurations::Range { min: 4, max: 15 },
            ends_on_frame: false,
            draft: Some(ClipDraftTier {
                model: model("seedance/480p"),
                resolution: "480p",
                final_way: way,
                final_model: model("upscale"),
                lifetime,
            }),
        }
    }

    #[test]
    fn a_draft_is_made_only_when_the_channel_asks_and_the_model_has_a_tier() {
        let model = drafted(DraftFinal::Upscale, None);
        assert_eq!(model.step_for(true), ClipStep::Draft);
        assert_eq!(
            model.step_for(false),
            ClipStep::Full,
            "off keeps today's clips"
        );
        let plain = ClipModel {
            references: None,
            draft: None,
            ..model
        };
        assert_eq!(plain.step_for(true), ClipStep::Full, "no tier, no draft");
    }

    #[test]
    fn a_draft_with_a_lifetime_is_finished_only_within_it() {
        let made = std::time::UNIX_EPOCH + secs(1_000_000);
        let tier = drafted(DraftFinal::Finishes, Some(secs(7 * 86_400)))
            .draft
            .unwrap();
        assert!(tier.can_finish(made, made + secs(6 * 86_400)));
        assert!(!tier.can_finish(made, made + secs(7 * 86_400)));
        assert!(
            !tier.can_finish(made, made - secs(1)),
            "a clock behind is no proof"
        );
        let upscaled = drafted(DraftFinal::Upscale, None).draft.unwrap();
        assert!(upscaled.can_finish(made, made + secs(400 * 86_400)));
    }

    #[test]
    fn a_final_way_is_stored_by_a_stable_name() {
        for way in DraftFinal::ALL {
            assert_eq!(DraftFinal::from_code(way.code()), Some(way));
        }
        assert_eq!(DraftFinal::from_code("regenerate"), None);
    }

    #[test]
    fn model_refs_are_trimmed_and_checked() {
        let model = ClipModelRef::new(Provider::Higgsfield, " kling/v3 ").unwrap();
        assert_eq!(model.model(), "kling/v3");
        assert_eq!(model.provider(), Provider::Higgsfield);
        assert_eq!(model.to_string(), "higgsfield:kling/v3");
        assert_eq!(
            ClipModelRef::new(Provider::Higgsfield, " "),
            Err(ClipModelError::Required)
        );
        assert_eq!(
            ClipModelRef::new(Provider::Higgsfield, "kling v3"),
            Err(ClipModelError::HasSpaces)
        );
        let long = "m".repeat(ClipModelRef::MAX_MODEL_CHARS + 1);
        assert_eq!(
            ClipModelRef::new(Provider::Higgsfield, &long),
            Err(ClipModelError::TooLong)
        );
    }

    const COVER: Option<StretchLimit> = None;
    const STRETCH: Option<StretchLimit> = Some(StretchLimit::DEFAULT);

    fn exact(seconds: u32) -> ClipLength {
        ClipLength {
            seconds,
            stretch: None,
        }
    }

    fn slowed(seconds: u32) -> ClipLength {
        ClipLength {
            seconds,
            stretch: STRETCH,
        }
    }

    #[test]
    fn a_saved_model_names_itself_or_what_replaced_it() {
        let model = |id: &str| ClipModelRef::new(Provider::Gemini, id).unwrap();
        let offer = |id: &str| ClipModel {
            references: None,
            id: model(id),
            name: id.to_uppercase().as_str().into(),
            durations: ClipDurations::Range { min: 3, max: 15 },
            ends_on_frame: false,
            draft: None,
        };
        let retire = |id: &str, replacement: &str| RetiredClipModel {
            id: model(id),
            name: id.to_uppercase(),
            replacement: model(replacement),
        };
        let models = [offer("new/720p"), offer("back/720p")];
        let retired = [
            retire("old/720p", "new/720p"),
            // Its replacement is not offered (any more).
            retire("older/720p", "old/720p"),
            // Offered again: the offer wins.
            retire("back/720p", "new/720p"),
        ];
        let current = |id: &str| current_clip_model(&models, &retired, &model(id));

        let kept = current("new/720p").unwrap();
        assert_eq!((kept.model, kept.replaces), (&models[0], None));
        let replaced = current("old/720p").unwrap();
        assert_eq!(
            (replaced.model, replaced.replaces),
            (&models[0], Some(&retired[0]))
        );
        let back = current("back/720p").unwrap();
        assert_eq!((back.model, back.replaces), (&models[1], None));
        assert_eq!(current("older/720p"), None);
        assert_eq!(current("unknown/720p"), None);
        // Another provider's model of the same name is another model.
        let elsewhere = ClipModelRef::new(Provider::Kling, "old/720p").unwrap();
        assert_eq!(current_clip_model(&models, &retired, &elsewhere), None);
    }

    #[test]
    fn a_range_fits_the_scene_rounded_up_within_its_limits() {
        let range = ClipDurations::Range { min: 3, max: 15 };
        for stretch in [COVER, STRETCH] {
            assert_eq!(range.fit(Duration::from_millis(7_200), stretch), exact(8));
            assert_eq!(range.fit(secs(7), stretch), exact(7));
            assert_eq!(
                range.fit(Duration::from_millis(900), stretch),
                exact(3),
                "at least min"
            );
            assert_eq!(range.fit(secs(40), stretch), exact(15), "at most max");
        }
        assert_eq!(range.longest(), 15);
    }

    #[test]
    fn choices_take_the_shortest_that_covers_the_scene() {
        let choices = ClipDurations::Choices(vec![5, 10]);
        assert_eq!(choices.fit(secs(4), COVER), exact(5));
        assert_eq!(choices.fit(Duration::from_millis(5_001), COVER), exact(10));
        assert_eq!(choices.fit(Duration::from_millis(6_500), COVER), exact(10));
        assert_eq!(choices.fit(secs(10), COVER), exact(10));
        assert_eq!(
            choices.fit(secs(25), COVER),
            exact(10),
            "the longest when none covers"
        );
        assert_eq!(choices.longest(), 10);
    }

    #[test]
    fn a_scene_a_little_over_a_length_takes_it_and_plays_it_slowed() {
        let kling = ClipDurations::Choices(vec![5, 10]);
        assert_eq!(kling.fit(Duration::from_millis(6_500), STRETCH), slowed(5));
        assert_eq!(kling.fit(Duration::from_millis(5_001), STRETCH), slowed(5));
        assert_eq!(kling.fit(secs(7), STRETCH), slowed(5), "40% over five");
        assert_eq!(
            kling.fit(Duration::from_millis(7_001), STRETCH),
            exact(10),
            "past the stretch, the longer one trimmed"
        );
        assert_eq!(kling.fit(secs(8), STRETCH), exact(10));
        assert_eq!(kling.fit(secs(5), STRETCH), exact(5), "a clip that fits");
        assert_eq!(kling.fit(secs(4), STRETCH), exact(5));
        assert_eq!(kling.fit(secs(12), STRETCH), slowed(10));
        assert_eq!(kling.fit(secs(14), STRETCH), slowed(10));
        assert_eq!(
            kling.fit(secs(25), STRETCH),
            slowed(10),
            "too long for any: the longest, slowed to cover more of it"
        );
    }

    #[test]
    fn the_longest_length_short_of_the_scene_is_the_one_stretched() {
        let veo = ClipDurations::Choices(vec![4, 6, 8]);
        // 4 s stretches to 5.6 and 6 s to 8.4.
        assert_eq!(veo.fit(secs(5), STRETCH), slowed(4));
        assert_eq!(veo.fit(Duration::from_millis(5_700), STRETCH), exact(6));
        assert_eq!(veo.fit(secs(7), STRETCH), slowed(6));
        assert_eq!(veo.fit(secs(8), STRETCH), slowed(6));
        assert_eq!(veo.fit(Duration::from_millis(8_500), STRETCH), slowed(8));
        assert_eq!(veo.fit(secs(11), STRETCH), slowed(8));
        assert_eq!(veo.fit(secs(12), STRETCH), slowed(8), "longer than any");
    }

    #[test]
    fn the_limit_says_how_far_a_clip_stretches() {
        let kling = ClipDurations::Choices(vec![5, 10]);
        let at = |percent: u32| Some(StretchLimit::new(percent));
        let stretched = |seconds, percent| ClipLength {
            seconds,
            stretch: at(percent),
        };
        // At 20%, five seconds cover six and no more.
        assert_eq!(kling.fit(secs(6), at(20)), stretched(5, 20));
        assert_eq!(kling.fit(Duration::from_millis(6_500), at(20)), exact(10));
        // At 100%, five seconds cover ten at half speed: only a scene
        // past that pays for the longer clip, itself stretched.
        assert_eq!(kling.fit(secs(9), at(100)), stretched(5, 100));
        assert_eq!(kling.fit(secs(10), at(100)), stretched(5, 100));
        assert_eq!(kling.fit(secs(11), at(100)), stretched(10, 100));
    }

    #[test]
    fn a_stretch_limit_stays_within_its_range() {
        assert_eq!(StretchLimit::default().percent(), 40);
        assert_eq!(StretchLimit::new(0).percent(), StretchLimit::MIN);
        assert_eq!(StretchLimit::new(37).percent(), 35);
        assert_eq!(StretchLimit::new(38).percent(), 40);
        assert_eq!(StretchLimit::new(3).percent(), StretchLimit::MIN);
        assert_eq!(StretchLimit::new(400).percent(), StretchLimit::MAX);
        let choices: Vec<u8> = StretchLimit::choices().map(StretchLimit::percent).collect();
        assert_eq!(choices.len(), 20);
        assert_eq!((choices[0], choices[19]), (5, 100));
        assert!(choices.contains(&StretchLimit::DEFAULT.percent()));
        assert!(choices.windows(2).all(|pair| pair[1] - pair[0] == 5));

        let limit = StretchLimit::default();
        assert_eq!(limit.longest(5), secs(7));
        assert_eq!(limit.longest(4), Duration::from_millis(5_600));
        assert!(limit.covers(5, secs(7)));
        assert!(!limit.covers(5, Duration::from_millis(7_001)));
        assert_eq!(StretchLimit::new(100).longest(5), secs(10));
    }

    #[test]
    fn a_fit_is_stored_by_a_stable_name() {
        for fit in ClipFit::ALL {
            assert_eq!(ClipFit::from_code(fit.code()), fit);
        }
        assert_eq!(ClipFit::Stretch.code(), "stretch");
        assert_eq!(ClipFit::Cover.code(), "cover");
        assert_eq!(
            ClipFit::from_code("from-a-newer-version"),
            ClipFit::default()
        );
    }

    #[test]
    fn a_clip_is_16_9_or_9_16_within_a_few_percent() {
        assert_eq!(clip_shape(1280, 720), Some(AspectRatio::Landscape));
        assert_eq!(clip_shape(720, 1280), Some(AspectRatio::Vertical));
        assert_eq!(clip_shape(1920, 1080), Some(AspectRatio::Landscape));
        // Drawn at 1344 × 768 and animated as it is.
        assert_eq!(clip_shape(1344, 768), Some(AspectRatio::Landscape));
        assert_eq!(clip_shape(768, 1344), Some(AspectRatio::Vertical));
        for (width, height) in [
            (1024, 1024),
            (1440, 1080),
            (1080, 1350),
            (2560, 1080),
            (0, 720),
        ] {
            assert_eq!(clip_shape(width, height), None, "{width} × {height}");
        }
    }

    #[test]
    fn an_edit_takes_a_clip_of_up_to_its_length_and_names_the_scenes_model_when_it_edits() {
        let model = |id: &str| ClipModelRef::new(Provider::Gemini, id).unwrap();
        let editing = ClipEditing {
            models: vec![model("omni/720p"), model("omni/1080p")],
            shortest: secs(3),
            longest: secs(15),
        };
        assert_eq!(
            editing.takes(1280, 720, secs(15)),
            Some(AspectRatio::Landscape)
        );
        assert_eq!(
            editing.takes(720, 1280, Duration::from_millis(15_040)),
            Some(AspectRatio::Vertical),
            "a container a little over its seconds"
        );
        assert_eq!(editing.takes(1280, 720, secs(16)), None, "too long");
        assert_eq!(editing.takes(1280, 720, Duration::ZERO), None);
        assert_eq!(editing.takes(1280, 720, secs(2)), None, "too short");
        assert_eq!(
            editing.takes(1280, 720, Duration::from_millis(2_900)),
            Some(AspectRatio::Landscape),
            "a 3-second clip read a little short"
        );
        assert_eq!(editing.takes(1080, 1080, secs(5)), None, "square");

        assert_eq!(
            editing.model_for(Some(&model("omni/1080p"))),
            Some(&model("omni/1080p"))
        );
        let elsewhere = ClipModelRef::new(Provider::Kling, "omni/1080p").unwrap();
        assert_eq!(
            editing.model_for(Some(&elsewhere)),
            Some(&model("omni/720p"))
        );
        assert_eq!(editing.model_for(None), Some(&model("omni/720p")));
        let none = ClipEditing {
            models: Vec::new(),
            shortest: secs(3),
            longest: secs(15),
        };
        assert_eq!(none.model_for(None), None);
    }

    #[test]
    fn polling_starts_at_two_seconds_and_slows_to_ten() {
        struct Polls;
        impl ClipGenerator for Polls {
            fn provider(&self) -> Provider {
                Provider::Higgsfield
            }
            fn models(&self) -> Vec<ClipModel> {
                Vec::new()
            }
            fn stage_image(
                &self,
                _: &ApiKey,
                _: &ClipImage,
            ) -> Result<StagedImage, ProviderFailure> {
                unreachable!()
            }
            fn submit(
                &self,
                _: &ApiKey,
                _: &ClipRequest,
                _: &str,
            ) -> Result<ClipSubmission, ProviderFailure> {
                unreachable!()
            }
            fn status(&self, _: &ApiKey, _: &ClipHandle) -> Result<ClipStatus, ProviderFailure> {
                unreachable!()
            }
            fn download(&self, _: &ApiKey, _: &str) -> Result<GeneratedClip, ProviderFailure> {
                unreachable!()
            }
        }
        // Edits nothing unless it says so, and refuses an edit unsent.
        assert_eq!(Polls.clip_editing(), None);
        let video = ClipVideo { bytes: Vec::new() };
        let key = ApiKey::parse(Provider::Higgsfield, "key-id:key-secret").unwrap();
        assert_eq!(
            Polls.stage_video(&key, &video).unwrap_err().kind,
            crate::ProviderFailureKind::NotAllowed
        );
        let delays: Vec<_> = (0..6).map(|n| Polls.poll_delay(n).as_millis()).collect();
        assert_eq!(delays, [2_000, 3_000, 4_500, 6_750, 10_000, 10_000]);
        assert_eq!(Polls.poll_delay(u32::MAX), secs(10));
    }
}
