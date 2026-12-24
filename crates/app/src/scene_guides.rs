//! A scene's motion guide (#625, slice E of #608, docs/spec/motion-guides.md,
//! ADR-0062): the text model writes the guide from the scene's shot, Bardo
//! draws it with the renderer the user picked, the contact sheet is checked
//! against the scene once, and the guide waits in the scene for the user's
//! approval. Only an approved guide goes with the
//! scene's clip (`crate::clips`), to a model that takes reference videos.
//!
//! One job (`scene_guide`) does the three steps; each paid answer and the
//! drawn files are kept on the job before the next step, so a resumed job
//! pays for no answer twice. No renderer stands in for another: the C++
//! engine draws 1920 × 1080 only, and a tall video asks the user to pick
//! the Rust port for its guide.
//!
//! Who checks (#788): the text model that wrote the guide answers in one
//! call whether it fits and the guide fixed. A checker of its own (*AI
//! checks*, #787) only judges, and a guide it finds wrong goes back to the
//! writer once, with what was found. The corrected guide is drawn and not
//! checked again.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use bardo_domain::{
    ApiKey, ClaudeRoute, ClipGenerator, CostPurpose, FrameShape, GUIDE_CHECK_INSTRUCTIONS,
    GUIDE_CHECK_SCHEMA, GUIDE_FINDINGS_MAX, GUIDE_REVIEW_INSTRUCTIONS, GUIDE_REVIEW_SCHEMA,
    GeneratedText, GuideCheck, GuidePick, GuideRendererId, GuideShotBrief, ImageFormat, Job,
    JobFailure, JobFailureKind, JobId, JobKind, LimitReason, MOTION_GUIDE_PROMPT, Money,
    MotionGuide, ProfileId, ProjectFiles, Provider, RepositoryError, SceneGuide, ScenePlan,
    ScenePlanId, ScenePlanRepository, SecretStore, ShapeNotDrawn, ShotFix, ShotModel, TextEffort,
    TextFormat, TextGenerator, TextImage, TextModel, TextRequest, VideoProjectId, guide_check_task,
    guide_correction_task, guide_retry_task, guide_review_task, guide_shape, json_object,
    renderer_draws,
};
use bardo_media::motion_guide::{GuideDevice, sheet_size};
use serde::{Deserialize, Serialize};

use crate::checker::{CheckHeld, CheckerError, start_checking};
use crate::claude_route::{StopReason, StoppedBy, note_stopped_by};
use crate::costs::{BudgetConsent, CostBook, PaidCall, PlannedCall, SpendEstimate};
use crate::jobs::{JobContext, JobHandler, Work};
use crate::motion_guides::{Drawn, GuidePayload, MotionGuideHandler};
use crate::{Bardo, KeyState, SceneError};

/// Why a scene offers no motion guide.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuideUnavailable {
    /// Both renderers are off in Settings › Motion guides.
    RenderersOff,
    /// The scene has no picture yet.
    NoImage,
    /// No video model is offered for the scene.
    NoModel,
    /// The scene's video model takes no reference videos.
    ModelTakesNone,
    /// The scene is shorter or longer than its model takes a reference
    /// video.
    Length,
}

/// What a scene offers for its motion guide.
#[derive(Debug, Clone, PartialEq)]
pub enum GuideOffer {
    /// No guide: why.
    None(GuideUnavailable),
    /// *Make a motion guide*.
    Ready {
        /// The renderer the settings pick; `None` asks the user each time.
        renderer: Option<GuideRendererId>,
        /// The renderers on, and on this computer, that draw this shape.
        drawable: Vec<GuideRendererId>,
        /// The renderers on that do not draw this shape (C++ for a tall
        /// video): the scene says so and offers the others.
        refused: Vec<ShapeNotDrawn>,
        /// The shape the guide is drawn at: the scene picture's.
        shape: FrameShape,
        /// What writing and checking the guide costs: with a checker
        /// apart from the writer, at most (#788).
        estimate: SpendEstimate,
        /// What it usually costs, when a checker apart may ask for a
        /// correction.
        usual: Option<Money>,
    },
}

/// A scene's motion guide panel.
#[derive(Debug, Clone, PartialEq)]
pub struct SceneGuideView {
    pub offer: GuideOffer,
    /// The scene's guide, approved or waiting.
    pub guide: Option<SceneGuide>,
    /// The latest guide job of the scene.
    pub job: Option<Job>,
    /// Where the guide's MP4 and contact sheet are, to play and show them.
    pub file: Option<PathBuf>,
    pub sheet: Option<PathBuf>,
    /// The contact sheet's width and height, known from the guide's shape
    /// and shots: its place on screen is held at this shape, never at the
    /// file's own height.
    pub sheet_size: Option<(u32, u32)>,
    /// The guide's shots, each with whether it can replace its part of
    /// the scene's clip on its own and what that costs (#645).
    pub shots: Vec<ShotFixView>,
}

/// The size of a saved guide's contact sheet, from its shape and shots.
fn sheet_size_of(guide: &SceneGuide) -> Option<(u32, u32)> {
    let shape = FrameShape::ALL
        .into_iter()
        .find(|shape| shape.code() == guide.shape)?;
    let shots = MotionGuide::parse(&guide.guide).ok()?.shot_starts().len();
    Some(sheet_size(shape.size(), u32::try_from(shots).ok()?))
}

/// One shot of a scene's guide, fixed on its own (#645).
#[derive(Debug, Clone, PartialEq)]
pub struct ShotFixView {
    pub fix: ShotFix,
    /// What a clip of the shot costs: its model's shortest length that
    /// holds it; `None` when it cannot be fixed or no rate covers it.
    pub estimate: Option<SpendEstimate>,
}

/// Why a motion guide was not made, approved or removed.
#[derive(Debug, thiserror::Error)]
pub enum SceneGuideError {
    #[error("no motion guide is offered here: {0:?}")]
    NotOffered(GuideUnavailable),
    /// The renderer is off in Settings, or not on this computer.
    #[error("the {} motion guide renderer is off or not on this computer", .0.code())]
    RendererOff(GuideRendererId),
    #[error(transparent)]
    Shape(ShapeNotDrawn),
    #[error("a motion guide is already being made for this scene")]
    Busy,
    #[error("no {0} key saved")]
    MissingKey(Provider),
    /// The model picked for the AI checks cannot check (#788).
    #[error(transparent)]
    Checker(#[from] CheckerError),
    #[error("over budget")]
    OverBudget(SpendEstimate),
    #[error("the scene has no motion guide")]
    NoGuide,
    #[error(transparent)]
    Scene(#[from] SceneError),
}

impl SceneGuideError {
    /// What the scene says.
    pub fn message(&self) -> crate::Text {
        use crate::Text;
        match self {
            SceneGuideError::NotOffered(GuideUnavailable::Length) => Text::MotionGuideLength,
            SceneGuideError::NotOffered(_) => Text::MotionGuideModelTakesNone,
            SceneGuideError::Shape(_) => Text::MotionGuideCppTall,
            SceneGuideError::OverBudget(_) => Text::BudgetReachedTitle,
            SceneGuideError::MissingKey(provider) => SceneError::MissingKey(*provider).message(),
            SceneGuideError::Checker(error) => error.message(),
            SceneGuideError::Scene(error) => error.message(),
            SceneGuideError::RendererOff(_) | SceneGuideError::Busy | SceneGuideError::NoGuide => {
                Text::MotionGuideNotMade
            }
        }
    }
}

impl From<CheckHeld> for SceneGuideError {
    fn from(held: CheckHeld) -> Self {
        match held {
            CheckHeld::WriterKey => Self::MissingKey(Provider::Claude),
            CheckHeld::Checker(error) => Self::Checker(error),
        }
    }
}

impl From<RepositoryError> for SceneGuideError {
    fn from(error: RepositoryError) -> Self {
        Self::Scene(SceneError::Repository(error))
    }
}

/// Output tokens a verdict on a guide usually takes, with its reasoning.
const REVIEW_TOKENS: u64 = 1_500;

/// `calls` answers of the model that writes the guide.
fn writer_calls(calls: u64) -> PlannedCall {
    PlannedCall::new(Provider::Claude, CostPurpose::MotionGuide, calls)
}

/// The verdict of a checker apart from the writer.
fn review_call() -> PlannedCall {
    writer_calls(1)
        .by_the_checker()
        .pictured()
        .with_output_tokens(REVIEW_TOKENS)
}

/// The writer's correction after that verdict.
fn correction_call() -> PlannedCall {
    writer_calls(1).pictured()
}

/// The paid calls of a guide.
#[derive(Debug, Clone)]
pub(crate) struct GuideCalls {
    /// What is priced and asked about: with one model, the writing and the
    /// check (a retry of an invalid answer is one more, left out as
    /// always); with a checker apart, every call the job can make.
    pub(crate) most: Vec<PlannedCall>,
    /// What a guide usually takes, when that is less.
    pub(crate) usual: Option<Vec<PlannedCall>>,
}

/// The calls of a whole guide, with the check done by a model `apart` from
/// the writer or by the writer.
pub(crate) fn guide_calls(apart: bool) -> GuideCalls {
    GuideCalls {
        most: GuideSteps::default().calls_left(apart),
        usual: apart.then(|| vec![writer_calls(1), review_call()]),
    }
}

/// The calls left of a guide job whose checkpoint is `checkpoint`.
#[cfg(test)]
pub(crate) fn calls_left_of(checkpoint: Option<&str>, apart: bool) -> Vec<PlannedCall> {
    GuideSteps::read(checkpoint).calls_left(apart)
}

/// What a guide costs, as its button says it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GuidePrice {
    pub(crate) estimate: SpendEstimate,
    pub(crate) usual: Option<Money>,
}

/// What a scene guide job works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SceneGuidePayload {
    pub(crate) project: String,
    pub(crate) plan: String,
    pub(crate) scene: usize,
    pub(crate) renderer: String,
    pub(crate) shape: String,
    pub(crate) length_ms: u64,
    /// The task, rendered when the job was queued.
    pub(crate) task: String,
}

/// What a scene guide job has done so far, kept on the job.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct GuideSteps {
    /// The first answer, when it was no valid guide and its retry has yet
    /// to be answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    refused: Option<RefusedGuide>,
    /// The guide the text model wrote, checked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    written: Option<String>,
    /// What was drawn last, and from which guide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    drawn: Option<DrawnGuide>,
    /// The check, once answered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    checked: Option<CheckedGuide>,
    /// The writer's correction after a checker apart found the guide
    /// wrong, once answered (#788).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    corrected: Option<CorrectedGuide>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct RefusedGuide {
    answer: String,
    problem: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct DrawnGuide {
    guide: String,
    file: String,
    sheet: String,
    device: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct CheckedGuide {
    note: String,
    /// The fixed guide the check wrote, when the first did not fit and the
    /// fix passes the format's checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    revised: Option<String>,
    /// Whether a checker apart from the writer said the guide does not
    /// fit: the writer corrects it (#788).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    misfit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct CorrectedGuide {
    /// The corrected guide; `None` when the answer was no valid guide or
    /// changed nothing, and the first one stays.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    guide: Option<String>,
}

impl GuideSteps {
    fn of(cx: &JobContext) -> Self {
        Self::read(cx.checkpoint())
    }

    fn read(checkpoint: Option<&str>) -> Self {
        checkpoint
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default()
    }

    /// Whether the writer still owes the correction a checker asked for.
    fn owes_correction(&self) -> bool {
        self.corrected.is_none() && self.checked.as_ref().is_some_and(|checked| checked.misfit)
    }

    /// The calls a run going on from here can still make, with the check
    /// done by a model `apart` from the writer or by the writer.
    fn calls_left(&self, apart: bool) -> Vec<PlannedCall> {
        let write = u64::from(self.written.is_none());
        let check = self.checked.is_none();
        if !apart {
            // The writer's own check answers with the guide fixed.
            let mut calls = vec![writer_calls(write + u64::from(check))];
            if self.owes_correction() {
                calls.push(correction_call());
            }
            calls.retain(|call| call.calls > 0);
            return calls;
        }
        let mut calls = Vec::new();
        if write > 0 {
            let retry = u64::from(self.refused.is_none());
            calls.push(writer_calls(write + retry));
        }
        if check {
            calls.push(review_call());
        }
        if check || self.owes_correction() {
            calls.push(correction_call());
        }
        calls
    }

    fn save(&self, cx: &mut JobContext) -> Result<(), JobFailure> {
        let json = serde_json::to_string(self).expect("guide steps serialize");
        cx.save_checkpoint(json, bardo_domain::Progress::ZERO)
            .map_err(|error| JobFailure::unexpected(error.to_string()))
    }
}

/// How a device is kept: `cpu`, or the card's name.
fn device_code(device: &GuideDevice) -> String {
    match device {
        GuideDevice::Cpu => "cpu".to_owned(),
        GuideDevice::Gpu(name) => name.clone(),
    }
}

fn unexpected(error: impl std::fmt::Display) -> JobFailure {
    JobFailure::unexpected(error.to_string())
}

/// Runs scene guide jobs.
pub(crate) struct SceneGuideHandler {
    pub(crate) owner: ProfileId,
    pub(crate) plans: Arc<dyn ScenePlanRepository>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) text: Arc<dyn TextGenerator>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) costs: CostBook,
    pub(crate) drawer: MotionGuideHandler,
}

impl JobHandler for SceneGuideHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: SceneGuidePayload = serde_json::from_str(payload).map_err(unexpected)?;
        self.make(&payload, cx)
    }
}

impl SceneGuideHandler {
    /// The key the writer is paid with.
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

    /// Refuses, before anything is paid, a job with a call to Google that
    /// carries the contact sheet while Google writes on the Google AI
    /// plan, which takes no pictures, and that would not move to the
    /// Gemini key (#788): the rule such a request follows when it is sent
    /// (#578), applied before the guide is written.
    fn plan_takes(&self, calls: &[PlannedCall], project: VideoProjectId) -> Result<(), JobFailure> {
        let route = &self.costs.route.google;
        if route.now() != ClaudeRoute::Plan {
            return Ok(());
        }
        for call in calls.iter().filter(|call| call.pictured) {
            let sent = self.costs.routed(call);
            let why = match sent.provider {
                Provider::GooglePlan => None,
                Provider::Gemini => {
                    let key = crate::text_choice::key_as_saved(
                        &*self.secrets,
                        self.owner,
                        Provider::Gemini,
                    )
                    .map_err(|e| JobFailure::unexpected(format!("could not read the key: {e}")))?;
                    let may = match key {
                        Some(_) => self.costs.may_pay(sent, Some(project)),
                        None => Err("no gemini key is saved".to_owned()),
                    };
                    match may {
                        Ok(()) => continue,
                        Err(why) => Some(why),
                    }
                }
                _ => continue,
            };
            let mut detail = "the Google AI plan takes text only, and the check of a motion guide \
                              carries its contact sheet; nothing was sent"
                .to_owned();
            if let Some(why) = why {
                detail.push_str(&format!(" (not moved to the Gemini key: {why})"));
            }
            note_stopped_by(Some(StoppedBy {
                reason: StopReason::Google(LimitReason::PlanCannotTake),
                detail: detail.clone(),
            }));
            return Err(JobFailure::new(JobFailureKind::LimitReached, detail));
        }
        Ok(())
    }

    /// Sends the writer `request`.
    fn ask(
        &self,
        request: &TextRequest,
        project: VideoProjectId,
        cx: &mut JobContext,
    ) -> Result<Option<GeneratedText>, JobFailure> {
        let call = PlannedCall::text(CostPurpose::MotionGuide, request);
        self.send(self.key()?, &call, request, project, cx)
    }

    /// Sends the checker `request`, with its own key and under its own
    /// name.
    fn ask_checker(
        &self,
        request: &TextRequest,
        project: VideoProjectId,
        cx: &mut JobContext,
    ) -> Result<Option<GeneratedText>, JobFailure> {
        let (_checking, key) =
            start_checking(&self.costs.route.choice, &*self.secrets, self.owner)?;
        let call = PlannedCall::text(CostPurpose::MotionGuide, request)
            .by_the_checker()
            .with_output_tokens(REVIEW_TOKENS);
        self.send(key, &call, request, project, cx)
    }

    /// Sends `request`, records what it cost and returns the answer; `None`
    /// when the job was told to stop before anything was sent.
    fn send(
        &self,
        key: ApiKey,
        paid_call: &PlannedCall,
        request: &TextRequest,
        project: VideoProjectId,
        cx: &mut JobContext,
    ) -> Result<Option<GeneratedText>, JobFailure> {
        if cx.should_stop() {
            return Ok(None);
        }
        let generated = {
            let _paying = self.costs.paying_for_project(cx.id(), paid_call, project)?;
            self.text
                .generate_until(&key, request, &cx.stop())
                .map_err(|failure| {
                    self.costs.record_failed_for_project(
                        &failure,
                        paid_call,
                        Some(cx.id()),
                        project,
                    );
                    JobFailure::new(
                        failure.kind.into(),
                        crate::text_choice::failed_detail(&failure),
                    )
                })
        }?;
        self.costs.record_for_project(
            PaidCall {
                provider: generated.provider,
                model: &generated.model,
                purpose: CostPurpose::MotionGuide,
                usage: generated.usage.into(),
                job: Some(cx.id()),
                reported: None,
            },
            project,
        );
        Ok(Some(generated))
    }

    fn writing(task: String) -> TextRequest {
        TextRequest {
            model: TextModel::Main,
            effort: TextEffort::Everyday,
            answer_tokens: Some(6_000),
            instructions: MOTION_GUIDE_PROMPT.to_owned(),
            prompt: task,
            images: Vec::new(),
            format: TextFormat::Prose,
        }
    }

    /// The guide in an answer, checked, or what the check said.
    fn read_guide(answer: &str) -> Result<MotionGuide, String> {
        let text = json_object(answer).ok_or("the answer holds no JSON object")?;
        MotionGuide::parse(text).map_err(|error| error.to_string())
    }

    /// Writes the guide: once, and once more with the check's message when
    /// the first answer is not a valid guide. The first answer is kept
    /// before the second is asked for, so a job stopped between the two
    /// does not pay it again. `None` when stopped.
    fn write(
        &self,
        payload: &SceneGuidePayload,
        steps: &mut GuideSteps,
        project: VideoProjectId,
        cx: &mut JobContext,
    ) -> Result<Option<String>, JobFailure> {
        let refused = match steps.refused.clone() {
            Some(refused) => refused,
            None => {
                let writing = Self::writing(payload.task.clone());
                let Some(first) = self.ask(&writing, project, cx)? else {
                    return Ok(None);
                };
                let refused = match Self::read_guide(&first.text) {
                    Ok(guide) => return Ok(Some(guide.to_json())),
                    Err(problem) => RefusedGuide {
                        answer: first.text,
                        problem,
                    },
                };
                steps.refused = Some(refused.clone());
                steps.save(cx)?;
                refused
            }
        };
        let retry = guide_retry_task(&payload.task, &refused.answer, &refused.problem);
        let Some(second) = self.ask(&Self::writing(retry), project, cx)? else {
            return Ok(None);
        };
        // Answered either way: a job the user runs again starts over.
        steps.refused = None;
        match Self::read_guide(&second.text) {
            Ok(guide) => Ok(Some(guide.to_json())),
            Err(problem) => {
                steps.save(cx)?;
                Err(JobFailure::new(
                    JobFailureKind::Unexpected,
                    format!("the text model wrote no valid motion guide: {problem}"),
                ))
            }
        }
    }

    /// Draws `guide` into the files of try `n`; `None` when stopped.
    fn draw(
        &self,
        payload: &SceneGuidePayload,
        guide: &str,
        n: u32,
        cx: &JobContext,
    ) -> Result<Option<DrawnGuide>, JobFailure> {
        let shape = FrameShape::ALL
            .into_iter()
            .find(|shape| shape.code() == payload.shape)
            .ok_or_else(|| unexpected(format!("no frame shape {}", payload.shape)))?;
        let (width, height) = shape.size();
        let stem = format!("guide-{}-{n}", cx.id());
        let order = GuidePayload {
            project: payload.project.clone(),
            guide: guide.to_owned(),
            pass: bardo_domain::GuidePass::Guide.code().to_owned(),
            width,
            height,
            renderer: payload.renderer.clone(),
            file: format!("{stem}.mp4"),
            sheet: format!("{stem}-sheet.png"),
        };
        let device = match self.drawer.draw(&order, Some(cx))? {
            Drawn::By(device) => device_code(&device),
            // Drawn before the app closed; what drew it is not known.
            Drawn::Already => String::new(),
            Drawn::Stopped => return Ok(None),
        };
        Ok(Some(DrawnGuide {
            guide: guide.to_owned(),
            file: order.file,
            sheet: order.sheet,
            device,
        }))
    }

    /// The drawn guide's contact sheet, as a request carries it.
    fn sheet(
        &self,
        project: VideoProjectId,
        drawn: &DrawnGuide,
    ) -> Result<Vec<TextImage>, JobFailure> {
        let bytes = self
            .files
            .read(project, &drawn.sheet)
            .map_err(|error| JobFailure::new(JobFailureKind::Files, error.to_string()))?;
        Ok(vec![TextImage {
            bytes,
            format: ImageFormat::Png,
            label: None,
        }])
    }

    /// Has the checker, a model apart from the writer, say whether the
    /// drawn guide fits its scene (#788). It writes no guide. An answer
    /// that cannot be read counts as one that found nothing.
    fn review(
        &self,
        payload: &SceneGuidePayload,
        project: VideoProjectId,
        drawn: &DrawnGuide,
        cx: &mut JobContext,
    ) -> Result<Option<CheckedGuide>, JobFailure> {
        let guide = MotionGuide::parse(&drawn.guide).map_err(unexpected)?;
        let request = TextRequest {
            model: TextModel::Main,
            effort: TextEffort::Everyday,
            answer_tokens: Some(REVIEW_TOKENS),
            instructions: GUIDE_REVIEW_INSTRUCTIONS.to_owned(),
            prompt: guide_review_task(&payload.task, &guide),
            images: self.sheet(project, drawn)?,
            format: TextFormat::Json {
                schema: GUIDE_REVIEW_SCHEMA.to_owned(),
            },
        };
        let Some(answer) = self.ask_checker(&request, project, cx)? else {
            return Ok(None);
        };
        let check = GuideCheck::parse(&answer.text);
        Ok(Some(CheckedGuide {
            misfit: check.as_ref().is_some_and(|check| !check.fits),
            note: check
                .map(|check| check.note.trim().chars().take(GUIDE_FINDINGS_MAX).collect())
                .unwrap_or_default(),
            revised: None,
        }))
    }

    /// Has the writer correct its guide from what the checker found. An
    /// answer that is no valid guide keeps the first one: nothing more is
    /// asked for.
    fn correct(
        &self,
        payload: &SceneGuidePayload,
        project: VideoProjectId,
        drawn: &DrawnGuide,
        findings: &str,
        cx: &mut JobContext,
    ) -> Result<Option<CorrectedGuide>, JobFailure> {
        let guide = MotionGuide::parse(&drawn.guide).map_err(unexpected)?;
        let request = TextRequest {
            images: self.sheet(project, drawn)?,
            ..Self::writing(guide_correction_task(&payload.task, &guide, findings))
        };
        let Some(answer) = self.ask(&request, project, cx)? else {
            return Ok(None);
        };
        Ok(Some(CorrectedGuide {
            guide: Self::read_guide(&answer.text)
                .ok()
                .map(|guide| guide.to_json())
                .filter(|corrected| *corrected != drawn.guide),
        }))
    }

    /// Has the text model that wrote the drawn guide check it on its
    /// contact sheet, and fix it in the same answer. An answer that cannot
    /// be read counts as one that found nothing.
    fn check(
        &self,
        payload: &SceneGuidePayload,
        project: VideoProjectId,
        drawn: &DrawnGuide,
        cx: &mut JobContext,
    ) -> Result<Option<CheckedGuide>, JobFailure> {
        let guide = MotionGuide::parse(&drawn.guide).map_err(unexpected)?;
        let request = TextRequest {
            model: TextModel::Main,
            effort: TextEffort::Everyday,
            answer_tokens: Some(6_000),
            instructions: GUIDE_CHECK_INSTRUCTIONS.to_owned(),
            prompt: guide_check_task(&payload.task, &guide),
            images: self.sheet(project, drawn)?,
            format: TextFormat::Json {
                schema: GUIDE_CHECK_SCHEMA.to_owned(),
            },
        };
        let Some(answer) = self.ask(&request, project, cx)? else {
            return Ok(None);
        };
        let Some(check) = GuideCheck::parse(&answer.text) else {
            return Ok(Some(CheckedGuide {
                note: String::new(),
                revised: None,
                misfit: false,
            }));
        };
        let revised = match check.fits {
            true => None,
            false => Self::read_guide(&check.guide)
                .ok()
                .map(|guide| guide.to_json())
                .filter(|revised| *revised != drawn.guide),
        };
        Ok(Some(CheckedGuide {
            note: check.note,
            revised,
            misfit: false,
        }))
    }

    fn remove(&self, project: VideoProjectId, drawn: &DrawnGuide) {
        let _ = self.files.remove(project, &drawn.file);
        let _ = self.files.remove(project, &drawn.sheet);
    }

    fn make(&self, payload: &SceneGuidePayload, cx: &mut JobContext) -> Result<(), JobFailure> {
        let project =
            VideoProjectId::from(uuid::Uuid::parse_str(&payload.project).map_err(unexpected)?);
        let plan_id = ScenePlanId::from(uuid::Uuid::parse_str(&payload.plan).map_err(unexpected)?);
        let mut steps = GuideSteps::of(cx);
        let apart = self.costs.route.choice.checks_apart();
        if apart {
            self.plan_takes(&steps.calls_left(apart), project)?;
        }
        if steps.written.is_none() {
            let Some(written) = self.write(payload, &mut steps, project, cx)? else {
                return Ok(());
            };
            steps.written = Some(written);
            steps.save(cx)?;
        }
        let written = steps.written.clone().expect("written above");
        if steps.drawn.is_none() {
            let Some(drawn) = self.draw(payload, &written, 1, cx)? else {
                return Ok(());
            };
            steps.drawn = Some(drawn);
            steps.save(cx)?;
        }
        if steps.checked.is_none() {
            let drawn = steps.drawn.clone().expect("drawn above");
            let checked = match apart {
                true => self.review(payload, project, &drawn, cx)?,
                false => self.check(payload, project, &drawn, cx)?,
            };
            let Some(checked) = checked else {
                return Ok(());
            };
            steps.checked = Some(checked);
            steps.save(cx)?;
        }
        let checked = steps.checked.clone().expect("checked above");
        // Owed whoever checks now: the writer corrects what was found.
        if steps.owes_correction() {
            let drawn = steps.drawn.clone().expect("drawn above");
            let Some(corrected) = self.correct(payload, project, &drawn, &checked.note, cx)? else {
                return Ok(());
            };
            steps.corrected = Some(corrected);
            steps.save(cx)?;
        }
        let corrected = steps.corrected.as_ref().and_then(|step| step.guide.clone());
        if let Some(revised) = checked.revised.as_ref().or(corrected.as_ref()) {
            let first = steps.drawn.clone().expect("drawn above");
            if first.guide != *revised {
                let Some(redrawn) = self.draw(payload, revised, 2, cx)? else {
                    return Ok(());
                };
                self.remove(project, &first);
                steps.drawn = Some(redrawn);
                steps.save(cx)?;
            }
        }
        let drawn = steps.drawn.clone().expect("drawn above");
        let guide = SceneGuide {
            guide: drawn.guide.clone(),
            renderer: payload.renderer.clone(),
            device: drawn.device.clone(),
            file: drawn.file.clone(),
            sheet: drawn.sheet.clone(),
            check: checked.note,
            shape: payload.shape.clone(),
            length_ms: payload.length_ms,
            approved: false,
            job: Some(cx.id().to_string()),
        };
        // The scenes were planned again since: the guide went with them.
        let plan = self
            .plans
            .scene_plan(project)
            .map_err(unexpected)?
            .filter(|plan| plan.id == plan_id);
        let Some(mut plan) = plan else {
            self.remove(project, &drawn);
            return Ok(());
        };
        let scene = plan
            .scene_mut(payload.scene, SystemTime::now())
            .map_err(unexpected)?;
        let replaced = scene.remove_motion_guide();
        scene.set_motion_guide(guide);
        self.plans
            .save_scene(&plan, payload.scene)
            .map_err(unexpected)?;
        if let Some(old) = replaced.filter(|old| old.file != drawn.file) {
            let _ = self.files.remove(project, &old.file);
            let _ = self.files.remove(project, &old.sheet);
        }
        Ok(())
    }
}

impl Bardo {
    /// The generator of `provider`'s clips.
    pub(crate) fn clip_generator(&self, provider: Provider) -> Option<&Arc<dyn ClipGenerator>> {
        self.clips
            .iter()
            .find(|generator| generator.provider() == provider)
    }

    /// What scene `index` offers for its guide, with the project's clips
    /// view (one for all its scenes).
    fn guide_offer(
        &self,
        project: &bardo_domain::VideoProject,
        plan: &ScenePlan,
        clips: &crate::ClipsView,
        index: usize,
        pick: GuidePick,
    ) -> Result<GuideOffer, SceneGuideError> {
        let scene = plan.scene(index).map_err(SceneError::from)?;
        let none = |why| Ok(GuideOffer::None(why));
        let renderer = match pick {
            GuidePick::Hidden => return none(GuideUnavailable::RenderersOff),
            GuidePick::Use(renderer) => Some(renderer),
            GuidePick::Ask => None,
        };
        if scene.image().is_none() {
            return none(GuideUnavailable::NoImage);
        }
        // The video's shape, which its pictures are drawn at and its clips
        // keep.
        let shape = guide_shape(self.video_format(project)?.aspect());
        let Some(model) = clips.scenes.get(index).and_then(|view| view.model.clone()) else {
            return none(GuideUnavailable::NoModel);
        };
        let limits = self
            .clip_generator(model.id.provider())
            .and_then(|generator| generator.reference_videos(model.id.model()));
        let Some(limits) = limits else {
            return none(GuideUnavailable::ModelTakesNone);
        };
        if !limits.takes(scene.duration().as_millis() as u64) {
            return none(GuideUnavailable::Length);
        }
        let settings = self.guide_renderer_settings();
        let on: Vec<GuideRendererId> = GuideRendererId::ALL
            .into_iter()
            .filter(|id| settings.is_on(*id) && self.guide_renderer_available(*id))
            .collect();
        let (drawable, refused): (Vec<_>, Vec<_>) = on
            .into_iter()
            .map(|id| (id, renderer_draws(id, shape)))
            .partition(|(_, draws)| draws.is_ok());
        let GuidePrice { estimate, usual } = self.guide_price()?;
        Ok(GuideOffer::Ready {
            renderer,
            drawable: drawable.into_iter().map(|(id, _)| id).collect(),
            refused: refused
                .into_iter()
                .filter_map(|(_, draws)| draws.err())
                .collect(),
            shape,
            estimate,
            usual,
        })
    }

    /// The calls of a guide made now, for the video this thread works for.
    fn guide_calls_now(&self) -> GuideCalls {
        guide_calls(self.claude_route.choice.checks_apart())
    }

    /// What a guide made now costs, for the video this thread works for.
    pub(crate) fn guide_price(&self) -> Result<GuidePrice, RepositoryError> {
        let calls = self.guide_calls_now();
        let usual = match &calls.usual {
            Some(usual) => Some(self.cost_book.price(usual)?.0),
            None => None,
        };
        Ok(GuidePrice {
            estimate: self.estimate(&calls.most)?,
            usual,
        })
    }

    /// The calls a stopped guide job still has to pay for when it runs
    /// again: what it answered is kept on it.
    pub(crate) fn guide_calls_left(&self, job: &Job) -> Option<(VideoProjectId, Vec<PlannedCall>)> {
        if job.kind() != JobKind::SceneGuide {
            return None;
        }
        let payload: SceneGuidePayload = serde_json::from_str(job.payload()).ok()?;
        let project = VideoProjectId::from(uuid::Uuid::parse_str(&payload.project).ok()?);
        let calls =
            GuideSteps::read(job.checkpoint()).calls_left(self.claude_route.choice.checks_apart());
        (!calls.is_empty()).then_some((project, calls))
    }

    /// The shots of scene `index`'s guide (#645), each with whether it can
    /// replace its part of the scene's clip and the price of its clip.
    pub(crate) fn shot_fix_views(
        &self,
        plan: &ScenePlan,
        clips: &crate::ClipsView,
        index: usize,
    ) -> Result<Vec<ShotFixView>, SceneGuideError> {
        let scene = plan.scene(index).map_err(SceneError::from)?;
        let Some(guide) = scene.motion_guide() else {
            return Ok(Vec::new());
        };
        let model = clips.scenes.get(index).and_then(|view| view.model.clone());
        let shot_model = ShotModel {
            videos: model.as_ref().and_then(|model| {
                self.clip_generator(model.id.provider())?
                    .reference_videos(model.id.model())
            }),
            with_frames: model
                .as_ref()
                .is_some_and(|model| model.references.is_none_or(|limits| limits.with_frames)),
        };
        // A shot is fixed by the scene's own clip only: a composed or
        // found scene has none of its own.
        let clip = scene.clip().filter(|_| !scene.is_undrawn());
        bardo_domain::shot_fixes(guide, clip, shot_model)
            .into_iter()
            .map(|fix| {
                let estimate = match (&fix.refused, &model) {
                    (None, Some(model)) => {
                        let call = crate::clips::shot_call(model, fix.span.length_ms());
                        Some(self.estimate(std::slice::from_ref(&call))?)
                    }
                    _ => None,
                };
                Ok(ShotFixView { fix, estimate })
            })
            .collect()
    }

    fn scene_guide_jobs(&self, project: VideoProjectId, index: usize) -> Vec<Job> {
        let work = Work::SceneGuide {
            project: project.to_string(),
            scene: index,
        };
        self.jobs()
            .into_iter()
            .filter(|job| Work::of(job).as_ref() == Some(&work))
            .collect()
    }

    /// Scene `index`'s motion guide panel.
    pub fn scene_guide(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<SceneGuideView, SceneGuideError> {
        let plan = self.own_plan(project)?;
        let video = self
            .themes
            .project(project)?
            .ok_or(SceneError::ProjectNotFound)?;
        let guide = plan
            .scene(index)
            .map_err(SceneError::from)?
            .motion_guide()
            .cloned();
        let clips = self.clips_view(&video, Some(&plan))?;
        let path = |file: &str| self.files.path(project, file);
        let _writing = self.writing_for(project);
        let pick = self.guide_pick_for(project)?;
        Ok(SceneGuideView {
            offer: self.guide_offer(&video, &plan, &clips, index, pick)?,
            file: guide.as_ref().map(|guide| path(&guide.file)),
            sheet: guide.as_ref().map(|guide| path(&guide.sheet)),
            sheet_size: guide.as_ref().and_then(sheet_size_of),
            guide,
            job: self.scene_guide_jobs(project, index).pop(),
            shots: self.shot_fix_views(&plan, &clips, index)?,
        })
    }

    /// Every scene's motion guide panel, in order: for the scenes screen,
    /// which shows them all.
    pub fn scene_guides(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<SceneGuideView>, SceneGuideError> {
        let plan = self.own_plan(project)?;
        let video = self
            .themes
            .project(project)?
            .ok_or(SceneError::ProjectNotFound)?;
        let clips = self.clips_view(&video, Some(&plan))?;
        let path = |file: &str| self.files.path(project, file);
        // Read once for the whole plan.
        let _writing = self.writing_for(project);
        let pick = self.guide_pick_for(project)?;
        (0..plan.scenes().len())
            .map(|index| {
                let guide = plan.scenes()[index].motion_guide().cloned();
                Ok(SceneGuideView {
                    offer: self.guide_offer(&video, &plan, &clips, index, pick)?,
                    file: guide.as_ref().map(|guide| path(&guide.file)),
                    sheet: guide.as_ref().map(|guide| path(&guide.sheet)),
                    sheet_size: guide.as_ref().and_then(sheet_size_of),
                    guide,
                    job: self.scene_guide_jobs(project, index).pop(),
                    shots: self.shot_fix_views(&plan, &clips, index)?,
                })
            })
            .collect()
    }

    /// Starts writing, drawing and checking scene `index`'s motion guide
    /// with `renderer`. The guide replaces the scene's once drawn, and
    /// waits for approval. Past the text provider's budget it needs
    /// `consent`.
    pub fn make_scene_guide(
        &self,
        project: VideoProjectId,
        index: usize,
        renderer: GuideRendererId,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneGuideError> {
        self.queue_scene_guide(project, index, renderer, None, consent)
    }

    /// Starts writing scene `index`'s motion guide again with `change`
    /// (the scene chat's *Change the motion guide*, #645): the whole guide
    /// rewritten from the one the scene has, with the same check and one
    /// retry, drawn again with the renderer that drew it and checked once
    /// more. The new guide replaces the scene's once drawn and waits for
    /// approval. Past the text provider's budget it needs `consent`.
    pub fn change_scene_guide(
        &self,
        project: VideoProjectId,
        index: usize,
        change: &str,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneGuideError> {
        let plan = self.own_plan(project)?;
        let guide = plan
            .scene(index)
            .map_err(SceneError::from)?
            .motion_guide()
            .cloned()
            .ok_or(SceneGuideError::NoGuide)?;
        let renderer = guide
            .renderer()
            .ok_or_else(|| SceneGuideError::NotOffered(GuideUnavailable::RenderersOff))?;
        self.queue_scene_guide(
            project,
            index,
            renderer,
            Some((guide.guide.as_str(), change)),
            consent,
        )
    }

    /// Queues the job that writes, draws and checks scene `index`'s guide
    /// with `renderer`: a new one, or the scene's guide (`changing`) with
    /// a change.
    fn queue_scene_guide(
        &self,
        project: VideoProjectId,
        index: usize,
        renderer: GuideRendererId,
        changing: Option<(&str, &str)>,
        consent: BudgetConsent,
    ) -> Result<JobId, SceneGuideError> {
        let _writing = self.writing_for(project);
        let plan = self.own_plan(project)?;
        let video = self
            .themes
            .project(project)?
            .ok_or(SceneError::ProjectNotFound)?;
        let clips = self.clips_view(&video, Some(&plan))?;
        let pick = self.guide_pick_for(project)?;
        let shape = match self.guide_offer(&video, &plan, &clips, index, pick)? {
            GuideOffer::None(why) => return Err(SceneGuideError::NotOffered(why)),
            GuideOffer::Ready { shape, .. } => shape,
        };
        if !self.guide_renderer_settings().is_on(renderer)
            || !self.guide_renderer_available(renderer)
        {
            return Err(SceneGuideError::RendererOff(renderer));
        }
        renderer_draws(renderer, shape).map_err(SceneGuideError::Shape)?;
        if self.work_busy(&Work::SceneGuide {
            project: project.to_string(),
            scene: index,
        }) {
            return Err(SceneGuideError::Busy);
        }
        if self.work_key_state(Provider::Claude) == KeyState::NotSet {
            return Err(SceneGuideError::MissingKey(Provider::Claude));
        }
        let calls = self.guide_calls_now().most;
        self.checks_ready(self.payer_of(project)?, &calls)?;
        if let Err(estimate) = self.check_video_budget(project, &calls, consent)? {
            return Err(SceneGuideError::OverBudget(estimate));
        }
        let scene = plan.scene(index).map_err(SceneError::from)?;
        let length_ms = scene.duration().as_millis() as u64;
        let brief = GuideShotBrief {
            narration: &scene.text,
            picture: scene.prompt().as_str(),
            motion: scene.own_motion_prompt().map(|prompt| prompt.as_str()),
            camera: scene.camera(),
            length_ms,
            shape,
        };
        let payload = SceneGuidePayload {
            project: project.to_string(),
            plan: plan.id.to_string(),
            scene: index,
            renderer: renderer.code().to_owned(),
            shape: shape.code().to_owned(),
            length_ms,
            task: match changing {
                None => brief.task(),
                Some((guide, change)) => {
                    bardo_domain::guide_change_task(&brief.task(), guide, change)
                }
            },
        };
        let job = Job::new(
            self.profile.id,
            JobKind::SceneGuide,
            serde_json::to_string(&payload).expect("a payload serializes"),
        );
        Ok(self.jobs.enqueue(job)?)
    }

    /// Approves scene `index`'s motion guide: its clips may send it.
    pub fn approve_scene_guide(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, SceneGuideError> {
        let mut plan = self.own_plan(project)?;
        if !plan
            .scene_mut(index, SystemTime::now())
            .map_err(SceneError::from)?
            .approve_motion_guide()
        {
            return Err(SceneGuideError::NoGuide);
        }
        self.scene_plans.save_scene(&plan, index)?;
        Ok(plan)
    }

    /// Removes scene `index`'s motion guide and its files.
    pub fn remove_scene_guide(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, SceneGuideError> {
        let mut plan = self.own_plan(project)?;
        let removed = plan
            .scene_mut(index, SystemTime::now())
            .map_err(SceneError::from)?
            .remove_motion_guide()
            .ok_or(SceneGuideError::NoGuide)?;
        self.scene_plans.save_scene(&plan, index)?;
        let _ = self.files.remove(project, &removed.file);
        let _ = self.files.remove(project, &removed.sheet);
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use bardo_domain::{CostRepository as _, GuideRendererId, JobState};

    use super::*;
    use crate::scenes::tests::{Harness, cast_project, done, wait_done};

    /// A tiny valid guide: one shot of `frames` frames and the ground.
    fn guide(frames: u32, lens: u32) -> String {
        serde_json::json!({
            "format": "bardo.motion-guide/1",
            "fps": 24,
            "shots": [{
                "name": "Wide",
                "frames": frames,
                "camera": [{"at": 0, "position": [0, 1.6, 6], "target": [0, 1, 0], "lens": lens}],
            }],
            "shapes": [{
                "name": "ground", "kind": "box", "group": "ground", "color": "#b6b3a1",
                "keys": [{"at": 0, "position": [0, -0.1, 0], "size": [20, 0.2, 20]}],
            }],
        })
        .to_string()
    }

    fn drawn(videos: bool) -> (Harness, Bardo, bardo_domain::VideoProject) {
        let h = Harness::new();
        if videos {
            *h.clips.video_references.lock().unwrap() = Some(bardo_domain::VideoReferenceLimits {
                shortest_ms: 0,
                longest_ms: 600_000,
            });
        }
        let app = h.start();
        let project = cast_project(&h, &app);
        done(
            &app,
            app.generate_scene_images(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        (h, app, project)
    }

    #[test]
    fn a_scene_offers_a_guide_only_when_its_model_takes_reference_videos() {
        let (_h, app, project) = drawn(false);
        assert_eq!(
            app.scene_guide(project.id, 0).unwrap().offer,
            GuideOffer::None(GuideUnavailable::ModelTakesNone)
        );
        assert!(matches!(
            app.make_scene_guide(project.id, 0, GuideRendererId::Rust, BudgetConsent::Ask),
            Err(SceneGuideError::NotOffered(
                GuideUnavailable::ModelTakesNone
            ))
        ));

        let (_h, app, project) = drawn(true);
        let GuideOffer::Ready {
            renderer, drawable, ..
        } = app.scene_guide(project.id, 0).unwrap().offer
        else {
            panic!("a guide is offered");
        };
        assert_eq!(renderer, Some(GuideRendererId::Rust), "Rust by default");
        assert!(drawable.contains(&GuideRendererId::Rust));
    }

    #[test]
    fn with_both_renderers_off_no_guide_is_offered() {
        let (_h, mut app, project) = drawn(true);
        app.set_guide_renderer_on(GuideRendererId::Rust, false)
            .unwrap();
        app.set_guide_renderer_on(GuideRendererId::Cpp, false)
            .unwrap();
        assert_eq!(
            app.scene_guide(project.id, 0).unwrap().offer,
            GuideOffer::None(GuideUnavailable::RenderersOff)
        );
    }

    #[test]
    fn a_guide_is_written_retried_once_drawn_checked_and_waits_for_approval() {
        let (h, app, project) = drawn(true);
        let asked = h.text.requests.lock().unwrap().len();
        h.answer("Here it is: {\"format\": \"bardo.motion-guide/1\"}".into());
        h.answer(format!("```json\n{}\n```", guide(4, 35)));
        h.answer(
            serde_json::json!({"fits": false, "note": "the lens is too wide",
                               "guide": guide(4, 50)})
            .to_string(),
        );
        let job = app
            .make_scene_guide(project.id, 0, GuideRendererId::Rust, BudgetConsent::Ask)
            .unwrap();
        done(&app, job);

        let requests: Vec<TextRequest> = h.text.requests.lock().unwrap()[asked..].to_vec();
        assert_eq!(requests.len(), 3, "write, retry, check");
        assert_eq!(requests[0].instructions, MOTION_GUIDE_PROMPT);
        assert!(requests[0].prompt.contains("<scene>"));
        assert!(requests[1].prompt.contains("The check said:"));
        assert_eq!(requests[2].images.len(), 1, "the contact sheet");
        assert_eq!(requests[2].images[0].format, ImageFormat::Png);

        let view = app.scene_guide(project.id, 0).unwrap();
        let saved = view.guide.unwrap();
        assert!(!saved.approved, "a new guide waits for approval");
        assert_eq!(saved.renderer, "rust");
        assert_eq!(saved.check, "the lens is too wide");
        assert!(saved.guide.contains("50"), "the check's fix was drawn");
        assert!(h.files.exists(project.id, &saved.file));
        assert!(h.files.exists(project.id, &saved.sheet));
        // The view says the sheet's size, so its place is held at the
        // sheet's shape: the PNG's own width and height.
        let png = h.files.read(project.id, &saved.sheet).unwrap();
        let side = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        assert_eq!(view.sheet_size, Some((side(16), side(20))));
        assert!(
            !h.files.exists(project.id, &format!("guide-{job}-1.mp4")),
            "the first drawing went"
        );
        let costs =
            h.db.recent_costs(app.profile().id, CostPurpose::MotionGuide, 10)
                .unwrap();
        assert_eq!(costs.len(), 3);

        let plan = app.approve_scene_guide(project.id, 0).unwrap();
        assert!(plan.scenes()[0].approved_guide().is_some());
        // A camera change since needs the guide approved again.
        let plan = app
            .edit_scene_camera(project.id, 0, bardo_domain::CameraField::Lens, "85 mm")
            .unwrap();
        assert!(plan.scenes()[0].approved_guide().is_none());

        app.remove_scene_guide(project.id, 0).unwrap();
        assert!(!h.files.exists(project.id, &saved.file));
        assert!(app.scene_guide(project.id, 0).unwrap().guide.is_none());
    }

    #[test]
    fn two_invalid_answers_fail_the_guide_and_draw_nothing() {
        let (h, app, project) = drawn(true);
        h.answer("no guide".into());
        h.answer("{\"format\": \"bardo.motion-guide/1\"}".into());
        let job = app
            .make_scene_guide(project.id, 0, GuideRendererId::Rust, BudgetConsent::Ask)
            .unwrap();
        let job = wait_done(&app, job);
        assert_eq!(job.state(), JobState::Failed);
        assert!(
            job.failure()
                .unwrap()
                .detail
                .contains("no valid motion guide"),
            "{:?}",
            job.failure()
        );
        assert!(app.scene_guide(project.id, 0).unwrap().guide.is_none());
    }

    #[test]
    fn a_renderer_that_is_off_or_not_here_draws_nothing() {
        let (_h, mut app, project) = drawn(true);
        app.set_guide_renderer_on(GuideRendererId::Cpp, false)
            .unwrap();
        assert!(matches!(
            app.make_scene_guide(project.id, 0, GuideRendererId::Cpp, BudgetConsent::Ask),
            Err(SceneGuideError::RendererOff(GuideRendererId::Cpp))
        ));
    }

    /// Draws an approved guide of `lens` for scene 0, as the user would.
    fn approved_guide(h: &Harness, app: &Bardo, project: VideoProjectId, lens: u32) -> SceneGuide {
        h.answer(guide(4, lens));
        h.answer(serde_json::json!({"fits": true, "note": "", "guide": ""}).to_string());
        let job = app
            .make_scene_guide(project, 0, GuideRendererId::Rust, BudgetConsent::Ask)
            .unwrap();
        done(app, job);
        app.approve_scene_guide(project, 0).unwrap();
        app.scene_guide(project, 0).unwrap().guide.unwrap()
    }

    #[test]
    fn a_changed_guide_is_written_from_the_scene_s_drawn_again_and_waits_for_approval() {
        let (h, app, project) = drawn(true);
        let first = approved_guide(&h, &app, project.id, 35);
        assert!(first.approved);
        assert!(first.job.is_some(), "the guide knows the job that wrote it");

        let asked = h.text.requests.lock().unwrap().len();
        // The first answer is invalid: retried once, as a new guide is.
        h.answer("not a guide".into());
        h.answer(guide(4, 85));
        h.answer(serde_json::json!({"fits": true, "note": "", "guide": ""}).to_string());
        let job = app
            .change_scene_guide(project.id, 0, "Use a long lens, 85 mm.", BudgetConsent::Ask)
            .unwrap();
        done(&app, job);

        let requests: Vec<TextRequest> = h.text.requests.lock().unwrap()[asked..].to_vec();
        assert_eq!(requests.len(), 3, "write, retry, check");
        assert!(
            requests[0].prompt.contains(&first.guide),
            "the guide as it was"
        );
        assert!(
            requests[0]
                .prompt
                .contains("<change>\nUse a long lens, 85 mm.\n</change>")
        );
        assert!(requests[1].prompt.contains("The check said:"));
        let changed = app.scene_guide(project.id, 0).unwrap().guide.unwrap();
        assert!(!changed.approved, "a changed guide needs approval again");
        assert_eq!(
            changed.renderer, first.renderer,
            "drawn by the same renderer"
        );
        assert_eq!(changed.job, Some(job.to_string()));
        assert_ne!(changed.fingerprint(), first.fingerprint());
        assert!(
            !h.files.exists(project.id, &first.file),
            "the old drawing went"
        );
    }

    #[test]
    fn a_scene_without_a_guide_has_none_to_change() {
        let (_h, app, project) = drawn(true);
        assert!(matches!(
            app.change_scene_guide(project.id, 0, "slower", BudgetConsent::Ask),
            Err(SceneGuideError::NoGuide)
        ));
    }
}
