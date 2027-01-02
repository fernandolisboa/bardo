//! Localized versions (#184): a project made again for a channel in
//! another language or country. Claude adapts the source narration
//! sentence by sentence; the version starts with the adapted script, copies
//! of the source's scenes and media, and what the source cut did with them.
//! Once the version has its own narration, its scenes are placed on it and
//! its cut is built from the carried one.
//!
//! Making a version calls Claude, so it runs as a job, rendered when it is
//! asked for like a script; the new project only exists once the
//! adaptation is usable, saved with everything it starts with at once.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    AdaptedOpening, ApiKey, BackdropId, CarriedCut, CastMember, CastRecord, Channel, ChannelId,
    ChannelRepository, ComposedShot, ContentLanguage, CostPurpose, CostRecordId, Country, Gap,
    GeneratedScript, Generation, GenerationId, Job, JobFailure, JobFailureKind, JobId, JobKind,
    Localization, LocalizationRepository, MediaAsset, MediaAssetId, MediaAssetRepository,
    MusicTrack, MusicTrackRepository, Narration, NarrationRepository, NewVersion, PlacedScene,
    ProductChecks, ProfileId, ProjectFiles, Provider, RenderedPrompt, RepositoryError, Scene,
    SceneClip, SceneImage, ScenePlan, ScenePlanId, ScenePlanRecord, ScenePlanRepository,
    SceneRecord, Script, ScriptRepository, SecretStore, Sentence, ShotBackdrop,
    ShotBackdropDrawing, ShotLook, SourceSentence, Stop, TemplateKind, TemplateUsed,
    TemplateValues, TemplateVariable, TemplateVersion, TemplateVersionId, TextEffort, TextFormat,
    TextGenerator, TextRequest, Theme, ThemeIdea, ThemeRepository, TimelineRepository, Touches,
    UiLanguage, VideoProject, VideoProjectId, adaptation_gaps, join_adapted, localized_cut,
    place_scenes, placed_scene_notes, scene_sentences, sentence_times, sentence_words,
    sentences_under, source_gaps,
};
use serde::{Deserialize, Serialize};

use crate::ads::as_data;
use crate::content_review::ScriptNotes;
use crate::costs::{BudgetConsent, CostBook, PaidCall, PlannedCall, SpendEstimate};
use crate::editor::project_cut;
use crate::jobs::{JobContext, JobHandler, Keeps, Work};
use crate::proxies::made_from;
use crate::scenes::clock;
use crate::{Bardo, Catalog, KeyState, ScriptError, TemplateError, Text};

/// The shape Claude answers in.
const ADAPTATION_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "title": {"type": "string"},
    "sentences": {"type": "array", "items": {"type": "string"}}
  },
  "required": ["title", "sentences"],
  "additionalProperties": false
}"#;

/// The same, for a source with text on screen over its first seconds (#863).
const ADAPTATION_WITH_OPENING_SCHEMA: &str = r#"{
  "type": "object",
  "properties": {
    "title": {"type": "string"},
    "sentences": {"type": "array", "items": {"type": "string"}},
    "opening_text": {"type": "string"}
  },
  "required": ["title", "sentences", "opening_text"],
  "additionalProperties": false
}"#;

#[derive(Debug, Deserialize)]
struct Adapted {
    title: String,
    sentences: Vec<String>,
    #[serde(default)]
    opening_text: String,
}

/// Asks for the source's opening line in the version's language, after the
/// template's own text: the user's templates know nothing of it.
fn add_opening(rendered: &mut RenderedPrompt, opening: Option<&Touches>) {
    let Some(opening) = opening else {
        return;
    };
    rendered.prompt = format!(
        "{}\n\nThe video also shows this text on screen over its first seconds. Adapt it as you \
         adapt the sentences, in at most {} characters, and give it as `opening_text`. It is not \
         one of the numbered sentences.\n<opening_text>\n{}\n</opening_text>",
        rendered.prompt.trim_end(),
        bardo_domain::MAX_OPENING_LINE,
        as_data(&opening.masked_text(&opening.line)),
    );
}

#[derive(Debug, thiserror::Error)]
pub enum LocalizationError {
    #[error("video project not found")]
    ProjectNotFound,
    #[error("channel not found")]
    ChannelNotFound,
    /// The channel has the source's language and country, or is its own.
    #[error("the channel speaks the project's language to its country")]
    SameAudience,
    /// The channel already has a version of the project.
    #[error("the channel already has a version of this project")]
    AlreadyMade,
    /// The source has no narration: its sentences are what is adapted.
    #[error("the project has no narration yet")]
    NoNarration,
    /// The source has no scene plan made on its narration.
    #[error("the project's scenes are not planned on its narration")]
    NoPlan,
    /// A version of the project is being made.
    #[error("a version of this project is being made")]
    Busy,
    /// An ad project has no versions in other languages: its product,
    /// brief and claims are not carried across.
    #[error("an ad project has no versions in other languages")]
    AdProject,
    /// The project is not a version.
    #[error("the project is not a version of another")]
    NotAVersion,
    /// The version's plan is not the one carried over, or it is already
    /// on the narration.
    #[error("there are no scenes to place on this narration")]
    NothingToPlace,
    /// Scenes, images or clips of the project are being made.
    #[error("the project's scenes are being worked on")]
    ScenesBusy,
    #[error("no {0} key saved")]
    MissingKey(Provider),
    #[error("over budget")]
    OverBudget(SpendEstimate),
    #[error(transparent)]
    Template(#[from] TemplateError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl LocalizationError {
    /// What the projects screen says.
    pub fn message(&self) -> Text {
        match self {
            LocalizationError::ProjectNotFound => Text::ProjectNotFound,
            LocalizationError::ChannelNotFound => Text::ChannelNotFound,
            LocalizationError::SameAudience => Text::VersionSameAudience,
            LocalizationError::AlreadyMade => Text::VersionAlreadyMade,
            LocalizationError::NoNarration => Text::VersionNoNarration,
            LocalizationError::NoPlan => Text::VersionNoPlan,
            LocalizationError::Busy => Text::VersionBusy,
            LocalizationError::AdProject => Text::VersionAdProject,
            LocalizationError::NotAVersion | LocalizationError::NothingToPlace => {
                Text::PlaceScenesNothing
            }
            LocalizationError::ScenesBusy => Text::ScenesBusy,
            LocalizationError::MissingKey(_) => Text::VersionMissingKey,
            LocalizationError::OverBudget(_) => Text::BudgetReachedTitle,
            LocalizationError::Template(error) => error.message(),
            LocalizationError::Repository(_) => Text::VersionNotSaved,
        }
    }
}

impl From<ScriptError> for LocalizationError {
    fn from(error: ScriptError) -> Self {
        match error {
            ScriptError::ChannelNotFound => LocalizationError::ChannelNotFound,
            ScriptError::MissingKey(provider) => LocalizationError::MissingKey(provider),
            ScriptError::OverBudget(estimate) => LocalizationError::OverBudget(estimate),
            ScriptError::Template(error) => LocalizationError::Template(error),
            ScriptError::Repository(error) => LocalizationError::Repository(error),
            ScriptError::Busy => LocalizationError::Busy,
            _ => LocalizationError::ProjectNotFound,
        }
    }
}

/// A channel a version can be made for.
#[derive(Debug, Clone, PartialEq)]
pub struct VersionTarget {
    pub channel: ChannelId,
    pub name: String,
    pub language: ContentLanguage,
    pub country: Country,
    /// The channel's default persona, who narrates the version.
    pub narrator: Option<String>,
    /// What the adaptation would cost.
    pub estimate: SpendEstimate,
    /// The localization template the adaptation would use.
    pub template: u32,
}

/// A version made from the project.
#[derive(Debug, Clone, PartialEq)]
pub struct MadeVersion {
    pub project: VideoProject,
    pub channel: String,
    pub language: ContentLanguage,
    pub country: Country,
}

/// What a version was made from.
#[derive(Debug, Clone, PartialEq)]
pub struct VersionSource {
    /// `None` once the source is gone.
    pub project: Option<VideoProjectId>,
    pub title: String,
    /// The source's channel, while it is there.
    pub channel: Option<String>,
    pub language: ContentLanguage,
    pub country: Country,
}

/// Why no version can be made yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VersionBlock {
    NoNarration,
    NoPlan,
    /// No other channel has another language or country.
    NoChannel,
    /// The project is an ad: its product and brief are not carried to
    /// another language.
    Ad,
}

/// The Script stage's "Versions in other languages".
#[derive(Debug, Clone, PartialEq)]
pub struct VersionsView {
    /// What the project is a version of, if it is one.
    pub source: Option<VersionSource>,
    /// The versions made from it, oldest first.
    pub made: Vec<MadeVersion>,
    /// The channels it can be made for now.
    pub targets: Vec<VersionTarget>,
    /// Why `targets` is empty, when it is.
    pub blocked: Option<VersionBlock>,
    /// The project's latest version job, and the channel it is for.
    pub job: Option<Job>,
    pub job_channel: Option<String>,
}

impl VersionsView {
    pub fn is_busy(&self) -> bool {
        self.job.as_ref().is_some_and(|job| job.state().is_active())
    }
}

/// What the Scenes stage of a version shows.
#[derive(Debug, Clone, PartialEq)]
pub struct VersionScenes {
    /// Whether the carried scenes wait to be placed on the narration.
    pub can_place: bool,
    /// Once placed, the scenes worth a look.
    pub notes: Vec<(usize, PlacedScene)>,
}

/// The version job's payload. With `channel`, it makes a version of
/// `project` for that channel as project `version`; without, it adapts the
/// version `project` again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct LocalizationPayload {
    project: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    channel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    version: Option<String>,
    /// The source narration the prompt was rendered from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    narration: Option<String>,
    template: String,
    template_number: u32,
    instructions: String,
    prompt: String,
    /// What the user asked to change, when a version is adapted again with
    /// a note of theirs (#854). The prompt holds it already.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    /// The source's opening line, which the prompt asks for too (#863).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    opening: Option<String>,
}

fn unexpected(error: impl std::fmt::Display) -> JobFailure {
    JobFailure::unexpected(error.to_string())
}

fn parse_id<T: From<uuid::Uuid>>(text: &str) -> Result<T, JobFailure> {
    uuid::Uuid::parse_str(text).map(T::from).map_err(unexpected)
}

impl LocalizationPayload {
    fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a version payload serializes")
    }

    fn parse(payload: &str) -> Result<Self, JobFailure> {
        serde_json::from_str(payload)
            .map_err(|e| JobFailure::unexpected(format!("invalid version payload: {e}")))
    }

    fn of(job: &Job) -> Option<Self> {
        (job.kind() == JobKind::Localization)
            .then(|| Self::parse(job.payload()).ok())
            .flatten()
    }

    fn template(&self) -> Result<TemplateUsed, JobFailure> {
        Ok(TemplateUsed {
            id: parse_id::<TemplateVersionId>(&self.template)?,
            number: self.template_number,
        })
    }
}

/// Whether `job` adapts the version `project` (its id) again.
pub(crate) fn adapts_again(job: &Job, project: &str) -> bool {
    LocalizationPayload::of(job)
        .is_some_and(|payload| payload.channel.is_none() && payload.project == project)
}

/// The user's own note that `job` adapts a version again with (#854).
pub(crate) fn note_of(job: &Job) -> Option<String> {
    LocalizationPayload::of(job)?.note
}

/// What a version's prompt says about its source.
struct SourceFacts<'a> {
    language: ContentLanguage,
    country: Country,
    title: &'a str,
    sentences: &'a [SourceSentence],
    length: Duration,
}

/// The source sentences as Claude reads them: one per line, with its
/// number and when it is spoken.
fn sentence_lines(sentences: &[SourceSentence], length: Duration) -> String {
    sentences
        .iter()
        .enumerate()
        .map(|(index, sentence)| {
            let end = sentences.get(index + 1).map_or(length, |next| next.start);
            format!(
                "[{index}] {}-{} {}",
                clock(sentence.start),
                clock(end.max(sentence.start)),
                sentence.text
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The narration's sentences `spoken`, as a version keeps them.
fn source_sentences(narration: &Narration, spoken: &[Sentence]) -> Vec<SourceSentence> {
    let text = narration.text.as_str();
    spoken
        .iter()
        .map(|sentence| SourceSentence {
            text: text[sentence.text.clone()]
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" "),
            start: sentence.start,
        })
        .collect()
}

/// How long the narration runs.
fn narration_length(narration: &Narration) -> Duration {
    narration.duration.max(
        narration
            .words
            .as_slice()
            .last()
            .map_or(Duration::ZERO, |word| word.end),
    )
}

/// The Claude call that adapts a script from `rendered`.
fn adaptation_call(rendered: &RenderedPrompt) -> PlannedCall {
    PlannedCall::new(Provider::Claude, CostPurpose::Script, 1)
        .with_prompt(&rendered.instructions, &rendered.prompt)
}

/// Whether `channel` speaks to another audience than `language` in
/// `country`.
fn other_audience(channel: &Channel, language: ContentLanguage, country: Country) -> bool {
    channel.details.language() != language || channel.details.country() != country
}

/// A copy of `plan` for `project`: the current images and clips with new
/// generation records, prompts and model picks, the cast with its
/// portraits and the places, and which portraits each image was drawn
/// with; nothing waiting for review, no failures and no clip of an image
/// the scene no longer shows. A product shot keeps its look, naming the
/// copy of its drawn backdrop that `backdrops` gives (#285). A composed
/// scene keeps its composition, its entries renamed to their copies in
/// `entries`, and no clip: the version composes it again (#472).
pub(crate) fn copy_plan(
    plan: &ScenePlan,
    project: VideoProjectId,
    backdrops: &HashMap<BackdropId, BackdropId>,
    assets: &HashMap<MediaAssetId, MediaAssetId>,
    entries: &HashMap<bardo_domain::DossierEntryId, bardo_domain::DossierEntryId>,
    other_language: bool,
    now: SystemTime,
) -> ScenePlan {
    let copied_look = |look: ShotLook| ShotLook {
        backdrop: match look.backdrop {
            ShotBackdrop::Drawn(id) => backdrops
                .get(&id)
                .map_or(ShotBackdrop::Auto, |copy| ShotBackdrop::Drawn(*copy)),
            other => other,
        },
        ..look
    };
    let copied = |generation: &Generation| Generation {
        id: GenerationId::new(),
        project,
        ..generation.clone()
    };
    let cast: Vec<CastMember> = plan
        .cast()
        .iter()
        .map(|member| {
            CastMember::restore(CastRecord {
                name: member.name.clone(),
                generated_description: member.generated_description().clone(),
                description: member.description().clone(),
                portrait: member.portrait().map(|portrait| SceneImage {
                    file: portrait.file.clone(),
                    generation: copied(&portrait.generation),
                }),
                failure: None,
            })
            .with_described_only(member.is_described_only())
            // A recurring object stays one (#361).
            .with_kind(member.kind())
        })
        .collect();
    // The copied portraits have records of their own: an image drawn with
    // a member's current portrait is one drawn with its copy.
    let copied_portrait = |member: usize, used: Option<GenerationId>| {
        let current = plan.cast().get(member).and_then(CastMember::portrait);
        match (
            used,
            current,
            cast.get(member).and_then(CastMember::portrait),
        ) {
            (Some(used), Some(current), Some(copy)) if used == current.generation.id => {
                Some(copy.generation.id)
            }
            _ => used,
        }
    };
    let follow_ons = plan.follow_ons();
    let scenes = plan
        .scenes()
        .iter()
        .enumerate()
        .map(|(index, scene)| {
            let image = scene.image().map(|image| SceneImage {
                file: image.file.clone(),
                generation: copied(&image.generation),
            });
            let clip = scene
                .clip()
                .filter(|_| !scene.is_clip_stale() && !follow_ons[index].1)
                .zip(image.as_ref())
                .map(|(clip, image)| SceneClip {
                    // A follow-on keeps the frame it started from (#446):
                    // once the copy's scene before ends elsewhere, it is
                    // stale there.
                    follows: clip.follows.clone(),
                    file: clip.file.clone(),
                    seconds: clip.seconds,
                    stretch: clip.stretch,
                    draft: clip.draft.clone(),
                    source_image: image.generation.id,
                    generation: copied(&clip.generation),
                });
            // A check names what it was made on: the copies (#279).
            let checks = scene.product_checks();
            let checks = ProductChecks {
                image_drawn: checks.image_drawn,
                pending_drawn: false,
                picture: checks
                    .picture
                    .filter(|id| scene.image().is_some_and(|i| i.generation.id == *id))
                    .and(image.as_ref().map(|i| i.generation.id)),
                clip: checks
                    .clip
                    .filter(|id| scene.clip().is_some_and(|c| c.generation.id == *id))
                    .and(clip.as_ref().map(|c| c.generation.id)),
            };
            Scene::restore(SceneRecord {
                start: scene.start,
                end: scene.end,
                text: scene.text.clone(),
                generated_prompt: scene.generated_prompt().clone(),
                prompt: scene.prompt().clone(),
                image,
                pending: None,
                failure: None,
                motion_prompt: scene.own_motion_prompt().cloned(),
                clip_model: scene.clip_model().cloned(),
                clip,
                pending_clip: None,
                clip_failure: None,
            })
            .with_cast(scene.cast().to_vec())
            .with_planned_motion(scene.planned_motion().cloned())
            // How it is shot and what its picture was drawn from go with
            // it: the version's clips see the same references (#605). The
            // files keep their names in the copy.
            .with_camera(scene.camera().clone())
            .with_place(scene.place())
            .with_portraits(
                scene.image_portraits().map(|portraits| {
                    portraits
                        .iter()
                        .map(|&(member, used)| (member, copied_portrait(member, used)))
                        .collect()
                }),
                None,
            )
            // An ad's scene keeps what it is, and a composed one its
            // picture (#278): the file is copied with the others.
            .with_kind(
                scene.kind(),
                scene.product_image(),
                scene.shot().map(|shot| ComposedShot {
                    look: shot.look.map(copied_look),
                    ..shot.clone()
                }),
            )
            .with_look(copied_look(scene.look()))
            .with_drawn_references(scene.image_references().to_vec(), Vec::new())
            .with_product_checks(checks)
            // Found media are copied with the version's media (#444): a
            // found scene shows the copy; one whose media was not copied
            // is drawn.
            .with_found(scene.found().and_then(|found| {
                Some(bardo_domain::FoundShot {
                    asset: *assets.get(&found.asset)?,
                    ..found.clone()
                })
            }))
            .with_found_marks(scene.matches_neighbour(), scene.is_reconstruction())
            .with_follow_on(scene.follows_on(), scene.ends_on_image(), scene.continues())
            .with_extends_before(scene.extends_before())
            // Another language writes numbers otherwise and its words
            // fall elsewhere: the version composes the scene again.
            .with_composition(
                scene
                    .composition()
                    .map(|composition| composition.clone().with_entries(entries)),
                None,
            )
            // Its texts stay as written, in the source's language, until
            // its form is saved (#473); its cues move, and are marked, when
            // its scenes are placed on the version's narration.
            .with_composed_marks(bardo_domain::ComposedMarks {
                source_text: other_language,
                cues_moved: false,
            })
            .with_composition_proposed(scene.is_composition_proposed())
            // Its page goes with it (#741), to be filmed once the user
            // settles which words it waits for.
            .with_custom(scene.custom().map(|custom| {
                custom
                    .clone()
                    .map(|custom| custom.for_a_version(entries, other_language))
            }))
            // So do its map or its 3D model and its clip (#735), which
            // plays on while it still fits.
            .with_three_d(scene.three_d().map(|scene| {
                scene
                    .clone()
                    .map(|scene| scene.for_a_version(entries, other_language))
            }))
        })
        .collect();
    ScenePlan::restore(ScenePlanRecord {
        id: ScenePlanId::new(),
        project,
        owner: plan.owner,
        narration: plan.narration,
        generation: copied(&plan.generation),
        scenes,
        updated_at: now,
    })
    .with_cast(cast)
    .with_places(plan.places().to_vec())
}

/// Runs version jobs.
pub(crate) struct LocalizationHandler {
    pub(crate) owner: ProfileId,
    pub(crate) themes: Arc<dyn ThemeRepository>,
    pub(crate) channels: Arc<dyn ChannelRepository>,
    pub(crate) scripts: Arc<dyn ScriptRepository>,
    pub(crate) narrations: Arc<dyn NarrationRepository>,
    pub(crate) plans: Arc<dyn ScenePlanRepository>,
    pub(crate) timelines: Arc<dyn TimelineRepository>,
    pub(crate) media: Arc<dyn MediaAssetRepository>,
    pub(crate) tracks: Arc<dyn MusicTrackRepository>,
    pub(crate) localizations: Arc<dyn LocalizationRepository>,
    /// The style in use, which a version starts with as its own (#383).
    pub(crate) styles: Arc<dyn bardo_domain::LearnedStyleRepository>,
    /// Each video's dossier: a version takes a copy of its source's
    /// (#435).
    pub(crate) dossiers: Arc<dyn bardo_domain::DossierRepository>,
    /// What a run ahead left unseen of them (#506).
    pub(crate) runs_ahead: Arc<dyn bardo_domain::RunAheadRepository>,
    /// The AI reviews of a version's scripts (#790).
    pub(crate) reviews: Arc<dyn bardo_domain::ContentReviewRepository>,
    /// Licence records, declarations and derived links of the media a
    /// version copies (#439).
    pub(crate) rights: Arc<dyn bardo_domain::MediaRightsRepository>,
    /// The excerpts of footage on the basis of commentary (#479).
    pub(crate) excerpts: Arc<dyn bardo_domain::CommentaryExcerptRepository>,
    /// The dossier's media pool (#440).
    pub(crate) pool: Arc<dyn bardo_domain::MediaPoolRepository>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) text: Arc<dyn TextGenerator>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) costs: CostBook,
}

impl JobHandler for LocalizationHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload = LocalizationPayload::parse(payload)?;
        match &payload.channel {
            Some(channel) => {
                let channel = parse_id::<ChannelId>(channel)?;
                let (id, stop, stopping) = (cx.id(), cx.stop(), cx.stopping());
                self.make(&payload, channel, id, &stop, &stopping, cx)
            }
            None => self.adapt_again(&payload, cx.id(), &cx.stop()),
        }
    }
}

/// Fails the job: the source changed or went away since it was asked for.
fn source_gone(detail: &str) -> JobFailure {
    JobFailure::new(JobFailureKind::Unexpected, detail.to_owned())
}

impl LocalizationHandler {
    fn key(&self) -> Result<ApiKey, JobFailure> {
        self.secrets
            .get(self.owner, Provider::Claude)
            .map_err(|e| JobFailure::unexpected(format!("could not read the key: {e}")))?
            .ok_or_else(|| {
                JobFailure::new(
                    JobFailureKind::MissingKey,
                    "no key is saved for the text provider",
                )
            })
    }

    /// Asks Claude for the adaptation. An answer that was lost or cut may
    /// still have been billed: it is recorded on `channel` and `project`.
    fn ask(
        &self,
        payload: &LocalizationPayload,
        job: JobId,
        channel: Option<ChannelId>,
        project: Option<VideoProjectId>,
        stop: &Stop,
    ) -> Result<bardo_domain::GeneratedText, JobFailure> {
        let key = self.key()?;
        let request = TextRequest {
            model: bardo_domain::TextModel::Main,
            effort: TextEffort::Everyday,
            // The adaptation is about as long as the script it adapts,
            // which the prompt carries, at about three characters a token.
            // A language that takes more tokens fits in the room the
            // adapter leaves around this size. A long script needs more
            // than the usual room.
            answer_tokens: Some((payload.prompt.chars().count() as u64).div_ceil(3)),
            instructions: payload.instructions.clone(),
            prompt: payload.prompt.clone(),
            images: Vec::new(),
            format: TextFormat::Json {
                schema: match payload.opening {
                    Some(_) => ADAPTATION_WITH_OPENING_SCHEMA,
                    None => ADAPTATION_SCHEMA,
                }
                .to_owned(),
            },
        };
        let paid_call = PlannedCall::text(CostPurpose::Script, &request);
        let generated = {
            let _paying = self.costs.paying(job, &paid_call, channel, project)?;
            self.text.generate_until(&key, &request, stop)
        };
        generated.map_err(|failure| {
            self.costs
                .record_failed(&failure, &paid_call, Some(job), channel, project);
            JobFailure::new(
                failure.kind.into(),
                crate::text_choice::failed_detail(&failure),
            )
        })
    }

    /// Records what the adaptation cost, on `channel` and, once it exists,
    /// `project`, under `id`: recording the same id again changes nothing.
    fn bill(
        &self,
        id: CostRecordId,
        generated: &bardo_domain::GeneratedText,
        job: JobId,
        channel: Option<ChannelId>,
        project: Option<VideoProjectId>,
    ) {
        self.costs.record_as(
            id,
            PaidCall {
                provider: generated.provider,
                model: &generated.model,
                purpose: CostPurpose::Script,
                usage: generated.usage.into(),
                job: Some(job),
                reported: None,
            },
            channel,
            project,
        );
    }

    /// The adaptation made `version`: its record in Costs, on the channel
    /// alone since it arrived, counts on the version from now on, and the
    /// answer is let go. A run cut short before this finds the version
    /// made on its next run and does it then.
    fn applied(&self, cost: Option<CostRecordId>, version: VideoProjectId, answer: &mut dyn Keeps) {
        if let Some(cost) = cost {
            self.costs.move_to_project(cost, version);
        }
        answer.settle();
    }

    /// Makes the version `payload` asked for, for `channel`.
    ///
    /// The adaptation is kept (`answer`) from the moment it is paid for
    /// and recorded in Costs until the version is started: a run told to
    /// stop before that (the user cancelled, so no project appears in the
    /// other channel behind their back; or the app is closing), cut short
    /// while it copies the source's files, or unable to save the version
    /// leaves it for the job's next run, which does not ask Claude again.
    /// An adaptation that turns out not to be usable is let go, so that
    /// the next run asks again.
    fn make(
        &self,
        payload: &LocalizationPayload,
        channel: ChannelId,
        job: JobId,
        stop: &Stop,
        should_stop: &dyn Fn() -> bool,
        answer: &mut dyn Keeps,
    ) -> Result<(), JobFailure> {
        let source_id = parse_id::<VideoProjectId>(&payload.project)?;
        let version = parse_id::<VideoProjectId>(
            payload
                .version
                .as_deref()
                .ok_or_else(|| JobFailure::unexpected("the version payload has no version"))?,
        )?;
        // An earlier attempt may have saved the version and stopped before
        // the queue recorded it as done.
        if self
            .localizations
            .localization(version)
            .map_err(unexpected)?
            .is_some()
        {
            // Cut short after the version was saved, perhaps before its
            // dossier was copied (#435): a version without one gets it now.
            if self
                .dossiers
                .dossier(version)
                .map_err(unexpected)?
                .is_none()
            {
                crate::dossiers::carry_dossier_to_version(
                    &*self.dossiers,
                    &*self.runs_ahead,
                    source_id,
                    version,
                )
                .map_err(unexpected)?;
            }
            // And the scenes it carries may have yet to say what nobody
            // looked at (#507).
            let plan = |video| self.plans.scene_plan(video).map_err(unexpected);
            if let (Some(source), Some(carried)) = (plan(source_id)?, plan(version)?) {
                crate::run_ahead::carry_unseen_scenes(&*self.runs_ahead, &source, &carried)
                    .map_err(unexpected)?;
            }
            crate::run_ahead::carry_unseen_found(
                &*self.runs_ahead,
                &*self.pool,
                source_id,
                version,
            )
            .map_err(unexpected)?;
            // Its adaptation may still be counted on the channel alone.
            if let Some((_, cost)) = answer.kept() {
                self.applied(cost, version, answer);
            }
            return Ok(());
        }
        let source = self
            .themes
            .project(source_id)
            .map_err(unexpected)?
            .ok_or_else(|| source_gone("the project was removed"))?;
        let target = self
            .channels
            .get(channel)
            .map_err(unexpected)?
            .ok_or_else(|| source_gone("the channel was removed"))?;
        // A loose video (#341) has no project, so no other channel to be
        // made for.
        let source_channel_id = source
            .channel
            .ok_or_else(|| source_gone("a loose video has no versions"))?;
        let mut source_channel = self
            .channels
            .get(source_channel_id)
            .map_err(unexpected)?
            .ok_or_else(|| source_gone("the project's channel was removed"))?;
        // A video that was loose keeps its own language and country (#341).
        if let Some(details) =
            crate::loose::details_of(&*self.themes, &*self.channels, &source).map_err(unexpected)?
        {
            source_channel.details = details;
        }
        let narration = self
            .narrations
            .narration(source.id)
            .map_err(unexpected)?
            .filter(|narration| Some(narration.id.to_string()) == payload.narration)
            .ok_or_else(|| {
                source_gone("the narration changed since the version was asked for; make it again")
            })?;
        let plan = self
            .plans
            .scene_plan(source.id)
            .map_err(unexpected)?
            .filter(|plan| !plan.is_stale(Some(&narration)))
            .ok_or_else(|| source_gone("the scenes are no longer planned on the narration"))?;
        // Asked again from the Jobs screen, the job skips `make_version`:
        // the channel must still take a version.
        let versions = self.localizations.versions(source.id).map_err(unexpected)?;
        if versions.iter().any(|made| made.channel == Some(target.id)) {
            return Err(source_gone(
                "that channel already has a version of this project",
            ));
        }
        let came_from = match self
            .localizations
            .localization(source.id)
            .map_err(unexpected)?
            .and_then(|localization| localization.source)
        {
            Some(id) => self
                .themes
                .project(id)
                .map_err(unexpected)?
                .and_then(|project| project.channel),
            None => None,
        };
        if target.id == source_channel_id
            || Some(target.id) == came_from
            || !other_audience(
                &target,
                source_channel.details.language(),
                source_channel.details.country(),
            )
        {
            return Err(source_gone(
                "the channel speaks the project's language to its country",
            ));
        }
        let spoken = sentences_under(&plan, &narration);
        let gaps = source_gaps(&narration, &spoken);

        // The adaptation is billed on the channel when it arrives, and its
        // record moved to the version once that exists: an unusable,
        // stopped or failed one stays on the channel. Each answer has a
        // record of its own, kept with it: a job that asks again after an
        // answer it could not use has paid twice.
        let (generated, on_channel) = match answer.kept() {
            Some(kept) => kept,
            None => {
                let generated = self.ask(payload, job, Some(target.id), None, stop)?;
                let cost = CostRecordId::new();
                self.bill(cost, &generated, job, Some(target.id), None);
                answer.keep(&generated, cost);
                (generated, Some(cost))
            }
        };
        let saved = (|| -> Result<bool, JobFailure> {
            let adapted: Adapted = serde_json::from_str(&generated.text)
                .map_err(|e| not_usable(generated.provider, &e.to_string()))?;
            let adaptation = join_adapted(&adapted.sentences, &gaps)
                .map_err(|e| not_usable(generated.provider, &e.to_string()))?;
            let angle = match source.theme {
                Some(theme) => self
                    .themes
                    .theme(theme)
                    .map_err(unexpected)?
                    .map(|theme| theme.idea().angle().to_owned())
                    .unwrap_or_default(),
                // A loose video's angle lives in its own settings (#341).
                None => self
                    .themes
                    .video_settings(source.id)
                    .map_err(unexpected)?
                    .map(|settings| settings.angle)
                    .unwrap_or_default(),
            };
            let idea = ThemeIdea::new(&adapted.title, &angle)
                .or_else(|_| ThemeIdea::new(&adapted.title, ""))
                .map_err(|e| {
                    not_usable(
                        generated.provider,
                        &format!("the title is not usable ({e:?})"),
                    )
                })?;
            if should_stop() {
                return Ok(false);
            }

            let now = bardo_domain::now();
            let mut theme = Theme::suggested(
                self.owner,
                target.id,
                source.niche.clone(),
                idea,
                now,
                0,
                None,
            );
            let mut project = theme
                .approve(now)
                .map_err(|e| JobFailure::unexpected(e.to_string()))?;
            project.id = version;
            // Its pictures have the source's shape.
            project.format = Some(source.format(source_channel.details.format()));
            // And its length: a version tells the same video.
            project.length = source.length;
            // Its clips are copies of the source's: the ones still to make
            // match them (#862).
            project.hook_model = source.hook_model;
            // And its style: the images it carries were drawn in it, and
            // the ones drawn next must belong with them (#259).
            project.style = Some(source.style(source_channel.details.style()));
            let generation = Generation {
                id: GenerationId::new(),
                owner: self.owner,
                project: version,
                provider: generated.provider,
                model: generated.model.clone(),
                template: payload.template()?,
                instructions: payload.instructions.clone(),
                prompt: payload.prompt.clone(),
                output: adaptation.text,
                usage: generated.usage,
                generated_at: now,
                job: Some(job),
            };
            let script = Script::first(
                GeneratedScript::new(generation).map_err(|e| {
                    not_usable(
                        generated.provider,
                        &format!("the script is not usable ({e:?})"),
                    )
                })?,
                now,
            );

            // What the source cut does with its scenes and sounds, now.
            let tracks = self.tracks.music_tracks(source.id).map_err(unexpected)?;
            let mut assets = self.media.media_assets(source.id).map_err(unexpected)?;
            assets.retain(|asset| !tracks.holds_back(asset.id));
            let music = tracks
                .in_use()
                .and_then(|track| assets.iter().find(|asset| asset.id == track.asset))
                .cloned();
            let timeline = self
                .timelines
                .saved_timeline(source.id)
                .map_err(unexpected)?;
            // Where the source's performed clips play, the version shows
            // the scenes a rough cut would (#193).
            let performed = crate::editor::PerformedCut::of(
                &self.media.performed_clips(source.id).map_err(unexpected)?,
                &assets,
                &narration,
                self.media
                    .performed_in_rough_cut(source.id)
                    .map_err(unexpected)?,
            );
            let opening = match &timeline {
                Some(saved) => saved.touches.clone(),
                None => crate::touches::first_opening(
                    &*self.themes,
                    &*self.localizations,
                    &source,
                    Some(&source_channel.details),
                    &plan,
                )
                .map_err(unexpected)?,
            };
            let (cut, _) = project_cut(
                &source,
                Some(&source_channel.details),
                &plan,
                &narration,
                timeline.as_ref(),
                &assets,
                music.as_ref(),
                &performed,
                opening,
            );
            let other_language = target.details.language() != source_channel.details.language();
            let carried = CarriedCut::of(&cut, &plan).with_opening(
                cut.touches(),
                (payload.opening.as_deref()).map(|of| AdaptedOpening {
                    of,
                    text: &adapted.opening_text,
                }),
                other_language,
            );

            // The kept drawn backdrops come along, under ids of their own,
            // so the copied product shots keep their looks.
            let mut backdrop_ids: HashMap<BackdropId, BackdropId> = HashMap::new();
            let backdrops: Vec<ShotBackdropDrawing> = self
                .plans
                .shot_backdrops(source.id)
                .map_err(unexpected)?
                .into_iter()
                .filter(|backdrop| backdrop.kept)
                .map(|backdrop| {
                    let id = BackdropId::new();
                    backdrop_ids.insert(backdrop.id, id);
                    ShotBackdropDrawing {
                        id,
                        project: version,
                        job: None,
                        ..backdrop
                    }
                })
                .collect();
            let mut ids: HashMap<MediaAssetId, MediaAssetId> = HashMap::new();
            // Performed clips are lip-synced to the source's narration: the
            // version leaves them out.
            let media: Vec<MediaAsset> = assets
                .iter()
                .filter(|asset| asset.source != bardo_domain::AssetSource::Performed)
                .map(|asset| {
                    let id = MediaAssetId::new();
                    ids.insert(asset.id, id);
                    MediaAsset {
                        id,
                        project: version,
                        ..asset.clone()
                    }
                })
                .collect();
            // A composition names the copy of the entry it named (#472).
            let entry_ids: HashMap<_, _> = self
                .dossiers
                .dossier(source.id)
                .map_err(unexpected)?
                .map(|dossier| {
                    dossier
                        .entries()
                        .iter()
                        .map(|entry| {
                            let copy = crate::dossiers::version_entry_id(version, entry.id);
                            (entry.id, copy)
                        })
                        .collect()
                })
                .unwrap_or_default();
            let new_plan = copy_plan(
                &plan,
                version,
                &backdrop_ids,
                &ids,
                &entry_ids,
                other_language,
                now,
            );
            // What may be done with the copied media comes along (#439).
            let rights = self
                .rights
                .media_rights(source.id)
                .map_err(unexpected)?
                .copied(version, &ids);
            // And the excerpts of what is commented on, off the version's cut
            // until the user puts them back (#479).
            let excerpts = crate::excerpts::copied_excerpts(
                &self
                    .excerpts
                    .commentary_excerpts(source.id)
                    .map_err(unexpected)?,
                version,
                &ids,
                &narration,
                &spoken,
                &adapted.sentences,
            );
            // And its pool, each candidate under its copied asset (#440).
            let pool = bardo_domain::copied_pool(
                &self.pool.candidates(source.id).map_err(unexpected)?,
                version,
                &ids,
            );
            let copied_tracks: Vec<MusicTrack> = tracks
                .all()
                .iter()
                .filter_map(|track| {
                    Some(MusicTrack {
                        asset: *ids.get(&track.asset)?,
                        project: version,
                        ..track.clone()
                    })
                })
                .collect();
            let localization = Localization {
                project: version,
                owner: self.owner,
                source: Some(source.id),
                source_title: source.title.clone(),
                source_language: source_channel.details.language(),
                source_country: source_channel.details.country(),
                source_length: narration_length(&narration),
                sentences: source_sentences(&narration, &spoken),
                plan: new_plan.id,
                scene_sentences: scene_sentences(&plan, &spoken),
                cut: carried,
                created_at: now,
            };

            let mut names: Vec<String> = new_plan
                .files()
                .map(str::to_owned)
                .chain(media.iter().map(|asset| asset.file.clone()))
                .chain(backdrops.iter().map(|backdrop| backdrop.file.clone()))
                .collect();
            names.sort();
            names.dedup();
            let mut copied: Vec<String> = Vec::new();
            let remove_copies = |copied: &[String]| {
                for name in copied {
                    let _ = self.files.remove(version, name);
                }
            };
            for name in &names {
                if let Err(error) = self.files.copy_from(source.id, name, version) {
                    remove_copies(&copied);
                    return Err(JobFailure::unexpected(format!(
                        "could not copy {name} into the version: {error}"
                    )));
                }
                copied.push(name.clone());
                // Previews made for the editor come along when they are there.
                for made in made_from(name) {
                    if self.files.exists(source.id, &made)
                        && self.files.copy_from(source.id, &made, version).is_ok()
                    {
                        copied.push(made);
                    }
                }
            }
            if should_stop() {
                remove_copies(&copied);
                return Ok(false);
            }
            let starts = adaptation.starts;
            let carried_plan = new_plan.clone();
            if let Err(error) = self.localizations.start_version(&NewVersion {
                theme,
                project,
                script,
                starts,
                plan: new_plan,
                media,
                tracks: copied_tracks,
                backdrops,
                rights,
                excerpts,
                pool,
                localization,
            }) {
                remove_copies(&copied);
                return Err(unexpected(error));
            }
            // Saved, it has a folder of its own, which the copies were made
            // without.
            self.files.gather(version);
            // And its source's style in use, as its own (#383): what it
            // plans and scores next belongs with what it carries.
            if let Err(error) = crate::style_in_use::carry_style_to_version(
                &*self.styles,
                &source,
                version,
                target.project,
            ) {
                // A version never follows its channel: with no choice
                // saved it would, so it gets none, or the step fails.
                tracing::warn!("could not give a version its source's style: {error}");
                self.styles
                    .set_video_style(version, bardo_domain::VideoStyle::NoStyle)
                    .map_err(unexpected)?;
            }
            crate::run_ahead::carry_unseen_scenes(&*self.runs_ahead, &plan, &carried_plan)
                .map_err(unexpected)?;
            crate::run_ahead::carry_unseen_found(
                &*self.runs_ahead,
                &*self.pool,
                source.id,
                version,
            )
            .map_err(unexpected)?;
            // And a copy of its source's dossier (#435): the entries stay
            // as they are, and a version's real people are its source's.
            crate::dossiers::carry_dossier_to_version(
                &*self.dossiers,
                &*self.runs_ahead,
                source.id,
                version,
            )
            .map_err(unexpected)?;
            Ok(true)
        })();
        match &saved {
            Ok(true) => self.applied(on_channel, version, answer),
            Err(failure) if failure.kind == JobFailureKind::UnexpectedAnswer => answer.settle(),
            // Stopped, or the version could not be saved: kept.
            Ok(false) | Err(_) => {}
        }
        saved.map(|_| ())
    }

    /// Adapts the version `payload` names again; the new adaptation waits
    /// for review.
    fn adapt_again(
        &self,
        payload: &LocalizationPayload,
        job: JobId,
        stop: &Stop,
    ) -> Result<(), JobFailure> {
        let project = parse_id::<VideoProjectId>(&payload.project)?;
        let saved = self.scripts.script(project).map_err(unexpected)?;
        if saved.as_ref().is_some_and(|script| {
            let by = |script: &GeneratedScript| script.generation().job == Some(job);
            script.source().is_some_and(by) || script.pending().is_some_and(by)
        }) {
            return Ok(());
        }
        let localization = self
            .localizations
            .localization(project)
            .map_err(unexpected)?
            .ok_or_else(|| source_gone("the project is not a version"))?;
        let gaps = match saved.as_ref().and_then(Script::generation) {
            Some(generation) => {
                match self
                    .localizations
                    .adapted_starts(generation.id)
                    .map_err(unexpected)?
                {
                    Some(starts) if starts.len() == localization.sentences.len() => {
                        adaptation_gaps(&generation.output, &starts)
                    }
                    _ => vec![Gap::Space; localization.sentences.len().saturating_sub(1)],
                }
            }
            None => vec![Gap::Space; localization.sentences.len().saturating_sub(1)],
        };
        let channel = self
            .themes
            .project(project)
            .map_err(unexpected)?
            .and_then(|project| project.channel);
        let generated = self.ask(payload, job, channel, Some(project), stop)?;
        self.bill(CostRecordId::new(), &generated, job, channel, Some(project));
        let adapted: Adapted = serde_json::from_str(&generated.text)
            .map_err(|e| not_usable(generated.provider, &e.to_string()))?;
        let adaptation = join_adapted(&adapted.sentences, &gaps)
            .map_err(|e| not_usable(generated.provider, &e.to_string()))?;
        let now = bardo_domain::now();
        let generation = Generation {
            id: GenerationId::new(),
            owner: self.owner,
            project,
            provider: generated.provider,
            model: generated.model,
            template: payload.template()?,
            instructions: payload.instructions.clone(),
            prompt: payload.prompt.clone(),
            output: adaptation.text,
            usage: generated.usage,
            generated_at: now,
            job: Some(job),
        };
        let id = generation.id;
        let generated = GeneratedScript::new(generation).map_err(|e| {
            not_usable(
                generated.provider,
                &format!("the script is not usable ({e:?})"),
            )
        })?;
        // Read again: the user may have edited the script meanwhile.
        let script = match self.scripts.script(project).map_err(unexpected)? {
            Some(mut script) => {
                script.offer(generated);
                script
            }
            None => Script::first(generated, now),
        };
        self.localizations
            .save_adaptation(&script, id, &adaptation.starts)
            .map_err(unexpected)?;
        // The review of a new adaptation this one replaced is no script's.
        crate::content_review::settle_script_reviews(&*self.reviews, project, &script)
            .map_err(unexpected)
    }
}

/// The adaptation `by` wrote cannot be used.
fn not_usable(by: Provider, detail: &str) -> JobFailure {
    crate::text_choice::unusable(Some(by), format!("the adaptation is not usable ({detail})"))
}

impl Bardo {
    fn version_project(&self, id: VideoProjectId) -> Result<VideoProject, LocalizationError> {
        self.themes
            .project(id)?
            .filter(|project| project.owner == self.profile.id)
            .ok_or(LocalizationError::ProjectNotFound)
    }

    /// The version jobs of `source`, oldest first, with their payloads.
    fn version_jobs(&self, source: VideoProjectId) -> Vec<(Job, LocalizationPayload)> {
        let source = source.to_string();
        self.jobs()
            .into_iter()
            .filter_map(|job| {
                let payload = LocalizationPayload::of(&job)?;
                (payload.channel.is_some() && payload.project == source).then_some((job, payload))
            })
            .collect()
    }

    /// The localization template filled for a version in `target`'s
    /// channel (narrated by its narrator) of `source`.
    fn render_localization(
        &self,
        target: &VideoProject,
        source: &SourceFacts<'_>,
        template: &TemplateVersion,
    ) -> Result<RenderedPrompt, ScriptError> {
        let values = self.script_values(target)?;
        let english = Catalog::load(UiLanguage::EnUs);
        let pick = |variable: TemplateVariable| values.get(&variable).cloned().unwrap_or_default();
        let values = TemplateValues::from([
            (
                TemplateVariable::ChannelName,
                pick(TemplateVariable::ChannelName),
            ),
            (
                TemplateVariable::ChannelNiche,
                pick(TemplateVariable::ChannelNiche),
            ),
            (TemplateVariable::Language, pick(TemplateVariable::Language)),
            (TemplateVariable::Country, pick(TemplateVariable::Country)),
            (TemplateVariable::Persona, pick(TemplateVariable::Persona)),
            (
                TemplateVariable::SourceLanguage,
                english
                    .get(Text::ContentLanguageName(source.language))
                    .into_owned(),
            ),
            (
                TemplateVariable::SourceCountry,
                english.get(Text::CountryName(source.country)).into_owned(),
            ),
            (TemplateVariable::ThemeTitle, source.title.to_owned()),
            (
                TemplateVariable::NarrationSentences,
                sentence_lines(source.sentences, source.length),
            ),
        ]);
        template.body.render(&values).map_err(|missing| {
            // Every localization variable has a value above.
            ScriptError::Repository(RepositoryError(Box::new(missing)))
        })
    }

    /// The project `source` would start as in `channel`, to fill the
    /// template with: the channel's facts and narrator.
    fn planned_version(source: &VideoProject, channel: &Channel) -> VideoProject {
        VideoProject {
            id: VideoProjectId::new(),
            channel: Some(channel.id),
            persona: None,
            ..source.clone()
        }
    }

    /// The opening line of `source`'s cut, for a version to have it in its
    /// language (#863); `None` for a cut that shows none.
    fn opening_to_adapt(
        &self,
        source: &VideoProject,
        channel: &bardo_domain::ChannelDetails,
        plan: &ScenePlan,
    ) -> Result<Option<Touches>, RepositoryError> {
        let saved = self.timelines.saved_timeline(source.id)?;
        let opening = self.starting_opening(source, Some(channel), plan, saved.as_ref())?;
        Ok(Some(opening).filter(|opening| {
            opening.opening != Default::default() && !opening.line.trim().is_empty()
        }))
    }

    /// The channel of the project `project` is a version of: a version is
    /// not made back for it.
    fn came_from(&self, project: VideoProjectId) -> Result<Option<ChannelId>, RepositoryError> {
        Ok(
            match self
                .localizations
                .localization(project)?
                .and_then(|localization| localization.source)
            {
                Some(id) => self.themes.project(id)?.and_then(|project| project.channel),
                None => None,
            },
        )
    }

    /// The Script stage's versions section of `project`.
    pub fn versions(&self, project: VideoProjectId) -> Result<VersionsView, LocalizationError> {
        let _writing = self.writing_for(project);
        let project = self.version_project(project)?;
        let channel_name = |id: ChannelId| -> Result<Option<String>, RepositoryError> {
            Ok(self
                .channels
                .get(id)?
                .map(|channel| channel.details.name().to_owned()))
        };
        let localization = self.localizations.localization(project.id)?;
        let source = match &localization {
            Some(localization) => {
                let from = match localization.source {
                    Some(id) => self.themes.project(id)?,
                    None => None,
                };
                Some(VersionSource {
                    project: from.as_ref().map(|project| project.id),
                    title: localization.source_title.clone(),
                    channel: match from.as_ref().and_then(|project| project.channel) {
                        Some(channel) => channel_name(channel)?,
                        None => None,
                    },
                    language: localization.source_language,
                    country: localization.source_country,
                })
            }
            None => None,
        };

        let mut made = Vec::new();
        for version in self.localizations.versions(project.id)? {
            let Some(channel) = version.channel else {
                continue;
            };
            let Some(channel) = self.channels.get(channel)? else {
                continue;
            };
            made.push(MadeVersion {
                channel: channel.details.name().to_owned(),
                language: channel.details.language(),
                country: channel.details.country(),
                project: version,
            });
        }

        // A loose video (#341) has no project, so no channel to be made
        // for.
        let Some(own_channel) = project.channel else {
            return Ok(VersionsView {
                source,
                made,
                targets: Vec::new(),
                blocked: Some(VersionBlock::NoChannel),
                job: None,
                job_channel: None,
            });
        };
        let mut own = self
            .channels
            .get(own_channel)?
            .ok_or(LocalizationError::ProjectNotFound)?;
        // A video that was loose keeps its own language and country (#341).
        if let Some(details) = self.video_details(&project)? {
            own.details = details;
        }
        let came_from = self.came_from(project.id)?;
        let narration = self.narrations.narration(project.id)?;
        let plan = self.scene_plans.scene_plan(project.id)?;
        let channels: Vec<Channel> = self
            .channels
            .list(self.profile.id)?
            .into_iter()
            .filter(|channel| {
                channel.id != own.id
                    && channel.project == own.project
                    && Some(channel.id) != came_from
                    && other_audience(channel, own.details.language(), own.details.country())
                    && !made
                        .iter()
                        .any(|made| made.project.channel == Some(channel.id))
            })
            .collect();
        let blocked = match (&narration, &plan) {
            _ if project.is_ad() => Some(VersionBlock::Ad),
            (None, _) => Some(VersionBlock::NoNarration),
            (Some(narration), plan)
                if plan
                    .as_ref()
                    .is_none_or(|plan| plan.is_stale(Some(narration))) =>
            {
                Some(VersionBlock::NoPlan)
            }
            _ if channels.is_empty() => Some(VersionBlock::NoChannel),
            _ => None,
        };
        let mut targets = Vec::new();
        if let (None, Some(narration), Some(plan)) = (blocked, &narration, &plan) {
            let template = self.channel_template(TemplateKind::Localization, project.channel)?;
            let sentences = source_sentences(narration, &sentences_under(plan, narration));
            let facts = SourceFacts {
                language: own.details.language(),
                country: own.details.country(),
                title: &project.title,
                sentences: &sentences,
                length: narration_length(narration),
            };
            let opening = self.opening_to_adapt(&project, &own.details, plan)?;
            for channel in channels {
                let planned = Self::planned_version(&project, &channel);
                let mut rendered = self.render_localization(&planned, &facts, &template)?;
                add_opening(&mut rendered, opening.as_ref());
                let (_checks, review) =
                    self.version_review_ahead(&project, &channel, &sentences)?;
                let calls: Vec<PlannedCall> = [adaptation_call(&rendered)]
                    .into_iter()
                    .chain(review)
                    .collect();
                targets.push(VersionTarget {
                    channel: channel.id,
                    name: channel.details.name().to_owned(),
                    language: channel.details.language(),
                    country: channel.details.country(),
                    narrator: self
                        .narrator(&planned)?
                        .map(|persona| persona.details.name().to_owned()),
                    estimate: self.estimate(&calls)?,
                    template: template.number,
                });
            }
        }

        let latest = self.version_jobs(project.id).pop();
        let job_channel = match latest.as_ref().and_then(|(_, p)| p.channel.as_deref()) {
            Some(id) => match uuid::Uuid::parse_str(id) {
                Ok(id) => channel_name(ChannelId::from(id))?,
                Err(_) => None,
            },
            None => None,
        };
        Ok(VersionsView {
            source,
            made,
            targets,
            blocked,
            job: latest.map(|(job, _)| job),
            job_channel,
        })
    }

    /// Starts a job in which Claude adapts `project` for `channel`, which
    /// then becomes a new project there. Past Claude's budget it needs
    /// `consent`.
    pub fn make_version(
        &self,
        project: VideoProjectId,
        channel: ChannelId,
        consent: BudgetConsent,
    ) -> Result<JobId, LocalizationError> {
        let _writing = self.writing_for(project);
        let project = self.version_project(project)?;
        if project.is_ad() {
            return Err(LocalizationError::AdProject);
        }
        if self.work_busy(&Work::Versions(project.id.to_string())) {
            return Err(LocalizationError::Busy);
        }
        let target = self
            .channels
            .get(channel)?
            .filter(|channel| channel.owner == self.profile.id)
            .ok_or(LocalizationError::ChannelNotFound)?;
        let mut own = match project.channel {
            Some(channel) => self.channels.get(channel)?,
            None => None,
        }
        .ok_or(LocalizationError::ChannelNotFound)?;
        // A video that was loose keeps its own language and country (#341).
        if let Some(details) = self.video_details(&project)? {
            own.details = details;
        }
        // Versions stay inside the project: another project's channel is
        // never offered.
        if target.project != own.project {
            return Err(LocalizationError::ChannelNotFound);
        }
        if target.id == own.id
            || Some(target.id) == self.came_from(project.id)?
            || !other_audience(&target, own.details.language(), own.details.country())
        {
            return Err(LocalizationError::SameAudience);
        }
        if self
            .localizations
            .versions(project.id)?
            .iter()
            .any(|version| version.channel == Some(target.id))
        {
            return Err(LocalizationError::AlreadyMade);
        }
        let narration = self
            .narrations
            .narration(project.id)?
            .ok_or(LocalizationError::NoNarration)?;
        let plan = self
            .scene_plans
            .scene_plan(project.id)?
            .filter(|plan| !plan.is_stale(Some(&narration)))
            .ok_or(LocalizationError::NoPlan)?;
        if self.work_key_state(Provider::Claude) == KeyState::NotSet {
            return Err(LocalizationError::MissingKey(Provider::Claude));
        }
        let template = self.channel_template(TemplateKind::Localization, project.channel)?;
        let sentences = source_sentences(&narration, &sentences_under(&plan, &narration));
        let facts = SourceFacts {
            language: own.details.language(),
            country: own.details.country(),
            title: &project.title,
            sentences: &sentences,
            length: narration_length(&narration),
        };
        let planned = Self::planned_version(&project, &target);
        let mut rendered = self.render_localization(&planned, &facts, &template)?;
        let opening = self.opening_to_adapt(&project, &own.details, &plan)?;
        add_opening(&mut rendered, opening.as_ref());
        let call = adaptation_call(&rendered);
        let payload = LocalizationPayload {
            project: project.id.to_string(),
            channel: Some(target.id.to_string()),
            version: Some(planned.id.to_string()),
            narration: Some(narration.id.to_string()),
            template: template.id.to_string(),
            template_number: template.number,
            instructions: rendered.instructions,
            prompt: rendered.prompt,
            note: None,
            opening: opening.map(|opening| opening.line),
        };
        // The same version was asked for and its adaptation paid for, and
        // the version was not started (its job was cancelled as the answer
        // arrived, or could not save it): its job goes on from that
        // adaptation. Only the id it gave the version differs.
        let work = Work::Versions(project.id.to_string());
        if let Some(kept) = self.kept_answer(&work, |job| {
            LocalizationPayload::of(job).is_some_and(|asked| {
                LocalizationPayload {
                    version: payload.version.clone(),
                    ..asked
                } == payload
            })
        }) {
            // Not queued (another window got to it first): nothing new is
            // paid for beside it.
            return match self.jobs.retry(kept) {
                Ok(()) => Ok(kept),
                Err(_) => Err(LocalizationError::Busy),
            };
        }
        let (checks, review) = self.version_review_ahead(&project, &target, &sentences)?;
        let calls: Vec<PlannedCall> = [call].into_iter().chain(review).collect();
        if let Err(estimate) = self.check_budget(&calls, consent)? {
            return Err(LocalizationError::OverBudget(estimate));
        }
        drop(checks);
        let job = Job::new(self.profile.id, JobKind::Localization, payload.to_json());
        self.note_due_review(
            &planned,
            bardo_domain::ReviewKind::Script,
            job.id(),
            consent,
        )?;
        Ok(self.jobs.enqueue(job)?)
    }

    /// The review that follows the version `source` starts in `target`'s
    /// channel, when that channel has it run by itself (#790), and the
    /// guard under which it is priced: who checks the new video is that
    /// channel's to say, and who writes it stays as it is.
    fn version_review_ahead(
        &self,
        source: &VideoProject,
        target: &Channel,
        sentences: &[SourceSentence],
    ) -> Result<(crate::Writing, Option<PlannedCall>), RepositoryError> {
        let checks = crate::working_with(
            crate::text_choice::writing_now(),
            Some(self.checker_of_new_video(&target.details)),
        );
        let on = target
            .details
            .reviews()
            .is_on(bardo_domain::ReviewKind::Script)
            && self.checker_ready(self.payer_of(source.id)?).is_ok();
        Ok((
            checks,
            on.then(|| {
                crate::content_review::call_ahead(Some(crate::content_review::source_chars(
                    sentences,
                )))
            }),
        ))
    }

    /// The prompt adapting the version `project` again, from what it
    /// carried; with `notes`, from what should change in the adaptation it
    /// has (#790, #854).
    pub(crate) fn render_adaptation(
        &self,
        project: &VideoProject,
        localization: &Localization,
        template: &TemplateVersion,
        notes: Option<&ScriptNotes>,
    ) -> Result<RenderedPrompt, ScriptError> {
        let facts = SourceFacts {
            language: localization.source_language,
            country: localization.source_country,
            title: &localization.source_title,
            sentences: &localization.sentences,
            length: localization.source_length,
        };
        let mut rendered = self.render_localization(project, &facts, template)?;
        if let Some(notes) = notes {
            rendered.prompt = format!("{}\n\n{}", rendered.prompt, notes.block(true));
        }
        Ok(rendered)
    }

    /// Starts a job adapting the version `project` again; the new
    /// adaptation waits for review. Called by `generate_script`, which
    /// checked the key and that nothing runs.
    pub(crate) fn adapt_version_again(
        &self,
        project: &VideoProject,
        localization: &Localization,
        notes: Option<&ScriptNotes>,
        consent: BudgetConsent,
    ) -> Result<JobId, ScriptError> {
        let template = self.channel_template(TemplateKind::Localization, project.channel)?;
        let rendered = self.render_adaptation(project, localization, &template, notes)?;
        let calls: Vec<PlannedCall> = [adaptation_call(&rendered)]
            .into_iter()
            .chain(self.script_review_ahead(project, Some(localization))?)
            .collect();
        if let Err(estimate) = self.check_video_budget(project.id, &calls, consent)? {
            return Err(ScriptError::OverBudget(estimate));
        }
        let payload = LocalizationPayload {
            project: project.id.to_string(),
            channel: None,
            version: None,
            narration: None,
            template: template.id.to_string(),
            template_number: template.number,
            instructions: rendered.instructions,
            prompt: rendered.prompt,
            note: notes.and_then(ScriptNotes::own),
            opening: None,
        };
        let job = Job::new(self.profile.id, JobKind::Localization, payload.to_json());
        self.note_due_review(project, bardo_domain::ReviewKind::Script, job.id(), consent)?;
        Ok(self.jobs.enqueue(job)?)
    }

    /// The paid calls adapting the version again takes: the adaptation, and
    /// the review that follows it by itself.
    pub(crate) fn adaptation_calls_ahead(
        &self,
        project: &VideoProject,
        localization: &Localization,
        notes: Option<&ScriptNotes>,
    ) -> Result<Vec<PlannedCall>, ScriptError> {
        let template = self.channel_template(TemplateKind::Localization, project.channel)?;
        let rendered = self.render_adaptation(project, localization, &template, notes)?;
        Ok([adaptation_call(&rendered)]
            .into_iter()
            .chain(self.script_review_ahead(project, Some(localization))?)
            .collect())
    }

    /// What adapting the version again would cost, with its template.
    pub(crate) fn adaptation_estimate(
        &self,
        project: &VideoProject,
        localization: &Localization,
    ) -> Result<(TemplateVersion, SpendEstimate), ScriptError> {
        let _writing = self.writing_for(project.id);
        let template = self.channel_template(TemplateKind::Localization, project.channel)?;
        let estimate =
            self.estimate(&self.adaptation_calls_ahead(project, localization, None)?)?;
        Ok((template, estimate))
    }

    /// The Scenes stage's part for a version: whether its carried scenes
    /// can be placed on its narration, and once they are, what to look at.
    pub(crate) fn version_scenes(
        &self,
        project: VideoProjectId,
        plan: Option<&ScenePlan>,
        narration: Option<&Narration>,
    ) -> Result<Option<VersionScenes>, RepositoryError> {
        let Some(localization) = self.localizations.localization(project)? else {
            return Ok(None);
        };
        let Some(plan) = plan.filter(|plan| localization.carries(plan)) else {
            return Ok(Some(VersionScenes {
                can_place: false,
                notes: Vec::new(),
            }));
        };
        let stale = plan.is_stale(narration);
        Ok(Some(VersionScenes {
            can_place: stale && narration.is_some(),
            notes: if stale {
                Vec::new()
            } else {
                placed_scene_notes(&localization, plan)
            },
        }))
    }

    /// Places the scenes the version carried on its narration and builds
    /// its cut from the carried one.
    pub fn place_scenes(&self, project: VideoProjectId) -> Result<ScenePlan, LocalizationError> {
        let project = self.version_project(project)?;
        let localization = self
            .localizations
            .localization(project.id)?
            .ok_or(LocalizationError::NotAVersion)?;
        let narration = self
            .narrations
            .narration(project.id)?
            .ok_or(LocalizationError::NoNarration)?;
        let plan = self
            .scene_plans
            .scene_plan(project.id)?
            .filter(|plan| localization.carries(plan) && plan.is_stale(Some(&narration)))
            .ok_or(LocalizationError::NothingToPlace)?;
        if self.scenes_busy(project.id)
            || self.clips_busy(project.id)
            || self.narration_busy(project.id)
        {
            return Err(LocalizationError::ScenesBusy);
        }
        let script = self
            .scripts
            .script(project.id)?
            .ok_or(LocalizationError::NothingToPlace)?;
        // One adapted from the original: its sentences have their places.
        let adaptation = script
            .generation()
            .ok_or(LocalizationError::NothingToPlace)?;
        let starts = self
            .localizations
            .adapted_starts(adaptation.id)?
            .filter(|starts| starts.len() == localization.sentences.len())
            .ok_or(LocalizationError::NothingToPlace)?;
        let words = sentence_words(&adaptation.output, &starts, &narration);
        let times = sentence_times(&words, &narration);
        let now = bardo_domain::now();
        let placed = place_scenes(
            &plan,
            &localization.scene_sentences,
            &words,
            &narration,
            now,
        );
        let map = localization.time_map(&times, narration_length(&narration));
        let media = self.media_assets.media_assets(project.id)?;
        let mut carried = localization.cut.clone();
        carried.opening = self.with_words_covered(carried.opening)?;
        let cut = localized_cut(&placed, &narration, &carried, &map, &media);
        let saved = cut.to_saved(
            project.id,
            self.profile.id,
            bardo_domain::CutBasis::Plan {
                scene_plan: placed.id,
                narration: narration.id,
            },
            now,
        );
        self.localizations.place_scenes(&placed, &saved)?;
        // Its composed scenes are composed again on its narration, for
        // free (#503).
        self.compose_waiting_quietly(project.id);
        Ok(placed)
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::{ChannelDraft, CostRepository, JobState, Persona};

    use super::*;
    use crate::scenes::tests::{Harness, done, wait_done};

    const ADAPTED: [&str; 4] = [
        "Once upon a time, in 1969, there was a probe.",
        "It flew far away.",
        "The signal vanished in March.",
        "Nobody knows why.",
    ];

    fn answer(h: &Harness, sentences: &[&str]) {
        h.answer(
            serde_json::json!({
                "title": "The Probe That Never Came Home",
                "sentences": sentences,
            })
            .to_string(),
        );
    }

    fn narrator(app: &Bardo) -> Persona {
        app.personas()
            .unwrap()
            .into_iter()
            .find(|p| p.details.name() == "Documentary Narrator (en-US)")
            .unwrap()
    }

    /// An English channel for the United States, narrated as the source.
    fn english_channel(app: &Bardo) -> Channel {
        app.create_channel(ChannelDraft {
            name: "Lost Signals".into(),
            niche: "space history".into(),
            language: ContentLanguage::English,
            country: Country::UnitedStates,
            default_persona: Some(narrator(app).id),
            ..ChannelDraft::default()
        })
        .unwrap()
    }

    /// A drawn source project, an English channel and the version made
    /// for it.
    fn made(h: &Harness, app: &Bardo) -> (VideoProject, Channel, VideoProject) {
        let (source, _) = h.drawn_project(app);
        let channel = english_channel(app);
        answer(h, &ADAPTED);
        done(
            app,
            app.make_version(source.id, channel.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let version = app.versions(source.id).unwrap().made[0].project.clone();
        (source, channel, version)
    }

    #[test]
    fn a_version_whose_answer_is_lost_is_asked_for_once_and_is_in_costs_of_its_channel() {
        use crate::costs::tests::lost_answer;

        let h = Harness::new();
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let channel = english_channel(&app);
        let before = h.text.requests().len();
        *h.text.failure.lock().unwrap() = Some(lost_answer());
        let id = app
            .make_version(source.id, channel.id, BudgetConsent::Ask)
            .unwrap();
        let job = wait_done(&app, id);
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.attempts(), 1, "not made again by the queue");
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::AnswerLost);
        assert_eq!(h.text.requests().len() - before, 1);
        assert_eq!(h.text.unstoppable(), 0, "the job hands over its stop");
        // The source's own script is a Script cost too: this one is the job's.
        let costs: Vec<_> =
            h.db.recent_costs(app.profile().id, CostPurpose::Script, 10)
                .unwrap()
                .into_iter()
                .filter(|cost| cost.job == Some(id))
                .collect();
        assert_eq!(
            costs.len(),
            1,
            "the adaptation may have been written and billed"
        );
        assert_eq!(costs[0].channel, Some(channel.id));
        assert_eq!(costs[0].project, None, "no version exists yet");
    }

    #[test]
    fn a_version_starts_in_the_channel_with_the_adapted_script_and_copies() {
        let h = Harness::new();
        let app = h.start();
        let (source, plan) = h.drawn_project(&app);
        let channel = english_channel(&app);
        // The source follows its channel's default style (#383).
        let style = {
            let mut draft = bardo_domain::LearnedStyleDraft {
                name: "Quiet explainer".into(),
                ..Default::default()
            };
            *draft.section_mut(bardo_domain::StyleSection::Music) = "Sparse piano, slow.".into();
            app.create_learned_style(None, draft).unwrap()
        };
        let used = bardo_domain::StyleInUse {
            style: style.id,
            switches: bardo_domain::StyleSwitches::of(&[bardo_domain::StyleSection::Music]),
        };
        app.set_default_style(source.channel.unwrap(), Some(used))
            .unwrap();
        // And its hook was made with the model from before (#862).
        app.themes
            .set_project_hook_model(source.id, bardo_domain::HookModel::Kling26)
            .unwrap();
        let before = app.versions(source.id).unwrap();
        assert_eq!(before.blocked, None);
        assert_eq!(before.source, None);
        let target = &before.targets[0];
        assert_eq!(before.targets.len(), 1);
        assert_eq!(target.channel, channel.id);
        assert_eq!(target.language, ContentLanguage::English);
        assert_eq!(
            target.narrator.as_deref(),
            Some("Documentary Narrator (en-US)")
        );

        answer(&h, &ADAPTED);
        let job = done(
            &app,
            app.make_version(source.id, channel.id, BudgetConsent::Ask)
                .unwrap(),
        );
        assert_eq!(job.kind(), JobKind::Localization);
        let request = h.text.requests().pop().unwrap();
        assert!(matches!(request.format, TextFormat::Json { .. }));
        // The adaptation is as long as the script: room by its length.
        assert_eq!(
            request.answer_tokens,
            Some((request.prompt.chars().count() as u64).div_ceil(3))
        );
        assert!(
            request.instructions.contains("English"),
            "{}",
            request.instructions
        );
        assert!(request.instructions.contains("Portuguese"));
        assert!(request.instructions.contains("United States"));
        assert!(
            request.prompt.contains("Channel: Lost Signals"),
            "{}",
            request.prompt
        );
        assert!(request.prompt.contains("[0] 0:00-"), "{}", request.prompt);
        assert!(request.prompt.contains("[3] "));
        assert!(request.prompt.contains("Ninguém sabe por quê."));
        assert!(request.prompt.contains("The probe that never came home"));

        let after = app.versions(source.id).unwrap();
        assert_eq!(after.made.len(), 1);
        assert_eq!(after.made[0].channel, "Lost Signals");
        assert!(after.targets.is_empty());
        assert_eq!(after.blocked, Some(VersionBlock::NoChannel));
        let version = &after.made[0].project;
        assert_eq!(version.channel, Some(channel.id));
        assert_eq!(version.title, "The Probe That Never Came Home");
        // The source's channel makes long videos; the English one short.
        assert_eq!(version.format, Some(bardo_domain::VideoFormat::Long));
        assert_eq!(version.hook_model, bardo_domain::HookModel::Kling26);
        assert_eq!(
            app.video_projects(channel.id).unwrap(),
            std::slice::from_ref(version)
        );

        let script = app.script(version.id).unwrap().script.unwrap();
        assert_eq!(script.text().as_str(), ADAPTED.join(" "));
        assert_eq!(script.generation().unwrap().job, Some(job.id()));
        assert!(!app.script(version.id).unwrap().takes_own);
        assert!(app.may_write_script(version.id).is_err());
        assert_eq!(
            app.script(version.id).unwrap().template.body.kind(),
            TemplateKind::Localization
        );

        let copied = app.scenes(version.id).unwrap().plan.unwrap();
        assert_ne!(copied.id, plan.id);
        assert_eq!(copied.project, version.id);
        assert_eq!(copied.scenes().len(), plan.scenes().len());
        for (copy, original) in copied.scenes().iter().zip(plan.scenes()) {
            let (copy, original) = (copy.image().unwrap(), original.image().unwrap());
            assert_eq!(copy.file, original.file);
            assert_ne!(copy.generation.id, original.generation.id);
            assert_eq!(copy.generation.project, version.id);
            assert_eq!(copy.generation.prompt, original.generation.prompt);
            assert!(h.files.exists(version.id, &copy.file));
            assert!(h.files.exists(source.id, &original.file));
        }
        assert_eq!(h.files.gathered(), [version.id]);
        // The source is as it was.
        assert_eq!(app.scenes(source.id).unwrap().plan.unwrap(), plan);

        let of = app.versions(version.id).unwrap().source.unwrap();
        assert_eq!(of.project, Some(source.id));
        assert_eq!(of.title, "The probe that never came home");
        assert_eq!(of.language, ContentLanguage::Portuguese);

        // It starts with the style its source used, as its own.
        assert_eq!(
            app.styles.video_style(version.id).unwrap(),
            bardo_domain::VideoStyle::Own(used)
        );

        // Only the adaptation is billed on the version, in its channel.
        let costs = app.cost_book.costs.project_costs(version.id).unwrap();
        assert_eq!(costs.len(), 1);
        assert_eq!(costs[0].purpose, CostPurpose::Script);
        assert_eq!(costs[0].channel, Some(channel.id));
        assert_eq!(costs[0].job, Some(job.id()));
    }

    #[test]
    fn a_version_opens_on_the_source_s_line_in_its_language() {
        let h = Harness::new();
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let channel = english_channel(&app);
        app.save_word_list(bardo_domain::WordList::Masked, &["droga".into()])
            .unwrap();
        // None on the source: the request says nothing of one.
        let quiet = app.versions(source.id).unwrap().targets[0].estimate.clone();
        let mut editor = app.open_editor(source.id).unwrap();
        app.set_opening_line(&mut editor, "Ninguém ouviu a <droga> da sonda.")
            .unwrap();
        let told = app.versions(source.id).unwrap().targets[0].estimate.clone();
        assert_ne!(told, quiet, "the estimate counts the line");
        h.answer(
            serde_json::json!({
                "title": "The Probe",
                "sentences": ADAPTED,
                "opening_text": " Nobody heard the damned  probe. ",
            })
            .to_string(),
        );
        done(
            &app,
            app.make_version(source.id, channel.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let request = h.text.requests().pop().unwrap();
        assert!(
            request
                .prompt
                .contains("<opening_text>\nNinguém ouviu a &lt;d"),
            "{}",
            request.prompt
        );
        assert!(!request.prompt.contains("droga"), "sent covered");
        let TextFormat::Json { schema, .. } = &request.format else {
            panic!("a typed answer")
        };
        assert!(schema.to_string().contains("opening_text"));

        let version = app.versions(source.id).unwrap().made[0].project.clone();
        let carried = app
            .localizations
            .localization(version.id)
            .unwrap()
            .unwrap()
            .cut
            .opening;
        assert_eq!(carried.opening, bardo_domain::OpeningLine::Start);
        assert_eq!(carried.line, "Nobody heard the damned probe.");
    }

    #[test]
    fn a_version_whose_line_has_no_translation_starts_with_it_off() {
        let h = Harness::new();
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let channel = english_channel(&app);
        let mut editor = app.open_editor(source.id).unwrap();
        app.set_opening_line(&mut editor, "Ninguém ouviu a sonda.")
            .unwrap();
        // An answer without the line, as one kept from before it was asked.
        answer(&h, &ADAPTED);
        done(
            &app,
            app.make_version(source.id, channel.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let version = app.versions(source.id).unwrap().made[0].project.clone();
        let made = app.localizations.localization(version.id).unwrap().unwrap();
        assert_eq!(made.cut.opening, Touches::default());
    }

    #[test]
    fn a_version_copies_its_found_media_with_their_records_and_declarations() {
        use bardo_domain::{
            AssetSource, BasisKind, Declaration, DeclarationDraft, LicenceCode, LicenceRecord,
            LicenceRecordId, MediaAsset, MediaKind, MediaRightsRepository, PictureSize,
            ProjectFiles,
        };
        let h = Harness::new();
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let channel = english_channel(&app);
        let asset = |source_kind: AssetSource, name: &str| {
            let id = MediaAssetId::new();
            let file = MediaAsset::file_name(id, name);
            h.files.write(source.id, &file, name.as_bytes()).unwrap();
            MediaAsset {
                id,
                project: source.id,
                owner: source.owner,
                kind: MediaKind::Picture,
                source: source_kind,
                file,
                name: name.into(),
                duration: Duration::ZERO,
                picture: Some(PictureSize::new(800, 600)),
                imported_at: SystemTime::now(),
            }
        };
        let found = asset(AssetSource::Found, "probe.jpg");
        let licence = LicenceCode::UsGov;
        let record = LicenceRecord {
            id: LicenceRecordId::new(),
            project: source.id,
            asset: found.id,
            bank: "nasa".into(),
            result_id: "probe".into(),
            page: "https://images.nasa.gov/details/probe".into(),
            raw_licence: "{}".into(),
            title: "Probe".into(),
            author: "NASA".into(),
            author_page: None,
            licence,
            stated: vec![licence],
            mapping: None,
            credit_line: "Probe, NASA".into(),
            conditions: licence.conditions(),
            found_at: SystemTime::now(),
            downloaded_at: SystemTime::now(),
            size: 9,
            checksum: "d".repeat(64),
        };
        h.db.save_found_asset(&found, &record).unwrap();
        h.db.link_derived_clip(source.id, "bridge-1.mp4", &[record.id])
            .unwrap();
        let kit = asset(AssetSource::Imported, "kit.png");
        let declaration = Declaration::new(
            kit.id,
            source.id,
            &DeclarationDraft {
                basis: BasisKind::Permission,
                detail: "The agency".into(),
                credit_line: "Courtesy of the agency".into(),
                notice: String::new(),
                confirmed: true,
            },
            SystemTime::now(),
        )
        .unwrap();
        h.db.save_declared_import(&kit, &declaration).unwrap();
        // The pool comes along too (#440): the downloaded candidate with its
        // asset's copy, the waiting one as it is.
        let pool_result = |n| {
            let result =
                crate::media_pool::testing::result(bardo_domain::BankCode::Nasa, n, "us-gov");
            (result, licence, vec![licence])
        };
        let mut downloaded =
            bardo_domain::candidate_of(source.id, "probe", &pool_result(1), SystemTime::now());
        downloaded.state = bardo_domain::CandidateState::Approved;
        downloaded.asset = Some(found.id);
        let waiting =
            bardo_domain::candidate_of(source.id, "probe", &pool_result(2), SystemTime::now());
        bardo_domain::MediaPoolRepository::add_candidates(
            &*h.db,
            &[downloaded.clone(), waiting.clone()],
        )
        .unwrap();

        answer(&h, &ADAPTED);
        done(
            &app,
            app.make_version(source.id, channel.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let version = app.versions(source.id).unwrap().made[0].project.clone();
        let media = h.db.media_assets(version.id).unwrap();
        let copy_of = |file: &str| media.iter().find(|asset| asset.file == file).unwrap();
        let (new_found, new_kit) = (copy_of(&found.file), copy_of(&kit.file));
        assert_ne!(new_found.id, found.id);
        assert!(h.files.exists(version.id, &found.file));
        let rights = h.db.media_rights(version.id).unwrap();
        assert_eq!(rights.licences.len(), 1);
        assert_eq!(rights.licences[0].asset, new_found.id);
        assert_eq!(rights.licences[0].page, record.page);
        assert_ne!(rights.licences[0].id, record.id);
        assert_eq!(rights.derived.len(), 1);
        assert_eq!(rights.derived[0].record, rights.licences[0].id);
        assert_eq!(rights.declarations.len(), 1);
        assert_eq!(rights.declarations[0].asset, new_kit.id);
        assert_eq!(rights.declarations[0].basis, declaration.basis);
        let pool = bardo_domain::MediaPoolRepository::candidates(&*h.db, version.id).unwrap();
        assert_eq!(pool.len(), 2);
        assert!(pool.iter().all(|candidate| candidate.project == version.id));
        let copy = pool.iter().find(|c| c.page == downloaded.page).unwrap();
        assert_ne!(copy.id, downloaded.id);
        assert_eq!(copy.asset, Some(new_found.id));
        assert_eq!(copy.state, bardo_domain::CandidateState::Approved);
        let copy = pool.iter().find(|c| c.page == waiting.page).unwrap();
        assert_eq!(
            (copy.asset, copy.state),
            (None, bardo_domain::CandidateState::Waiting)
        );
        // The source keeps its own.
        let kept = h.db.media_rights(source.id).unwrap().licences;
        assert_eq!(
            (kept.len(), kept[0].id, kept[0].asset),
            (1, record.id, found.id)
        );
    }

    #[test]
    fn an_adaptation_with_another_count_fails_and_leaves_nothing() {
        let h = Harness::new();
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let channel = english_channel(&app);
        answer(&h, &ADAPTED[..3]);
        let job = wait_done(
            &app,
            app.make_version(source.id, channel.id, BudgetConsent::Ask)
                .unwrap(),
        );
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(
            job.failure().map(|f| f.kind),
            Some(JobFailureKind::UnexpectedAnswer)
        );
        let view = app.versions(source.id).unwrap();
        assert!(view.made.is_empty());
        assert_eq!(view.job.as_ref().map(Job::id), Some(job.id()));
        assert_eq!(view.job_channel.as_deref(), Some("Lost Signals"));
        assert_eq!(view.targets.len(), 1);
        assert!(app.video_projects(channel.id).unwrap().is_empty());
        // The answer was paid for: on the channel, with no project.
        let costs = app
            .cost_book
            .costs
            .recent_costs(app.profile.id, CostPurpose::Script, 10)
            .unwrap();
        let billed: Vec<_> = costs
            .iter()
            .filter(|cost| cost.job == Some(job.id()))
            .collect();
        assert_eq!(billed.len(), 1);
        assert_eq!(billed[0].channel, Some(channel.id));
        assert_eq!(billed[0].project, None);
    }

    #[test]
    fn only_another_audience_without_a_version_is_offered() {
        let h = Harness::new();
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let same = app
            .create_channel(ChannelDraft {
                name: "Arquivos 2".into(),
                language: ContentLanguage::Portuguese,
                country: Country::Brazil,
                ..ChannelDraft::default()
            })
            .unwrap();
        let view = app.versions(source.id).unwrap();
        assert!(view.targets.is_empty());
        assert_eq!(view.blocked, Some(VersionBlock::NoChannel));
        assert!(matches!(
            app.make_version(source.id, same.id, BudgetConsent::Ask),
            Err(LocalizationError::SameAudience)
        ));
        assert!(matches!(
            app.make_version(source.id, source.channel.unwrap(), BudgetConsent::Ask),
            Err(LocalizationError::SameAudience)
        ));

        let channel = english_channel(&app);
        answer(&h, &ADAPTED);
        done(
            &app,
            app.make_version(source.id, channel.id, BudgetConsent::Ask)
                .unwrap(),
        );
        assert!(matches!(
            app.make_version(source.id, channel.id, BudgetConsent::Ask),
            Err(LocalizationError::AlreadyMade)
        ));
        // Nor is the version made again for the channel it came from.
        let version = app.versions(source.id).unwrap().made[0].project.id;
        assert!(matches!(
            app.make_version(version, source.channel.unwrap(), BudgetConsent::Ask),
            Err(LocalizationError::SameAudience)
        ));
    }

    #[test]
    fn a_channel_whose_video_has_a_version_elsewhere_stays_in_its_project() {
        let h = Harness::new();
        let app = h.start();
        let (source, channel, _) = made(&h, &app);
        let target = app
            .create_project(bardo_domain::ProjectDraft {
                name: "Elsewhere".into(),
                ..Default::default()
            })
            .unwrap();
        for moving in [source.channel.unwrap(), channel.id] {
            assert_eq!(
                app.move_channel_blocks(moving).unwrap(),
                [crate::MoveBlock::VersionElsewhere]
            );
            assert!(matches!(
                app.move_channel(moving, target.id),
                Err(crate::ProjectError::MoveBlocked(_))
            ));
        }
    }

    #[test]
    fn another_projects_channel_is_never_offered() {
        let h = Harness::new();
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let home = app.open_project().unwrap().unwrap();
        app.create_project(bardo_domain::ProjectDraft {
            name: "Elsewhere".into(),
            ..Default::default()
        })
        .unwrap();
        let elsewhere = english_channel(&app);
        app.switch_project(home.id).unwrap();

        let view = app.versions(source.id).unwrap();
        assert!(view.targets.is_empty());
        assert_eq!(view.blocked, Some(VersionBlock::NoChannel));
        assert!(matches!(
            app.make_version(source.id, elsewhere.id, BudgetConsent::Ask),
            Err(LocalizationError::ChannelNotFound)
        ));
    }

    #[test]
    fn a_version_needs_the_narration_and_scenes_planned_on_it() {
        let h = Harness::new();
        let app = h.start();
        let source = h.narrated_project(&app);
        let channel = english_channel(&app);
        assert_eq!(
            app.versions(source.id).unwrap().blocked,
            Some(VersionBlock::NoPlan)
        );
        assert!(matches!(
            app.make_version(source.id, channel.id, BudgetConsent::Ask),
            Err(LocalizationError::NoPlan)
        ));
        let bare = crate::scenes::tests::project(&app);
        assert_eq!(
            app.versions(bare.id).unwrap().blocked,
            Some(VersionBlock::NoNarration)
        );
        assert!(matches!(
            app.make_version(bare.id, channel.id, BudgetConsent::Ask),
            Err(LocalizationError::NoNarration)
        ));
    }

    fn handler(h: &Harness, app: &Bardo) -> LocalizationHandler {
        LocalizationHandler {
            owner: app.profile().id,
            themes: Arc::clone(&h.db) as _,
            channels: Arc::clone(&h.db) as _,
            scripts: Arc::clone(&h.db) as _,
            narrations: Arc::clone(&h.db) as _,
            plans: Arc::clone(&h.db) as _,
            timelines: Arc::clone(&h.db) as _,
            media: Arc::clone(&h.db) as _,
            tracks: Arc::clone(&h.db) as _,
            localizations: Arc::clone(&h.db) as _,
            runs_ahead: Arc::clone(&h.db) as _,
            styles: Arc::clone(&h.db) as _,
            dossiers: Arc::clone(&h.db) as _,
            excerpts: Arc::clone(&h.db) as _,
            reviews: Arc::clone(&h.db) as _,
            rights: Arc::clone(&h.db) as _,
            pool: Arc::clone(&h.db) as _,
            files: Arc::clone(&h.files) as _,
            text: Arc::clone(&h.text) as _,
            secrets: Arc::clone(&h.secrets) as _,
            // Run here, outside the queue: no job runs to note a call on.
            costs: crate::costs::CostBook {
                in_flight: Arc::default(),
                spent: Arc::default(),
                ..app.cost_book.clone()
            },
        }
    }

    #[test]
    fn a_resumed_job_does_not_make_the_version_twice() {
        let h = Harness::new();
        let app = h.start();
        let (source, channel, version) = made(&h, &app);
        let job = app.versions(source.id).unwrap().job.unwrap();
        let asked = h.text.requests().len();

        let payload = LocalizationPayload::of(&job).unwrap();
        handler(&h, &app)
            .make(
                &payload,
                channel.id,
                job.id(),
                &Stop::never(),
                &|| false,
                &mut None,
            )
            .unwrap();
        assert_eq!(h.text.requests().len(), asked, "Claude is asked once");
        assert_eq!(app.video_projects(channel.id).unwrap(), [version]);
    }

    #[test]
    fn a_stopped_job_leaves_no_project_or_file() {
        let h = Harness::new();
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let channel = english_channel(&app);
        // Asked for, but held so the handler can run it here.
        app.jobs.pause(true);
        let id = app
            .make_version(source.id, channel.id, BudgetConsent::Ask)
            .unwrap();
        let job = app.jobs().into_iter().find(|job| job.id() == id).unwrap();
        let payload = LocalizationPayload::of(&job).unwrap();
        let version = parse_id::<VideoProjectId>(payload.version.as_deref().unwrap()).unwrap();
        answer(&h, &ADAPTED);
        let calls = std::cell::Cell::new(0);
        let mut kept: Option<(bardo_domain::GeneratedText, Option<CostRecordId>)> = None;
        handler(&h, &app)
            .make(
                &payload,
                channel.id,
                id,
                &Stop::never(),
                &|| {
                    calls.set(calls.get() + 1);
                    calls.get() > 1
                },
                &mut kept,
            )
            .unwrap();
        assert_eq!(calls.get(), 2, "stopped after copying");
        assert!(kept.is_some(), "the paid adaptation is for the job to keep");
        assert!(app.video_projects(channel.id).unwrap().is_empty());
        let plan = app.scenes(source.id).unwrap().plan.unwrap();
        for scene in plan.scenes() {
            assert!(!h.files.exists(version, &scene.image().unwrap().file));
        }
    }

    #[test]
    fn generating_a_version_again_adapts_the_original_for_review() {
        let h = Harness::new();
        let app = h.start();
        let (_, _, version) = made(&h, &app);
        let first = app.script(version.id).unwrap().script.unwrap();

        answer(
            &h,
            &[
                "In 1969, a probe set off.",
                "It went far.",
                "In March, the signal died.",
                "No one knows why.",
            ],
        );
        let job = done(
            &app,
            app.generate_script(version.id, BudgetConsent::Ask).unwrap(),
        );
        assert_eq!(job.kind(), JobKind::Localization);
        let request = h.text.requests().pop().unwrap();
        assert!(request.prompt.contains("Ninguém sabe por quê."));
        assert!(request.prompt.contains("Channel: Lost Signals"));

        let view = app.script(version.id).unwrap();
        assert_eq!(view.job.as_ref().map(Job::id), Some(job.id()));
        let script = view.script.unwrap();
        assert_eq!(script.text(), first.text());
        let pending = script.pending().unwrap();
        assert_eq!(
            pending.text().as_str(),
            "In 1969, a probe set off. It went far. In March, the signal died. No one knows why."
        );
        assert_eq!(
            app.localizations
                .adapted_starts(pending.generation().id)
                .unwrap(),
            Some(vec![0, 26, 39, 66])
        );

        // A wrong count leaves the review as it was.
        answer(&h, &ADAPTED[..2]);
        let failed = wait_done(
            &app,
            app.generate_script(version.id, BudgetConsent::Ask).unwrap(),
        );
        assert_eq!(failed.state(), JobState::Failed);
        assert_eq!(app.script(version.id).unwrap().script.unwrap(), script);
    }

    #[test]
    fn a_version_carries_the_places_and_keeps_them_when_its_scenes_are_placed() {
        let h = Harness::new();
        let app = h.start();
        let source = crate::scenes::tests::storyboard_project(&h, &app);
        done(
            &app,
            app.generate_scene_images(source.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let planned = app.scenes(source.id).unwrap().plan.unwrap();
        assert_eq!(planned.places().len(), 2);
        let channel = english_channel(&app);
        answer(&h, &ADAPTED);
        done(
            &app,
            app.make_version(source.id, channel.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let version = app.versions(source.id).unwrap().made[0].project.clone();

        let carried = app.scenes(version.id).unwrap().plan.unwrap();
        assert_eq!(carried.places(), planned.places());
        let of = |plan: &ScenePlan| -> Vec<Option<usize>> {
            (0..plan.scenes().len())
                .map(|index| plan.scene_place(index))
                .collect()
        };
        assert_eq!(of(&carried), [Some(0), Some(0), Some(0), Some(1)]);

        done(
            &app,
            app.generate_narration(version.id, crate::PicturesConsent::Ask, BudgetConsent::Ask)
                .unwrap(),
        );
        let placed = app.place_scenes(version.id).unwrap();
        assert_eq!(placed.places(), planned.places());
        assert_eq!(of(&placed), of(&carried));
        // A scene of the version drawn again still follows its place.
        assert_eq!(
            placed.reference_shots(2, bardo_domain::VideoLook::from_notes()),
            [
                (0, bardo_domain::OtherShot::SamePlace),
                (1, bardo_domain::OtherShot::Before)
            ]
        );
    }

    #[test]
    fn a_version_carries_which_portraits_its_images_were_drawn_with() {
        let h = Harness::new();
        let app = h.start();
        let source = crate::scenes::tests::cast_project(&h, &app);
        done(
            &app,
            app.generate_scene_images(source.id, BudgetConsent::Ask)
                .unwrap(),
        );
        // The chef's portrait is drawn again: his scenes show the old one.
        done(
            &app,
            app.redraw_cast_portrait(source.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        done(
            &app,
            app.regenerate_scene_image(source.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        app.accept_scene_image(source.id, 0).unwrap();
        assert_eq!(app.scenes(source.id).unwrap().old_portraits, [2]);

        let channel = english_channel(&app);
        answer(&h, &ADAPTED);
        done(
            &app,
            app.make_version(source.id, channel.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let version = app.versions(source.id).unwrap().made[0].project.clone();

        // The copy's images go by the copy's portrait: the one drawn with
        // the current portrait matches it, the other is still out of date.
        let view = app.scenes(version.id).unwrap();
        assert_eq!(view.old_portraits, [2]);
        let carried = view.plan.unwrap();
        let portrait = carried.cast()[0].portrait().unwrap().generation.id;
        assert_eq!(
            carried.scenes()[0].image_portraits(),
            Some(&vec![(0, Some(portrait))])
        );
    }

    #[test]
    fn a_version_carries_its_sources_learned_look() {
        const LINE: &str = "Soft gouache shapes on warm paper, low contrast.";
        let h = Harness::new();
        let app = h.start();
        let source = h.narrated_project(&app);
        let owner = app.open_project().unwrap().map(|project| project.id);
        let style = app
            .create_learned_style(
                owner,
                bardo_domain::LearnedStyleDraft {
                    name: "Gouache".into(),
                    render_line: LINE.into(),
                    ..bardo_domain::LearnedStyleDraft::default()
                },
            )
            .unwrap();
        app.set_style_for_video(
            source.id,
            bardo_domain::VideoStyle::Own(bardo_domain::StyleInUse {
                style: style.id,
                switches: bardo_domain::StyleSwitches::of(&[bardo_domain::StyleSection::Visual]),
            }),
        )
        .unwrap();
        h.answer(crate::scenes::tests::plan_answer());
        done(
            &app,
            app.plan_scenes(source.id, false, BudgetConsent::Ask)
                .unwrap(),
        );
        done(
            &app,
            app.generate_scene_images(source.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let channel = english_channel(&app);
        answer(&h, &ADAPTED);
        done(
            &app,
            app.make_version(source.id, channel.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let version = app.versions(source.id).unwrap().made[0].project.clone();
        let view = app.scenes(version.id).unwrap();
        assert_eq!(
            view.style,
            bardo_domain::VideoLook::Learned(bardo_domain::LearnedLook::new(LINE).unwrap())
        );
        assert!(view.restyled.is_empty(), "its images are in its look");
    }

    #[test]
    fn a_version_keeps_the_style_its_images_were_drawn_in() {
        let h = Harness::new();
        let app = h.start();
        let source = h.narrated_project(&app);
        let clay = bardo_domain::StyleChoice::Catalog(bardo_domain::VisualStyle::ClayStopMotion);
        app.set_project_style(source.id, Some(clay)).unwrap();
        h.answer(crate::scenes::tests::plan_answer());
        done(
            &app,
            app.plan_scenes(source.id, false, BudgetConsent::Ask)
                .unwrap(),
        );
        done(
            &app,
            app.generate_scene_images(source.id, BudgetConsent::Ask)
                .unwrap(),
        );
        // The other channel has no style of its own.
        let channel = english_channel(&app);
        assert_eq!(
            channel.details.style(),
            bardo_domain::StyleChoice::FromNotes
        );
        answer(&h, &ADAPTED);
        done(
            &app,
            app.make_version(source.id, channel.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let version = app.versions(source.id).unwrap().made[0].project.clone();
        assert_eq!(version.style, Some(clay));
        let view = app.scenes(version.id).unwrap();
        assert_eq!(view.style, clay.into());
        assert!(view.restyled.is_empty(), "its images are in its style");
    }

    #[test]
    fn the_carried_scenes_are_placed_on_the_version_s_narration() {
        let h = Harness::new();
        let app = h.start();
        let (source, _, version) = made(&h, &app);
        let carried = app.scenes(version.id).unwrap();
        assert!(carried.version.as_ref().is_some_and(|v| !v.can_place));
        assert!(matches!(
            app.place_scenes(version.id),
            Err(LocalizationError::NoNarration)
        ));
        assert!(matches!(
            app.place_scenes(source.id),
            Err(LocalizationError::NotAVersion)
        ));

        done(
            &app,
            app.generate_narration(version.id, crate::PicturesConsent::Ask, BudgetConsent::Ask)
                .unwrap(),
        );
        let narration = app.narrations.narration(version.id).unwrap().unwrap();
        let view = app.scenes(version.id).unwrap();
        assert!(view.stale);
        assert!(view.version.as_ref().is_some_and(|v| v.can_place));
        // Placing is the carried scenes' way onto the narration: they are
        // not fitted, and nothing is drawn for them until they are placed.
        assert!(!view.can_fit);
        assert!(matches!(
            app.fit_scenes(version.id),
            Err(crate::SceneError::PlanOutOfDate)
        ));
        assert!(matches!(
            app.regenerate_scene_image(version.id, 0, BudgetConsent::Ask),
            Err(crate::SceneError::PlanOutOfDate)
        ));
        let stages = crate::stages::project_stages(
            &app.script(version.id).unwrap(),
            &app.narration(version.id).unwrap(),
            &view,
            &app.render_summary(version.id).unwrap(),
            &app.export_summary(version.id).unwrap(),
        );
        assert_eq!(stages[3].note, crate::StageNote::ScenesToPlace);

        let placed = app.place_scenes(version.id).unwrap();
        assert_eq!(placed.id, carried.plan.as_ref().unwrap().id);
        assert_eq!(placed.narration, narration.id);
        let scenes = placed.scenes();
        assert_eq!(scenes.len(), 3);
        assert_eq!(scenes[0].start, Duration::ZERO);
        assert_eq!(scenes[0].text, ADAPTED[0]);
        assert_eq!(scenes[1].text, ADAPTED[1]);
        assert_eq!(scenes[2].text, format!("{} {}", ADAPTED[2], ADAPTED[3]));
        let words = narration.words.as_slice();
        let it = words
            .iter()
            .find(|word| &narration.text.as_str()[word.text.clone()] == "It")
            .unwrap();
        assert_eq!(scenes[1].start, it.start);
        assert_eq!(scenes[0].end, scenes[1].start);
        for (scene, copied) in scenes.iter().zip(carried.plan.unwrap().scenes()) {
            assert_eq!(scene.image(), copied.image());
        }

        let after = app.scenes(version.id).unwrap();
        assert!(!after.stale);
        assert!(after.version.as_ref().is_some_and(|v| !v.can_place));
        let saved = app.timelines.saved_timeline(version.id).unwrap().unwrap();
        assert_eq!(saved.basis.scene_plan(), Some(placed.id));
        assert_eq!(saved.basis.narration(), Some(narration.id));
        assert!(matches!(
            app.place_scenes(version.id),
            Err(LocalizationError::NothingToPlace)
        ));
    }

    /// The costs recorded for `job`'s adaptation.
    fn adaptation_costs(h: &Harness, app: &Bardo, job: JobId) -> Vec<bardo_domain::CostRecord> {
        h.db.recent_costs(app.profile().id, CostPurpose::Script, 10)
            .unwrap()
            .into_iter()
            .filter(|cost| cost.job == Some(job))
            .collect()
    }

    #[test]
    fn a_cancelled_version_job_that_still_stops_keeps_versions_busy_and_its_answer_is_kept() {
        use crate::testing::arriving;

        let h = Harness::new();
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let channel = english_channel(&app);
        let asked = h.text.requests().len();
        answer(&h, &ADAPTED);
        let id = arriving::cancelled(&app, &h.text, || {
            app.make_version(source.id, channel.id, BudgetConsent::Ask)
                .unwrap()
        });

        // No second request beside the one still out, from the stage or
        // from Jobs.
        assert!(matches!(
            app.make_version(source.id, channel.id, BudgetConsent::Ask),
            Err(LocalizationError::Busy)
        ));
        arriving::retry_refused(&app, id);

        // The answer arrives whole: the user said stop, so no project is
        // started in the other channel behind their back. The adaptation
        // is paid for, in Costs, and kept on the job.
        arriving::lands(&app, &h.text, id);
        assert!(app.video_projects(channel.id).unwrap().is_empty());
        assert!(app.versions(source.id).unwrap().made.is_empty());
        let costs = adaptation_costs(&h, &app, id);
        assert_eq!(costs.len(), 1);
        assert_eq!(
            (costs[0].channel, costs[0].project),
            (Some(channel.id), None)
        );

        // Run again, the job makes the version from the adaptation it
        // kept: Claude is not asked, or paid, twice.
        assert_eq!(arriving::retried(&app, id).state(), JobState::Done);
        assert_eq!(h.text.requests().len(), asked + 1);
        let version = app.versions(source.id).unwrap().made[0].project.clone();
        // Counted once, and on the version now that it exists.
        let costs = adaptation_costs(&h, &app, id);
        assert_eq!(costs.len(), 1);
        assert_eq!(
            (costs[0].channel, costs[0].project),
            (Some(channel.id), Some(version.id))
        );
        assert_eq!(
            app.script(version.id)
                .unwrap()
                .script
                .unwrap()
                .text()
                .as_str(),
            ADAPTED.join(" ")
        );
    }

    #[test]
    fn making_the_version_again_from_the_stage_uses_the_adaptation_its_cancelled_job_kept() {
        use crate::testing::arriving;

        let h = Harness::new();
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let channel = english_channel(&app);
        let other = app
            .create_channel(ChannelDraft {
                name: "Signals UK".into(),
                niche: "space history".into(),
                language: ContentLanguage::English,
                country: Country::UnitedKingdom,
                default_persona: Some(narrator(&app).id),
                ..ChannelDraft::default()
            })
            .unwrap();
        let asked = h.text.requests().len();
        answer(&h, &ADAPTED);
        let id = arriving::cancelled(&app, &h.text, || {
            app.make_version(source.id, channel.id, BudgetConsent::Ask)
                .unwrap()
        });
        arriving::lands(&app, &h.text, id);

        // Asked for the same channel again, the cancelled job goes on from
        // the adaptation it kept: no new job, no request, one Costs line.
        // Nothing is paid, so nothing is asked about the budget either.
        app.set_budget(Provider::Claude, "0.0001").unwrap();
        let again = app
            .make_version(source.id, channel.id, BudgetConsent::Ask)
            .unwrap();
        assert_eq!(again, id);
        assert_eq!(arriving::ended(&app, id).state(), JobState::Done);
        assert_eq!(h.text.requests().len(), asked + 1);
        assert_eq!(adaptation_costs(&h, &app, id).len(), 1);
        assert_eq!(app.versions(source.id).unwrap().made.len(), 1);

        // A version for another channel is another request: it pays, so
        // it asks first.
        assert!(matches!(
            app.make_version(source.id, other.id, BudgetConsent::Ask),
            Err(LocalizationError::OverBudget(_))
        ));
        answer(&h, &ADAPTED);
        let new = app
            .make_version(source.id, other.id, BudgetConsent::Confirmed)
            .unwrap();
        assert_ne!(new, id);
        assert_eq!(arriving::ended(&app, new).state(), JobState::Done);
        assert_eq!(h.text.requests().len(), asked + 2);
    }

    /// A slot that notes, when an answer is put in it, what `seen` reads.
    struct Watched<F: Fn() -> bool> {
        answer: Option<(bardo_domain::GeneratedText, Option<CostRecordId>)>,
        seen_at_keep: Option<bool>,
        seen: F,
    }

    impl<F: Fn() -> bool> Keeps for Watched<F> {
        fn kept(&self) -> Option<(bardo_domain::GeneratedText, Option<CostRecordId>)> {
            self.answer.clone()
        }

        fn keep(&mut self, generated: &bardo_domain::GeneratedText, cost: CostRecordId) {
            self.seen_at_keep = Some((self.seen)());
            self.answer = Some((generated.clone(), Some(cost)));
        }

        fn settle(&mut self) {
            self.answer = None;
        }
    }

    #[test]
    fn the_adaptation_is_kept_and_in_costs_before_the_version_s_files_are_copied() {
        let h = Harness::new();
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let channel = english_channel(&app);
        // Asked for, but held so the handler can run it here.
        app.jobs.pause(true);
        let id = app
            .make_version(source.id, channel.id, BudgetConsent::Ask)
            .unwrap();
        let job = app.jobs().into_iter().find(|job| job.id() == id).unwrap();
        let payload = LocalizationPayload::of(&job).unwrap();
        let version = parse_id::<VideoProjectId>(payload.version.as_deref().unwrap()).unwrap();
        answer(&h, &ADAPTED);
        let plan = app.scenes(source.id).unwrap().plan.unwrap();
        let image = plan.scenes()[0].image().unwrap().file.clone();
        // A run cut short while it copies (the app closes, the process
        // dies) must find the answer kept: it is kept, and counted,
        // before the first file is copied.
        let mut slot = Watched {
            answer: None,
            seen_at_keep: None,
            seen: || h.files.exists(version, &image) || adaptation_costs(&h, &app, id).is_empty(),
        };
        let calls = std::cell::Cell::new(0);
        handler(&h, &app)
            .make(
                &payload,
                channel.id,
                id,
                &Stop::never(),
                &|| {
                    calls.set(calls.get() + 1);
                    calls.get() > 1
                },
                &mut slot,
            )
            .unwrap();
        assert_eq!(
            slot.seen_at_keep,
            Some(false),
            "kept after it was counted and before anything was copied"
        );
        assert!(slot.answer.is_some(), "and still kept: no version was made");
    }

    #[test]
    fn a_kept_adaptation_that_turns_out_not_usable_is_let_go() {
        let h = Harness::new();
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let channel = english_channel(&app);
        app.jobs.pause(true);
        let id = app
            .make_version(source.id, channel.id, BudgetConsent::Ask)
            .unwrap();
        let job = app.jobs().into_iter().find(|job| job.id() == id).unwrap();
        let payload = LocalizationPayload::of(&job).unwrap();
        let asked = h.text.requests().len();
        let mut slot = Some((
            bardo_domain::GeneratedText {
                text: "not an adaptation".into(),
                model: "claude-fake".into(),
                usage: bardo_domain::TokenUsage::default(),
                provider: Provider::Claude,
            },
            None,
        ));
        let failure = handler(&h, &app)
            .make(
                &payload,
                channel.id,
                id,
                &Stop::never(),
                &|| false,
                &mut slot,
            )
            .unwrap_err();
        assert_eq!(failure.kind, JobFailureKind::UnexpectedAnswer);
        assert_eq!(slot, None, "the next run asks Claude again");
        assert_eq!(
            h.text.requests().len(),
            asked,
            "this one used what was kept"
        );
        assert!(
            adaptation_costs(&h, &app, id).is_empty(),
            "nothing new in Costs: it was counted when it arrived"
        );
    }

    #[test]
    fn a_run_cut_short_after_the_version_was_saved_moves_its_cost_on_the_next_run() {
        let h = Harness::new();
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let channel = english_channel(&app);
        app.jobs.pause(true);
        let id = app
            .make_version(source.id, channel.id, BudgetConsent::Ask)
            .unwrap();
        let job = app.jobs().into_iter().find(|job| job.id() == id).unwrap();
        let payload = LocalizationPayload::of(&job).unwrap();
        let version = parse_id::<VideoProjectId>(payload.version.as_deref().unwrap()).unwrap();
        answer(&h, &ADAPTED);
        // The first run makes the version, and is cut short before its
        // answer's record moved: the answer is still kept, with a record
        // on the channel alone.
        let mut first = None;
        handler(&h, &app)
            .make(
                &payload,
                channel.id,
                id,
                &Stop::never(),
                &|| false,
                &mut first,
            )
            .unwrap();
        assert_eq!(first, None, "settled once the version was made");
        let asked = h.text.requests().len();
        let made = adaptation_costs(&h, &app, id);
        assert_eq!(made.len(), 1);
        let generated = bardo_domain::GeneratedText {
            text: String::new(),
            model: made[0].model.clone(),
            usage: bardo_domain::TokenUsage::default(),
            provider: Provider::Claude,
        };
        let left = CostRecordId::new();
        handler(&h, &app).bill(left, &generated, id, Some(channel.id), None);
        let mut kept = Some((generated, Some(left)));

        // The next run finds the version made: it asks nothing, and counts
        // the record on the version.
        handler(&h, &app)
            .make(
                &payload,
                channel.id,
                id,
                &Stop::never(),
                &|| false,
                &mut kept,
            )
            .unwrap();
        assert_eq!(kept, None);
        assert_eq!(h.text.requests().len(), asked);
        let costs = adaptation_costs(&h, &app, id);
        assert_eq!(costs.len(), 2);
        assert!(
            costs
                .iter()
                .all(|cost| (cost.channel, cost.project) == (Some(channel.id), Some(version))),
            "{costs:?}"
        );
    }

    #[test]
    fn an_adaptation_that_is_not_usable_is_not_kept() {
        use crate::testing::arriving;

        let h = Harness::new();
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let channel = english_channel(&app);
        let asked = h.text.requests().len();
        // One sentence short: not an adaptation of this narration.
        answer(&h, &ADAPTED[..3]);
        let id = arriving::cancelled(&app, &h.text, || {
            app.make_version(source.id, channel.id, BudgetConsent::Ask)
                .unwrap()
        });
        arriving::lands(&app, &h.text, id);
        assert_eq!(adaptation_costs(&h, &app, id).len(), 1);

        // The cancelled run saw it was not usable and kept nothing of it:
        // run again, the job asks Claude again. Both answers were paid, so
        // both are in Costs: the one that made the version on the version,
        // the other on the channel alone.
        answer(&h, &ADAPTED);
        assert_eq!(arriving::retried(&app, id).state(), JobState::Done);
        assert_eq!(h.text.requests().len(), asked + 2);
        let made = app.versions(source.id).unwrap().made;
        assert_eq!(made.len(), 1);
        let mut on: Vec<_> = adaptation_costs(&h, &app, id)
            .into_iter()
            .map(|cost| (cost.channel, cost.project))
            .collect();
        on.sort_by_key(|(_, project)| project.is_some());
        assert_eq!(
            on,
            [
                (Some(channel.id), None),
                (Some(channel.id), Some(made[0].project.id))
            ]
        );
    }

    #[test]
    fn a_cancelled_adaptation_that_still_stops_keeps_the_script_busy_and_its_answer_waits_for_review()
     {
        use crate::testing::arriving;

        let h = Harness::new();
        let app = h.start();
        let (_, _, version) = made(&h, &app);
        let first = app.script(version.id).unwrap().script.unwrap();
        let asked = h.text.requests().len();
        answer(
            &h,
            &[
                "In 1969, a probe set off.",
                "It went far.",
                "In March, the signal died.",
                "No one knows why.",
            ],
        );
        let id = arriving::cancelled(&app, &h.text, || {
            app.generate_script(version.id, BudgetConsent::Ask).unwrap()
        });

        // No second request beside the one still out, from the stage or
        // from Jobs.
        assert!(matches!(
            app.generate_script(version.id, BudgetConsent::Ask),
            Err(ScriptError::Busy)
        ));
        arriving::retry_refused(&app, id);

        // The answer arrives whole: it is paid for, replaces nothing, and
        // waits for review beside the script.
        arriving::lands(&app, &h.text, id);
        let script = app.script(version.id).unwrap().script.unwrap();
        assert_eq!(script.text(), first.text());
        assert!(script.pending().is_some());

        // Run again, the job finds its adaptation: Claude is not asked
        // twice.
        assert_eq!(arriving::retried(&app, id).state(), JobState::Done);
        assert_eq!(h.text.requests().len(), asked + 1);
    }

    #[test]
    fn a_version_answered_while_the_app_closes_is_made_from_that_answer_on_the_next_start() {
        use crate::testing::arriving;

        let mut h = Harness::new();
        // The app waits for the answer, which comes in time.
        h.closing_wait = Some(Duration::from_secs(60));
        let app = h.start();
        let (source, _) = h.drawn_project(&app);
        let channel = english_channel(&app);
        let asked = h.text.requests().len();
        answer(&h, &ADAPTED);
        *h.text.deaf.lock().unwrap() = true;
        h.text.hold();
        let id = app
            .make_version(source.id, channel.id, BudgetConsent::Ask)
            .unwrap();
        arriving::wait_until("the request left", || h.text.requests().len() > asked);
        let probe = app.jobs.probe();

        // The answer arrives once the app has begun to close: the run is
        // told to stop, and starts no version.
        let text = Arc::clone(&h.text);
        let closing = app.jobs.probe();
        let answer = std::thread::spawn(move || {
            arriving::wait_until("the app is closing", || closing.closing());
            assert!(closing.runs(id), "the answer is still on its way");
            text.let_go();
        });
        drop(app);
        answer.join().unwrap();
        assert!(!probe.runs(id), "the app waited for the handler");
        *h.text.deaf.lock().unwrap() = false;

        // The next start takes the job up by itself and makes the version
        // from the adaptation it kept: Claude is not asked, or paid, twice.
        let app = h.start();
        assert_eq!(arriving::ended(&app, id).state(), JobState::Done);
        assert_eq!(h.text.requests().len(), asked + 1);
        assert_eq!(adaptation_costs(&h, &app, id).len(), 1);
        assert_eq!(app.versions(source.id).unwrap().made.len(), 1);
    }
}
