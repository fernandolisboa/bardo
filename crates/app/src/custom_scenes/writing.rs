//! The job that writes custom scenes (*Custom scenes*): the domain's
//! writing with the models it asks and the place its record is kept.

use std::sync::Arc;
use std::time::SystemTime;

use bardo_domain::{
    ApiKey, AspectRatio, Attempt, AttemptFrame, ChangeBase, ChangeNote, ChangeOf, CodeAnswer,
    CodeAuthor, CodeCall, CodeRequest, CodeWriting, CostPurpose, DossierEntry, FilmedClip, Job,
    JobFailure, JobFailureKind, LeftCode, PAGE_CONTRACT, PageNumber, PageVersion, Progress,
    Provider, ProviderFailure, ProviderFailureKind, RepositoryError, Scene, SceneCode, SceneModels,
    ScenePlan, ScenePlanId, SecretStore, SlotMap, TextGenerator, VideoProjectId, WritingEnd,
    WritingLog, WritingMade, WritingStop,
};
use bardo_media::ffmpeg::Monitor;
use serde::{Deserialize, Serialize};

use super::contract::PageFacts;
use super::cost::{FRAME_TOKENS, writing_calls};
use super::maker::{Camera, PageMaker};
use super::{CustomStage, unexpected};
use crate::checker::{plan_takes_pictures, start_checking};
use crate::composed_scenes::{said_words, scene_words};
use crate::costs::{CostBook, PaidCall, PlannedCall};
use crate::jobs::{JobContext, JobHandler};
use crate::scenes::out_of_date;

/// What is done to one scene.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Order {
    /// Written from its subject, while it has no page.
    Write,
    /// Written from its subject again, whatever page it has.
    Rewrite,
    /// A writing that stopped goes on.
    GoOn,
    /// A page it has is changed.
    Change { of: ChangeOf, note: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct SceneOrder {
    pub scene: usize,
    pub order: Order,
}

impl SceneOrder {
    /// Whether it is still to do on `scene`, which may have changed since
    /// its job was started: turned into another kind, given a page, or
    /// with nothing left to go on with. Only a change is made on a scene
    /// that is another kind.
    pub(super) fn stands(&self, scene: &Scene) -> bool {
        let Some(custom) = scene.custom_scene() else {
            return false;
        };
        match &self.order {
            Order::Write => scene.is_custom_scene() && !custom.has_page(),
            Order::Rewrite => scene.is_custom_scene(),
            Order::GoOn => custom
                .writing()
                .is_some_and(|writing| scene.is_custom_scene() || writing.change().is_some()),
            Order::Change { of, .. } => custom.version(*of).is_some(),
        }
    }
}

/// What a writing job works on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct WritingPayload {
    pub project: String,
    pub plan: String,
    /// The video's frame, by its code: a new page is laid out for it.
    pub aspect: String,
    pub orders: Vec<SceneOrder>,
    /// The user saw the highest figure and chose to go over.
    #[serde(default)]
    pub consented: bool,
}

/// How far a job is: which order is next, and whether its writing started.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Place {
    next: usize,
    #[serde(default)]
    started: bool,
}

/// The change the job of `payload` asks for: its scene, its words, and
/// whether the scene has them, for its writing started.
pub(super) fn change_sent(payload: &WritingPayload, job: &Job) -> Option<(usize, String, bool)> {
    let place = Place::read(job.checkpoint());
    (payload.orders.iter().enumerate()).find_map(|(at, order)| match &order.order {
        Order::Change { note, .. } => {
            let used = at < place.next || (at == place.next && place.started);
            Some((order.scene, note.clone(), used))
        }
        _ => None,
    })
}

/// The orders of a writing job not done yet, for what running it again
/// would pay.
pub(super) fn orders_left(payload: &str, checkpoint: Option<&str>) -> Option<Vec<SceneOrder>> {
    let payload: WritingPayload = serde_json::from_str(payload).ok()?;
    let place = Place::read(checkpoint);
    Some(
        payload
            .orders
            .into_iter()
            .enumerate()
            .skip(place.next)
            .map(
                |(index, order)| match index == place.next && place.started {
                    true => SceneOrder {
                        order: Order::GoOn,
                        ..order
                    },
                    false => order,
                },
            )
            .collect(),
    )
}

impl Place {
    fn read(checkpoint: Option<&str>) -> Self {
        checkpoint
            .and_then(|text| serde_json::from_str(text).ok())
            .unwrap_or_default()
    }

    fn save(self, cx: &mut JobContext, orders: usize) -> Result<(), JobFailure> {
        let text = serde_json::to_string(&self).expect("a place serializes");
        cx.save_checkpoint(text, Progress::of(self.next as u64, orders as u64))
            .map_err(unexpected)
    }
}

/// Runs writing jobs.
pub(crate) struct WritingHandler {
    pub(crate) stage: CustomStage,
    pub(crate) text: Arc<dyn TextGenerator>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) costs: CostBook,
}

/// The scene a writing is for.
#[derive(Debug, Clone, Copy)]
struct Spot {
    project: VideoProjectId,
    plan: ScenePlanId,
    scene: usize,
}

/// How one scene's writing went.
enum Written {
    /// It came to its end, right or not.
    Done,
    /// The job was told to stop, or the plan is no longer there.
    Stopped,
}

impl JobHandler for WritingHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: WritingPayload = serde_json::from_str(payload).map_err(unexpected)?;
        // Its text is *Scene writing*'s, for the whole job.
        let _scenes = self.costs.route.choice.writing_scenes();
        let project: VideoProjectId = crate::scenes::id(&payload.project)?;
        let plan: ScenePlanId = crate::scenes::id(&payload.plan)?;
        let orders = payload.orders.len();
        let mut place = Place::read(cx.checkpoint());
        while let Some(order) = payload.orders.get(place.next) {
            if cx.should_stop() {
                return Ok(());
            }
            let at = Spot {
                project,
                plan,
                scene: order.scene,
            };
            match self.write(&payload, order, at, &mut place, cx)? {
                Written::Done => {}
                Written::Stopped => return Ok(()),
            }
            place = Place {
                next: place.next + 1,
                started: false,
            };
            place.save(cx, orders)?;
        }
        Ok(())
    }
}

impl WritingHandler {
    /// Does one order, from where an earlier run of the job left it.
    fn write(
        &self,
        payload: &WritingPayload,
        order: &SceneOrder,
        at: Spot,
        place: &mut Place,
        cx: &mut JobContext,
    ) -> Result<Written, JobFailure> {
        let Some(mut plan) = self.stage.plan(at.project, at.plan).map_err(unexpected)? else {
            return Ok(Written::Stopped);
        };
        let narration = self
            .stage
            .narrations
            .narration(at.project)
            .map_err(unexpected)?;
        if plan.is_stale(narration.as_ref()) {
            return Err(out_of_date("custom scenes"));
        }
        let asked = SceneOrder {
            order: match place.started {
                true => Order::GoOn,
                false => order.order.clone(),
            },
            scene: at.scene,
        };
        if !asked.stands(plan.scene(at.scene).map_err(unexpected)?) {
            // Done just before the job was cut, or no longer asked for: the
            // scene is another kind by now, or a newer Bardo's.
            return Ok(Written::Done);
        }
        let Some(custom) = plan
            .scene_mut(at.scene, SystemTime::now())
            .map_err(unexpected)?
            .custom_scene_mut()
        else {
            return Ok(Written::Done);
        };
        match &asked.order {
            Order::GoOn => match custom.writing_mut() {
                // Nothing was charged for what stopped it: the job run
                // again is the user's word, or the queue's.
                Some(writing) if !place.started || !writing.lost_an_answer() => writing.go_on(),
                Some(_) => {}
                None => return Ok(Written::Done),
            },
            Order::Write | Order::Rewrite => custom.write(),
            Order::Change { of, note } => {
                let changed = ChangeNote::new(note)
                    .ok()
                    .and_then(|note| custom.change(*of, &note));
                if changed.is_none() {
                    return Ok(Written::Done);
                }
            }
        }
        let writing = custom.writing().cloned().expect("just started");
        let base = custom.base().cloned();
        // What can be known before the first call is said before it, and
        // the scene is left as it was.
        self.may_start(&writing, at.project, payload.consented)?;
        self.stage
            .plans
            .save_custom_scene(&plan, at.scene)
            .map_err(unexpected)?;
        if !place.started {
            place.started = true;
            place.save(cx, payload.orders.len())?;
        }

        let Some(video) = self.stage.facts(at.project).map_err(unexpected)? else {
            return Ok(Written::Stopped);
        };
        let entries = self.entries(&video.video).map_err(unexpected)?;
        let scene = plan.scene(at.scene).map_err(unexpected)?;
        let words = scene_words(narration.as_ref(), scene);
        // A change keeps the frame its page was laid out for.
        let aspect = base.as_ref().map_or_else(
            || payload.aspect.parse().unwrap_or(AspectRatio::Vertical),
            ChangeBase::aspect,
        );
        let base = base.map(|base| base.slots);
        let facts = PageFacts {
            language: video.language,
            aspect,
            faces: video.faces,
            said: said_words(narration.as_ref(), scene),
            offered: SlotMap::offered(&words, base.as_ref()),
            words,
            length: scene.duration(),
            entries,
        };
        let done = place.next;
        let monitor = StopMonitor(cx);
        let mut maker = PageMaker {
            camera: Camera {
                room: &self.stage.room,
                media: self.stage.media.as_ref(),
                files: self.stage.files.as_ref(),
                project: at.project,
                monitor: &monitor,
            },
            facts: &facts,
            colours: video.colours,
            base,
            failure: None,
        };
        let mut models = Models {
            handler: self,
            facts: &facts,
            project: at.project,
            cx,
            failure: None,
        };
        let mut record = Record {
            stage: &self.stage,
            at,
            cx,
            done,
            orders: payload.orders.len(),
            gone: false,
        };
        let mut writing = writing;
        let end = writing.run(&mut maker, &mut models, &mut record);
        let end = match end {
            Ok(end) => end,
            // The plan was replaced or its video removed: nobody waits for
            // the scene any more.
            Err(_) if record.gone => return Ok(Written::Stopped),
            Err(error) => return Err(unexpected(error)),
        };
        let made = WritingMade::new(cx.id(), SystemTime::now());
        match end {
            WritingEnd::Right { code, clip } => {
                let slots = maker.slots_of(&code);
                let (clip, findings) = clip;
                let version = PageVersion {
                    slots,
                    findings,
                    clip: Some(clip.clone()),
                    made: Some(made),
                    ..version(&facts, &writing, &code)
                };
                self.came_right(at, version, &clip)
            }
            WritingEnd::NotRight(left) => self.came_wrong(at, &maker, &writing, left, None, made),
            WritingEnd::Cannot { reason, left } => {
                self.came_wrong(at, &maker, &writing, left, Some(reason), made)
            }
            WritingEnd::Stopped(why) => match why {
                WritingStop::Interrupted => Ok(Written::Stopped),
                WritingStop::AnswerLost => Err(models.failure.unwrap_or_else(|| {
                    JobFailure::new(
                        JobFailureKind::AnswerLost,
                        "the answer was lost and may have been charged",
                    )
                })),
                WritingStop::NotAnswered(why) => {
                    Err(models.failure.unwrap_or_else(|| unexpected(why)))
                }
                WritingStop::MakerCannotRun(why) => Err(maker
                    .failure
                    .unwrap_or_else(|| JobFailure::new(JobFailureKind::Browser, why))),
            },
        }
    }

    /// Whether the scene's calls can be paid for: both keys, what the
    /// Google AI plan takes, and the highest figure against the cap and
    /// the budgets, unless the user said so already.
    fn may_start(
        &self,
        writing: &CodeWriting,
        project: VideoProjectId,
        consented: bool,
    ) -> Result<(), JobFailure> {
        let choice = &self.costs.route.choice;
        let apart = choice.checks_apart();
        let calls = writing_calls(Some(writing), writing.change().is_some(), apart).most;
        if calls.is_empty() {
            // Its clip alone is left to film, for free.
            return Ok(());
        }
        self.key()?;
        drop(start_checking(choice, &*self.secrets, self.stage.owner)?);
        plan_takes_pictures(
            &self.costs,
            &*self.secrets,
            self.stage.owner,
            &calls,
            project,
            "a custom scene is checked on its frames",
        )?;
        let settled: Vec<PlannedCall> = calls
            .iter()
            .flat_map(|call| self.costs.settled(call))
            .collect();
        // A plan's calls are no part of the cap or a budget.
        if consented || settled.is_empty() {
            return Ok(());
        }
        self.costs
            .may_pay_together(&settled, Some(project))
            .map_err(|why| {
                JobFailure::new(
                    JobFailureKind::LimitReached,
                    format!("the scene was not started: {why}"),
                )
            })
    }

    /// The key the writer is paid with.
    fn key(&self) -> Result<ApiKey, JobFailure> {
        self.secrets
            .get(self.stage.owner, Provider::Claude)
            .map_err(|e| JobFailure::unexpected(format!("could not read the key: {e}")))?
            .ok_or_else(|| {
                JobFailure::new(
                    JobFailureKind::MissingKey,
                    "no key is saved for the model that writes scenes",
                )
            })
    }

    /// The confirmed entries a page's numbers may come from.
    fn entries(
        &self,
        video: &bardo_domain::VideoProject,
    ) -> Result<Vec<DossierEntry>, RepositoryError> {
        if video.is_ad() {
            return Ok(Vec::new());
        }
        Ok(self
            .stage
            .dossiers
            .dossier(video.id)?
            .as_ref()
            .map(crate::composed_plan::listed)
            .unwrap_or_default())
    }

    /// The plan as it is now, to take a scene's result in.
    fn plan_now(&self, at: Spot) -> Result<Option<ScenePlan>, JobFailure> {
        self.stage.plan(at.project, at.plan).map_err(unexpected)
    }

    fn came_right(
        &self,
        at: Spot,
        version: PageVersion,
        clip: &FilmedClip,
    ) -> Result<Written, JobFailure> {
        let drop_clip = || self.stage.remove(at.project, [clip.file.clone()]);
        let Some(mut plan) = self.plan_now(at)? else {
            drop_clip();
            return Ok(Written::Stopped);
        };
        let gone = {
            let scene = plan
                .scene_mut(at.scene, SystemTime::now())
                .map_err(unexpected)?;
            let Some(custom) = scene.custom_scene_mut() else {
                drop_clip();
                return Ok(Written::Done);
            };
            custom.came_right(version).1
        };
        if let Err(error) = self.stage.plans.save_custom_scene(&plan, at.scene) {
            // The record still says that the clip is next: it is filmed
            // again for free.
            drop_clip();
            return Err(unexpected(error));
        }
        self.stage.remove(at.project, gone);
        Ok(Written::Done)
    }

    /// Keeps what a writing that did not come out right left, and sends
    /// the scene back to what it was unless it has a page of its own.
    fn came_wrong(
        &self,
        at: Spot,
        maker: &PageMaker<'_>,
        writing: &CodeWriting,
        left: LeftCode,
        cannot: Option<String>,
        made: WritingMade,
    ) -> Result<Written, JobFailure> {
        let mut attempt = Attempt {
            faults: left.faults,
            cannot,
            made: Some(made),
            ..Attempt::default()
        };
        if let Some((code, frames)) = left.code {
            attempt.page = Some(Box::new(PageVersion {
                slots: maker.slots_of(&code),
                findings: writing.findings().to_vec(),
                made: Some(made),
                ..version(maker.facts, writing, &code)
            }));
            for frame in frames {
                let file = format!("attempt-{}.jpg", uuid::Uuid::new_v4());
                if let Err(error) = self.stage.files.write(at.project, &file, &frame.jpeg) {
                    self.stage
                        .remove(at.project, attempt.frames.into_iter().map(|kept| kept.file));
                    return Err(JobFailure::new(JobFailureKind::Files, error.to_string()));
                }
                attempt.frames.push(AttemptFrame {
                    file,
                    at_ms: u64::try_from(frame.at.as_millis()).unwrap_or(u64::MAX),
                });
            }
        }
        let new: Vec<String> = attempt
            .frames
            .iter()
            .map(|kept| kept.file.clone())
            .collect();
        let Some(mut plan) = self.plan_now(at)? else {
            self.stage.remove(at.project, new);
            return Ok(Written::Stopped);
        };
        let now = SystemTime::now();
        let scene = plan.scene_mut(at.scene, now).map_err(unexpected)?;
        let Some(custom) = scene.custom_scene_mut() else {
            self.stage.remove(at.project, new);
            return Ok(Written::Done);
        };
        let gone = custom.came_wrong(attempt);
        let stays = custom.has_page();
        if !stays {
            plan.leave_custom(at.scene, now).map_err(unexpected)?;
        }
        if let Err(error) = self.stage.plans.save_custom_scene(&plan, at.scene) {
            self.stage.remove(at.project, new);
            return Err(unexpected(error));
        }
        self.stage.remove(at.project, gone);
        Ok(Written::Done)
    }
}

/// The version `code` makes, with no clip, slots or findings yet.
fn version(facts: &PageFacts, writing: &CodeWriting, code: &SceneCode) -> PageVersion {
    PageVersion {
        page: code.text.clone(),
        contract: PAGE_CONTRACT,
        shape: facts.aspect.code().to_owned(),
        faces: facts.faces.code().to_owned(),
        language: facts.language.code().to_owned(),
        slots: SlotMap::default(),
        numbers: PageNumber::read(&code.beside),
        writer: writing.writer().cloned(),
        checker: writing.checker().cloned(),
        corrections: writing.corrections(),
        findings: Vec::new(),
        note: writing.change().map(|change| change.note.clone()),
        clip: None,
        not_filmed: None,
        made: None,
    }
}

/// Stops the filmer with its job. What the job shows is how far its
/// writing is, not a clip's frames.
struct StopMonitor<'a>(&'a JobContext);

impl Monitor for StopMonitor<'_> {
    fn should_stop(&self) -> bool {
        self.0.should_stop()
    }

    fn progress(&self, _: f32) {}
}

/// Keeps the writing on its scene.
struct Record<'a> {
    stage: &'a CustomStage,
    at: Spot,
    cx: &'a JobContext,
    done: usize,
    orders: usize,
    /// The scene is no longer there to keep it.
    gone: bool,
}

/// The most calls a writing has answered, which its progress is shown
/// against.
const CALLS: u64 = 6;

impl WritingLog for Record<'_> {
    fn save(&mut self, writing: &CodeWriting) -> Result<(), String> {
        let saved = |error: RepositoryError| error.to_string();
        let plan = self
            .stage
            .plan(self.at.project, self.at.plan)
            .map_err(saved)?;
        let Some(mut plan) = plan else {
            self.gone = true;
            return Err("the scene plan is gone".to_owned());
        };
        let custom = plan
            .scene_mut(self.at.scene, SystemTime::now())
            .ok()
            .and_then(|scene| scene.custom_scene_mut());
        let Some(custom) = custom else {
            self.gone = true;
            return Err("the custom scene is gone".to_owned());
        };
        custom.set_writing(writing.clone());
        self.stage
            .plans
            .save_custom_scene(&plan, self.at.scene)
            .map_err(saved)?;
        let answered = u64::from(writing.answered()).min(CALLS);
        self.cx.report_progress(Progress::of(
            self.done as u64 * (CALLS + 1) + answered,
            self.orders as u64 * (CALLS + 1),
        ));
        Ok(())
    }
}

/// The models of a writing: *Scene writing*'s, and who does the AI checks.
struct Models<'a> {
    handler: &'a WritingHandler,
    facts: &'a PageFacts,
    project: VideoProjectId,
    cx: &'a JobContext,
    /// Why a call brought no answer, for the job.
    failure: Option<JobFailure>,
}

impl Models<'_> {
    fn not_answered(&mut self, failure: JobFailure) -> bardo_domain::AskFailed {
        let why = failure.detail.clone();
        self.failure = Some(failure);
        bardo_domain::AskFailed::NotAnswered(why)
    }

    /// What a failed call means for the writing.
    fn failed(
        &mut self,
        failure: &ProviderFailure,
        sent_to: CodeAuthor,
    ) -> Result<(CodeAnswer, CodeAuthor), bardo_domain::AskFailed> {
        let author = match (&failure.provider, &failure.billed) {
            (Some(provider), Some(billed)) => CodeAuthor {
                provider: provider.code().to_owned(),
                model: billed.model.clone(),
            },
            _ => sent_to,
        };
        let detail = crate::text_choice::failed_detail(failure);
        match failure.kind {
            // Its words are the answer.
            ProviderFailureKind::Declined => Ok((CodeAnswer::Cannot(detail), author)),
            // Paid for, and not what was asked: cut at its limit, say.
            ProviderFailureKind::Unexpected if failure.billed.is_some() => {
                Ok((CodeAnswer::Malformed(detail), author))
            }
            ProviderFailureKind::AnswerLost => {
                self.failure = Some(JobFailure::new(JobFailureKind::AnswerLost, detail));
                Err(bardo_domain::AskFailed::Lost)
            }
            _ if self.cx.should_stop() => Err(bardo_domain::AskFailed::Stopped),
            kind => Err(self.not_answered(JobFailure::new(kind.into(), detail))),
        }
    }
}

impl SceneModels for Models<'_> {
    fn checks_apart(&self) -> bool {
        self.handler.costs.route.choice.checks_apart()
    }

    fn should_stop(&self) -> bool {
        self.cx.should_stop()
    }

    fn ask(
        &mut self,
        asked: &CodeRequest<'_>,
    ) -> Result<(CodeAnswer, CodeAuthor), bardo_domain::AskFailed> {
        let costs = &self.handler.costs;
        let request = self.facts.request(asked);
        let checks = asked.call == CodeCall::Check;
        let mut call = PlannedCall::new(Provider::Claude, CostPurpose::CustomScenes, 1)
            .with_prompt(&request.instructions, &request.prompt)
            .with_output_tokens(request.answer_tokens.unwrap_or_default());
        if !request.images.is_empty() {
            call = call.pictured().with_picture_tokens(FRAME_TOKENS);
        }
        // Who checks stands from the key to the answer.
        let (_checking, key) = if checks {
            call = call.by_the_checker();
            match start_checking(
                &costs.route.choice,
                &*self.handler.secrets,
                self.handler.stage.owner,
            ) {
                Ok((checking, key)) => (Some(checking), key),
                Err(failure) => return Err(self.not_answered(failure)),
            }
        } else {
            match self.handler.key() {
                Ok(key) => (None, key),
                Err(failure) => return Err(self.not_answered(failure)),
            }
        };
        let routed = costs.routed(&call);
        let sent_to = CodeAuthor {
            provider: routed.provider.code().to_owned(),
            model: routed.model.to_string(),
        };
        let generated = {
            let _paying = match costs.paying_for_project(self.cx.id(), &call, self.project) {
                Ok(paying) => paying,
                // Not sent: the job is stopping, or its note was not kept.
                Err(_) if self.cx.should_stop() => return Err(bardo_domain::AskFailed::Stopped),
                Err(failure) => return Err(self.not_answered(failure)),
            };
            self.handler
                .text
                .generate_until(&key, &request, &self.cx.stop())
                .inspect_err(|failure| {
                    costs.record_failed_for_project(
                        failure,
                        &call,
                        Some(self.cx.id()),
                        self.project,
                    );
                })
        };
        let generated = match generated {
            Ok(generated) => generated,
            Err(failure) => return self.failed(&failure, sent_to),
        };
        costs.record_for_project(
            PaidCall {
                provider: generated.provider,
                model: &generated.model,
                purpose: CostPurpose::CustomScenes,
                usage: generated.usage.into(),
                job: Some(self.cx.id()),
                reported: None,
            },
            self.project,
        );
        Ok((
            self.facts.read_answer(asked, &generated.text),
            CodeAuthor {
                provider: generated.provider.code().to_owned(),
                model: generated.model,
            },
        ))
    }
}
