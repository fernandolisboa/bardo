//! Running a video ahead (#506, ADR-0058, `docs/spec/run-ahead.md`): Bardo
//! takes the video's next steps by itself, up to a last stage the user
//! chose, on risks the user accepted.
//!
//! A run ahead is no job and has no way to a provider of its own. It takes
//! the step the Overview shows as the video's next one, through the call
//! that step's stage makes, and its jobs are those the stage would queue.
//! Bardo's window decides again whenever a job ends, the video changes and
//! Bardo opens ([`Bardo::advance_runs_ahead`]); what comes next is read
//! from the video and its jobs, so a restart between two steps takes none
//! twice (ADR-0030).

use std::collections::{HashMap, HashSet};
use std::time::{Duration, SystemTime};

use bardo_domain::{
    AcceptedRisks, AspectRatio, CandidateState, CastMember, CostPurpose, CustomScene, Dossier,
    DossierEntryId, EntryState, Gate, Generation, GenerationId, HaltReason, Job, JobFailureKind,
    JobId, JobKind, JobState, KeyOf, LAST_STAGES, LengthFit, Mark, Marks, MediaAssetId, Money,
    MoneyError, Network, PlateOf, PostSettings, Provider, RISK_STATEMENT, RepositoryError,
    RunAhead, RunAheadChoices, RunAheadId, RunAheadRepository, RunAheadStep, RunFacts, RunHalt,
    RunMove, RunNext, RunState, RunStep, RunStepKind, Scene, SceneClip, ScenePlan, SceneToMake,
    ScheduleProblem, Script, SeenHow, Stage, StepKind, StepOutcome, ThreeDScene, ThumbnailDesign,
    ThumbnailFacts, Unseen, UnseenKind, UnseenThing, VideoFormat, VideoProject, VideoProjectId,
    WritingMade, WrittenScene, YouTubePost, last_stages_from,
};

use crate::checker::CheckHeld;
use crate::claims_check::NarrationClaims;
use crate::clips::finishes_drafts;
use crate::costs::{BudgetConsent, PlannedCall, Role, SpendEstimate};
use crate::dossier_check::NarrationDossier;
use crate::jobs::running_ahead;
use crate::overview::{NextStep, Posts, capitalized, next_step};
use crate::production::typed_cap;
use crate::project_keys::asking_for;
use crate::publications::whole_millis;
use crate::readings::reading_failure;
use crate::scenes::clock;
use crate::three_d::ThreeDSceneError;
use crate::uploads::upload_state_in;
use crate::video_models::video_of_payload;
mod extras;
mod found;
mod post;
mod publish;
mod render;

pub use extras::{ExtraLack, RunExtra};
pub(crate) use found::carry_unseen_found;
pub use post::{PostWhy, RunPostRow};
pub(crate) use render::RunChecking;
pub use render::{RunCheck, RunChecks, RunFound};

use crate::{
    Bardo, CheckerError, CustomSceneError, DossierError, KeyState, LocalizationError,
    NarrationError, Pictured, PicturesConsent, ReuseNotice, SceneError, ScriptError, Text,
    UploadState,
};

/// The most steps a run ahead takes in one go: more than it has. Only the
/// steps that are done at once come one after another.
const STEPS_AT_ONCE: usize = 8;

/// Why a video cannot be run ahead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunRefusal {
    /// It has one going.
    Going,
    Archived,
    /// The folder of its project cannot be found.
    FolderAway,
    /// Posted, or its post is on its way.
    Posted,
    /// Its narration is a performance capture's: the takes are the user's
    /// to make.
    Capture,
    /// No stage Bardo runs ahead to is left.
    NothingAhead,
}

#[derive(Debug, thiserror::Error)]
pub enum RunAheadError {
    #[error("video project not found")]
    ProjectNotFound,
    #[error("the video cannot be run ahead: {0:?}")]
    Refused(RunRefusal),
    /// The risks were not accepted as they are stated now.
    #[error("the risks were not accepted")]
    RisksNotAccepted,
    /// The last stage is not one it can go through.
    #[error("the last stage is not offered")]
    LastStage,
    /// Through Dossier, with neither the research nor the story bible.
    #[error("nothing was asked of the dossier")]
    NothingAsked,
    /// Everything is made and exported, and no account is ticked.
    #[error("no account to post to was chosen")]
    NoAccountTicked,
    #[error("the posting statement was not accepted")]
    PostingNotAccepted,
    /// A ticked account cannot be posted to any more.
    #[error("an account chosen for posting cannot be posted to")]
    PostingAccount,
    #[error("the publish time cannot be used: {0}")]
    PostingTime(ScheduleProblem),
    #[error("the dossier needs a mark")]
    NoMark,
    #[error("invalid spend cap")]
    CapInvalid,
    /// The cap reads as an amount, but not as one to be sure of.
    #[error("spend cap: {0}")]
    CapAmount(MoneyError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// Why the cap typed in the form was not taken.
fn cap_refused(error: ScriptError) -> RunAheadError {
    match error {
        ScriptError::CapAmount(error) => RunAheadError::CapAmount(error),
        ScriptError::Repository(error) => RunAheadError::Repository(error),
        ScriptError::ProjectNotFound => RunAheadError::ProjectNotFound,
        _ => RunAheadError::CapInvalid,
    }
}

impl RunAheadError {
    pub fn message(&self) -> Text {
        match self {
            RunAheadError::ProjectNotFound => Text::ProjectNotFound,
            RunAheadError::Refused(refusal) => refusal.message(),
            RunAheadError::RisksNotAccepted => Text::RunAheadNotAccepted,
            RunAheadError::LastStage => Text::RunAheadNothingAhead,
            RunAheadError::NothingAsked => Text::RunAheadNothingAsked,
            RunAheadError::NoAccountTicked => Text::RunAheadNoAccount,
            RunAheadError::PostingNotAccepted => Text::RunAheadPostingNotAccepted,
            RunAheadError::PostingAccount => Text::RunAheadPostingAccount,
            RunAheadError::PostingTime(problem) => Text::ScheduleProblem(*problem),
            RunAheadError::NoMark => Text::RunAheadNoMark,
            RunAheadError::CapInvalid => Text::SpendCapInvalid,
            RunAheadError::CapAmount(error) => Text::MoneyError(*error),
            RunAheadError::Repository(_) => Text::RunAheadNotSaved,
        }
    }
}

impl RunRefusal {
    pub fn message(self) -> Text {
        match self {
            RunRefusal::Going => Text::RunAheadGoing,
            RunRefusal::Archived => Text::RunAheadArchived,
            RunRefusal::FolderAway => Text::RunAheadFolderAway,
            RunRefusal::Posted => Text::RunAheadPosted,
            RunRefusal::Capture => Text::RunAheadCapture,
            RunRefusal::NothingAhead => Text::RunAheadNothingAhead,
        }
    }
}

/// What the run form asks about a video, before anything is started.
#[derive(Debug, Clone, PartialEq)]
pub struct RunForm {
    pub project: VideoProjectId,
    pub refusal: Option<RunRefusal>,
    /// The stages it may be asked to go through, in order.
    pub last_stages: Vec<Stage>,
    /// Whether it asks what comes before the script: its dossier holds no
    /// confirmed entry.
    pub before_script: bool,
    /// The marks of the dossier it has; `None` when a research or a bible
    /// starts one, with the marks the form asks for.
    pub marks: Option<Marks>,
    /// How many entries wait for the user already: it halts at them.
    pub waiting: usize,
    /// The choices it starts with: the last ones of its channel, as far as
    /// this video has them.
    pub choices: RunAheadChoices,
    /// Whether it asks what becomes of the drafts: the video's clips start
    /// as drafts (#604).
    pub drafts: bool,
    /// Its scenes are still to be planned with nothing picked under *Who
    /// appears*, though the world has something to pick (#511).
    pub nobody_picked: bool,
    /// The accounts it may post to (#510): none without a channel.
    pub post_rows: Vec<RunPostRow>,
    /// The channel's networks that stay the user's to post on.
    pub by_hand: Vec<Network>,
    /// A media bank is switched on: *Use found media* has where to search
    /// (#512).
    pub banks_on: bool,
    /// *Compose the music* (#865): `None` where the video has some, or a
    /// place of its own for it.
    pub music: Option<RunExtra>,
    /// *Make the thumbnail*: `None` where one was saved, or YouTube takes
    /// none.
    pub thumbnail: Option<RunExtra>,
    /// Everything is made and exported: posting is all there is to do.
    pub only_posting: bool,
    pub spent: Money,
    pub cap: Option<Money>,
}

impl RunForm {
    /// What to say about who appears in the video when the run ahead goes
    /// through `last`; `None` when there is nothing to say.
    pub fn who_appears_note(&self, last: Stage) -> Option<Text> {
        let plans = matches!(
            last,
            Stage::Scenes | Stage::Clips | Stage::Edit | Stage::Render | Stage::Publish
        );
        (self.nobody_picked && plans).then(|| {
            // Scenes, where it is picked, opens once there is a narration.
            if self.last_stages.contains(&Stage::Narration) {
                Text::RunAheadNobodyPicked
            } else {
                Text::RunAheadNobodyPickedNow
            }
        })
    }
}

/// What a run ahead would spend, and where it would likely halt.
#[derive(Debug, Clone, PartialEq)]
pub struct RunEstimate {
    /// Every paid step up to its last stage: a research and a story bible
    /// at the most they can cost.
    pub estimate: SpendEstimate,
    /// The cap it was held against.
    pub cap: Option<Money>,
    /// The first step it would not pay for, and why.
    pub halt: Option<RunHalt>,
    /// Nothing it has left to do is paid: this computer renders and exports.
    pub free: bool,
}

/// What the user started a run ahead with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunOrder {
    pub choices: RunAheadChoices,
    /// The spend cap as typed in the form; `None` leaves the video's.
    pub cap: Option<String>,
    /// The risk statement the user ticked, by its version.
    pub accepted: Option<u32>,
    /// The accounts ticked for posting, by their networks. Nothing is
    /// posted without one.
    pub post_to: Vec<Network>,
    /// The posting statement the user ticked, by its version.
    pub posting_accepted: Option<u32>,
}

/// What a run ahead that is going does now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunNow {
    /// A step of its own is at work.
    Step(RunStepKind, Box<Job>),
    /// The cut is checked before its files are rendered.
    Checking,
    /// The files and the accounts are checked before the video is posted.
    CheckingPosts,
    /// The thumbnail's picture is made before the export.
    MakingThumbnail,
    /// Another job of the video is: it waits.
    Waiting,
    /// Its project's folder cannot be found, or its project is archived:
    /// it goes on once it is back.
    Held,
}

/// A video's latest run ahead, as its strip shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct RunView {
    pub run: RunAhead,
    /// `None` once it ended.
    pub now: Option<RunNow>,
    /// What the video has spent, and what of it this run ahead did.
    pub spent: Money,
    pub run_spent: Money,
    pub cap: Option<Money>,
    /// The step that failed or was stopped, for what it says.
    pub job: Option<Box<Job>>,
    /// It was to use found media and got past them with none: why.
    pub found_none: Option<Text>,
    /// The music or the thumbnail it was to make and went on without.
    pub without: Vec<Text>,
}

/// A thing nobody looked at since a run ahead made or confirmed it.
#[derive(Debug, Clone, PartialEq)]
pub struct UnseenItem {
    pub thing: UnseenThing,
    /// What an entry says, how a script starts, whose portrait it is, or
    /// which scene and what is said over it.
    pub label: String,
    /// The picture that stands for it.
    pub picture: Option<Pictured>,
    /// The shape of that picture where it may not be the video's: a
    /// rendered file has its network's.
    pub shape: Option<VideoFormat>,
    /// The scene it is of.
    pub scene: Option<usize>,
    /// A fact or a myth with a digit in it: *Confirm all waiting* would have
    /// left it to be read.
    pub numbers: bool,
    pub made_at: SystemTime,
    /// What the job that made it cost; `None` for one that came with
    /// others (an entry, a portrait, a picture, a clip) and for a rendered
    /// file, which is free.
    pub cost: Option<Money>,
    /// What a rendered file was warned of, but for what goes for the whole
    /// cut.
    pub warnings: Vec<String>,
    /// The network a post is on.
    pub network: Option<Network>,
    /// A post's address on its network, once it has one.
    pub link: Option<String>,
}

/// A video's unseen list.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct UnseenList {
    /// By stage, then those with digits first.
    pub items: Vec<UnseenItem>,
    /// The flags the check of a script nobody looked at left open.
    pub flags: usize,
    /// What the cut of the rendered files among them was warned of.
    pub cut_warnings: Vec<String>,
    /// How much of that cut someone else made; `None` without a rendered
    /// file among them.
    pub reuse: Option<ReuseNotice>,
    /// What the licences of what the files show ask for, for the user to see
    /// to: Bardo checks none of it.
    pub licences: Vec<String>,
    /// What a custom bank's description read their licences as.
    pub licence_claims: Vec<String>,
    /// Those files show a cut the user never opened in the editor.
    pub cut_unopened: bool,
    /// Those files show clips that are drafts.
    pub shows_drafts: bool,
    /// The networks a gate left without a file, one line each.
    pub left_out: Vec<String>,
    /// The video's, which its pictures have the shape of.
    pub format: VideoFormat,
    /// The findings its AI review left open (#790).
    pub findings: usize,
    /// Those the AI check of the scene plan left open (#793).
    pub plan_findings: usize,
    /// Those the AI check of the scenes' pictures left open (#791).
    pub picture_findings: usize,
    /// Those the AI check of its clips left open (#792).
    pub clip_findings: usize,
    /// What the checks of its custom scenes left on their pages (#741).
    pub custom_findings: usize,
    /// The numbers of those pages the value check flags.
    pub custom_flags: usize,
    /// The names and metres of its 3D scenes the value check flags (#735).
    pub three_d_flags: usize,
    /// Those the review of its dossier's entries left open on the entries
    /// nobody looked at (#794).
    pub entry_findings: usize,
    /// Those the review of a narration nobody heard left open (#795).
    pub narration_findings: usize,
    /// Those the review of its post texts left open (#796).
    pub post_findings: usize,
    /// What the YouTube post among them goes without (#856).
    pub post_lacks: Vec<crate::PostLack>,
    /// How long the video runs, when that is well outside what it aims at
    /// and nobody looked at its script or its narration (#853).
    pub length: Option<crate::ScriptLength>,
    /// No check read what that script states (#853).
    pub states_unread: bool,
}

impl UnseenList {
    pub fn at(&self, stage: Stage) -> impl Iterator<Item = &UnseenItem> {
        self.items
            .iter()
            .filter(move |item| item.thing.kind.stage() == stage)
    }

    pub fn is_unseen(&self, thing: UnseenThing) -> bool {
        self.items.iter().any(|item| item.thing == thing)
    }
}

/// How taking a step went.
enum Taken {
    Yes,
    /// Something else is at work on the same thing.
    Later,
    Halted(RunHalt),
}

/// The stages a video's run ahead may be asked to go through, with its
/// next step at `stage`. A highlight has no steps before its render that
/// Bardo takes: which stretch it cuts is the user's to say.
fn last_stages_of(video: &VideoProject, stage: Stage, dossier: bool) -> Vec<Stage> {
    last_stages_from(stage, dossier)
        .into_iter()
        .filter(|last| !video.is_highlight() || matches!(last, Stage::Render | Stage::Publish))
        .collect()
}

/// Whether a video at `next` has a stage Bardo can run it ahead to: what
/// shows *Run ahead…* beside its stages. With everything exported only
/// posting is left, which takes an account it `can_post` to.
fn can_run_ahead(next: &NextStep, can_post: impl FnOnce() -> bool) -> bool {
    match next {
        NextStep::Do(action) if action.step == StepKind::Post => can_post(),
        NextStep::Do(action) => !last_stages_from(action.stage, true).is_empty(),
        NextStep::Working(stage) => LAST_STAGES.contains(stage),
        NextStep::WaitingOnPost { .. } | NextStep::Finished => false,
    }
}

/// The step a job of a run ahead is.
fn step_of(job: &Job) -> Option<RunStepKind> {
    match job.kind() {
        JobKind::ScriptGeneration | JobKind::Localization => Some(RunStepKind::WriteScript),
        JobKind::Narration => Some(RunStepKind::RecordNarration),
        JobKind::ScenePlan => Some(RunStepKind::PlanScenes),
        JobKind::SceneWriting | JobKind::ThreeDWriting => Some(RunStepKind::WriteCustomScenes),
        JobKind::Filming => Some(RunStepKind::FilmScenes),
        JobKind::ThreeDDrawing => Some(RunStepKind::DrawThreeD),
        JobKind::SceneImages => Some(RunStepKind::DrawImages),
        JobKind::SceneClips if finishes_drafts(job) => Some(RunStepKind::MakeFinals),
        JobKind::SceneClips => Some(RunStepKind::AnimateClips),
        JobKind::MusicPrompt => Some(RunStepKind::WriteMusicPrompt),
        JobKind::Music => Some(RunStepKind::ComposeMusic),
        JobKind::Thumbnail => Some(RunStepKind::WriteThumbnail),
        JobKind::ThumbnailImage => Some(RunStepKind::DrawThumbnail),
        JobKind::Render => Some(RunStepKind::Render),
        JobKind::Metadata => Some(RunStepKind::WritePosts),
        JobKind::Export => Some(RunStepKind::Export),
        JobKind::Upload => Some(RunStepKind::Post),
        JobKind::MediaSearch => Some(RunStepKind::SearchMedia),
        JobKind::MediaReview => Some(RunStepKind::ReviewMedia),
        JobKind::MediaDownload => Some(RunStepKind::ApproveMedia),
        JobKind::DossierResearch => Bardo::dossier_job_wrote(job).map(|(bible, _)| {
            if bible {
                RunStepKind::StoryBible
            } else {
                RunStepKind::Research
            }
        }),
        _ => None,
    }
}

/// Why an estimate that asks halts a run ahead: a run ahead answers no
/// question, so the first thing asked is the reason.
fn asked(estimate: &SpendEstimate) -> HaltReason {
    if estimate.cap.is_some() {
        return HaltReason::SpendCap;
    }
    if let Some(over) = estimate.over_budget().next() {
        return HaltReason::Budget {
            provider: KeyOf(over.provider),
        };
    }
    match estimate.unpriced.first() {
        Some((provider, model)) => HaltReason::NoPrice {
            provider: KeyOf(*provider),
            model: model.clone(),
        },
        None => HaltReason::NotStarted,
    }
}

/// The step of a run ahead a paid call belongs to.
fn step_paying(call: &PlannedCall) -> RunStepKind {
    match call.purpose {
        CostPurpose::Script
        | CostPurpose::ScriptCheck
        | CostPurpose::ClaimsCheck
        | CostPurpose::DossierCheck => RunStepKind::WriteScript,
        CostPurpose::ScenePlan | CostPurpose::ScenePlanReview => RunStepKind::PlanScenes,
        CostPurpose::CustomScenes | CostPurpose::ThreeDScenes => RunStepKind::WriteCustomScenes,
        CostPurpose::SceneImage | CostPurpose::PictureReview => RunStepKind::DrawImages,
        CostPurpose::ClipFinal => RunStepKind::MakeFinals,
        CostPurpose::SceneClip | CostPurpose::ClipDraft | CostPurpose::ClipReview => {
            RunStepKind::AnimateClips
        }
        CostPurpose::MediaReview => RunStepKind::ReviewMedia,
        CostPurpose::Metadata | CostPurpose::TitlePick | CostPurpose::PostTextsReview => {
            RunStepKind::WritePosts
        }
        CostPurpose::MusicPrompt => RunStepKind::WriteMusicPrompt,
        CostPurpose::Music => RunStepKind::ComposeMusic,
        CostPurpose::Thumbnail => RunStepKind::WriteThumbnail,
        CostPurpose::ThumbnailImage => RunStepKind::DrawThumbnail,
        _ => RunStepKind::RecordNarration,
    }
}

fn scenes_of(plan: &ScenePlan, scenes: Vec<usize>) -> Vec<SceneToMake> {
    scenes
        .into_iter()
        .map(|index| SceneToMake {
            plan: plan.id,
            index,
        })
        .collect()
}

/// A video's scenes that did not read.
fn unread(error: SceneError) -> RepositoryError {
    match error {
        SceneError::Repository(error) => error,
        error => RepositoryError(Box::new(error)),
    }
}

/// Whether `stage` is within a run ahead through `last`.
fn within(stage: Stage, last: Stage) -> bool {
    let place = |wanted: Stage| Stage::ALL.iter().position(|stage| *stage == wanted);
    place(stage) <= place(last)
}

/// A thing of a video that a job may have made, with that job.
struct Made {
    thing: UnseenThing,
    job: Option<JobId>,
    at: SystemTime,
    item: MadeItem,
}

/// What the unseen list says of it.
struct MadeItem {
    label: MadeLabel,
    picture: Option<Pictured>,
    scene: Option<usize>,
}

enum MadeLabel {
    /// How a script starts.
    Said(String),
    Narration(Duration),
    Music(Duration),
    Thumbnail,
    Plan(usize),
    Portrait(String),
    Scene {
        index: usize,
        text: String,
        draft: bool,
    },
    /// A custom scene that did not come out right (#741).
    Attempt {
        index: usize,
        text: String,
    },
    /// A rendered file, and what its review warned of.
    File {
        network: Network,
        aspect: AspectRatio,
        warned: Vec<Gate>,
    },
    /// A network's post, by its title or how its text starts.
    Post {
        network: Network,
        says: String,
    },
    /// The post itself: where it stands, and its address.
    Sent {
        network: Network,
        state: UploadState,
        /// What was asked for it.
        seen_by: Option<bardo_domain::Visibility>,
        link: Option<String>,
    },
}

impl Made {
    fn of(kind: UnseenKind, generation: &Generation, label: MadeLabel) -> Self {
        Self {
            thing: UnseenThing::made(kind, generation.id),
            job: generation.job,
            at: generation.generated_at,
            item: MadeItem {
                label,
                picture: None,
                scene: None,
            },
        }
    }

    fn unseen(&self, video: VideoProjectId, run: RunAheadId) -> Unseen {
        Unseen {
            project: video,
            thing: self.thing,
            run: Some(run),
            made_at: self.at,
            seen: None,
        }
    }
}

/// The pictures and clips of a plan, each with its kind, its file and the
/// generation it came from: those in use and those waiting for review.
fn media_of(plan: &ScenePlan) -> Vec<(UnseenKind, &str, &Generation)> {
    let portraits = plan.cast().iter().filter_map(CastMember::portrait);
    let shown = || plan.scenes().iter().filter(|scene| !scene.is_undrawn());
    let pictures = shown().flat_map(|scene| [scene.image(), scene.pending()].into_iter().flatten());
    let clips =
        shown().flat_map(|scene| [scene.clip(), scene.pending_clip()].into_iter().flatten());
    portraits
        .map(|portrait| (UnseenKind::Portrait, &*portrait.file, &portrait.generation))
        .chain(pictures.map(|image| (UnseenKind::Picture, &*image.file, &image.generation)))
        .chain(clips.map(|clip| (UnseenKind::Clip, &*clip.file, &clip.generation)))
        .collect()
}

/// What writing a plan's custom scenes made, each with its scene: a copy
/// keeps what its source's is known by.
fn written_of(plan: &ScenePlan) -> impl Iterator<Item = (usize, &WritingMade)> {
    (plan.scenes().iter().enumerate()).flat_map(|(index, scene)| {
        (scene.custom_scene().into_iter())
            .flat_map(CustomScene::made)
            .map(move |made| (index, made))
    })
}

/// What Blender drew of a plan's 3D scenes, and what writing their scripts
/// made, each with its scene.
fn drawn_of(plan: &ScenePlan) -> impl Iterator<Item = (usize, &WritingMade)> {
    (plan.scenes().iter().enumerate()).flat_map(|(index, scene)| {
        let three_d = scene.three_d_scene().into_iter();
        three_d
            .flat_map(|scene| {
                let drawn = scene.plate().and_then(|plate| plate.made.as_ref());
                // Its clip, once a run ahead drew it, shows all there is to
                // see of the script: one thing to look at, not two.
                let shown = scene.script().filter(|script| {
                    let of = scene.plate().map(|plate| &plate.of);
                    drawn.is_some()
                        && matches!(of, Some(PlateOf::Written { script: of }) if *of == script.page)
                });
                let shown = shown.and_then(|script| script.made.as_ref());
                let written = scene.written().into_iter().flat_map(WrittenScene::made);
                (drawn.into_iter()).chain(written.filter(move |made| Some(*made) != shown))
            })
            .map(move |made| (index, made))
    })
}

/// Gives a version what nobody looked at yet of the scenes it carries: its
/// copies are unseen too, each with a state of its own from here on (#507).
/// A copy keeps its file's name, so it is found again however often this
/// runs.
pub(crate) fn carry_unseen_scenes(
    runs: &dyn RunAheadRepository,
    source: &ScenePlan,
    version: &ScenePlan,
) -> Result<(), RepositoryError> {
    let unseen: HashMap<UnseenThing, Unseen> = runs
        .unseen(source.project)?
        .into_iter()
        .map(|unseen| (unseen.thing, unseen))
        .collect();
    let copies = media_of(version);
    let mut carried = Vec::new();
    let mut carry = |kind, from: &Generation, to: &Generation| {
        if let Some(unseen) = unseen.get(&UnseenThing::made(kind, from.id)) {
            carried.push(Unseen {
                project: version.project,
                thing: UnseenThing::made(kind, to.id),
                run: None,
                ..unseen.clone()
            });
        }
    };
    carry(UnseenKind::Plan, &source.generation, &version.generation);
    for (kind, file, from) in media_of(source) {
        for (_, _, to) in copies
            .iter()
            .filter(|copy| copy.0 == kind && copy.1 == file)
        {
            carry(kind, from, to);
        }
    }
    let written = written_of(version).map(|(_, made)| UnseenThing::custom_scene(made));
    let drawn = drawn_of(version).map(|(_, made)| UnseenThing::three_d_scene(made));
    for thing in written.chain(drawn) {
        if let Some(unseen) = unseen.get(&thing) {
            carried.push(Unseen {
                project: version.project,
                run: None,
                ..unseen.clone()
            });
        }
    }
    if carried.is_empty() {
        return Ok(());
    }
    runs.note_unseen(&carried)
}

impl Bardo {
    fn run_video(&self, id: VideoProjectId) -> Result<VideoProject, RunAheadError> {
        self.themes
            .project(id)?
            .filter(|video| video.owner == self.profile.id)
            .ok_or(RunAheadError::ProjectNotFound)
    }

    /// The video's next step, as the Overview shows it; `None` when its
    /// stages do not read.
    pub(crate) fn next_of(&self, video: VideoProjectId) -> Option<NextStep> {
        let (stages, estimates) = self.stages_of(video)?;
        let posts = Posts::of(&self.publications.publications(video).ok()?);
        Some(next_step(&stages, posts, &estimates))
    }

    /// Whether a job of the video is at work, whoever started it. An AI
    /// review (#789) changes nothing of the video: no step waits for one,
    /// nor for a post that is due later.
    fn video_busy(&self, video: VideoProjectId, jobs: &[Job]) -> bool {
        jobs.iter()
            .filter(|job| job.kind() != JobKind::ContentReview)
            .any(|job| {
                self.at_work(job)
                    && video_of_payload(job.payload()) == Some(video)
                    && !self.waits_for_its_time(job)
            })
    }

    /// Why the video cannot be run ahead, in the order the form says it.
    /// What only its stages can tell comes with `next`.
    fn run_refusal(
        &self,
        video: &VideoProject,
        next: Option<&NextStep>,
    ) -> Result<Option<RunRefusal>, RepositoryError> {
        if self.archived_videos().contains(&video.id) {
            return Ok(Some(RunRefusal::Archived));
        }
        if self.folder_book.watch.holds_video(video.id) {
            let owner = video
                .channel
                .and_then(|channel| self.project_of_channel(channel));
            let away = match owner {
                Some(owner) => self.folder_book.watch.waiting().contains(&owner),
                None => true,
            };
            return Ok(Some(if away {
                RunRefusal::FolderAway
            } else {
                RunRefusal::Archived
            }));
        }
        if self
            .runs_ahead
            .latest_run(video.id)?
            .is_some_and(|run| run.is_going())
        {
            return Ok(Some(RunRefusal::Going));
        }
        if matches!(
            next,
            Some(NextStep::WaitingOnPost { .. } | NextStep::Finished)
        ) || self.is_posting(video.id)?
        {
            return Ok(Some(RunRefusal::Posted));
        }
        let narration = self.narrations.narration(video.id)?;
        if self.capture_of(narration.as_ref(), video.id)?.is_some() {
            return Ok(Some(RunRefusal::Capture));
        }
        Ok(None)
    }

    /// Whether a post of the video is on its way.
    fn is_posting(&self, video: VideoProjectId) -> Result<bool, RepositoryError> {
        Ok(Posts::of(&self.publications.publications(video)?).sending)
    }

    /// Whether the video shows *Run ahead…*: it has a stage to be run ahead
    /// to, and no run ahead is going.
    pub fn run_ahead_offered(&self, video: VideoProjectId) -> bool {
        self.runs_ahead
            .latest_run(video)
            .is_ok_and(|run| run.is_none_or(|run| !run.is_going()))
            && self.next_of(video).is_some_and(|next| {
                can_run_ahead(&next, || {
                    self.run_video(video)
                        .is_ok_and(|video| self.can_post_ahead(&video))
                })
            })
            && self.is_posting(video).is_ok_and(|posting| !posting)
    }

    /// Why the video's *Run ahead…* cannot start now, said before it is
    /// pressed (#880).
    pub fn run_ahead_refusal(
        &self,
        video: VideoProjectId,
    ) -> Result<Option<RunRefusal>, RunAheadError> {
        Ok(self.run_ahead_form(video)?.refusal)
    }

    /// The run form of a video.
    pub fn run_ahead_form(&self, video: VideoProjectId) -> Result<RunForm, RunAheadError> {
        let video = self.run_video(video)?;
        let next = self.next_of(video.id);
        let dossier = if video.is_ad() || video.is_highlight() {
            None
        } else {
            self.dossiers.dossier(video.id)?
        };
        let before_script = !video.is_ad()
            && !video.is_highlight()
            && dossier.as_ref().is_none_or(|held| held.confirmed() == 0);
        let (post_rows, by_hand) = self.post_rows(&video)?;
        // A job at a stage may leave the video there or take it on.
        let stage = next
            .as_ref()
            .filter(|next| can_run_ahead(next, || post_rows.iter().any(|row| row.block.is_none())))
            .and_then(NextStep::stage);
        let last_stages = stage
            .map(|stage| last_stages_of(&video, stage, before_script))
            .unwrap_or_default();
        let refusal = self
            .run_refusal(&video, next.as_ref())?
            .or_else(|| last_stages.is_empty().then_some(RunRefusal::NothingAhead));
        let payer = self.payer_of(video.id)?;
        let (music, thumbnail) = asking_for(payer, || self.extras_offered(&video, stage))?;
        let remembered = self
            .runs_ahead
            .last_run_choices(self.profile.id, video.channel)?;
        let mut choices = remembered.unwrap_or(RunAheadChoices {
            depth: self.default_research_depth(&video),
            ..RunAheadChoices::default()
        });
        if !last_stages.contains(&choices.last)
            && let Some(last) = last_stages.last()
        {
            choices.last = *last;
        }
        let marks = dossier.as_ref().map(Dossier::marks);
        if let Some(marks) = marks {
            choices.marks = marks;
        } else if choices.marks == Marks::default() && !video.is_loose() {
            // As *Start the dossier* suggests for a video from a theme.
            choices.marks = choices.marks.with(Mark::Fact, true);
        }
        choices.posting = self.posting_asked(choices.posting);
        choices = self.asked_of(before_script, choices);
        let drafts = !video.is_highlight() && self.channel_clip_drafts(&video)?;
        // Through Dossier there is nothing to do without one of them.
        if choices.last == Stage::Dossier
            && !choices.research
            && !choices.bible
            && let Some(last) = last_stages.last()
        {
            choices.last = *last;
        }
        let nobody_picked = last_stages.contains(&Stage::Scenes)
            && self.scene_plans.scene_plan(video.id)?.is_none()
            && self
                .who_appears(video.id)
                .is_ok_and(|who| who.picked.is_empty() && !who.available.is_empty());
        let form = RunForm {
            project: video.id,
            refusal,
            last_stages,
            before_script,
            marks,
            waiting: dossier.as_ref().map_or(0, Dossier::waiting),
            choices,
            drafts,
            nobody_picked,
            post_rows,
            by_hand,
            banks_on: !self.banks_switched_on()?.is_empty(),
            music,
            thumbnail,
            only_posting: matches!(
                &next,
                Some(NextStep::Do(action)) if action.step == StepKind::Post
            ),
            spent: self.project_spend(video.id)?,
            cap: video.spend_cap.amount(self.video_format(&video)?),
        };
        Ok(RunForm {
            choices: form.starting_extras(form.choices),
            ..form
        })
    }

    /// `choices` without what this video has no place for: a research of
    /// nothing but fiction, a story bible without fiction, both where the
    /// form does not ask, and found media without a research.
    fn asked_of(&self, before_script: bool, choices: RunAheadChoices) -> RunAheadChoices {
        let research = choices.research && before_script && choices.can_research();
        RunAheadChoices {
            research,
            found_media: choices.found_media && research,
            bible: choices.bible && before_script && choices.can_write_bible(),
            ..choices
        }
    }

    /// The paid calls of each step a run ahead of the video, now `at` a
    /// stage, would take up to its last one.
    fn run_calls(
        &self,
        video: &VideoProject,
        choices: &RunAheadChoices,
        at: Option<Stage>,
    ) -> Result<Vec<(RunStepKind, Vec<PlannedCall>)>, RunAheadError> {
        let mut steps = self.calls_to_render(video, choices, at)?;
        steps.extend(self.music_calls_of(video, choices, at)?);
        if within(Stage::Publish, choices.last) {
            let calls = self.post_text_calls(video)?;
            if !calls.is_empty() {
                steps.push((RunStepKind::WritePosts, calls));
            }
        }
        steps.extend(self.thumbnail_calls_of(video, choices, at)?);
        Ok(steps)
    }

    /// Those of the steps before its music.
    fn calls_to_render(
        &self,
        video: &VideoProject,
        choices: &RunAheadChoices,
        at: Option<Stage>,
    ) -> Result<Vec<(RunStepKind, Vec<PlannedCall>)>, RunAheadError> {
        let mut steps = Vec::new();
        // What a highlight still pays for is the user's to start, and a
        // video past its clips goes on without what it lacks.
        if video.is_highlight() || at.is_some_and(|at| !within(at, Stage::Clips)) {
            return Ok(steps);
        }
        if choices.research || choices.bible {
            let dossier = match self.dossiers.dossier(video.id)? {
                Some(dossier) => dossier,
                None => Dossier::new(video.id, choices.marks, bardo_domain::now())
                    .map_err(|_| RunAheadError::NoMark)?,
            };
            let (research, bible) = self
                .dossier_calls_ahead(video, &dossier, choices.depth)
                .map_err(|error| match error {
                    DossierError::Repository(error) => RunAheadError::Repository(error),
                    _ => RunAheadError::ProjectNotFound,
                })?;
            if choices.research {
                steps.push((RunStepKind::Research, research));
            }
            if choices.bible {
                steps.push((RunStepKind::StoryBible, vec![bible]));
            }
            // With no bank on, nothing is found and nothing is reviewed.
            if choices.research && choices.found_media && !self.banks_switched_on()?.is_empty() {
                let review = self.found_review_calls_ahead(&dossier);
                steps.push((RunStepKind::ReviewMedia, review));
            }
        }
        if self.scripts.script(video.id)?.is_none() && within(Stage::Script, choices.last) {
            match self.script_calls_ahead(video) {
                Ok(mut calls) => {
                    // The dossier it is about to fill is checked against too.
                    let checks = calls
                        .iter()
                        .any(|call| call.purpose == CostPurpose::DossierCheck);
                    if !checks && !steps.is_empty() {
                        calls.push(PlannedCall::new(
                            Provider::Claude,
                            CostPurpose::DossierCheck,
                            1,
                        ));
                    }
                    steps.push((RunStepKind::WriteScript, calls));
                }
                Err(ScriptError::Repository(error)) => return Err(error.into()),
                // A template that does not read: the step says so itself.
                Err(error) => tracing::warn!(%error, "could not price a run ahead's script"),
            }
        }
        if !within(Stage::Narration, choices.last) {
            return Ok(steps);
        }
        let ahead = self.calls_ahead(video)?;
        for step in [
            RunStepKind::RecordNarration,
            RunStepKind::PlanScenes,
            RunStepKind::WriteCustomScenes,
            RunStepKind::DrawImages,
            RunStepKind::AnimateClips,
            RunStepKind::MakeFinals,
        ] {
            if !within(step.stage(), choices.last)
                || (step == RunStepKind::MakeFinals && !choices.finals)
            {
                continue;
            }
            let calls: Vec<PlannedCall> = ahead
                .iter()
                .filter(|call| step_paying(call) == step)
                .cloned()
                .collect();
            if !calls.is_empty() {
                steps.push((step, calls));
            }
        }
        Ok(steps)
    }

    /// The key `calls`, those of `step`, need and nobody saved. Its checks
    /// may be another model's: [`Self::step_lacks`] asks for theirs.
    fn missing_key(
        &self,
        video: VideoProjectId,
        step: RunStepKind,
        calls: &[PlannedCall],
    ) -> Result<Option<Provider>, RepositoryError> {
        let payer = self.payer_of(video)?;
        if step == RunStepKind::Research && self.research_key_state_for(payer) == KeyState::NotSet {
            return Ok(Some(self.claude_route.choice.research().provider()));
        }
        Ok(calls
            .iter()
            .filter(|call| call.role != Role::Checks)
            .map(|call| call.provider)
            .find(|provider| self.key_state_for(payer, *provider) == KeyState::NotSet)
            .map(|provider| self.asked_provider(provider)))
    }

    /// The provider whose key a call of `provider` asks for: a text task is
    /// the chosen text provider's (#570).
    fn asked_provider(&self, provider: Provider) -> Provider {
        match provider {
            Provider::Claude => self.claude_route.choice.text().provider(),
            provider => provider,
        }
    }

    /// Why a model that cannot do the AI checks halts a run ahead (#787).
    fn checker_halt(&self, error: CheckerError) -> HaltReason {
        match error {
            CheckerError::WriterKey => HaltReason::MissingKey {
                provider: KeyOf(self.asked_provider(Provider::Claude)),
            },
            CheckerError::MissingKey(of) => HaltReason::CheckerNoKey {
                provider: KeyOf(of.provider()),
            },
            CheckerError::Gone(of) => HaltReason::CheckerGone {
                provider: KeyOf(of.provider()),
            },
        }
    }

    /// The first thing of the video's now that a run ahead would leave to
    /// the user: it would halt there before anything else.
    fn halts_at_once(
        &self,
        video: &VideoProject,
        choices: &RunAheadChoices,
    ) -> Result<Option<RunHalt>, RepositoryError> {
        let jobs = self.jobs();
        if self.video_busy(video.id, &jobs) {
            return Ok(None);
        }
        let Some(NextStep::Do(next)) = self.next_of(video.id) else {
            return Ok(None);
        };
        let mut facts = self.run_facts(None, video, &jobs, (next.stage, next.step))?;
        if publish::publishes(next.step, choices.last) {
            facts.export = self.export_facts(video)?;
        }
        Ok(match choices.decide(&facts) {
            RunMove::Halt(halt) => Some(halt),
            RunMove::Take(RunStep::RecordNarration) => self.no_narrator(video)?.then(|| {
                RunHalt::new(HaltReason::Yours {
                    step: StepKind::RecordNarration,
                })
            }),
            _ => None,
        })
    }

    /// Whether nobody can read the video's narration: no narrator is
    /// chosen, or the voice of the one chosen is flagged.
    fn no_narrator(&self, video: &VideoProject) -> Result<bool, RepositoryError> {
        Ok(self
            .narrator(video)?
            .is_none_or(|persona| persona.voice_flag.is_some()))
    }

    /// What the step's `calls` lack before they can be sent: the key that
    /// writes, or what the AI checks among them need.
    fn step_lacks(
        &self,
        video: VideoProjectId,
        step: RunStepKind,
        calls: &[PlannedCall],
    ) -> Result<Option<HaltReason>, RepositoryError> {
        if let Some(provider) = self.missing_key(video, step, calls)? {
            return Ok(Some(HaltReason::MissingKey {
                provider: KeyOf(provider),
            }));
        }
        Ok(match self.checks_ready(self.payer_of(video)?, calls) {
            Ok(()) => None,
            Err(CheckHeld::Checker(error)) => Some(self.checker_halt(error)),
            Err(CheckHeld::WriterKey) => Some(HaltReason::MissingKey {
                provider: KeyOf(self.asked_provider(Provider::Claude)),
            }),
        })
    }

    /// What a run ahead of the video with `choices` would spend, and where
    /// it would halt with `cap`, as typed in the form, as the video's.
    pub fn run_ahead_estimate(
        &self,
        video: VideoProjectId,
        choices: &RunAheadChoices,
        cap: &str,
    ) -> Result<RunEstimate, RunAheadError> {
        let cap = typed_cap(cap).map_err(cap_refused)?;
        let video = self.run_video(video)?;
        let _writing = self.writing_for(video.id);
        let payer = self.payer_of(video.id)?;
        let spent = self.project_spend(video.id)?;
        let at = self.next_of(video.id).as_ref().and_then(NextStep::stage);
        let (mut halt, steps) = asking_for(payer, || {
            Ok::<_, RunAheadError>((
                self.halts_at_once(&video, choices)?,
                self.run_calls(&video, choices, at)?,
            ))
        })?;
        let free = steps.is_empty() && at.is_some_and(|at| !within(at, Stage::Clips));
        let mut calls = Vec::new();
        let mut estimate = SpendEstimate::default();
        for (step, of_step) in steps {
            let lacks = match halt {
                Some(_) => None,
                None => self.step_lacks(video.id, step, &of_step)?,
            };
            // The writing asks before it starts by the most it may pay for.
            let most = match step {
                RunStepKind::WriteCustomScenes => {
                    let mut most = calls.clone();
                    most.extend(self.most_custom_calls(video.id)?);
                    Some(self.estimate_for(payer, &most)?)
                }
                _ => None,
            };
            calls.extend(of_step);
            estimate = self.estimate_for(payer, &calls)?;
            let judged = most.as_ref().unwrap_or(&estimate);
            if halt.is_some() {
                continue;
            }
            if step == RunStepKind::RecordNarration && self.no_narrator(&video)? {
                halt = Some(RunHalt::new(HaltReason::Yours {
                    step: StepKind::RecordNarration,
                }));
                continue;
            }
            halt = if lacks.is_some() {
                lacks
            } else if cap.is_some_and(|cap| judged.passes(spent, cap)) {
                Some(HaltReason::SpendCap)
            } else {
                judged.asks().then(|| asked(judged))
            }
            .map(|reason| RunHalt::at(reason, step));
        }
        Ok(RunEstimate {
            estimate,
            cap,
            halt,
            free,
        })
    }

    /// Starts a run ahead of the video and takes its first step. Everything
    /// the form checks is checked again.
    pub fn start_run_ahead(
        &self,
        video: VideoProjectId,
        order: &RunOrder,
    ) -> Result<RunAheadId, RunAheadError> {
        if order.accepted != Some(RISK_STATEMENT) {
            return Err(RunAheadError::RisksNotAccepted);
        }
        let form = self.run_ahead_form(video)?;
        if let Some(refusal) = form.refusal {
            return Err(RunAheadError::Refused(refusal));
        }
        let video = self.run_video(video)?;
        let mut choices = order.choices;
        if !form.last_stages.contains(&choices.last) {
            return Err(RunAheadError::LastStage);
        }
        if let Some(marks) = form.marks {
            choices.marks = marks;
        }
        if form.before_script
            && (choices.research || choices.bible)
            && choices.marks == Marks::default()
        {
            return Err(RunAheadError::NoMark);
        }
        choices = self.asked_of(form.before_script, choices);
        choices.finals &= form.drafts;
        choices = form.with_extras(choices);
        if choices.last == Stage::Dossier && !choices.research && !choices.bible {
            return Err(RunAheadError::NothingAsked);
        }
        let before = self
            .runs_ahead
            .last_run_choices(self.profile.id, video.channel)?
            .unwrap_or_default();
        let now = whole_millis(bardo_domain::now());
        let posting = self.posting_ordered(&form, order, now)?;
        if form.only_posting && posting.is_none() {
            return Err(RunAheadError::NoAccountTicked);
        }
        // What the statement said of a video whose visibility nobody
        // changed stays so if the account's default changes meanwhile.
        let youtube = form
            .post_rows
            .iter()
            .find(|row| row.network == Network::YouTube)
            .map(|row| row.visibility);
        let asked = &mut choices.posting.youtube.visibility;
        *asked = asked.or(youtube);
        if let Some(cap) = &order.cap {
            self.set_spend_cap(video.id, cap).map_err(cap_refused)?;
        }
        let run = RunAhead {
            id: RunAheadId::new(),
            project: video.id,
            owner: self.profile.id,
            channel: video.channel,
            owner_project: self.payer_of(video.id)?,
            choices,
            accepted: AcceptedRisks {
                at: now,
                statement: RISK_STATEMENT,
            },
            state: RunState::Going,
            left_out: Vec::new(),
            posting,
            started_at: now,
            continued_at: None,
            ended_at: None,
            closed: false,
        };
        if !self.runs_ahead.start_run(&run)? {
            return Err(RunAheadError::Refused(RunRefusal::Going));
        }
        // What was asked stays asked where the video had no place for it.
        let remembered = RunAheadChoices {
            research: if form.before_script {
                choices.research
            } else {
                order.choices.research
            },
            bible: if form.before_script {
                choices.bible
            } else {
                order.choices.bible
            },
            // As ticked: without a research there was nothing to use.
            found_media: order.choices.found_media,
            finals: order.choices.finals,
            posting: PostSettings {
                youtube: YouTubePost {
                    // The default is not a choice of the user's.
                    visibility: choices
                        .posting
                        .youtube
                        .visibility
                        .filter(|visibility| Some(*visibility) != youtube),
                    ..choices.posting.youtube
                },
                ..choices.posting
            },
            ..form.extras_to_remember(choices, before)
        };
        if let Err(error) =
            self.runs_ahead
                .save_last_run_choices(self.profile.id, video.channel, &remembered)
        {
            tracing::warn!(%error, "could not keep the choices of a run ahead");
        }
        tracing::info!(last = choices.last.code(), "started a run ahead");
        let id = run.id;
        self.advance_run(run, None);
        Ok(id)
    }

    /// Halts the video's run ahead: nothing new starts. A job it queued that
    /// still waits for its turn is cancelled, so it is never paid for; one at
    /// work goes on, and what it saves is unseen.
    pub fn stop_run_ahead(&self, video: VideoProjectId) -> Result<(), RepositoryError> {
        let Some(run) = self
            .runs_ahead
            .latest_run(video)?
            .filter(|run| run.owner == self.profile.id && run.is_going())
        else {
            return Ok(());
        };
        let jobs = self.jobs();
        let step = self
            .own_jobs(&run, &jobs)?
            .into_iter()
            .find(|job| self.at_work(job))
            .and_then(step_of);
        let id = run.id;
        let stopped = run.clone();
        self.end_run(
            run,
            RunState::Halted(RunHalt {
                reason: HaltReason::Stopped,
                at: step,
            }),
        )?;
        for job in jobs.iter().filter(|job| job.run_ahead() == Some(id)) {
            if let Err(error) = self.jobs.cancel_unstarted(job.id()) {
                tracing::warn!(%error, "could not cancel a stopped run ahead's job");
            }
        }
        self.drop_unsent_posts(&stopped)
    }

    /// Takes the video's halted run ahead on, with the choices and the
    /// accepted risks it started with. What it halted at is settled: the
    /// user saw it.
    pub fn continue_run_ahead(&self, video: VideoProjectId) -> Result<(), RunAheadError> {
        let video = self.run_video(video)?;
        let Some(mut run) = self
            .runs_ahead
            .latest_run(video.id)?
            .filter(RunAhead::can_continue)
        else {
            return Ok(());
        };
        let jobs = self.jobs();
        self.adopt_jobs(&run, &jobs)?;
        // Whether anything is left to do is for the run ahead to tell, and
        // a post on its way may be its own.
        let next = self.next_of(video.id);
        if let Some(refusal) = self.run_refusal(&video, next.as_ref())?
            && !(refusal == RunRefusal::Posted && self.has_own_posts(&run, &jobs)?)
        {
            return Err(RunAheadError::Refused(refusal));
        }
        self.drop_unsent_posts(&run)?;
        // Drafts that can no longer be finished are left as they are.
        if let RunState::Halted(RunHalt {
            reason: HaltReason::DraftsLost { .. },
            ..
        }) = &run.state
        {
            let (_, lost) = self.own_drafts(&run, &video, &jobs)?;
            self.note_step(
                &run,
                RunStepKind::MakeFinals,
                RunStep::MakeFinals(lost).things(),
                None,
            )?;
        }
        let taken = self.taken(&run, &jobs)?;
        let steps: Vec<RunAheadStep> = taken
            .into_iter()
            .map(|(step, outcome)| RunAheadStep {
                settled: step.settled || run.settles(&step, outcome),
                ..step
            })
            .collect();
        self.runs_ahead.settle_run_steps(run.id, &steps)?;
        run.state = RunState::Going;
        // An encoder may work by now: it is looked at again.
        run.left_out = Vec::new();
        if let Some(posting) = &mut run.posting {
            posting.left_out = Vec::new();
        }
        run.continued_at = Some(whole_millis(bardo_domain::now()));
        run.ended_at = None;
        run.closed = false;
        self.runs_ahead.save_run(&run)?;
        self.advance_run(run, None);
        Ok(())
    }

    /// Closes what the video shows of a run ahead that ended.
    pub fn close_run_ahead(&self, video: VideoProjectId) -> Result<(), RepositoryError> {
        match self.runs_ahead.latest_run(video)? {
            Some(run) if run.owner == self.profile.id && !run.is_going() => {
                self.runs_ahead.save_run(&RunAhead {
                    closed: true,
                    ..run
                })
            }
            _ => Ok(()),
        }
    }

    /// Whether a run ahead is going, so Bardo's window keeps deciding.
    pub fn runs_ahead_go_on(&self) -> bool {
        self.runs_ahead
            .runs_going(self.profile.id)
            .is_ok_and(|runs| !runs.is_empty())
    }

    /// Takes every run ahead as far as it goes now: call it when Bardo
    /// opens, whenever a job starts, ends or is stopped, and when a video
    /// changes. Whether one of them moved. One about to render may ask for
    /// its cut to be checked first ([`Self::take_run_check`]).
    pub fn advance_runs_ahead(&self) -> bool {
        let runs = match self.runs_ahead.runs_going(self.profile.id) {
            Ok(runs) => runs,
            Err(error) => {
                tracing::warn!(%error, "could not read the runs ahead");
                return false;
            }
        };
        let mut moved = false;
        for run in runs {
            moved |= self.advance_run(run, None);
        }
        moved
    }

    fn end_run(&self, run: RunAhead, state: RunState) -> Result<(), RepositoryError> {
        let (code, halt) = state.stored();
        tracing::info!(
            state = code,
            halt = halt.unwrap_or_default(),
            "a run ahead ended"
        );
        self.runs_ahead.save_run(&RunAhead {
            state,
            ended_at: Some(whole_millis(bardo_domain::now())),
            ..run
        })
    }

    /// Takes one run ahead on until it waits or ends, with what a check of
    /// its cut found. Whether it moved.
    fn advance_run(&self, mut run: RunAhead, mut found: Option<RunFound>) -> bool {
        let mut moved = false;
        for _ in 0..STEPS_AT_ONCE {
            let (state, stepped) = match self.advance_once(&mut run, &mut found) {
                Ok(step) => step,
                Err(error) => {
                    // Nothing was decided: it is read again next time.
                    tracing::warn!(%error, "could not read a run ahead's video");
                    return moved;
                }
            };
            moved |= stepped;
            if let Some(state) = state {
                if let Err(error) = self.end_run(run, state) {
                    tracing::warn!(%error, "could not keep how a run ahead ended");
                }
                return true;
            }
            if !stepped {
                return moved;
            }
        }
        moved
    }

    /// Decides once: the state it ends in, if it does, and whether it took
    /// a step. The keys are those of the project that pays for the video,
    /// whichever is open.
    fn advance_once(
        &self,
        run: &mut RunAhead,
        found: &mut Option<RunFound>,
    ) -> Result<(Option<RunState>, bool), RepositoryError> {
        asking_for(run.owner_project, || self.advance_now(run, found))
    }

    fn advance_now(
        &self,
        run: &mut RunAhead,
        found: &mut Option<RunFound>,
    ) -> Result<(Option<RunState>, bool), RepositoryError> {
        let jobs = self.jobs();
        self.adopt_jobs(run, &jobs)?;
        self.note_made(run.project)?;
        let Some(video) = self.themes.project(run.project)? else {
            return Ok((
                Some(RunState::Halted(RunHalt::new(HaltReason::Gone))),
                false,
            ));
        };
        let gone = self.archived_videos().contains(&video.id)
            || video.channel != run.channel
            || self.payer_of(video.id)? != run.owner_project;
        if !gone && self.folder_book.watch.holds_video(video.id) {
            return Ok((None, false));
        }
        let taken = self.taken(run, &jobs)?;
        let busy = self.video_busy(video.id, &jobs);
        // A video's stages are costly to read: only once nothing of it runs.
        let mut posting = self.posting_facts(run, &jobs, &taken)?;
        let next = if gone || busy {
            RunNext::Working
        } else {
            match self.next_of(video.id) {
                // Nothing of the video is at work: an upload of its own
                // waits for its time, or was stopped halfway.
                Some(NextStep::Working(Stage::Publish)) if self.has_own_posts(run, &jobs)? => {
                    match posting.as_ref().is_some_and(|posts| posts.sent > 0) {
                        true => RunNext::Posted,
                        false => RunNext::Do {
                            stage: Stage::Publish,
                            step: StepKind::Post,
                        },
                    }
                }
                Some(NextStep::Do(action)) => RunNext::Do {
                    stage: action.stage,
                    step: action.step,
                },
                Some(NextStep::Working(_)) => RunNext::Working,
                Some(NextStep::WaitingOnPost { .. } | NextStep::Finished) => RunNext::Posted,
                None => {
                    return Err(RepositoryError(
                        "the stages of the video do not read".into(),
                    ));
                }
            }
        };
        let facts = match next {
            RunNext::Do { stage, step } => {
                self.run_facts(Some(run), &video, &jobs, (stage, step))?
            }
            next => RunFacts::at(next),
        };
        let facts = match next {
            RunNext::Do { step, .. } if render::renders(step) => {
                let (of_render, left_out) = self.render_facts(Some(run), &video, &jobs)?;
                self.leave_out(run, left_out)?;
                RunFacts {
                    render: of_render,
                    ..facts
                }
            }
            _ => facts,
        };
        let facts = match next {
            RunNext::Do { step, .. } if run.choices.music && render::renders(step) => RunFacts {
                music: self.music_facts(&video)?,
                ..facts
            },
            _ => facts,
        };
        let facts = match next {
            RunNext::Do { step, .. } if publish::publishes(step, run.choices.last) => RunFacts {
                export: self.export_facts(&video)?,
                thumbnail: match run.choices.thumbnail {
                    true => self.thumbnail_facts(&video)?,
                    false => ThumbnailFacts::Nothing,
                },
                ..facts
            },
            _ => facts,
        };
        let facts = RunFacts {
            gone,
            busy,
            taken,
            posting: posting.take(),
            ..facts
        };
        let step = match next {
            RunNext::Do { step, .. } => Some(step),
            _ => None,
        };
        Ok(match run.choices.decide(&facts) {
            RunMove::Wait => (None, false),
            RunMove::Reached => (Some(RunState::Reached), false),
            RunMove::Halt(halt) => (Some(RunState::Halted(halt)), false),
            RunMove::Take(taking) => match match &taking {
                RunStep::Render(_) => self.take_render(run, &video, &jobs, found.take())?,
                RunStep::ResumeRender(_) => self.take_resumed_render(run, &video, &taking)?,
                RunStep::WritePosts => self.take_post_texts(run, &video)?,
                RunStep::Export(files) => self.take_export(run, &video, files)?,
                RunStep::Post(accounts) => self.take_posts(run, &video, accounts, found.take())?,
                RunStep::WriteMusicPrompt
                | RunStep::ComposeMusic
                | RunStep::WriteThumbnail
                | RunStep::DrawThumbnail => self.take_extra(run, &video, &taking)?,
                RunStep::PlaceMusic(track) => self.take_music_placing(run, &video, *track)?,
                RunStep::SaveThumbnail => self.take_thumbnail_saving(run, &video, found.take())?,
                _ => self.take(run, &video, &taking, step)?,
            } {
                Taken::Yes => (None, true),
                Taken::Later => (None, false),
                Taken::Halted(halt) => (Some(RunState::Halted(halt)), false),
            },
        })
    }

    /// What `run` decides from, for a video at `next` with nothing of it at
    /// work; with no run, what a new one would. Only what `next` asks about
    /// is read.
    fn run_facts(
        &self,
        run: Option<&RunAhead>,
        video: &VideoProject,
        jobs: &[Job],
        (stage, step): (Stage, StepKind),
    ) -> Result<RunFacts, RepositoryError> {
        let mut facts = RunFacts::at(RunNext::Do { stage, step });
        facts.flags = self.open_flags(video)?;
        match step {
            StepKind::ReviewDossier(waiting) => {
                (facts.own_waiting, facts.others_waiting) = match run {
                    Some(run) => self.waiting_entries(run, jobs)?,
                    None => (Vec::new(), waiting),
                };
            }
            StepKind::WriteCustomScenes(_) => {
                if let Some(plan) = self.scene_plans.scene_plan(video.id)? {
                    let scenes = self.written_ahead(&plan).map(|(_, scenes)| scenes);
                    facts.to_write = scenes_of(&plan, scenes.unwrap_or_default());
                }
            }
            StepKind::FilmScenes(_) => {
                if let Some(plan) = self.scene_plans.scene_plan(video.id)? {
                    let scenes = self.scenes_not_filmed(video, &plan)?;
                    facts.to_film = scenes_of(&plan, scenes);
                }
            }
            StepKind::DrawThreeD(_) => {
                // On the processor a night may not be enough: the user's.
                if self.blender.draws_on_a_card()
                    && let Some(plan) = self.scene_plans.scene_plan(video.id)?
                {
                    let scenes = self.three_d_to_draw(&plan)?;
                    facts.to_draw_in_3d = scenes_of(&plan, scenes);
                }
            }
            StepKind::WriteScript => {
                if let Some(run) = run.filter(|run| run.choices.found_media) {
                    facts.found = self.found_facts(run, jobs)?;
                }
            }
            StepKind::DrawImages(_) => {
                if let Some(plan) = self.scene_plans.scene_plan(video.id)? {
                    facts.to_draw = self.scenes_to_draw(video, &plan)?;
                    facts.world_pictures = self.world_pictures_to_draw(video, &plan)?;
                }
            }
            StepKind::AnimateClips(_) => {
                if let Some(plan) = self.scene_plans.scene_plan(video.id)? {
                    let view = self.clips_view(video, Some(&plan)).map_err(unread)?;
                    facts.to_animate = scenes_of(&plan, view.missing);
                }
            }
            StepKind::ReviewClips(waiting) => match run {
                Some(run) => {
                    (facts.own_clips, facts.others_clips) = self.waiting_clips(run, video, jobs)?;
                }
                None => facts.others_clips = waiting,
            },
            _ => {}
        }
        if run.is_none() && render::renders(step) {
            facts.render = self.render_facts(None, video, jobs)?.0;
        }
        if let Some(run) = run.filter(|run| run.choices.finals && !within(stage, Stage::Clips)) {
            (facts.drafts, facts.lost_drafts) = self.own_drafts(run, video, jobs)?;
        }
        Ok(facts)
    }

    /// The scenes the image job would draw or compose.
    fn scenes_to_draw(
        &self,
        video: &VideoProject,
        plan: &ScenePlan,
    ) -> Result<Vec<SceneToMake>, RepositoryError> {
        let aspect = self.video_format(video)?.aspect();
        let mut scenes = plan.missing_images();
        scenes.extend(self.missing_shots(video, plan, aspect)?);
        scenes.extend(self.scenes_to_compose(video, plan)?);
        scenes.sort_unstable();
        scenes.dedup();
        Ok(scenes_of(plan, scenes))
    }

    /// How many pictures of the World's people, places and objects drawing
    /// the video's missing pictures would draw first. The World keeps
    /// those, and a run ahead saves nothing there.
    fn world_pictures_to_draw(
        &self,
        video: &VideoProject,
        plan: &ScenePlan,
    ) -> Result<usize, RepositoryError> {
        let missing = plan.missing_images();
        let style = self.video_look(video)?;
        let look = self.world_book.look_of(video, &style);
        let mut people = 0;
        for member in plan.missing_portraits(&missing, &style) {
            let Some(character) = plan.cast()[member].character() else {
                continue;
            };
            // One whose picture the World has is lent it for free.
            if let Some(item) = self.world_book.world.character(character)?
                && self.world_book.usable(&item, &look)?.is_none()
            {
                people += 1;
            }
        }
        Ok(people + self.world_book.missing_pictures(plan, &missing, &look))
    }

    /// The clip jobs of the run ahead.
    fn own_clip_jobs(
        &self,
        run: &RunAhead,
        jobs: &[Job],
    ) -> Result<HashSet<JobId>, RepositoryError> {
        Ok(self
            .own_jobs(run, jobs)?
            .into_iter()
            .filter(|job| job.kind() == JobKind::SceneClips)
            .map(Job::id)
            .collect())
    }

    /// The clips waiting for review that the run ahead may accept, and how
    /// many others wait: those its own jobs made, for a scene with no clip
    /// in use, or the final of a draft it made itself.
    fn waiting_clips(
        &self,
        run: &RunAhead,
        video: &VideoProject,
        jobs: &[Job],
    ) -> Result<(Vec<GenerationId>, usize), RepositoryError> {
        let Some(plan) = self.scene_plans.scene_plan(video.id)? else {
            return Ok((Vec::new(), 0));
        };
        let own = self.own_clip_jobs(run, jobs)?;
        let made = |clip: &SceneClip| clip.generation.job.is_some_and(|job| own.contains(&job));
        let (mut mine, mut others) = (Vec::new(), 0);
        for scene in plan.scenes().iter().filter(|scene| !scene.is_undrawn()) {
            let Some(waiting) = scene.pending_clip() else {
                continue;
            };
            let free = scene
                .clip()
                .is_none_or(|used| used.is_draft() && made(used) && !waiting.is_draft());
            if free && made(waiting) {
                mine.push(waiting.generation.id);
            } else {
                others += 1;
            }
        }
        Ok((mine, others))
    }

    /// The drafts in use that the run ahead's own jobs made: those whose
    /// final can be made, and those whose final no longer can.
    fn own_drafts(
        &self,
        run: &RunAhead,
        video: &VideoProject,
        jobs: &[Job],
    ) -> Result<(Vec<GenerationId>, Vec<GenerationId>), RepositoryError> {
        let Some(plan) = self.scene_plans.scene_plan(video.id)? else {
            return Ok(Default::default());
        };
        let own = self.own_clip_jobs(run, jobs)?;
        let view = self.clips_view(video, Some(&plan)).map_err(unread)?;
        let (mut drafts, mut lost) = (Vec::new(), Vec::new());
        for (scene, clips) in plan.scenes().iter().zip(&view.scenes) {
            let draft = scene.clip().filter(|clip| {
                !scene.is_undrawn()
                    && clip.is_draft()
                    && clip.generation.job.is_some_and(|job| own.contains(&job))
            });
            let Some(draft) = draft else { continue };
            let can_finish = clips
                .final_offer
                .as_ref()
                .is_some_and(|offer| !offer.expired && !offer.unavailable);
            if can_finish { &mut drafts } else { &mut lost }.push(draft.generation.id);
        }
        Ok((drafts, lost))
    }

    /// The jobs the run ahead queued.
    fn own_jobs<'a>(
        &self,
        run: &RunAhead,
        jobs: &'a [Job],
    ) -> Result<Vec<&'a Job>, RepositoryError> {
        let steps: HashSet<JobId> = self
            .runs_ahead
            .run_steps(run.id)?
            .iter()
            .filter_map(|step| step.job)
            .collect();
        Ok(jobs
            .iter()
            .filter(|job| job.run_ahead() == Some(run.id) || steps.contains(&job.id()))
            .collect())
    }

    /// Notes the step of each job the run ahead queued that has none: Bardo
    /// closed between the two.
    fn adopt_jobs(&self, run: &RunAhead, jobs: &[Job]) -> Result<(), RepositoryError> {
        let queued: Vec<&Job> = jobs
            .iter()
            .filter(|job| job.run_ahead() == Some(run.id))
            .collect();
        if queued.is_empty() {
            return Ok(());
        }
        let steps = self.runs_ahead.run_steps(run.id)?;
        for job in queued {
            if steps.iter().all(|step| step.job != Some(job.id()))
                && let Some(kind) = step_of(job)
            {
                let things = found::thing_of(job).unwrap_or_else(|| post::things_of(job));
                self.note_step(run, kind, things, Some(job.id()))?;
            }
        }
        Ok(())
    }

    fn note_step(
        &self,
        run: &RunAhead,
        kind: RunStepKind,
        things: String,
        job: Option<JobId>,
    ) -> Result<(), RepositoryError> {
        self.runs_ahead.add_run_step(
            run.id,
            &RunAheadStep {
                kind,
                things,
                job,
                at: whole_millis(bardo_domain::now()),
                settled: false,
            },
        )
    }

    /// The steps the run ahead took and how each ended.
    fn taken(
        &self,
        run: &RunAhead,
        jobs: &[Job],
    ) -> Result<Vec<(RunAheadStep, StepOutcome)>, RepositoryError> {
        let by_id: HashMap<JobId, &Job> = jobs.iter().map(|job| (job.id(), job)).collect();
        Ok(self
            .runs_ahead
            .run_steps(run.id)?
            .into_iter()
            .map(|step| {
                let outcome = match step.job.and_then(|id| by_id.get(&id)) {
                    // Done at once, or a job taken off the list: what it
                    // left is read from the video, and the same step for
                    // the same things is not taken twice.
                    None => StepOutcome::Done,
                    // Scheduled: it goes at its time.
                    Some(job) if self.waits_for_its_time(job) => StepOutcome::Done,
                    Some(job) if self.at_work(job) => StepOutcome::Working,
                    Some(job) => match job.state() {
                        JobState::Done => StepOutcome::Done,
                        JobState::Cancelled if job.never_ran() => StepOutcome::NotStarted,
                        JobState::Cancelled => StepOutcome::Cancelled,
                        _ => StepOutcome::Failed,
                    },
                };
                (step, outcome)
            })
            .collect())
    }

    /// The waiting entries of the video's dossier this run ahead's own jobs
    /// wrote, and how many others wait.
    fn waiting_entries(
        &self,
        run: &RunAhead,
        jobs: &[Job],
    ) -> Result<(Vec<DossierEntryId>, usize), RepositoryError> {
        let Some(dossier) = self.dossiers.dossier(run.project)? else {
            return Ok((Vec::new(), 0));
        };
        let own: HashSet<DossierEntryId> = self
            .own_jobs(run, jobs)?
            .into_iter()
            .filter_map(Self::dossier_job_wrote)
            .flat_map(|(_, entries)| entries)
            .collect();
        let (own, others): (Vec<_>, Vec<_>) = dossier
            .entries()
            .iter()
            .filter(|entry| entry.state == EntryState::Suggested)
            .map(|entry| entry.id)
            .partition(|id| own.contains(id));
        Ok((own, others.len()))
    }

    /// The flags the check of the video's script leaves open.
    fn open_flags(&self, video: &VideoProject) -> Result<usize, RepositoryError> {
        let script = self.scripts.script(video.id)?;
        let claims = match self.narration_claims(video, script.as_ref())? {
            Some(NarrationClaims::Unbacked(open)) => open,
            _ => 0,
        };
        let dossier = match self.narration_dossier(video, script.as_ref())? {
            Some(NarrationDossier::Open(open)) => open,
            _ => 0,
        };
        Ok(claims + dossier)
    }

    /// Takes a step through the call its stage makes, asking what the stage
    /// asks.
    fn take(
        &self,
        run: &RunAhead,
        video: &VideoProject,
        step: &RunStep,
        next: Option<StepKind>,
    ) -> Result<Taken, RepositoryError> {
        let kind = step.kind();
        let queued = match step {
            // Each has a call of its own in `advance_now`.
            RunStep::Render(_)
            | RunStep::ResumeRender(_)
            | RunStep::WritePosts
            | RunStep::Export(_)
            | RunStep::Post(_)
            | RunStep::WriteMusicPrompt
            | RunStep::ComposeMusic
            | RunStep::PlaceMusic(_)
            | RunStep::WriteThumbnail
            | RunStep::DrawThumbnail
            | RunStep::SaveThumbnail => return Ok(Taken::Later),
            RunStep::ConfirmEntries(entries) => {
                return self.confirm_entries(run, entries, step.things());
            }
            RunStep::ApproveMedia(candidates) => return self.approve_found(run, candidates),
            RunStep::SearchMedia => match self.search_found(run)? {
                Some(queued) => queued,
                None => return Ok(Taken::Later),
            },
            RunStep::ReviewMedia(candidates) => match self.review_found(run, candidates)? {
                Some(queued) => queued,
                None => return Ok(Taken::Later),
            },
            RunStep::Research => self.dossier_step(run, video, kind, || {
                self.research_dossier(video.id, run.choices.depth, "", BudgetConsent::Ask)
            }),
            RunStep::StoryBible => self.dossier_step(run, video, kind, || {
                self.write_story_bible(video.id, "", BudgetConsent::Ask)
            }),
            RunStep::WriteScript => {
                match running_ahead(run.id, || {
                    self.generate_script(video.id, BudgetConsent::Ask)
                }) {
                    Ok(job) => Ok(job),
                    Err(ScriptError::Busy) => return Ok(Taken::Later),
                    Err(ScriptError::OverBudget(estimate)) => Err(asked(&estimate)),
                    Err(ScriptError::MissingKey(_)) => Err(self.no_key(video.id, kind)?),
                    Err(ScriptError::Checker(error)) => Err(self.checker_halt(error)),
                    Err(ScriptError::Repository(error)) => return Err(error),
                    Err(ScriptError::BriefNotConfirmed) => Err(HaltReason::Yours {
                        step: StepKind::ConfirmBrief,
                    }),
                    Err(ScriptError::BriefNotReady) => Err(HaltReason::Yours {
                        step: StepKind::CompleteBrief,
                    }),
                    Err(error) => {
                        tracing::warn!(%error, "a run ahead's script did not start");
                        Err(HaltReason::NotStarted)
                    }
                }
            }
            RunStep::RecordNarration => {
                match running_ahead(run.id, || {
                    self.generate_narration(video.id, PicturesConsent::Ask, BudgetConsent::Ask)
                }) {
                    Ok(job) => Ok(job),
                    Err(NarrationError::Busy | NarrationError::ScenesBusy) => {
                        return Ok(Taken::Later);
                    }
                    Err(NarrationError::OverBudget(estimate)) => Err(asked(&estimate)),
                    Err(NarrationError::MissingKey(provider)) => Err(HaltReason::MissingKey {
                        provider: KeyOf(self.asked_provider(provider)),
                    }),
                    Err(NarrationError::Repository(error)) => return Err(error),
                    // Who reads it is the user's to choose, and so is
                    // whether pictures it would put out of date go.
                    Err(
                        NarrationError::NoPersona
                        | NarrationError::VoiceFlagged(_)
                        | NarrationError::WouldOutdatePictures(_),
                    ) => Err(HaltReason::Yours {
                        step: StepKind::RecordNarration,
                    }),
                    Err(error) => {
                        tracing::warn!(%error, "a run ahead's narration did not start");
                        Err(HaltReason::NotStarted)
                    }
                }
            }
            RunStep::PlaceScenes => {
                // The composed scenes it starts composing again, for free,
                // are the plan's: the run ahead waits for them as for any
                // job of the video.
                return match self.place_scenes(video.id) {
                    Ok(_) => {
                        self.note_step(run, kind, step.things(), None)?;
                        Ok(Taken::Yes)
                    }
                    Err(LocalizationError::ScenesBusy) => Ok(Taken::Later),
                    Err(LocalizationError::Repository(error)) => Err(error),
                    Err(error) => {
                        tracing::warn!(%error, "a run ahead's scenes were not placed");
                        Ok(Taken::Halted(RunHalt::at(HaltReason::NotStarted, kind)))
                    }
                };
            }
            RunStep::PlanScenes => {
                match self.scene_step(run, next, || {
                    self.plan_scenes(video.id, false, BudgetConsent::Ask)
                })? {
                    Some(queued) => queued,
                    None => return Ok(Taken::Later),
                }
            }
            RunStep::WriteCustomScenes(_) => {
                match self.scene_step(run, next, || {
                    self.write_scenes_ahead(video.id, BudgetConsent::Ask)
                })? {
                    Some(queued) => queued,
                    None => return Ok(Taken::Later),
                }
            }
            RunStep::FilmScenes(scenes) => {
                let again: Vec<usize> = scenes.iter().map(|scene| scene.index).collect();
                match running_ahead(run.id, || self.film_waiting(video.id, &again))? {
                    Some(job) => Ok(job),
                    None => return Ok(Taken::Later),
                }
            }
            RunStep::DrawThreeD(_) => {
                match running_ahead(run.id, || self.draw_three_d_scenes(video.id)) {
                    Ok(job) => Ok(job),
                    Err(ThreeDSceneError::Scene(SceneError::Repository(error))) => {
                        return Err(error);
                    }
                    Err(
                        ThreeDSceneError::AtWork
                        | ThreeDSceneError::Nothing
                        | ThreeDSceneError::Scene(SceneError::Busy | SceneError::NarrationBusy),
                    ) => return Ok(Taken::Later),
                    // Its card, or its Blender, is another since.
                    Err(ThreeDSceneError::NotReady(_)) => Err(HaltReason::Yours {
                        step: next.unwrap_or(StepKind::DrawThreeD(1)),
                    }),
                    Err(error) => {
                        tracing::warn!(%error, "a run ahead's 3D scenes did not start");
                        Err(HaltReason::NotStarted)
                    }
                }
            }
            RunStep::DrawImages(_) => {
                match self.scene_step(run, next, || {
                    self.generate_scene_images(video.id, BudgetConsent::Ask)
                })? {
                    Some(queued) => queued,
                    None => return Ok(Taken::Later),
                }
            }
            RunStep::AnimateClips(_) => {
                match self.scene_step(run, next, || {
                    self.generate_missing_clips(video.id, BudgetConsent::Ask)
                })? {
                    Some(queued) => queued,
                    None => return Ok(Taken::Later),
                }
            }
            RunStep::MakeFinals(drafts) => {
                let scenes = self.scenes_with(video.id, |scene| {
                    scene
                        .clip()
                        .is_some_and(|clip| drafts.contains(&clip.generation.id))
                })?;
                match self.scene_step(run, next, || {
                    self.finish_drafts(video.id, &scenes, BudgetConsent::Ask)
                })? {
                    Some(queued) => queued,
                    None => return Ok(Taken::Later),
                }
            }
            RunStep::AcceptClips(clips) => {
                return self.accept_clips(run, video.id, clips, step.things());
            }
        };
        match queued {
            Ok(job) => {
                self.note_step(run, kind, step.things(), Some(job))?;
                Ok(Taken::Yes)
            }
            Err(reason) => Ok(Taken::Halted(RunHalt::at(reason, kind))),
        }
    }

    /// Queues a job of the video's scenes, asking what their stage asks.
    /// `None` when something else is at work on them; else the job, or why
    /// there is none.
    fn scene_step<E: Into<CustomSceneError>>(
        &self,
        run: &RunAhead,
        next: Option<StepKind>,
        queue: impl FnOnce() -> Result<JobId, E>,
    ) -> Result<Option<Result<JobId, HaltReason>>, RepositoryError> {
        let halted = |reason| Ok(Some(Err(reason)));
        let error = match running_ahead(run.id, queue).map_err(Into::into) {
            Ok(job) => return Ok(Some(Ok(job))),
            Err(CustomSceneError::Scene(error)) => error,
            // *Scene writing* may be another provider's than the texts.
            Err(CustomSceneError::NoWriterKey(writer)) => {
                return halted(HaltReason::MissingKey {
                    provider: KeyOf(writer.provider()),
                });
            }
            Err(CustomSceneError::Drawing) => return Ok(None),
            // Another model for *Scene writing* is theirs to choose, and so
            // is a Blender that draws.
            Err(error) => {
                tracing::warn!(%error, "a run ahead's custom scenes did not start");
                let gone = matches!(
                    error,
                    CustomSceneError::WriterGone(_) | CustomSceneError::NotReady(_)
                );
                return halted(match next.filter(|_| gone) {
                    Some(step) => HaltReason::Yours { step },
                    None => HaltReason::NotStarted,
                });
            }
        };
        match error {
            SceneError::Busy | SceneError::NarrationBusy => Ok(None),
            SceneError::OverBudget(estimate) => halted(asked(&estimate)),
            SceneError::MissingKey(provider) => halted(HaltReason::MissingKey {
                provider: KeyOf(self.asked_provider(provider)),
            }),
            SceneError::Checker(error) => halted(self.checker_halt(error)),
            SceneError::Repository(error) => Err(error),
            error => {
                tracing::warn!(%error, "a run ahead's scenes did not start");
                // What would replace work, or waits for a look of the
                // user's, is a step of theirs.
                let yours = matches!(
                    error,
                    SceneError::WouldDiscardImages(_)
                        | SceneError::NothingToAnimate
                        | SceneError::ProductUnchecked
                        | SceneError::PlanOutOfDate
                        | SceneError::NoFollowOnStart
                        | SceneError::FoundFrame(_)
                );
                halted(match next.filter(|_| yours) {
                    Some(step) => HaltReason::Yours { step },
                    None => HaltReason::NotStarted,
                })
            }
        }
    }

    /// The scenes of the video's plan that `are`.
    fn scenes_with(
        &self,
        video: VideoProjectId,
        are: impl Fn(&Scene) -> bool,
    ) -> Result<Vec<usize>, RepositoryError> {
        Ok(self
            .scene_plans
            .scene_plan(video)?
            .iter()
            .flat_map(|plan| plan.scenes().iter().enumerate())
            .filter(|(_, scene)| are(scene))
            .map(|(index, _)| index)
            .collect())
    }

    /// Accepts clips the run ahead's own jobs made. They are unseen from
    /// before ([`Self::note_made`]): Bardo closing in between leaves none
    /// accepted and taken for looked at.
    fn accept_clips(
        &self,
        run: &RunAhead,
        video: VideoProjectId,
        clips: &[GenerationId],
        things: String,
    ) -> Result<Taken, RepositoryError> {
        let scenes = self.scenes_with(video, |scene| {
            scene
                .pending_clip()
                .is_some_and(|clip| clips.contains(&clip.generation.id))
        })?;
        for index in scenes {
            match self.take_scene_clip(video, index) {
                Ok(_) => {}
                Err(SceneError::Repository(error)) => return Err(error),
                Err(error) => {
                    tracing::warn!(%error, "a run ahead's clip was not accepted");
                    return Ok(Taken::Halted(RunHalt::at(
                        HaltReason::NotStarted,
                        RunStepKind::AcceptClips,
                    )));
                }
            }
        }
        self.note_step(run, RunStepKind::AcceptClips, things, None)?;
        Ok(Taken::Yes)
    }

    fn no_key(
        &self,
        video: VideoProjectId,
        step: RunStepKind,
    ) -> Result<HaltReason, RepositoryError> {
        let _writing = self.writing_for(video);
        let text = PlannedCall::new(Provider::Claude, CostPurpose::Script, 1);
        Ok(match self.missing_key(video, step, &[text])? {
            Some(provider) => HaltReason::MissingKey {
                provider: KeyOf(provider),
            },
            None => HaltReason::NotStarted,
        })
    }

    /// Queues a research or a story bible, starting the dossier with the
    /// marks chosen when the video has none.
    fn dossier_step(
        &self,
        run: &RunAhead,
        video: &VideoProject,
        kind: RunStepKind,
        queue: impl FnOnce() -> Result<JobId, DossierError>,
    ) -> Result<JobId, HaltReason> {
        match self.start_dossier(video.id, run.choices.marks) {
            Ok(_) | Err(DossierError::AlreadyStarted) => {}
            Err(error) => {
                tracing::warn!(%error, "a run ahead's dossier did not start");
                return Err(HaltReason::NotStarted);
            }
        }
        running_ahead(run.id, queue).map_err(|error| match error {
            DossierError::OverBudget(estimate) => asked(&estimate),
            DossierError::MissingKey => self
                .no_key(video.id, kind)
                .unwrap_or(HaltReason::NotStarted),
            error => {
                tracing::warn!(%error, "a run ahead's dossier step did not start");
                HaltReason::NotStarted
            }
        })
    }

    /// Confirms entries the run ahead's own jobs wrote. They are noted as
    /// unseen first: Bardo closing in between leaves none confirmed and
    /// taken for read.
    fn confirm_entries(
        &self,
        run: &RunAhead,
        entries: &[DossierEntryId],
        things: String,
    ) -> Result<Taken, RepositoryError> {
        let now = whole_millis(bardo_domain::now());
        let unseen: Vec<Unseen> = entries
            .iter()
            .map(|entry| Unseen {
                project: run.project,
                thing: UnseenThing::entry(*entry),
                run: Some(run.id),
                made_at: now,
                seen: None,
            })
            .collect();
        self.runs_ahead.note_unseen(&unseen)?;
        let confirmed = self.change_dossier(run.project, |dossier, now| {
            for entry in entries {
                dossier.set_state(*entry, EntryState::Confirmed, now)?;
            }
            Ok(())
        });
        match confirmed {
            Ok(_) => {
                self.note_step(run, RunStepKind::ConfirmEntries, things, None)?;
                Ok(Taken::Yes)
            }
            Err(DossierError::Busy) => Ok(Taken::Later),
            Err(DossierError::Repository(error)) => Err(error),
            Err(error) => {
                tracing::warn!(%error, "a run ahead's entries were not confirmed");
                Ok(Taken::Halted(RunHalt::at(
                    HaltReason::NotStarted,
                    RunStepKind::ConfirmEntries,
                )))
            }
        }
    }

    // What is unseen.

    /// The things of the video that jobs make, as they are now.
    fn made(&self, video: VideoProjectId) -> Result<Vec<Made>, RepositoryError> {
        let mut made = Vec::new();
        // One the user wrote was made by no job, and is theirs to know.
        if let Some(script) = self.scripts.script(video)?
            && let Some(generation) = script.generation()
        {
            let first = script
                .text()
                .sentences()
                .first()
                .map(|first| (*first).to_owned());
            made.push(Made::of(
                UnseenKind::Script,
                generation,
                MadeLabel::Said(first.unwrap_or_default()),
            ));
        }
        if let Some(narration) = self.narrations.narration(video)? {
            made.push(Made {
                thing: UnseenThing::narration(narration.id),
                job: narration.job,
                at: narration.generated_at,
                item: MadeItem {
                    label: MadeLabel::Narration(narration.duration),
                    picture: None,
                    scene: None,
                },
            });
        }
        // The prompt a track was composed from stands behind it.
        let tracks = self.music_tracks.music_tracks(video)?;
        let shown = [tracks.in_use(), tracks.in_review()];
        if shown.iter().any(Option::is_some) {
            let assets = self.media_assets.media_assets(video)?;
            for track in shown.into_iter().flatten() {
                let Some(asset) = assets.iter().find(|asset| asset.id == track.asset) else {
                    continue;
                };
                made.push(Made {
                    thing: UnseenThing::music(track.asset),
                    job: track.job,
                    at: track.generated_at,
                    item: MadeItem {
                        label: MadeLabel::Music(asset.duration),
                        picture: None,
                        scene: None,
                    },
                });
            }
        }
        // Making its picture is no job: the run ahead notes it as it does.
        if let Some(thumbnail) = self.thumbnails.thumbnail(video)?
            && let Some(picture) = thumbnail.picture()
        {
            made.push(Made {
                thing: UnseenThing::thumbnail(&thumbnail.design),
                job: None,
                at: thumbnail.updated_at,
                item: MadeItem {
                    label: MadeLabel::Thumbnail,
                    picture: Some((self.files.path(video, picture), None)),
                    scene: None,
                },
            });
        }
        for render in self.renders.renders(video)? {
            // A second in: a file may open on black.
            let frame = Duration::from_secs(1).min(render.duration / 2);
            made.push(Made {
                thing: UnseenThing::render(render.id),
                job: render.job,
                at: render.rendered_at,
                item: MadeItem {
                    picture: Some((self.files.path(video, &render.file), Some(frame))),
                    label: MadeLabel::File {
                        network: render.network,
                        aspect: render.preset.aspect,
                        warned: render.warnings,
                    },
                    scene: None,
                },
            });
        }
        for post in self.posts_on_stage(video)? {
            // As its row on the Publish stage starts.
            let says = match post.network.metadata_rules().title {
                Some(_) => post.title(),
                None => post.description().trim(),
            };
            let says = says.lines().next().unwrap_or_default();
            made.push(Made::of(
                UnseenKind::PostText(post.network),
                post.generation(),
                MadeLabel::Post {
                    network: post.network,
                    says: says.to_owned(),
                },
            ));
        }
        let jobs = self.jobs();
        for publication in self.publications.publications(video)? {
            let Some(state) = upload_state_in(&publication, &jobs) else {
                continue;
            };
            made.push(Made {
                thing: UnseenThing::post(publication.id),
                job: publication.upload().map(|upload| upload.job),
                at: publication.linked_at,
                item: MadeItem {
                    label: MadeLabel::Sent {
                        network: publication.network(),
                        state,
                        seen_by: publication.upload().map(|upload| upload.visibility),
                        link: publication.link.map(|link| link.url().to_owned()),
                    },
                    picture: None,
                    scene: None,
                },
            });
        }
        let Some(plan) = self.scene_plans.scene_plan(video)? else {
            return Ok(made);
        };
        made.push(Made::of(
            UnseenKind::Plan,
            &plan.generation,
            MadeLabel::Plan(plan.scenes().len()),
        ));
        for (kind, file, generation) in media_of(&plan) {
            let of = |scene: &Scene| {
                [scene.image(), scene.pending()]
                    .into_iter()
                    .flatten()
                    .map(|image| &image.generation)
                    .chain(
                        [scene.clip(), scene.pending_clip()]
                            .into_iter()
                            .flatten()
                            .map(|clip| &clip.generation),
                    )
                    .any(|one| one.id == generation.id)
            };
            let scene = plan.scenes().iter().position(of);
            let label = match scene {
                Some(index) => {
                    let scene = &plan.scenes()[index];
                    MadeLabel::Scene {
                        index,
                        text: scene.text.clone(),
                        draft: [scene.clip(), scene.pending_clip()]
                            .into_iter()
                            .flatten()
                            .any(|clip| clip.generation.id == generation.id && clip.is_draft()),
                    }
                }
                None => MadeLabel::Portrait(
                    plan.cast()
                        .iter()
                        .find(|member| {
                            member
                                .portrait()
                                .is_some_and(|portrait| portrait.generation.id == generation.id)
                        })
                        .map(|member| member.name.clone())
                        .unwrap_or_default(),
                ),
            };
            let mut one = Made::of(kind, generation, label);
            one.item.scene = scene;
            // A clip is shown by its first frame.
            let frame = (kind == UnseenKind::Clip).then_some(Duration::ZERO);
            one.item.picture = Some((self.files.path(video, file), frame));
            made.push(one);
        }
        for (index, of) in written_of(&plan) {
            let scene = &plan.scenes()[index];
            let Some(custom) = scene.custom_scene() else {
                continue;
            };
            let text = scene.text.clone();
            let page = [custom.in_use(), custom.waiting()]
                .into_iter()
                .flatten()
                .find(|page| page.made.as_ref() == Some(of));
            let (label, picture) = match page {
                // Halfway in: a page may open on nothing.
                Some(page) => (
                    MadeLabel::Scene {
                        index,
                        text,
                        draft: false,
                    },
                    (page.clip.as_ref()).map(|clip| (&clip.file, Some(clip.length() / 2))),
                ),
                None => (
                    MadeLabel::Attempt { index, text },
                    (custom.attempt())
                        .and_then(|attempt| attempt.frames.last())
                        .map(|frame| (&frame.file, None)),
                ),
            };
            made.push(Made {
                thing: UnseenThing::custom_scene(of),
                job: Some(of.job()),
                at: of.at(),
                item: MadeItem {
                    label,
                    picture: picture.map(|(file, at)| (self.files.path(video, file), at)),
                    scene: Some(index),
                },
            });
        }
        for (index, of) in drawn_of(&plan) {
            let scene = &plan.scenes()[index];
            let text = scene.text.clone();
            let three_d = scene.three_d_scene();
            let record = three_d.and_then(|scene| Some(scene.written()?.record()));
            let attempt = (record.and_then(|record| record.attempt()))
                .filter(|attempt| attempt.made.as_ref() == Some(of));
            let script = record.and_then(|record| {
                ([record.in_use(), record.waiting()].into_iter().flatten())
                    .find(|script| script.made.as_ref() == Some(of))
            });
            // Halfway in, where its camera has shown what it is of.
            let picture = match (attempt, script) {
                (Some(attempt), _) => attempt.frames.last().map(|frame| (&frame.file, None)),
                (None, Some(script)) => {
                    (script.frames.get(script.frames.len() / 2)).map(|frame| (&frame.file, None))
                }
                (None, None) => (three_d.and_then(ThreeDScene::clip))
                    .map(|clip| (&clip.file, Some(clip.length() / 2))),
            };
            let label = match attempt {
                Some(_) => MadeLabel::Attempt { index, text },
                None => MadeLabel::Scene {
                    index,
                    text,
                    draft: false,
                },
            };
            made.push(Made {
                thing: UnseenThing::three_d_scene(of),
                job: Some(of.job()),
                at: of.at(),
                item: MadeItem {
                    label,
                    picture: picture.map(|(file, at)| (self.files.path(video, file), at)),
                    scene: Some(index),
                },
            });
        }
        Ok(made)
    }

    /// The runs ahead of the video whose jobs these are. A version's things
    /// name the jobs of the video it came from, whose runs ahead are not
    /// its own.
    fn runs_that_made(
        &self,
        video: VideoProjectId,
        made: impl IntoIterator<Item = JobId>,
    ) -> Result<HashMap<JobId, RunAheadId>, RepositoryError> {
        let made: HashSet<JobId> = made.into_iter().collect();
        let mut runs: HashMap<JobId, RunAheadId> = HashMap::new();
        if made.is_empty() {
            return Ok(runs);
        }
        let mut of_video: HashMap<RunAheadId, bool> = HashMap::new();
        // A job of the user's that kept an answer goes on for a run ahead
        // that takes the same step: its step alone says so.
        if let Some(latest) = self.runs_ahead.latest_run(video)? {
            of_video.insert(latest.id, true);
            for step in self.runs_ahead.run_steps(latest.id)? {
                if let Some(job) = step.job.filter(|job| made.contains(job)) {
                    runs.insert(job, latest.id);
                }
            }
        }
        for job in self.jobs().iter().filter(|job| made.contains(&job.id())) {
            let Some(run) = job.run_ahead() else { continue };
            let is_its = match of_video.get(&run) {
                Some(is_its) => *is_its,
                None => {
                    let is_its = self
                        .runs_ahead
                        .run(run)?
                        .is_some_and(|run| run.project == video);
                    of_video.insert(run, is_its);
                    is_its
                }
            };
            if is_its {
                runs.insert(job.id(), run);
            }
        }
        Ok(runs)
    }

    /// Notes what the jobs of the video's runs ahead made as unseen, unless
    /// it has a state already. A job may end after its run ahead was
    /// stopped, or be retried from Jobs, so it is read from the video and
    /// not from a step.
    fn note_made(&self, video: VideoProjectId) -> Result<Vec<Made>, RepositoryError> {
        let made = self.made(video)?;
        if self.runs_ahead.latest_run(video)?.is_none() {
            return Ok(made);
        }
        let known: HashSet<UnseenThing> = self
            .runs_ahead
            .unseen(video)?
            .into_iter()
            .map(|unseen| unseen.thing)
            .collect();
        let new = || made.iter().filter(|made| !known.contains(&made.thing));
        let runs = self.runs_that_made(video, new().filter_map(|made| made.job))?;
        let unseen: Vec<Unseen> = new()
            .filter_map(|made| Some(made.unseen(video, *runs.get(&made.job?)?)))
            .collect();
        if !unseen.is_empty() {
            self.runs_ahead.note_unseen(&unseen)?;
        }
        Ok(made)
    }

    /// The user did something with `script` themselves. One they wrote was
    /// never unseen.
    pub(crate) fn saw_script(&self, script: &Script, how: SeenHow) -> Result<(), RepositoryError> {
        match script.generation() {
            Some(generation) => self.saw_made(UnseenKind::Script, generation, how),
            None => Ok(()),
        }
    }

    /// The user changed the video's scene plan.
    pub(crate) fn saw_plan(&self, plan: &ScenePlan) -> Result<(), RepositoryError> {
        self.saw_made(UnseenKind::Plan, &plan.generation, SeenHow::Edited)
    }

    /// The user did something themselves with what `generation` made.
    pub(crate) fn saw_made(
        &self,
        kind: UnseenKind,
        generation: &Generation,
        how: SeenHow,
    ) -> Result<(), RepositoryError> {
        self.saw_thing(
            generation.project,
            UnseenThing::made(kind, generation.id),
            generation.job,
            generation.generated_at,
            how,
        )
    }

    /// The user did something themselves with what a writing of a custom
    /// scene made (#741).
    pub(crate) fn saw_written(
        &self,
        video: VideoProjectId,
        made: &WritingMade,
        how: SeenHow,
    ) -> Result<(), RepositoryError> {
        let thing = UnseenThing::custom_scene(made);
        self.saw_thing(video, thing, Some(made.job()), made.at(), how)
    }

    /// The user did something themselves with a clip Blender drew (#735).
    pub(crate) fn saw_three_d(
        &self,
        video: VideoProjectId,
        made: &WritingMade,
        how: SeenHow,
    ) -> Result<(), RepositoryError> {
        let thing = UnseenThing::three_d_scene(made);
        self.saw_thing(video, thing, Some(made.job()), made.at(), how)
    }

    /// The user chose the video's track `track`, or another in its place.
    pub(crate) fn saw_music(
        &self,
        video: VideoProjectId,
        track: MediaAssetId,
        how: SeenHow,
    ) -> Result<(), RepositoryError> {
        let tracks = self.music_tracks.music_tracks(video)?;
        let Some(track) = tracks.get(track) else {
            return Ok(());
        };
        let thing = UnseenThing::music(track.asset);
        self.saw_thing(video, thing, track.job, track.generated_at, how)
    }

    /// The user saved the thumbnail of `design`, or changed it.
    pub(crate) fn saw_thumbnail(
        &self,
        video: VideoProjectId,
        design: &ThumbnailDesign,
    ) -> Result<(), RepositoryError> {
        self.runs_ahead.mark_seen(
            video,
            &[UnseenThing::thumbnail(design)],
            whole_millis(bardo_domain::now()),
            SeenHow::Edited,
        )
    }

    fn saw_thing(
        &self,
        video: VideoProjectId,
        thing: UnseenThing,
        job: Option<JobId>,
        made_at: SystemTime,
        how: SeenHow,
    ) -> Result<(), RepositoryError> {
        let now = whole_millis(bardo_domain::now());
        // It may not be noted yet: its job ended a moment ago.
        let run = self.runs_that_made(video, job)?;
        if let Some(run) = job.and_then(|job| run.get(&job)) {
            self.runs_ahead.note_unseen(&[Unseen {
                project: video,
                thing,
                run: Some(*run),
                made_at,
                seen: Some((now, how)),
            }])?;
        }
        self.runs_ahead.mark_seen(video, &[thing], now, how)
    }

    /// The user did something with entries of the video's dossier
    /// themselves.
    pub(crate) fn saw_entries(
        &self,
        video: VideoProjectId,
        entries: &[DossierEntryId],
    ) -> Result<(), RepositoryError> {
        let things: Vec<UnseenThing> = entries.iter().copied().map(UnseenThing::entry).collect();
        self.runs_ahead.mark_seen(
            video,
            &things,
            whole_millis(bardo_domain::now()),
            SeenHow::Edited,
        )
    }

    /// How many things of each video nobody looked at yet, for those of
    /// `videos` with any.
    pub fn unseen_counts(
        &self,
        videos: impl IntoIterator<Item = VideoProjectId>,
    ) -> HashMap<VideoProjectId, usize> {
        videos
            .into_iter()
            .filter_map(|video| match self.unseen_list(video) {
                Ok(list) => (!list.items.is_empty()).then_some((video, list.items.len())),
                Err(error) => {
                    tracing::warn!(%error, "could not read what a run ahead left unseen");
                    None
                }
            })
            .collect()
    }

    /// What of the video nobody looked at yet.
    pub fn unseen_list(&self, video: VideoProjectId) -> Result<UnseenList, RepositoryError> {
        let mut made: HashMap<UnseenThing, Made> = self
            .note_made(video)?
            .into_iter()
            .map(|made| (made.thing, made))
            .collect();
        let unseen: Vec<Unseen> = self
            .runs_ahead
            .unseen(video)?
            .into_iter()
            .filter(|unseen| unseen.seen.is_none())
            .collect();
        if unseen.is_empty() {
            return Ok(UnseenList::default());
        }
        let Some(project) = self.themes.project(video)? else {
            return Ok(UnseenList::default());
        };
        let dossier = self.dossiers.dossier(video)?;
        let pool = match unseen
            .iter()
            .any(|one| one.thing.kind == UnseenKind::FoundMedia)
        {
            true => self.media_pool.candidates(video)?,
            false => Vec::new(),
        };
        let mut items = Vec::new();
        let (mut flags, mut findings, mut narration_findings) = (0, 0, 0);
        let mut cut_warnings = Vec::new();
        for one in unseen {
            match one.thing.kind {
                UnseenKind::DossierEntry => {
                    // One that is gone, or that waits after all, has
                    // nothing to look at.
                    if let Some(entry) = dossier
                        .as_ref()
                        .and_then(|dossier| dossier.entry(one.thing.id.into()))
                        .filter(|entry| entry.state == EntryState::Confirmed)
                    {
                        items.push(UnseenItem {
                            thing: one.thing,
                            label: match &entry.name {
                                Some(name) => format!("{name}: {}", entry.text),
                                None => entry.text.clone(),
                            },
                            picture: None,
                            shape: None,
                            scene: None,
                            numbers: entry.checks_numbers(),
                            made_at: one.made_at,
                            cost: None,
                            warnings: Vec::new(),
                            network: None,
                            link: None,
                        });
                    }
                }
                UnseenKind::FoundMedia => {
                    // One that waits after all, or that the user rejected,
                    // has nothing to look at.
                    if let Some(candidate) = pool
                        .iter()
                        .find(|candidate| UnseenThing::found(candidate.id) == one.thing)
                        .filter(|candidate| candidate.state == CandidateState::Approved)
                    {
                        items.push(UnseenItem {
                            thing: one.thing,
                            label: self.found_label(candidate),
                            picture: self
                                .pool_thumbnails
                                .thumbnail(candidate.id)
                                .map(|thumbnail| (thumbnail, None)),
                            shape: Some(VideoFormat::Long),
                            scene: None,
                            numbers: false,
                            made_at: one.made_at,
                            cost: None,
                            warnings: self.found_claim(candidate).into_iter().collect(),
                            network: None,
                            link: None,
                        });
                    }
                }
                kind => {
                    // One that something took the place of is gone.
                    let Some(made) = made.remove(&one.thing) else {
                        continue;
                    };
                    if kind == UnseenKind::Script {
                        flags = self.open_flags(&project)?;
                        if let Some(script) = self.scripts.script(video)? {
                            findings = self.open_script_findings(video, &script)?;
                        }
                    }
                    if kind == UnseenKind::Narration {
                        narration_findings = self.open_narration_findings(video)?;
                    }
                    let warnings = match &made.item.label {
                        MadeLabel::File { warned, .. } => {
                            let (cut, file): (Vec<&Gate>, Vec<&Gate>) =
                                warned.iter().partition(|gate| gate.of_the_cut());
                            for gate in cut {
                                let says = self.gate_text(gate);
                                if !cut_warnings.contains(&says) {
                                    cut_warnings.push(says);
                                }
                            }
                            file.into_iter().map(|gate| self.gate_text(gate)).collect()
                        }
                        _ => Vec::new(),
                    };
                    let shape = match &made.item.label {
                        MadeLabel::File { aspect, .. } => VideoFormat::ALL
                            .into_iter()
                            .find(|format| format.aspect() == *aspect),
                        _ => None,
                    };
                    let alone = matches!(
                        kind,
                        UnseenKind::Script
                            | UnseenKind::Narration
                            | UnseenKind::Plan
                            | UnseenKind::Music
                    );
                    let (network, link) = match &made.item.label {
                        MadeLabel::Sent { network, link, .. } => (Some(*network), link.clone()),
                        _ => (None, None),
                    };
                    items.push(UnseenItem {
                        thing: one.thing,
                        network,
                        link,
                        label: self.made_text(made.item.label),
                        picture: made.item.picture,
                        shape,
                        scene: made.item.scene,
                        numbers: false,
                        made_at: one.made_at,
                        cost: match made.job.filter(|_| alone) {
                            Some(job) => Some(self.spent_by(video, &HashSet::from([job]))?),
                            None => None,
                        },
                        warnings,
                    });
                }
            }
        }
        // By stage, those with digits first; the rest as they were noted.
        items.sort_by_key(|item| {
            let stage = item.thing.kind.stage();
            let place = Stage::ALL.iter().position(|one| *one == stage);
            let kind = UnseenKind::ALL
                .iter()
                .position(|one| *one == item.thing.kind);
            (place, !item.numbers, kind, item.scene)
        });
        let plan_findings = if items.iter().any(|item| item.thing.kind == UnseenKind::Plan) {
            self.open_plan_findings(video)?
        } else {
            0
        };
        let picture_findings = if items
            .iter()
            .any(|item| item.thing.kind == UnseenKind::Picture)
        {
            self.open_picture_findings(video)?
        } else {
            0
        };
        let clip_findings = if items.iter().any(|item| item.thing.kind == UnseenKind::Clip) {
            self.open_clip_findings(video)?
        } else {
            0
        };
        let (mut custom_findings, mut custom_flags) = (0, 0);
        if items
            .iter()
            .any(|item| item.thing.kind == UnseenKind::CustomScene)
            && let Some(plan) = self.scene_plans.scene_plan(video)?
        {
            custom_flags = self.flagged_numbers(&project, &plan)?;
            custom_findings = (plan.scenes().iter())
                .filter(|scene| scene.is_custom_scene())
                .filter_map(|scene| scene.custom_scene()?.in_use())
                .map(|page| page.findings.len())
                .sum();
        }
        let mut three_d_flags = 0;
        if items
            .iter()
            .any(|item| item.thing.kind == UnseenKind::ThreeDScene)
            && let Some(plan) = self.scene_plans.scene_plan(video)?
        {
            three_d_flags = (self.flagged_names(&project, &plan)?.iter())
                .map(Vec::len)
                .sum();
        }
        let post_findings = if items
            .iter()
            .any(|item| matches!(item.thing.kind, UnseenKind::PostText(_)))
        {
            self.open_posts_findings(&project)?
        } else {
            0
        };
        let on_youtube = |item: &UnseenItem| {
            item.thing.kind == UnseenKind::PostText(Network::YouTube)
                || item.network == Some(Network::YouTube)
        };
        let post_lacks = match items.iter().any(on_youtube) {
            true => self.post_lacks(&project)?,
            false => Vec::new(),
        };
        let (mut length, mut states_unread) = (None, false);
        if items
            .iter()
            .any(|item| matches!(item.thing.kind, UnseenKind::Script | UnseenKind::Narration))
            && let Some(script) = self.scripts.script(video)?
        {
            let narration = self.narrations.narration(video)?;
            length = Some(self.length_ahead(&project, &script, narration.as_ref())?)
                .filter(|length| length.fit != LengthFit::Near);
            states_unread = self.states_unread(&project)?;
        }
        let rendered = items
            .iter()
            .any(|item| item.thing.kind == UnseenKind::Render);
        let found::FilesSay {
            reuse,
            licences,
            licence_claims,
        } = match rendered {
            true => self.reuse_and_licences(&project, &items)?,
            false => Default::default(),
        };
        let entry_findings = match &dossier {
            Some(dossier) => self.open_entry_findings(dossier)?,
            None => 0,
        };
        Ok(UnseenList {
            cut_warnings,
            reuse,
            licences,
            licence_claims,
            cut_unopened: rendered && !self.themes.was_cut_opened(video)?,
            shows_drafts: rendered && self.has_draft_clips(video)?,
            left_out: self.still_left_out(video)?,
            items,
            flags,
            findings,
            // Of a plan, pictures and clips that are on the list, so that a note
            // always has something under it.
            plan_findings,
            picture_findings,
            clip_findings,
            custom_findings,
            custom_flags,
            three_d_flags,
            entry_findings,
            narration_findings,
            post_findings,
            post_lacks,
            length,
            states_unread,
            format: self.video_format(&project)?,
        })
    }

    fn made_text(&self, label: MadeLabel) -> String {
        match label {
            MadeLabel::Said(said) => said,
            MadeLabel::Portrait(name) => self.text_with(Text::UnseenPortrait, &[("name", &name)]),
            MadeLabel::Narration(length) => {
                self.text_with(Text::UnseenNarration, &[("length", &clock(length))])
            }
            MadeLabel::Music(length) => {
                self.text_with(Text::UnseenMusic, &[("length", &clock(length))])
            }
            MadeLabel::Thumbnail => self.text(Text::UnseenThumbnail).into_owned(),
            MadeLabel::File { network, .. } => self.text_with(
                Text::UnseenRender,
                &[("network", &self.text(Text::NetworkName(network)))],
            ),
            MadeLabel::Post { network, says } => self.text_with(
                Text::UnseenPostText,
                &[
                    ("network", &self.text(Text::NetworkName(network))),
                    ("text", &says),
                ],
            ),
            MadeLabel::Sent {
                network,
                state,
                seen_by,
                ..
            } => self.text_with(
                Text::UnseenPost,
                &[
                    ("network", &self.text(Text::NetworkName(network))),
                    ("state", &self.post_state_text(network, &state, seen_by)),
                ],
            ),
            MadeLabel::Plan(1) => self.text(Text::UnseenPlanOne).into_owned(),
            MadeLabel::Plan(scenes) => {
                self.text_with(Text::UnseenPlan, &[("n", &scenes.to_string())])
            }
            MadeLabel::Attempt { index, text } => self.text_with(
                Text::UnseenAttempt,
                &[("n", &(index + 1).to_string()), ("text", text.trim())],
            ),
            MadeLabel::Scene { index, text, draft } => self.text_with(
                if draft {
                    Text::UnseenSceneDraft
                } else {
                    Text::UnseenScene
                },
                &[("n", &(index + 1).to_string()), ("text", text.trim())],
            ),
        }
    }

    /// The user looked at these.
    pub fn mark_seen(
        &self,
        video: VideoProjectId,
        things: &[UnseenThing],
    ) -> Result<(), RepositoryError> {
        self.runs_ahead.mark_seen(
            video,
            things,
            whole_millis(bardo_domain::now()),
            SeenHow::Marked,
        )
    }

    // What is shown.

    fn spent_by(
        &self,
        video: VideoProjectId,
        jobs: &HashSet<JobId>,
    ) -> Result<Money, RepositoryError> {
        let rates = self.cost_book.rates()?;
        Ok(self
            .cost_book
            .costs
            .project_costs(video)?
            .into_iter()
            .filter(|record| record.job.is_some_and(|job| jobs.contains(&job)))
            .map(|record| record.priced_with(&rates).cost.amount())
            .sum())
    }

    /// The video's latest run ahead, unless the user closed it.
    pub fn run_ahead(&self, video: VideoProjectId) -> Result<Option<RunView>, RepositoryError> {
        let Some(run) = self
            .runs_ahead
            .latest_run(video)?
            .filter(|run| run.owner == self.profile.id && !run.closed)
        else {
            return Ok(None);
        };
        let Some(project) = self.themes.project(video)? else {
            return Ok(None);
        };
        let jobs = self.jobs();
        let mut own: HashSet<JobId> = self
            .own_jobs(&run, &jobs)?
            .into_iter()
            .map(Job::id)
            .collect();
        own.extend(
            self.runs_ahead
                .run_steps(run.id)?
                .iter()
                .filter_map(|step| step.job),
        );
        // Of uploads or downloads that went together, the one that failed.
        let latest = || jobs.iter().rev().filter(|job| own.contains(&job.id()));
        let latest = latest()
            .find(|job| job.state() == JobState::Failed)
            .filter(|job| matches!(job.kind(), JobKind::Upload | JobKind::MediaDownload))
            .or_else(|| latest().next());
        let job = match &run.state {
            RunState::Halted(halt) if halt.reason == HaltReason::JobFailed => {
                latest.cloned().map(Box::new)
            }
            _ => None,
        };
        Ok(Some(RunView {
            now: run.is_going().then(|| self.run_now(&run, &jobs, &own)),
            spent: self.project_spend(video)?,
            run_spent: self.spent_by(video, &own)?,
            cap: project.spend_cap.amount(self.video_format(&project)?),
            job,
            found_none: self.found_none(&run, &jobs)?,
            without: self.went_without(&run, &project, &jobs)?,
            run,
        }))
    }

    fn run_now(&self, run: &RunAhead, jobs: &[Job], own: &HashSet<JobId>) -> RunNow {
        let step = jobs
            .iter()
            .find(|job| own.contains(&job.id()) && self.at_work(job));
        match step.and_then(|job| Some((step_of(job)?, job))) {
            Some((kind, job)) => RunNow::Step(kind, Box::new(job.clone())),
            None if self.folder_book.watch.holds_video(run.project) => RunNow::Held,
            None => self.run_checks(run.project).unwrap_or(RunNow::Waiting),
        }
    }

    /// The runs ahead the Overview says a line about: the latest of each
    /// video, going or halted, unless the user closed it.
    pub fn runs_ahead_shown(&self) -> HashMap<VideoProjectId, RunAhead> {
        match self.runs_ahead.runs_open(self.profile.id) {
            Ok(runs) => runs
                .into_iter()
                .filter(|run| run.state != RunState::Reached)
                .map(|run| (run.project, run))
                .collect(),
            Err(error) => {
                tracing::warn!(%error, "could not read the runs ahead");
                HashMap::new()
            }
        }
    }

    /// The line a video with a run ahead has in place of its next step.
    pub fn run_line(&self, run: &RunAhead) -> String {
        match &run.state {
            RunState::Going => {
                let jobs = self.jobs();
                let own: HashSet<JobId> = self
                    .own_jobs(run, &jobs)
                    .unwrap_or_default()
                    .into_iter()
                    .map(Job::id)
                    .collect();
                self.text_with(
                    Text::RunAheadLineGoing,
                    &[("step", &self.run_now_text(&self.run_now(run, &jobs, &own)))],
                )
            }
            RunState::Halted(halt) => self.text_with(
                Text::RunAheadLineHalted,
                &[("reason", &self.run_halt_reason(halt))],
            ),
            RunState::Reached => self.run_reached_text(run),
        }
    }

    /// What a run ahead that got there says of it: at Publish, what was
    /// posted, or that nothing was.
    pub fn run_reached_hint(&self, run: &RunAhead) -> String {
        if run.posting.is_some() {
            return self.posts_reached_text(run);
        }
        self.text(if run.choices.last == Stage::Publish {
            Text::RunAheadReachedPublishHint
        } else {
            Text::RunAheadReachedHint
        })
        .into_owned()
    }

    pub fn run_reached_text(&self, run: &RunAhead) -> String {
        self.text_with(
            Text::RunAheadReached,
            &[("stage", &self.text(Text::StageName(run.choices.last)))],
        )
    }

    /// What a run ahead that is going does, on a line of its own.
    pub fn run_now_line(&self, now: &RunNow) -> String {
        capitalized(&self.run_now_text(now))
    }

    /// The same inside a sentence.
    fn run_now_text(&self, now: &RunNow) -> String {
        self.text(match now {
            RunNow::Step(kind, _) => Text::RunAheadStep(*kind),
            RunNow::Checking => Text::RunAheadChecking,
            RunNow::CheckingPosts => Text::RunAheadCheckingPosts,
            RunNow::MakingThumbnail => Text::RunAheadStep(RunStepKind::SaveThumbnail),
            RunNow::Waiting => Text::RunAheadWaiting,
            RunNow::Held => Text::RunAheadHeld,
        })
        .into_owned()
    }

    /// Why a run ahead halted, in a few words.
    pub fn run_halt_reason(&self, halt: &RunHalt) -> String {
        let provider = |text, provider: &KeyOf| {
            self.text_with(
                text,
                &[("provider", &self.text(Text::ProviderName(provider.0)))],
            )
        };
        match &halt.reason {
            HaltReason::SpendCap => self.text(Text::RunHaltCap).into_owned(),
            HaltReason::Budget { provider: of } => provider(Text::RunHaltBudget, of),
            HaltReason::NoPrice { model, .. } => self.text_with(
                Text::RunHaltNoPrice,
                &[("model", crate::text_choice::model_name(model))],
            ),
            HaltReason::MissingKey { provider: of } => provider(Text::RunHaltNoKey, of),
            HaltReason::CheckerNoKey { provider: of } => provider(Text::RunHaltCheckerNoKey, of),
            HaltReason::CheckerGone { provider: of } => provider(Text::RunHaltCheckerGone, of),
            HaltReason::Flags { open } => {
                self.text_with(Text::RunHaltFlags, &[("n", &open.to_string())])
            }
            HaltReason::JobFailed => match halt.at {
                Some(step) => self.text(Text::RunHaltFailed(step)).into_owned(),
                None => self.text(Text::RunHaltFailedStep).into_owned(),
            },
            HaltReason::Stopped => self.text(Text::RunHaltStopped).into_owned(),
            HaltReason::NoStepTwice => self.text(Text::RunHaltTwice).into_owned(),
            HaltReason::Yours { step } => {
                self.text_with(Text::RunHaltYours, &[("step", &self.step_text(*step))])
            }
            HaltReason::WorldPictures => self.text(Text::RunHaltWorld).into_owned(),
            HaltReason::DraftsLost { drafts: 1 } => self.text(Text::RunHaltDraftLost).into_owned(),
            HaltReason::DraftsLost { drafts } => {
                self.text_with(Text::RunHaltDraftsLost, &[("n", &drafts.to_string())])
            }
            HaltReason::RenderHeld { by } => self.render_hold_text(*by),
            HaltReason::ExportHeld { by } => self.export_hold_text(by),
            HaltReason::PostHeld { .. } => self.text(Text::RunHaltPost).into_owned(),
            HaltReason::NotStarted => self
                .text(match halt.at {
                    Some(step) if step.is_of_music() => Text::RunHaltNoMusic,
                    Some(step) if step.is_of_thumbnail() => Text::RunHaltNoThumbnail,
                    _ => Text::RunHaltNotStarted,
                })
                .into_owned(),
            HaltReason::Gone => self.text(Text::RunHaltGone).into_owned(),
        }
    }

    /// The same with the network its post failed on, or the found file that did
    /// not come, when `job` still tells.
    pub fn run_halt_title(&self, halt: &RunHalt, job: Option<&Job>) -> String {
        if halt.reason == HaltReason::JobFailed
            && let Some(title) = job.and_then(|job| self.title_of_download(job))
        {
            return self.text_with(Text::RunHaltDownloadFailed, &[("title", &title)]);
        }
        match job.and_then(|job| self.network_of_post(job)) {
            Some(network) if halt.reason == HaltReason::JobFailed => self.text_with(
                Text::RunHaltPostFailed,
                &[("network", &self.text(Text::NetworkName(network)))],
            ),
            _ => self.run_halt_reason(halt),
        }
    }

    /// Why its step failed, when `job` still tells, and what the user does
    /// about a halt. A run ahead tries nothing again by itself, whatever
    /// the job says of its kind.
    pub fn run_halt_detail(&self, halt: &RunHalt, job: Option<&Job>) -> String {
        if halt.reason == HaltReason::JobFailed
            && let Some(failure) = job.and_then(|job| self.failed_post_text(job))
        {
            return format!("{failure} {}", self.text(Text::RunAdviceFailedPost));
        }
        match job.and_then(Job::failure) {
            Some(failure) => self.run_halt_said(halt, failure.kind),
            None => self.run_halt_advice(halt),
        }
    }

    fn run_halt_said(&self, halt: &RunHalt, kind: JobFailureKind) -> String {
        // The reason for any provider speaks of an API to enable: here the
        // permission that is missing has a name.
        if halt.reason == HaltReason::JobFailed
            && halt.at == Some(RunStepKind::ComposeMusic)
            && kind == JobFailureKind::NotAllowed
        {
            return self.text(Text::RunAdviceMusicNotAllowed).into_owned();
        }
        let advice = match (&halt.reason, halt.at) {
            (HaltReason::JobFailed, Some(step)) if step.is_optional() => {
                self.text(Text::RunAdviceFailedBeforeKnown).into_owned()
            }
            (HaltReason::JobFailed, Some(RunStepKind::ApproveMedia)) => {
                self.text(Text::RunAdviceFailedDownloadKnown).into_owned()
            }
            (HaltReason::JobFailed, Some(RunStepKind::Render)) => {
                self.text(Text::RunAdviceFailedRender).into_owned()
            }
            (HaltReason::JobFailed, Some(RunStepKind::Export)) => {
                self.text(Text::RunAdviceFailedExport).into_owned()
            }
            (HaltReason::JobFailed, Some(RunStepKind::Post)) => {
                self.text(Text::RunAdviceFailedPost).into_owned()
            }
            (HaltReason::JobFailed, _) => self.text(Text::RunAdviceFailedKnown).into_owned(),
            _ => self.run_halt_advice(halt),
        };
        format!("{} {advice}", self.text(reading_failure(kind)))
    }

    /// What the user does about a halt.
    pub fn run_halt_advice(&self, halt: &RunHalt) -> String {
        self.text(match &halt.reason {
            HaltReason::SpendCap => Text::RunAdviceCap,
            HaltReason::Budget { .. } => Text::RunAdviceBudget,
            HaltReason::NoPrice { .. } => Text::RunAdviceNoPrice,
            HaltReason::MissingKey { .. } => Text::RunAdviceNoKey,
            HaltReason::CheckerNoKey { .. } => Text::RunAdviceCheckerNoKey,
            HaltReason::CheckerGone { .. } => Text::RunAdviceCheckerGone,
            HaltReason::Flags { .. } => Text::RunAdviceFlags,
            // What the video does without: it goes on without it.
            HaltReason::JobFailed => match halt.at {
                Some(step) if step.is_optional() => Text::RunAdviceFailedBefore,
                Some(RunStepKind::ApproveMedia) => Text::RunAdviceFailedDownload,
                Some(RunStepKind::Render) => Text::RunAdviceFailedRender,
                Some(RunStepKind::Export) => Text::RunAdviceFailedExport,
                Some(RunStepKind::Post) => Text::RunAdviceFailedPost,
                _ => Text::RunAdviceFailed,
            },
            HaltReason::Stopped => Text::RunAdviceStopped,
            HaltReason::NoStepTwice => Text::RunAdviceTwice,
            HaltReason::Yours { .. } => Text::RunAdviceYours,
            HaltReason::WorldPictures => Text::RunAdviceWorld,
            HaltReason::DraftsLost { .. } => Text::RunAdviceDraftsLost,
            HaltReason::RenderHeld { by } => Self::render_hold_advice(*by),
            HaltReason::ExportHeld { by } => Self::export_hold_advice(by),
            HaltReason::PostHeld { .. } if !halt.can_continue() => Text::RunAdvicePostOver,
            HaltReason::PostHeld { .. } => Text::RunAdvicePost,
            HaltReason::NotStarted
                if halt
                    .at
                    .is_some_and(|step| step.is_of_music() || step.is_of_thumbnail()) =>
            {
                Text::RunAdviceNotStartedOptional
            }
            HaltReason::NotStarted => Text::RunAdviceNotStarted,
            HaltReason::Gone => Text::RunAdviceGone,
        })
        .into_owned()
    }

    /// The risk statement, line by line, for a run ahead with `choices` of a
    /// video with `cap`. Its version is [`RISK_STATEMENT`]: a change of what
    /// it says takes a new one.
    pub fn risk_statement(&self, choices: &RunAheadChoices, cap: Option<Money>) -> Vec<String> {
        let last = choices.last;
        let text = |text| self.text(text).into_owned();
        let pictures = within(Stage::Scenes, last).then(|| text(Text::RunRiskPictures));
        let found = choices.found_media.then(|| text(Text::RunRiskFound));
        let music = choices.music.then(|| text(Text::RunRiskMusic));
        let thumbnail = choices.thumbnail.then(|| text(Text::RunRiskThumbnail));
        let lines = [
            self.text_with(
                Text::RunRiskSteps,
                &[("stage", &self.text(Text::StageName(last)))],
            ),
            match cap {
                Some(cap) => self.text_with(Text::RunRiskCap, &[("cap", &self.money(cap))]),
                None => text(Text::RunRiskNoCap),
            },
            text(Text::RunRiskLost),
            text(Text::RunRiskModels),
        ];
        lines
            .into_iter()
            .chain(found)
            .chain(pictures)
            .chain(music)
            .chain(thumbnail)
            .chain([text(Text::RunRiskUnseen), text(Text::RunRiskStop)])
            .collect()
    }
}

#[cfg(test)]
#[path = "run_ahead_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "run_ahead_found_tests.rs"]
mod found_tests;

#[cfg(test)]
#[path = "run_ahead_scenes_tests.rs"]
mod scenes_tests;

#[cfg(test)]
#[path = "run_ahead_three_d_tests.rs"]
mod three_d_tests;

#[cfg(test)]
#[path = "run_ahead_custom_tests.rs"]
mod custom_tests;

#[cfg(test)]
#[path = "run_ahead_render_tests.rs"]
mod render_tests;

#[cfg(test)]
#[path = "run_ahead_publish_tests.rs"]
mod publish_tests;

#[cfg(test)]
#[path = "run_ahead_extras_tests.rs"]
mod extras_tests;

#[cfg(test)]
#[path = "run_ahead_post_tests.rs"]
mod post_tests;
