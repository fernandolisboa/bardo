//! Clips already paid for that a stopped job never collected (#297).
//!
//! A clip job that was cancelled, or that gave up on a download, keeps the
//! provider's request for a later retry. Animating the scene again finds
//! that request here: when it asked for the very clip the scene asks for
//! now, the new job takes it over and collects it instead of paying for a
//! second one. The user may still ask for a new clip, explicitly.

use super::*;
use crate::SpendEstimate;

/// What the user asks to animate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipsAsked {
    /// A scene's next clip.
    Scene(usize),
    /// A scene's clip at full resolution though the channel makes drafts
    /// first (#604).
    SceneFull(usize),
    /// The scenes without a clip.
    Missing,
}

/// What animating does with clips paid for already.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Paid {
    /// Fetches the ones there are.
    Fetched,
    /// Fetches them, when they are as many as the user was told.
    Agreed(usize),
    /// Leaves them: the user asked for new clips at their price.
    Anew,
}

/// The clips of an ask that are paid for already, for the question asked
/// before animating.
#[derive(Debug, Clone, PartialEq)]
pub struct PaidClips {
    /// The scenes asked for.
    pub scenes: Vec<usize>,
    /// Those of them whose clip is paid for: fetched at no new cost.
    pub paid: Vec<usize>,
    /// What the others cost; `None` when every one is paid for.
    pub rest: Option<SpendEstimate>,
    /// What new clips for all of them would cost.
    pub anew: SpendEstimate,
}

/// A scene's next clip, paid for ahead.
#[derive(Debug, Clone)]
pub(crate) struct PaidAhead {
    pub(crate) model: ClipModelRef,
    pub(crate) owed_final: Option<PlannedCall>,
}

/// A request a stopped clip job holds: accepted by its provider, with no
/// clip saved from it.
#[derive(Debug, Clone)]
pub(super) struct HeldRequest {
    job: JobId,
    order: ClipOrder,
    run: ClipRun,
}

impl HeldRequest {
    pub(super) fn scene(&self) -> usize {
        self.order.scene
    }
}

/// The requests the stopped jobs among `jobs` hold for `plan`, the latest
/// job's first. Only clips animated from a scene: an edit, a final and a
/// shot fix are asked for by other buttons.
pub(super) fn held_requests(jobs: &[(Job, ClipsPayload)], plan: &ScenePlan) -> Vec<HeldRequest> {
    let id = plan.id.to_string();
    jobs.iter()
        .rev()
        .filter(|(job, payload)| job.can_retry() && payload.plan == id)
        .filter_map(|(job, payload)| {
            let state: ClipsState = serde_json::from_str(job.external_handle()?).ok()?;
            Some((job.id(), payload, state))
        })
        .flat_map(|(job, payload, state)| {
            state
                .out()
                .filter(|run| run.request.is_some())
                .filter_map(|run| {
                    let order = payload
                        .scenes
                        .iter()
                        .find(|order| order.scene == run.scene)?;
                    let scene = plan.scene(run.scene).ok()?;
                    // Saved by a run cut before it noted so.
                    (order.animates() && !animated_by(scene, job)).then(|| HeldRequest {
                        job,
                        order: order.clone(),
                        run: run.clone(),
                    })
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Whether the references `run` was sent with are the ones the scene's
/// clip would be sent with now (`chosen`). One that could not be read then
/// says nothing either way.
fn same_references(run: &ClipRun, chosen: &[DrawnReference]) -> bool {
    let unreadable = bardo_domain::ReferenceLeftOut::Unreadable.to_string();
    let mut sent = run.references.iter().peekable();
    for reference in chosen {
        let same = sent.peek().is_some_and(|sent| {
            sent.name == reference.name
                && ((sent.file == reference.file && sent.job() == reference.job)
                    || sent.stands_for.as_ref() == Some(&reference.file))
        });
        if same {
            sent.next();
        } else if !run
            .left_out
            .iter()
            .any(|(name, why)| *name == reference.name && *why == unreadable)
        {
            return false;
        }
    }
    sent.next().is_none()
}

impl Bardo {
    /// Whether `held` asked its provider for the very clip `order` asks for
    /// now: the same model and draft choice, motion, length, picture, frame
    /// it starts from, references and motion guide.
    fn asks_the_same(
        &self,
        held: &HeldRequest,
        order: &ClipOrder,
        plan: &ScenePlan,
        models: &[ClipModel],
        stretch: Option<StretchLimit>,
    ) -> bool {
        let (sent, run) = (&held.order, &held.run);
        let Ok(scene) = plan.scene(order.scene) else {
            return false;
        };
        let Some(model) = models.iter().find(|model| {
            model.id.provider().code() == order.provider && model.id.model() == order.model
        }) else {
            return false;
        };
        let start = match order.follows {
            true => plan.follow_on_from(order.scene),
            false => None,
        };
        let same_order = sent.scene == order.scene
            && sent.provider == order.provider
            && sent.model == order.model
            && sent.draft == order.draft
            && sent.priced_as == order.priced_as
            && sent.follows == order.follows
            && sent.ends_on_image == order.ends_on_image;
        let same_clip = run.prompt == order.prompt(scene)
            && run.seconds == model.durations.fit(order.covers(scene), stretch).seconds
            && scene
                .image()
                .is_some_and(|image| image.generation.id.to_string() == run.source_image)
            && run.follows.as_ref().map(FollowStart::frame) == start;
        if !same_order || !same_clip {
            return false;
        }
        let exact_frames = order.follows;
        let same_references = model.references.is_none() || {
            let (choice, _) =
                choose_references(plan, scene, model, exact_frames, order.ends_on_image);
            same_references(run, &choice.sent)
        };
        let limits = self
            .clips
            .iter()
            .find(|generator| generator.provider() == model.id.provider())
            .and_then(|generator| generator.reference_videos(model.id.model()));
        let same_guide = match (
            guide_to_send(scene, model, limits, exact_frames, None),
            &run.guide,
        ) {
            (Some(Ok(guide)), Some(sent)) => sent.fingerprint == guide.fingerprint(),
            (Some(Ok(_)), None) => {
                run.guide_left == Some(bardo_domain::GuideLeftOut::Unreadable.to_string())
            }
            (_, sent) => sent.is_none(),
        };
        same_references && same_guide
    }

    /// Of the requests `held`, the ones that ask for what `orders` ask for,
    /// at most one for each: the latest.
    pub(super) fn paid_for(
        &self,
        held: Vec<HeldRequest>,
        orders: &[ClipOrder],
        plan: &ScenePlan,
        models: &[ClipModel],
        stretch: Option<StretchLimit>,
        being_animated: &HashSet<usize>,
    ) -> Vec<HeldRequest> {
        let mut found: Vec<HeldRequest> = Vec::new();
        for held in held {
            let scene = held.scene();
            let Some(order) = orders.iter().find(|order| order.scene == scene) else {
                continue;
            };
            // A follow-on asked for while the scene before is animated, by
            // the same ask or by a job at work, starts from the clip that
            // one is about to get, not from what its request was sent with.
            let after_another = order.follows
                && orders
                    .iter()
                    .map(|other| other.scene)
                    .chain(being_animated.iter().copied())
                    .any(|other| other + 1 == scene);
            if !after_another
                && found.iter().all(|other| other.scene() != scene)
                && self.asks_the_same(&held, order, plan, models, stretch)
            {
                found.push(held);
            }
        }
        found
    }

    /// The scenes of `plan` a clip job at work may still deliver.
    pub(super) fn being_animated(&self, plan: &ScenePlan) -> HashSet<usize> {
        self.scenes_of_jobs(
            plan,
            |job| job.state().is_active(),
            |state, scene| {
                state.delivered.contains(&scene)
                    || state.ended.iter().any(|ended| ended.scene == scene)
            },
        )
    }

    /// The scenes of `plan` whose cancelled clip job has yet to return. It
    /// may be in the middle of sending one: only then is it known whether
    /// a clip of it is paid for, so nothing is animated beside it.
    pub(super) fn clips_stopping(&self, plan: &ScenePlan) -> HashSet<usize> {
        self.scenes_of_jobs(
            plan,
            |job| {
                !job.state().is_active()
                    && (self.jobs.runs_here(job.id()) || self.jobs.held_elsewhere(job.id()))
            },
            |state, scene| state.delivered.contains(&scene),
        )
    }

    /// The scenes of `plan` that its clip jobs matching `which` were asked
    /// for, but those they are `over` with.
    fn scenes_of_jobs(
        &self,
        plan: &ScenePlan,
        which: impl Fn(&Job) -> bool,
        over: impl Fn(&ClipsState, usize) -> bool,
    ) -> HashSet<usize> {
        let id = plan.id.to_string();
        let mut scenes = HashSet::new();
        for (job, payload) in self.clip_jobs(plan.project) {
            if payload.plan != id || !which(&job) {
                continue;
            }
            let state: ClipsState = job
                .external_handle()
                .and_then(|state| serde_json::from_str(state).ok())
                .unwrap_or_default();
            scenes.extend(
                payload
                    .scenes
                    .iter()
                    .map(|order| order.scene)
                    .filter(|&scene| !over(&state, scene)),
            );
        }
        scenes
    }

    /// The scenes `asked` for, and whether at full resolution.
    pub(super) fn scenes_asked(
        plan: &ScenePlan,
        view: &ClipsView,
        asked: ClipsAsked,
    ) -> Result<(Vec<usize>, bool), SceneError> {
        let (index, full) = match asked {
            ClipsAsked::Missing if view.missing.is_empty() => {
                return Err(SceneError::NothingToAnimate);
            }
            ClipsAsked::Missing => return Ok((view.missing.clone(), false)),
            ClipsAsked::Scene(index) => (index, false),
            ClipsAsked::SceneFull(index) => (index, true),
        };
        let scene = plan.scene(index)?;
        if !scene.can_animate() {
            return Err(SceneError::NoImageToAnimate);
        }
        if !scene.product_checked() {
            return Err(SceneError::ProductUnchecked);
        }
        if view.scenes[index].is_busy() {
            return Err(SceneError::Busy);
        }
        Ok((vec![index], full))
    }

    /// Which of the clips `asked` for are paid for already, held by a
    /// stopped job: the question to ask before animating. `None` when none
    /// is, or when they cannot be animated now (animating then says why).
    pub fn clips_paid_for(&self, project: VideoProjectId, asked: ClipsAsked) -> Option<PaidClips> {
        let (plan, view) = self.clips_of(project).ok()?;
        let (scenes, full) = Self::scenes_asked(&plan, &view, asked).ok()?;
        let held = held_requests(&self.clip_jobs(project), &plan);
        if held.is_empty() {
            return None;
        }
        let orders = Self::clip_orders(&plan, &view.scenes, &scenes, None, full).ok()?;
        let mut paid: Vec<usize> = self
            .paid_for(
                held,
                &orders,
                &plan,
                &view.models,
                view.stretch,
                &self.being_animated(&plan),
            )
            .iter()
            .map(HeldRequest::scene)
            .collect();
        if paid.is_empty() {
            return None;
        }
        paid.sort_unstable();
        let rest: Vec<usize> = scenes
            .iter()
            .copied()
            .filter(|scene| !paid.contains(scene))
            .collect();
        let estimate = |scenes: &[usize]| {
            self.estimate(&clip_calls(&view.scenes, scenes, full))
                .inspect_err(|error| tracing::warn!("could not price the clips: {error}"))
                .ok()
        };
        Some(PaidClips {
            rest: match rest.is_empty() {
                true => None,
                false => Some(estimate(&rest)?),
            },
            anew: estimate(&scenes)?,
            scenes,
            paid,
        })
    }

    /// The scenes of `plan` whose next clip a stopped job holds paid for,
    /// each with that clip's model and the final its draft will owe: nothing
    /// else of them is left to pay for while they are made with that model.
    pub(crate) fn clips_paid_ahead(
        &self,
        project: &VideoProject,
        plan: &ScenePlan,
    ) -> Result<std::collections::HashMap<usize, PaidAhead>, RepositoryError> {
        if held_requests(&self.clip_jobs(plan.project), plan).is_empty() {
            return Ok(std::collections::HashMap::new());
        }
        let view = match self.clips_view(project, Some(plan)) {
            Ok(view) => view,
            Err(SceneError::Repository(error)) => return Err(error),
            Err(error) => {
                tracing::warn!("could not read the clips paid for: {error}");
                return Ok(std::collections::HashMap::new());
            }
        };
        Ok((0..view.scenes.len())
            .filter(|&index| view.scenes[index].paid)
            // A follow-on after a scene that needs a clip too starts from
            // that clip, once it is made.
            .filter(|&index| {
                let scenes = plan.scenes();
                !starts_from_before(&scenes[index], index)
                    || scenes[index - 1].clip().is_some()
                    || scenes[index - 1].pending_clip().is_some()
            })
            .filter_map(|index| {
                let ahead = PaidAhead {
                    model: view.scenes[index].model.as_ref()?.id.clone(),
                    owed_final: final_calls(&view.scenes, &[index]).pop(),
                };
                Some((index, ahead))
            })
            .collect())
    }

    /// Which clips are paid for, naming their scenes while they are few:
    /// the question before animating.
    pub fn clips_paid_title(&self, clips: &PaidClips) -> String {
        const NAMED: usize = 3;
        let text = match (clips.scenes.len(), clips.paid.len()) {
            (1, _) => Text::ClipsPaidOne,
            (_, 1) => Text::ClipsPaidScene,
            (_, 2..=NAMED) => Text::ClipsPaidScenes,
            _ => Text::ClipsPaidMany,
        };
        let scenes: Vec<String> = clips
            .paid
            .iter()
            .map(|scene| (scene + 1).to_string())
            .collect();
        self.clips_paid_text(text, clips, &scenes.join(", "))
    }

    /// The choice of fetching the clips paid for, and that of new ones for
    /// all the scenes, which pays for those again.
    pub fn clips_paid_choices(&self, clips: &PaidClips) -> (String, String) {
        let (fetch, anew) = match (clips.scenes.len(), &clips.rest) {
            (1, _) => (Text::ClipsPaidFetch, Text::ClipsPaidAnew),
            (_, None) => (Text::ClipsPaidFetchAll, Text::ClipsPaidAnewAll),
            (_, Some(_)) => (Text::ClipsPaidFetchRest, Text::ClipsPaidAnewSome),
        };
        (
            self.clips_paid_text(fetch, clips, ""),
            self.clips_paid_text(anew, clips, ""),
        )
    }

    fn clips_paid_text(&self, text: Text, clips: &PaidClips, scenes: &str) -> String {
        let (n, paid) = (clips.scenes.len(), clips.paid.len());
        self.text_with(
            text,
            &[
                ("scenes", scenes),
                ("paid", &paid.to_string()),
                ("n", &n.to_string()),
                ("rest", &(n - paid).to_string()),
            ],
        )
    }

    /// Queues the clip job of `payload`, going on with the requests `held`
    /// by stopped jobs instead of sending their scenes: they leave those
    /// jobs, which are then done with the scenes for good. `Busy` when one
    /// of them is not there to take any more (its job was retried, or is
    /// still stopping), with nothing queued.
    pub(super) fn enqueue_with_paid(
        &self,
        payload: &ClipsPayload,
        held: Vec<HeldRequest>,
        plan: &ScenePlan,
        models: &[ClipModel],
    ) -> Result<JobId, SceneError> {
        let job = Job::new(self.profile.id, JobKind::SceneClips, to_json(payload));
        if held.is_empty() {
            return Ok(self.jobs.enqueue(job)?);
        }
        let mut from: Vec<JobId> = held.iter().map(|held| held.job).collect();
        from.sort_unstable_by_key(|id| id.as_uuid());
        from.dedup();
        let queued = self.jobs.enqueue_taking_over(&from, |stopped| {
            let mut state = ClipsState::default();
            for held in &held {
                let source = stopped.iter_mut().find(|job| job.id() == held.job)?;
                let mut left: ClipsState = serde_json::from_str(source.external_handle()?).ok()?;
                let at = left.scenes.iter().position(|run| {
                    run.scene == held.scene()
                        && run.request == held.run.request
                        && !left.delivered.contains(&run.scene)
                })?;
                let mut run = left.scenes.remove(at);
                left.delivered.push(run.scene);
                source.hand_over(to_json(&left)).ok()?;
                // The same clip may play over a scene fitted since, or
                // under another limit.
                let order = payload
                    .scenes
                    .iter()
                    .find(|order| order.scene == run.scene)?;
                let model = models.iter().find(|model| {
                    model.id.provider().code() == order.provider && model.id.model() == order.model
                })?;
                run.stretch_percent = model
                    .durations
                    .fit(order.covers(plan.scene(run.scene).ok()?), payload.stretch())
                    .stretch
                    .map_or(0, StretchLimit::percent);
                state.scenes.push(run);
            }
            Some(job.going_on_from(to_json(&state)))
        })?;
        queued.ok_or(SceneError::Busy)
    }
}
