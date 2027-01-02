//! What the user does with a custom scene, and what the Scenes stage knows
//! of a video's.

use std::path::PathBuf;
use std::time::SystemTime;

use bardo_domain::{
    ChangeNote, ChangeOf, CustomError, CustomScene, CustomState, Job, JobId, JobKind, NoSuchScene,
    Provider, RepositoryError, Scene, ScenePlan, SceneSubject, SeenHow, SubjectError, TextModelRef,
    TextProvider, ValueFlag, VideoProject, VideoProjectId, WritingMade, check_page_numbers,
};

use super::cost::{WritingCalls, writing_calls};
use super::kind::CodeKind;
use super::writing::{Order, SceneOrder, WritingPayload, change_sent, orders_left};
use super::{Wanted, next_calls, scene_calls, to_film};
use crate::blender_room::NotReady;
use crate::costs::{BudgetConsent, PlannedCall, SpendEstimate};
use crate::production::StepMakes;
use crate::scenes::to_json;
use crate::text_choice::{offered, writing_now};
use crate::{Bardo, KeyState, SceneError};

/// Why something of a custom scene was not done.
#[derive(Debug, thiserror::Error)]
pub enum CustomSceneError {
    /// An ad has no custom scenes.
    #[error("an ad has no custom scenes")]
    InAnAd,
    #[error(transparent)]
    Subject(#[from] SubjectError),
    /// There is nothing of that kind to do it with: no subject, no page,
    /// no writing that stopped.
    #[error("the scene has nothing to do it with")]
    Nothing,
    /// Its page was made by a newer Bardo.
    #[error("the scene was made by a newer Bardo")]
    Newer,
    /// The model *Scene writing* names is no longer offered.
    #[error("the model of {0} picked for scene writing is no longer offered")]
    WriterGone(TextProvider),
    /// The model that writes scenes has no key: not the one that draws them.
    #[error("no key saved for {0}, which writes the scenes")]
    NoWriterKey(TextProvider),
    /// Its frames are drawn by a Blender, and none that passed its test
    /// can.
    #[error("no Blender that passed its test can draw")]
    NotReady(NotReady),
    /// Blender draws a clip, for minutes or hours: a writing would wait for
    /// it with everything else of the scenes held.
    #[error("Blender is drawing a clip")]
    Drawing,
    #[error(transparent)]
    Scene(#[from] SceneError),
}

impl From<RepositoryError> for CustomSceneError {
    fn from(error: RepositoryError) -> Self {
        Self::Scene(SceneError::Repository(error))
    }
}

impl From<NoSuchScene> for CustomSceneError {
    fn from(error: NoSuchScene) -> Self {
        Self::Scene(SceneError::SceneNotFound(error))
    }
}

impl From<CustomError> for CustomSceneError {
    fn from(error: CustomError) -> Self {
        match error {
            CustomError::NoSuchScene(index) => NoSuchScene(index).into(),
            CustomError::NoSubject => Self::Nothing,
            CustomError::Newer => Self::Newer,
        }
    }
}

/// A writing the user asks for, of one scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomOrder {
    /// *Write it*, or *Write from scratch*.
    Write,
    /// *Go on*, with what is left of the estimate.
    GoOn,
    /// *Ask for a change*.
    Change { of: ChangeOf, note: String },
}

/// What a writing costs, as every place says it: *About US$ 0.32, at most
/// US$ 0.50*.
#[derive(Debug, Clone, PartialEq)]
pub struct WritingEstimate {
    pub usual: SpendEstimate,
    /// The highest, by provider, with the budgets it would reach.
    pub most: SpendEstimate,
    /// How many of its scenes lost an answer, and may be charged twice for
    /// it.
    pub lost: usize,
}

/// Where one custom scene stands.
#[derive(Debug, Clone, PartialEq)]
pub struct CustomSceneView {
    pub state: CustomState,
    /// Why the Scenes stage and the render wait for it, when they do.
    pub hold: Option<CustomHold>,
    /// Whether the job at work now writes it, or will.
    pub being_written: bool,
    /// The value check's flags on the numbers of its page in use, by their
    /// place in it.
    pub flags: Vec<(usize, ValueFlag)>,
    /// What *Write it* or *Go on* costs, when one of them is there.
    pub estimate: Option<WritingEstimate>,
    /// Its page was laid out for another frame than the video's: its clip
    /// plays whole, with bars.
    pub other_frame: bool,
    /// Its page names other typefaces than the video's graphics now.
    pub other_faces: bool,
    /// The texts of its page are in another language than the video's.
    pub other_language: bool,
}

/// The change the latest writing job of a video was sent with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeSent {
    pub job: JobId,
    /// The scene it is of, by its place in the plan.
    pub scene: usize,
    pub note: String,
    pub went: ChangeWent,
}

/// What came of a change that was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeWent {
    /// Its job has not reached it yet.
    Waiting,
    /// The scene has it, however its writing ends.
    Used,
    /// Its job stopped before it: the words are the user's again.
    Unused,
}

/// Where the writing of one scene's code stands.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneWritingView {
    /// Whether the job at work now writes it, or will.
    pub being_written: bool,
    /// What *Write it* or *Go on* costs, when one of them is there.
    pub estimate: Option<WritingEstimate>,
}

/// What the Scenes stage knows of the writing of one kind of scene code.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WritingsView {
    /// What writing one scene from its subject costs, and changing one:
    /// `None` in an ad, which has none, and with no plan.
    pub whole: Option<WritingEstimate>,
    pub change: Option<WritingEstimate>,
    /// Who checks the frames, when it is another model than the writer.
    pub checker: Option<TextModelRef>,
    /// Each scene's, by its place in the plan: empty for those that keep
    /// nothing of this kind.
    pub scenes: Vec<SceneWritingView>,
    /// The scenes *To write* and those that stopped, and what writing them
    /// all costs, when there is one.
    pub to_write: Vec<usize>,
    pub estimate: Option<WritingEstimate>,
    /// The latest writing job of the video.
    pub writing: Option<Job>,
    /// The change `writing` was sent with, when it is of this plan.
    pub change_sent: Option<ChangeSent>,
}

impl WritingsView {
    /// Whether a job writes a scene now, or will.
    pub fn is_busy(&self) -> bool {
        (self.writing.as_ref()).is_some_and(|job| job.state().is_active())
    }

    pub fn scene(&self, index: usize) -> Option<&SceneWritingView> {
        self.scenes.get(index)
    }
}

/// What the Scenes stage knows of its custom scenes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CustomScenesView {
    /// What writing one scene from its subject costs, and changing one:
    /// `None` in an ad, which has none, and with no plan.
    pub whole: Option<WritingEstimate>,
    pub change: Option<WritingEstimate>,
    /// Who checks the frames, when it is another model than the writer.
    pub checker: Option<TextModelRef>,
    /// Each scene's, by its place in the plan; `None` for another kind,
    /// unless a change of its page stopped or waits for review there.
    pub scenes: Vec<Option<CustomSceneView>>,
    /// The scenes *Write custom scenes (n)* writes: those *To write* and
    /// those that stopped.
    pub to_write: Vec<usize>,
    /// What it costs, when there is one.
    pub estimate: Option<WritingEstimate>,
    /// The latest writing job of the video, and its latest filming job.
    pub writing: Option<Job>,
    /// The change `writing` was sent with, when it is of this plan.
    pub change_sent: Option<ChangeSent>,
    pub filming: Option<Job>,
}

impl CustomScenesView {
    /// How many scenes hold the stage, by why.
    pub fn holds(&self) -> CustomHolds {
        CustomHolds::of(self.scenes.iter().flatten().filter_map(|scene| scene.hold))
    }

    /// Scene `index`, while it is custom or a change of its page waits.
    pub fn scene(&self, index: usize) -> Option<&CustomSceneView> {
        self.scenes.get(index)?.as_ref()
    }

    /// Whether a job writes or films a scene now, or will.
    pub fn is_busy(&self) -> bool {
        [&self.writing, &self.filming]
            .into_iter()
            .flatten()
            .any(|job| job.state().is_active())
    }

    /// How many numbers the value check flags, in every scene.
    pub fn flagged(&self) -> usize {
        self.scenes
            .iter()
            .flatten()
            .map(|scene| scene.flags.len())
            .sum()
    }
}

/// How many scenes of `scenes` lost an answer.
fn lost<'a>(kind: CodeKind, scenes: impl IntoIterator<Item = &'a Scene>) -> usize {
    scenes
        .into_iter()
        .filter_map(|scene| kind.record(scene)?.writing())
        .filter(|writing| writing.lost_an_answer())
        .count()
}

impl Bardo {
    /// Whether another model than the writer of scenes checks them, for
    /// the video this thread works for.
    pub(crate) fn scenes_checked_apart(&self) -> bool {
        let _scenes = self.claude_route.choice.writing_scenes();
        self.claude_route.choice.checks_apart()
    }

    fn writing_estimate(
        &self,
        project: VideoProjectId,
        calls: &WritingCalls,
        lost: usize,
    ) -> Result<WritingEstimate, RepositoryError> {
        let payer = self.payer_of(project)?;
        Ok(WritingEstimate {
            usual: self.estimate_for(payer, &calls.usual)?,
            most: self.estimate_for(payer, &calls.most)?,
            lost,
        })
    }

    /// Whether *Scene writing* and who checks its frames can answer now
    /// with the keys of `project`'s payer: said before anything is sent.
    pub(crate) fn scene_writing_ready(
        &self,
        project: VideoProjectId,
        calls: &[PlannedCall],
    ) -> Result<(), CustomSceneError> {
        let payer = self.payer_of(project)?;
        let _scenes = self.claude_route.choice.writing_scenes();
        if let Some(model) = writing_now()
            && offered(&model).is_none()
        {
            return Err(CustomSceneError::WriterGone(model.provider()));
        }
        if self.key_state_for(payer, Provider::Claude) == KeyState::NotSet {
            return Err(CustomSceneError::NoWriterKey(
                self.claude_route.choice.text(),
            ));
        }
        self.checks_ready(payer, calls)
            .map_err(SceneError::from)
            .map_err(Into::into)
    }

    /// The latest job of `kind` of `video`: the one at work, when there is
    /// one.
    pub(crate) fn latest_job(&self, kind: JobKind, video: VideoProjectId) -> Option<Job> {
        let of_video = |job: &&Job| {
            job.kind() == kind
                && crate::video_models::video_of_payload(job.payload()) == Some(video)
        };
        let jobs = self.jobs();
        jobs.iter()
            .rev()
            .filter(of_video)
            .find(|job| job.state().is_active())
            .or_else(|| jobs.iter().rev().find(of_video))
            .cloned()
    }

    /// What the Scenes stage knows of the writing of `plan`'s scenes of
    /// `kind`. For a video that may have them.
    pub(crate) fn writings_view(
        &self,
        kind: CodeKind,
        video: &VideoProject,
        plan: &ScenePlan,
    ) -> Result<WritingsView, RepositoryError> {
        let _writing = self.writing_for(video.id);
        let apart = self.scenes_checked_apart();
        let one = |changes| {
            self.writing_estimate(video.id, &writing_calls(kind, None, changes, apart), 0)
                .map(Some)
        };
        let offered = WritingsView {
            whole: one(false)?,
            change: one(true)?,
            checker: apart.then(|| self.scene_checker()).flatten(),
            ..WritingsView::default()
        };
        if !(plan.scenes().iter()).any(|scene| kind.record(scene).is_some()) {
            return Ok(offered);
        }
        let writing = self.latest_job(kind.job(), video.id);
        let being_written: Vec<usize> = writing
            .as_ref()
            .filter(|job| self.at_work(job))
            .and_then(|job| orders_left(job.payload(), job.checkpoint()))
            .unwrap_or_default()
            .into_iter()
            .map(|order| order.scene)
            .collect();
        let change_sent = writing.as_ref().and_then(|job| {
            let payload: WritingPayload = serde_json::from_str(job.payload()).ok()?;
            let ours = payload.plan == plan.id.to_string();
            let (scene, note, used) = change_sent(&payload, job).filter(|_| ours)?;
            let went = match used {
                true => ChangeWent::Used,
                false if self.at_work(job) => ChangeWent::Waiting,
                false => ChangeWent::Unused,
            };
            Some(ChangeSent {
                job: job.id(),
                scene,
                note,
                went,
            })
        });
        let scenes = plan
            .scenes()
            .iter()
            .enumerate()
            .map(|(index, scene)| {
                // A change of it may have stopped while the scene shows
                // something else.
                let stopped = || {
                    let writing = kind.record(scene)?.writing()?;
                    let changes = writing.change().is_some();
                    changes.then(|| writing_calls(kind, Some(writing), changes, apart))
                };
                let shown = kind.is_shown(scene).then(|| scene_calls(scene, apart));
                let estimate = shown
                    .flatten()
                    .or_else(stopped)
                    .map(|calls| self.writing_estimate(video.id, &calls, lost(kind, [scene])))
                    .transpose()?;
                Ok(SceneWritingView {
                    being_written: being_written.contains(&index),
                    estimate,
                })
            })
            .collect::<Result<Vec<_>, RepositoryError>>()?;
        let to_write = self.scenes_to_write(kind, plan, true);
        // One that starts over sends no lost call again.
        let resent = |scenes: &[&Scene]| {
            let goes_on = |scene: &&Scene| {
                kind.record(scene)
                    .is_some_and(|record| !record.starts_over())
            };
            lost(kind, scenes.iter().copied().filter(goes_on))
        };
        let estimate = match to_write.is_empty() {
            true => None,
            false => {
                let of: Vec<&Scene> = to_write.iter().map(|&i| &plan.scenes()[i]).collect();
                Some(self.writing_estimate(video.id, &calls_of(&of, apart), resent(&of))?)
            }
        };
        Ok(WritingsView {
            scenes,
            to_write,
            estimate,
            writing,
            change_sent,
            ..offered
        })
    }

    /// What the Scenes stage knows of `plan`'s custom scenes.
    pub(crate) fn custom_scenes_view(
        &self,
        video: &VideoProject,
        plan: Option<&ScenePlan>,
    ) -> Result<CustomScenesView, RepositoryError> {
        let Some(plan) = plan.filter(|_| !video.is_ad()) else {
            return Ok(CustomScenesView::default());
        };
        let WritingsView {
            whole,
            change,
            checker,
            scenes: writings,
            to_write,
            estimate,
            writing,
            change_sent,
        } = self.writings_view(CodeKind::Page, video, plan)?;
        let offered = CustomScenesView {
            whole,
            change,
            checker,
            to_write,
            estimate,
            writing,
            change_sent,
            ..CustomScenesView::default()
        };
        if !plan.scenes().iter().any(|scene| scene.custom().is_some()) {
            return Ok(offered);
        }
        let facts = self.custom.facts_of(video.clone())?;
        let aspect = self.video_format(video)?.aspect();
        let narration = self.narrations.narration(video.id)?;
        let dossier = self.dossiers.dossier(video.id)?;
        let mut writings = writings.into_iter();
        let scenes = plan
            .scenes()
            .iter()
            .map(|scene| {
                let writing = writings.next().unwrap_or_default();
                let wanted = Wanted::of(scene, narration.as_ref(), facts.colours);
                let state = scene.custom_state(&wanted.wants());
                let aside = scene.custom_scene().and_then(CustomScene::aside);
                let state = state.or(aside)?;
                // What another kind of scene shows is not its page.
                let used = scene
                    .custom_scene()
                    .filter(|_| scene.is_custom_scene())
                    .and_then(CustomScene::in_use);
                let flags = match (used, &dossier) {
                    (Some(used), Some(dossier)) => check_page_numbers(
                        &used.numbers,
                        used.language().unwrap_or(facts.language),
                        dossier,
                        facts.language,
                    ),
                    _ => Vec::new(),
                };
                Some(CustomSceneView {
                    state,
                    hold: hold_of(scene, &wanted),
                    being_written: writing.being_written,
                    flags,
                    estimate: writing.estimate,
                    other_frame: used.is_some_and(|used| used.aspect() != aspect),
                    other_faces: used.is_some_and(|used| used.type_pair() != facts.faces),
                    other_language: used.is_some_and(|used| {
                        used.language()
                            .is_some_and(|language| language != facts.language)
                    }),
                })
            })
            .collect();
        Ok(CustomScenesView {
            scenes,
            filming: self.latest_job(JobKind::Filming, video.id),
            ..offered
        })
    }

    /// The scenes of `plan` whose code of `kind` is written next: those *To
    /// write*, and with `stopped` those whose writing stopped.
    pub(crate) fn scenes_to_write(
        &self,
        kind: CodeKind,
        plan: &ScenePlan,
        stopped: bool,
    ) -> Vec<usize> {
        plan.scenes()
            .iter()
            .enumerate()
            .filter(|(_, scene)| kind.is_shown(scene))
            .filter(|(_, scene)| {
                (kind.record(scene)).is_some_and(|record| match record.writing() {
                    Some(_) => stopped,
                    None => !record.has_page(),
                })
            })
            .map(|(index, _)| index)
            .collect()
    }

    /// The scenes of `plan` a run ahead writes next: one kind of code at a
    /// time, a page first, and a script only with a Blender that draws its
    /// frames. It never goes on with a writing that stopped.
    pub(crate) fn written_ahead(&self, plan: &ScenePlan) -> Option<(CodeKind, Vec<usize>)> {
        self.kinds_ahead()
            .map(|kind| (kind, self.scenes_to_write(kind, plan, false)))
            .find(|(_, scenes)| !scenes.is_empty())
    }

    /// The kinds of code a run ahead can write now.
    fn kinds_ahead(&self) -> impl Iterator<Item = CodeKind> {
        let draws = self.blender.may_draw().is_ok();
        (CodeKind::ALL.into_iter()).filter(move |kind| *kind == CodeKind::Page || draws)
    }

    /// Whether Blender draws a clip now, of any video, or is about to.
    pub(crate) fn blender_draws(&self) -> bool {
        (self.jobs().iter()).any(|job| job.kind() == JobKind::ThreeDDrawing && self.at_work(job))
    }

    /// The plan of `project`, while nothing else saves its scenes.
    fn plan_to_change(&self, project: VideoProjectId) -> Result<ScenePlan, CustomSceneError> {
        self.scenes_idle(project)?;
        if self.clips_running(project) {
            return Err(SceneError::Busy.into());
        }
        Ok(self.own_plan(project)?)
    }

    /// Makes scene `index` a custom scene that must show `subject`, free:
    /// what it had stays on it. One that is custom already takes the new
    /// subject for its next writing.
    pub fn set_scene_custom(
        &self,
        project: VideoProjectId,
        index: usize,
        subject: &str,
    ) -> Result<ScenePlan, CustomSceneError> {
        let subject = SceneSubject::new(subject)?;
        self.make_custom(project, index, Some(&subject))
    }

    /// Turns scene `index` custom again, as it was left.
    pub fn turn_custom(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, CustomSceneError> {
        self.make_custom(project, index, None)
    }

    fn make_custom(
        &self,
        project: VideoProjectId,
        index: usize,
        subject: Option<&SceneSubject>,
    ) -> Result<ScenePlan, CustomSceneError> {
        if self.scenes_project(project)?.is_ad() {
            return Err(CustomSceneError::InAnAd);
        }
        let mut plan = self.plan_to_change(project)?;
        let written = made_on(plan.scene(index)?);
        if plan.set_scene_custom(index, subject, SystemTime::now())? {
            self.scene_plans.save_custom_scene(&plan, index)?;
            self.saw_custom(&plan, &written)?;
            self.film_waiting_quietly(project);
        }
        Ok(plan)
    }

    /// Turns custom scene `index` back into what it was before. Its page,
    /// clip and attempt stay on it, and it costs nothing.
    pub fn leave_custom(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, CustomSceneError> {
        let mut plan = self.plan_to_change(project)?;
        let written = made_on(plan.scene(index)?);
        if plan.leave_custom(index, SystemTime::now())? {
            self.scene_plans.save_custom_scene(&plan, index)?;
            self.saw_custom(&plan, &written)?;
            self.compose_waiting_quietly(project);
        }
        Ok(plan)
    }

    /// Writes every custom scene of `project` *To write* and goes on with
    /// every one that stopped, one after the other. Past the video's cap
    /// or a budget, by the highest figure, it needs `consent`.
    pub fn write_custom_scenes(
        &self,
        project: VideoProjectId,
        consent: BudgetConsent,
    ) -> Result<JobId, CustomSceneError> {
        self.write_every_scene(CodeKind::Page, project, consent)
    }

    /// The same for the written 3D scenes.
    pub fn write_three_d_scenes(
        &self,
        project: VideoProjectId,
        consent: BudgetConsent,
    ) -> Result<JobId, CustomSceneError> {
        self.write_every_scene(CodeKind::Script, project, consent)
    }

    fn write_every_scene(
        &self,
        kind: CodeKind,
        project: VideoProjectId,
        consent: BudgetConsent,
    ) -> Result<JobId, CustomSceneError> {
        let plan = self.own_plan(project)?;
        let scenes = self.scenes_to_write(kind, &plan, true);
        self.queue_writing(kind, &plan, orders_of(kind, &plan, &scenes), consent)
    }

    /// Writes what a run ahead writes next ([`Self::written_ahead`]).
    pub(crate) fn write_scenes_ahead(
        &self,
        project: VideoProjectId,
        consent: BudgetConsent,
    ) -> Result<JobId, CustomSceneError> {
        let plan = self.own_plan(project)?;
        let (kind, scenes) = self.written_ahead(&plan).ok_or(CustomSceneError::Nothing)?;
        self.queue_writing(kind, &plan, orders_of(kind, &plan, &scenes), consent)
    }

    /// Does what the user asks of one custom scene.
    pub fn write_custom_scene(
        &self,
        project: VideoProjectId,
        index: usize,
        order: CustomOrder,
        consent: BudgetConsent,
    ) -> Result<JobId, CustomSceneError> {
        self.write_scene(CodeKind::Page, project, index, order, consent)
    }

    /// Does what the user asks of one written 3D scene.
    pub fn write_three_d_scene(
        &self,
        project: VideoProjectId,
        index: usize,
        order: CustomOrder,
        consent: BudgetConsent,
    ) -> Result<JobId, CustomSceneError> {
        self.write_scene(CodeKind::Script, project, index, order, consent)
    }

    fn write_scene(
        &self,
        kind: CodeKind,
        project: VideoProjectId,
        index: usize,
        order: CustomOrder,
        consent: BudgetConsent,
    ) -> Result<JobId, CustomSceneError> {
        let plan = self.own_plan(project)?;
        let order = checked(kind, plan.scene(index)?, order)?;
        let orders = vec![SceneOrder {
            scene: index,
            order,
        }];
        self.queue_writing(kind, &plan, orders, consent)
    }

    /// What `order` on custom scene `index` costs, before the user says so.
    pub fn custom_order_estimate(
        &self,
        project: VideoProjectId,
        index: usize,
        order: &CustomOrder,
    ) -> Result<WritingEstimate, CustomSceneError> {
        self.order_estimate(CodeKind::Page, project, index, order)
    }

    /// What `order` on written 3D scene `index` costs.
    pub fn three_d_order_estimate(
        &self,
        project: VideoProjectId,
        index: usize,
        order: &CustomOrder,
    ) -> Result<WritingEstimate, CustomSceneError> {
        self.order_estimate(CodeKind::Script, project, index, order)
    }

    fn order_estimate(
        &self,
        kind: CodeKind,
        project: VideoProjectId,
        index: usize,
        order: &CustomOrder,
    ) -> Result<WritingEstimate, CustomSceneError> {
        let _writing = self.writing_for(project);
        let plan = self.own_plan(project)?;
        let scene = plan.scene(index)?;
        let apart = self.scenes_checked_apart();
        let writing = match order {
            CustomOrder::GoOn => kind.record(scene).and_then(CustomScene::writing),
            CustomOrder::Write | CustomOrder::Change { .. } => None,
        };
        let changes = match writing {
            Some(writing) => writing.change().is_some(),
            None => matches!(order, CustomOrder::Change { .. }),
        };
        let lost = usize::from(writing.is_some_and(|writing| writing.lost_an_answer()));
        let calls = writing_calls(kind, writing, changes, apart);
        Ok(self.writing_estimate(project, &calls, lost)?)
    }

    fn queue_writing(
        &self,
        kind: CodeKind,
        plan: &ScenePlan,
        orders: Vec<SceneOrder>,
        consent: BudgetConsent,
    ) -> Result<JobId, CustomSceneError> {
        let project = plan.project;
        let _writing = self.writing_for(project);
        let video = self.scenes_project(project)?;
        if video.is_ad() {
            return Err(CustomSceneError::InAnAd);
        }
        if orders.is_empty() {
            return Err(CustomSceneError::Nothing);
        }
        self.scenes_idle(project)?;
        if self.clips_running(project) {
            return Err(SceneError::Busy.into());
        }
        self.scenes_current(plan)?;
        if kind == CodeKind::Script {
            (self.blender.may_draw()).map_err(CustomSceneError::NotReady)?;
            if self.blender_draws() {
                return Err(CustomSceneError::Drawing);
            }
        }
        let calls = self.order_calls(kind, plan, &orders);
        // With its clip alone left to film, nothing is asked of anybody.
        if !calls.is_empty() {
            self.scene_writing_ready(project, &calls)?;
            let makes = StepMakes {
                pages: orders.iter().map(|order| order.scene).collect(),
                ..StepMakes::default()
            };
            self.check_step_budget(project, &calls, &makes, consent)?
                .map_err(SceneError::OverBudget)?;
        }
        let payload = WritingPayload {
            project: project.to_string(),
            plan: plan.id.to_string(),
            aspect: self.video_format(&video)?.aspect().code().to_owned(),
            orders,
            consented: consent == BudgetConsent::Confirmed,
        };
        let job = Job::new(self.profile.id, kind.job(), to_json(&payload));
        Ok(self.jobs.enqueue(job)?)
    }

    /// The most `orders` can pay for.
    fn order_calls(
        &self,
        kind: CodeKind,
        plan: &ScenePlan,
        orders: &[SceneOrder],
    ) -> Vec<PlannedCall> {
        let apart = self.scenes_checked_apart();
        orders
            .iter()
            .filter_map(|order| {
                let scene = plan.scenes().get(order.scene)?;
                order.stands(kind, scene).then_some((order, scene))
            })
            .flat_map(|(order, scene)| {
                let writing = kind
                    .record(scene)
                    .and_then(CustomScene::writing)
                    .filter(|_| order.order == Order::GoOn);
                let changes = match writing {
                    Some(writing) => writing.change().is_some(),
                    None => matches!(order.order, Order::Change { .. }),
                };
                writing_calls(kind, writing, changes, apart).most
            })
            .collect()
    }

    /// The calls a writing job still has to pay for when it runs again.
    pub(crate) fn writing_calls_left(
        &self,
        job: &Job,
    ) -> Option<(VideoProjectId, Vec<PlannedCall>, StepMakes)> {
        let kind = CodeKind::of_job(job.kind())?;
        let project = crate::video_models::video_of_payload(job.payload())?;
        let plan = self.plan_of_writing(job, project)?;
        let orders = orders_left(job.payload(), job.checkpoint())?;
        let calls = self.order_calls(kind, &plan, &orders);
        let makes = StepMakes {
            pages: orders.iter().map(|order| order.scene).collect(),
            ..StepMakes::default()
        };
        (!calls.is_empty()).then_some((project, calls, makes))
    }

    /// Whether running `job` again would send again a call whose answer
    /// was lost: only the user's *Go on*, which says so, does.
    pub(crate) fn writing_lost_an_answer(&self, job: &Job, project: VideoProjectId) -> bool {
        let Some(kind) = CodeKind::of_job(job.kind()) else {
            return false;
        };
        let plan = self.plan_of_writing(job, project);
        let left = orders_left(job.payload(), job.checkpoint()).unwrap_or_default();
        plan.is_some_and(|plan| {
            left.iter().any(|order| {
                plan.scenes()
                    .get(order.scene)
                    .is_some_and(|scene| order.stands(kind, scene) && lost(kind, [scene]) > 0)
            })
        })
    }

    /// The plan `job` writes scenes of, while running it again would: it
    /// is still the video's, on the narration there is.
    fn plan_of_writing(&self, job: &Job, project: VideoProjectId) -> Option<ScenePlan> {
        let payload: WritingPayload = serde_json::from_str(job.payload()).ok()?;
        let plan = self.scene_plans.scene_plan(project).ok().flatten()?;
        let narration = self.narrations.narration(project).ok().flatten();
        (plan.id.to_string() == payload.plan && !plan.is_stale(narration.as_ref())).then_some(plan)
    }

    /// Queues what is left of a writing `job` again with the user's yes to
    /// its highest figure, which the job itself was not started with.
    /// `None` for any other job, and for one that has that yes.
    pub(crate) fn retry_agreed_writing(&self, job: &Job) -> Option<Result<(), RepositoryError>> {
        let kind = CodeKind::of_job(job.kind())?;
        let payload: WritingPayload = serde_json::from_str(job.payload()).ok()?;
        if payload.consented {
            return None;
        }
        let payload = WritingPayload {
            orders: orders_left(job.payload(), job.checkpoint())?,
            consented: true,
            ..payload
        };
        let again = Job::new(self.profile.id, kind.job(), to_json(&payload));
        Some(self.jobs.enqueue(again).map(|_| ()))
    }

    /// The user did something with a scene: they looked at what writings
    /// left on it, `written`, and at the plan.
    fn saw_custom(&self, plan: &ScenePlan, written: &[WritingMade]) -> Result<(), RepositoryError> {
        self.saw_plan(plan)?;
        for made in written {
            self.saw_written(plan.project, made, SeenHow::Edited)?;
        }
        Ok(())
    }

    /// The user made scene `index` of `plan` another kind: they looked at
    /// the plan, and at what a writing or a drawing left on the scene.
    pub(crate) fn saw_scene(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError> {
        self.saw_drawn(plan, index)?;
        let written = plan.scenes().get(index).map(made_on).unwrap_or_default();
        self.saw_custom(plan, &written)
    }

    /// Changes what scene `index` keeps as a custom scene, and removes the
    /// files that go.
    fn change_custom(
        &self,
        project: VideoProjectId,
        index: usize,
        change: impl FnOnce(&mut ScenePlan) -> Result<Vec<String>, CustomSceneError>,
    ) -> Result<ScenePlan, CustomSceneError> {
        let mut plan = self.plan_to_change(project)?;
        if plan
            .scene(index)?
            .custom()
            .is_some_and(|kept| kept.scene().is_none())
        {
            return Err(CustomSceneError::Newer);
        }
        let written = made_on(plan.scene(index)?);
        let gone = change(&mut plan)?;
        self.scene_plans.save_custom_scene(&plan, index)?;
        self.saw_custom(&plan, &written)?;
        self.custom.remove(project, gone);
        self.film_waiting_quietly(project);
        Ok(plan)
    }

    /// *Discard the change*, of a writing that stopped: a scene with no
    /// page of its own goes back to what it was.
    pub fn discard_writing(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, CustomSceneError> {
        self.change_custom(project, index, |plan| {
            let custom = kept(plan, index)?;
            custom.drop_writing().ok_or(CustomSceneError::Nothing)?;
            if !custom.has_page() {
                plan.leave_custom(index, SystemTime::now())?;
            }
            Ok(Vec::new())
        })
    }

    /// *Use new*. On a scene that is another kind now, it turns custom.
    pub fn use_new_page(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, CustomSceneError> {
        self.change_custom(project, index, |plan| {
            let gone = kept(plan, index)?
                .use_waiting()
                .ok_or(CustomSceneError::Nothing)?;
            plan.set_scene_custom(index, None, SystemTime::now())?;
            Ok(gone)
        })
    }

    /// *Keep current*.
    pub fn keep_current_page(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, CustomSceneError> {
        self.change_custom(project, index, |plan| {
            kept(plan, index)?
                .keep_current()
                .ok_or(CustomSceneError::Nothing)
        })
    }

    /// *Use it anyway*: the attempt's page is the scene's, and it is
    /// filmed.
    pub fn use_attempt(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, CustomSceneError> {
        self.change_custom(project, index, |plan| {
            let gone = kept(plan, index)?
                .use_attempt()
                .ok_or(CustomSceneError::Nothing)?;
            plan.set_scene_custom(index, None, SystemTime::now())?;
            Ok(gone)
        })
    }

    /// *Discard*, an attempt.
    pub fn discard_attempt(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, CustomSceneError> {
        self.change_custom(project, index, |plan| {
            Ok(kept(plan, index)?.discard_attempt())
        })
    }

    /// *Film it with the new words*.
    pub fn film_with_new_words(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, CustomSceneError> {
        let narration = self.narrations.narration(project)?;
        self.change_custom(project, index, |plan| {
            let words = crate::composed_scenes::scene_words(narration.as_ref(), plan.scene(index)?);
            match kept(plan, index)?.film_with_new_words(&words) {
                true => Ok(Vec::new()),
                false => Err(CustomSceneError::Nothing),
            }
        })
    }

    /// *Keep this clip*: it is taken as it is for what the scene wants
    /// now.
    pub fn keep_custom_clip(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, CustomSceneError> {
        let video = self.scenes_project(project)?;
        let facts = self.custom.facts_of(video)?;
        let narration = self.narrations.narration(project)?;
        self.change_custom(project, index, |plan| {
            let wanted = Wanted::of(plan.scene(index)?, narration.as_ref(), facts.colours);
            match kept(plan, index)?.keep_clip(&wanted.wants()) {
                true => Ok(Vec::new()),
                false => Err(CustomSceneError::Nothing),
            }
        })
    }

    /// *Film now*: free. Scene `index` is tried though it would not film
    /// before.
    pub fn film_now(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<JobId, CustomSceneError> {
        let plan = self.plan_to_change(project)?;
        plan.scene(index)?;
        self.scenes_current(&plan)?;
        self.film_waiting(project, &[index])?
            .ok_or(CustomSceneError::Nothing)
    }

    /// *Film now (n)*: every scene of `project` that waits for its clip,
    /// those that would not film before included.
    pub fn film_all_now(&self, project: VideoProjectId) -> Result<JobId, CustomSceneError> {
        let plan = self.plan_to_change(project)?;
        self.scenes_current(&plan)?;
        let scenes = self.scenes_not_filmed(&self.scenes_project(project)?, &plan)?;
        self.film_waiting(project, &scenes)?
            .ok_or(CustomSceneError::Nothing)
    }

    /// Where the frames of scene `index`'s attempt are, in order.
    pub fn attempt_frames(&self, project: VideoProjectId, scene: &Scene) -> Vec<PathBuf> {
        scene
            .custom_scene()
            .and_then(CustomScene::attempt)
            .map(|attempt| {
                attempt
                    .frames
                    .iter()
                    .map(|frame| self.files.path(project, &frame.file))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The calls that write what `plan` still waits for, as they usually
    /// go: a whole writing for a scene *To write*, and what is left of one
    /// that stopped.
    pub(crate) fn custom_calls_ahead(
        &self,
        project: VideoProjectId,
        plan: &ScenePlan,
        but: &[usize],
    ) -> Vec<PlannedCall> {
        let _writing = self.writing_for(project);
        let left = (plan.scenes().iter().enumerate())
            .filter(|(index, _)| !but.contains(index))
            .map(|(_, scene)| scene);
        super::usual_calls(left, self.scenes_checked_apart())
    }

    /// The most that writing the scenes of `project` *To write* pays for:
    /// what a run ahead writes.
    pub(crate) fn most_custom_calls(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<PlannedCall>, RepositoryError> {
        let _writing = self.writing_for(project);
        let Some(plan) = self.scene_plans.scene_plan(project)? else {
            return Ok(Vec::new());
        };
        // Every kind, though it writes one after the other.
        Ok(self
            .kinds_ahead()
            .flat_map(|kind| {
                let scenes = self.scenes_to_write(kind, &plan, false);
                self.order_calls(kind, &plan, &orders_of(kind, &plan, &scenes))
            })
            .collect())
    }

    /// What writing every scene of `plan` that waits for it costs as it
    /// usually goes, whatever its kind.
    pub(crate) fn every_writing_estimate(
        &self,
        plan: &ScenePlan,
    ) -> Result<Option<SpendEstimate>, RepositoryError> {
        let _writing = self.writing_for(plan.project);
        let scenes: Vec<&Scene> = (CodeKind::ALL.into_iter())
            .flat_map(|kind| self.scenes_to_write(kind, plan, true))
            .map(|index| &plan.scenes()[index])
            .collect();
        if scenes.is_empty() {
            return Ok(None);
        }
        let calls = calls_of(&scenes, self.scenes_checked_apart());
        self.estimate_for(self.payer_of(plan.project)?, &calls.usual)
            .map(Some)
    }

    /// The custom scenes of `project` that hold its render, by why.
    pub(crate) fn custom_holds(
        &self,
        project: VideoProjectId,
    ) -> Result<CustomHolds, RepositoryError> {
        let holding = self.custom_scenes_holding(project)?;
        Ok(CustomHolds::of(holding.into_iter().map(|(_, hold)| hold)))
    }

    /// The custom scenes (from 0) of `project` that hold its render, each
    /// with why.
    pub(crate) fn custom_scenes_holding(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<(usize, CustomHold)>, RepositoryError> {
        let Some(plan) = self.scene_plans.scene_plan(project)? else {
            return Ok(Vec::new());
        };
        if !plan.scenes().iter().any(|scene| scene.is_custom_scene()) {
            return Ok(Vec::new());
        }
        let Some(facts) = self.custom.facts(project)? else {
            return Ok(Vec::new());
        };
        let narration = self.narrations.narration(project)?;
        Ok((plan.scenes().iter().enumerate())
            .filter_map(|(index, scene)| {
                let wanted = Wanted::of(scene, narration.as_ref(), facts.colours);
                Some((index, hold_of(scene, &wanted)?))
            })
            .collect())
    }

    /// The scenes of `plan` to film, in a video whose jobs are over, those
    /// that would not film before included.
    pub(crate) fn scenes_not_filmed(
        &self,
        video: &VideoProject,
        plan: &ScenePlan,
    ) -> Result<Vec<usize>, RepositoryError> {
        let facts = self.custom.facts_of(video.clone())?;
        let narration = self.narrations.narration(video.id)?;
        Ok((plan.scenes().iter().enumerate())
            .filter(|(_, scene)| {
                let wanted = Wanted::of(scene, narration.as_ref(), facts.colours);
                matches!(
                    hold_of(scene, &wanted),
                    Some(CustomHold::ToFilm | CustomHold::NotFilmed)
                )
            })
            .map(|(index, _)| index)
            .collect())
    }

    /// How many numbers of `project`'s custom scenes the value check
    /// flags.
    pub(crate) fn flagged_numbers(
        &self,
        video: &VideoProject,
        plan: &ScenePlan,
    ) -> Result<usize, RepositoryError> {
        if video.is_ad() || !plan.scenes().iter().any(Scene::is_custom_scene) {
            return Ok(0);
        }
        let Some(dossier) = self.dossiers.dossier(video.id)? else {
            return Ok(0);
        };
        let language = self.custom.facts_of(video.clone())?.language;
        Ok((plan.scenes().iter())
            .filter(|scene| scene.is_custom_scene())
            .filter_map(|scene| scene.custom_scene()?.in_use())
            .map(|used| {
                let page = used.language().unwrap_or(language);
                check_page_numbers(&used.numbers, page, &dossier, language).len()
            })
            .sum())
    }
}

/// Why a custom scene holds its video's Scenes stage and the render.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomHold {
    ToWrite,
    /// Its writing stopped, and it has no page to stay with.
    Stopped,
    WordsChanged,
    /// Bardo films it by itself, for free.
    ToFilm,
    /// It would not film: *Film now* or *Keep this clip*.
    NotFilmed,
}

fn hold_of(scene: &Scene, wanted: &Wanted) -> Option<CustomHold> {
    let has_page = scene.custom_scene().is_some_and(CustomScene::has_page);
    let state = scene.custom_state(&wanted.wants())?;
    match state.holds(has_page).then_some(state)? {
        CustomState::ToWrite => Some(CustomHold::ToWrite),
        CustomState::Stopped => Some(CustomHold::Stopped),
        CustomState::WordsChanged => Some(CustomHold::WordsChanged),
        CustomState::ToFilm => Some(match to_film(scene, wanted, false) {
            Some(_) => CustomHold::ToFilm,
            None => CustomHold::NotFilmed,
        }),
        CustomState::Review | CustomState::Ready | CustomState::Newer => None,
    }
}

/// How many custom scenes hold a video's Scenes stage and its render, by
/// why.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CustomHolds {
    pub to_write: usize,
    /// Stopped with no page to stay with.
    pub stopped: usize,
    pub words_changed: usize,
    /// Filmed by itself, for free.
    pub to_film: usize,
    /// It would not film: *Film now* or *Keep this clip*.
    pub not_filmed: usize,
}

impl CustomHolds {
    pub(crate) fn of(holds: impl IntoIterator<Item = CustomHold>) -> Self {
        let mut all = Self::default();
        for hold in holds {
            *match hold {
                CustomHold::ToWrite => &mut all.to_write,
                CustomHold::Stopped => &mut all.stopped,
                CustomHold::WordsChanged => &mut all.words_changed,
                CustomHold::ToFilm => &mut all.to_film,
                CustomHold::NotFilmed => &mut all.not_filmed,
            } += 1;
        }
        all
    }

    pub fn all(self) -> usize {
        self.to_write + self.stopped + self.words_changed + self.to_film + self.not_filmed
    }
}

/// What writings left on `scene`.
fn made_on(scene: &Scene) -> Vec<WritingMade> {
    (scene.custom_scene().into_iter())
        .flat_map(CustomScene::made)
        .copied()
        .collect()
}

/// What scene `index` keeps as a custom scene, to change.
fn kept(plan: &mut ScenePlan, index: usize) -> Result<&mut CustomScene, CustomSceneError> {
    plan.scene_mut(index, SystemTime::now())?
        .custom_scene_mut()
        .ok_or(CustomSceneError::Nothing)
}

/// `order` on `scene`, once the scene has what it needs.
fn checked(kind: CodeKind, scene: &Scene, order: CustomOrder) -> Result<Order, CustomSceneError> {
    if kind.is_newer(scene) {
        return Err(CustomSceneError::Newer);
    }
    let record = kind.record(scene).ok_or(CustomSceneError::Nothing)?;
    match order {
        CustomOrder::Write if kind.is_shown(scene) => Ok(match record.has_page() {
            true => Order::Rewrite,
            false => Order::Write,
        }),
        CustomOrder::GoOn if record.writing().is_some() => Ok(Order::GoOn),
        CustomOrder::Change { of, note } => {
            let order = SceneOrder {
                scene: 0,
                order: Order::Change {
                    of,
                    note: ChangeNote::new(&note)?.as_str().to_owned(),
                },
            };
            match order.stands(kind, scene) {
                true => Ok(order.order),
                false => Err(CustomSceneError::Nothing),
            }
        }
        _ => Err(CustomSceneError::Nothing),
    }
}

/// The orders that write `scenes`: from the subject, or from where a
/// writing stopped, unless what the scene must show changed since.
fn orders_of(kind: CodeKind, plan: &ScenePlan, scenes: &[usize]) -> Vec<SceneOrder> {
    scenes
        .iter()
        .map(|&scene| SceneOrder {
            scene,
            order: match kind.record(&plan.scenes()[scene]) {
                Some(record) if record.starts_over() => match record.has_page() {
                    true => Order::Rewrite,
                    false => Order::Write,
                },
                Some(record) if record.writing().is_some() => Order::GoOn,
                _ => Order::Write,
            },
        })
        .collect()
}

fn calls_of(scenes: &[&Scene], apart: bool) -> WritingCalls {
    let mut all = WritingCalls {
        usual: Vec::new(),
        most: Vec::new(),
    };
    for calls in (scenes.iter()).filter_map(|scene| next_calls(scene, apart)) {
        all.usual.extend(calls.usual);
        all.most.extend(calls.most);
    }
    all
}
