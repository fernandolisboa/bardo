//! Production mode use cases (issue #248): how a video is produced, and
//! what it will about cost in each mode before anything is generated. A
//! project follows its channel's mode unless it picks its own, as with the
//! format. The estimate adds up what is left to make (script, narration,
//! scene plan, images and portraits, the clips the mode animates) from the
//! rate table, the way each step's own estimate does, on top of what the
//! video already cost.
//!
//! A video has a spend cap: a paid job of the project that would take its
//! spend past the cap asks first, with what the rest of the video would
//! cost in its mode. A new video starts with the default cap of its format
//! (#268), so nothing set up by the user never means nothing asked; the
//! user sets another amount or takes the cap away. A video from before
//! that has none until the user answers the one offer of the default.

use std::time::Duration;

use bardo_domain::{
    ClipModel, ClipModelRef, CostPurpose, HookModel, Money, MoneyError, ProductionMode, Provider,
    RepositoryError, ScenePlanSize, Script, SpendCap, StretchLimit, VideoFormat, VideoLength,
    VideoProject, VideoProjectId, ad_scenes_on, default_spend_cap, typical_ad_scenes,
    typical_length, typical_scenes,
};

use crate::costs::{BudgetConsent, CapReached, PlannedCall, SpendEstimate};
use crate::video_models::OwnClip;
use crate::{Bardo, KeyState, ScriptError};

/// About how many characters a second of narration reads, before the
/// narration exists.
const CHARS_PER_SECOND: u64 = bardo_domain::NARRATION_CHARS_PER_SECOND;

impl Bardo {
    /// About how many characters are said in a video with no script yet.
    pub(crate) fn said_ahead(&self, video: &VideoProject) -> Result<usize, RepositoryError> {
        let format = self.video_format(video)?;
        let length = video
            .length
            .map_or_else(|| typical_length(format), VideoLength::duration);
        Ok((length.as_secs() * CHARS_PER_SECOND) as usize)
    }

    /// About how long a video with no narration yet will be.
    pub(crate) fn length_to_come(&self, video: &VideoProject) -> Result<Duration, RepositoryError> {
        let format = self.video_format(video)?;
        let script = self.scripts.script(video.id)?;
        Ok(length_unsaid(video, format, script.as_ref()))
    }
}

/// How long a video with no narration yet is about to be: its script's
/// length read aloud, else what it aims at.
fn length_unsaid(video: &VideoProject, format: VideoFormat, script: Option<&Script>) -> Duration {
    match script {
        Some(script) => Duration::from_secs(
            (script.text().as_str().chars().count() as u64).div_ceil(CHARS_PER_SECOND),
        ),
        None => video
            .length
            .map_or_else(|| typical_length(format), VideoLength::duration),
    }
}

/// How many people a plan not made yet is counted with: one portrait.
const TYPICAL_CAST: usize = 1;

/// What the rest of a video would cost in one mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModeEstimate {
    pub mode: ProductionMode,
    /// What is left to make, priced.
    pub remaining: Money,
    /// Whether some call has no rate, so `remaining` is short.
    pub partial: bool,
    /// How many clips are left to make.
    pub clips: usize,
    /// A provider the mode's clips call that has no key saved.
    pub missing_key: Option<Provider>,
}

/// A project's production mode, its estimate in every mode and its cap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionView {
    /// The mode the project is made in: its own, else its channel's.
    pub mode: ProductionMode,
    /// The project's own mode; `None` follows the channel.
    pub own: Option<ProductionMode>,
    pub channel_mode: ProductionMode,
    /// The model its animated hook is made with.
    pub hook_model: HookModel,
    /// For a video in *Animated hook* that keeps the model from before
    /// (#862): what the rest of it would cost with today's. `None` for
    /// every other, and for one whose own clip model stands over both.
    pub hook_move: Option<ModeEstimate>,
    /// What the video cost so far.
    pub spent: Money,
    /// The cap in force; `None` without one.
    pub cap: Option<Money>,
    /// Where the cap comes from: the default, the user, or nowhere.
    pub cap_choice: SpendCap,
    /// The default cap of the video's format, for the offer and for going
    /// back to it.
    pub default_cap: Money,
    /// One per mode, in [`ProductionMode::ALL`] order.
    pub estimates: Vec<ModeEstimate>,
}

impl ProductionView {
    /// The estimate in `mode`.
    pub fn estimate(&self, mode: ProductionMode) -> Option<&ModeEstimate> {
        self.estimates.iter().find(|estimate| estimate.mode == mode)
    }

    /// What the whole video would cost in `mode`: spent so far plus what
    /// is left.
    pub fn total(&self, mode: ProductionMode) -> Option<Money> {
        self.estimate(mode)
            .map(|estimate| self.spent.saturating_add(estimate.remaining))
    }

    /// The clip model the video's mode names; `None` when it names none.
    pub fn mode_model(&self) -> Option<ClipModelRef> {
        self.mode.clip_model(self.hook_model)
    }

    /// What the whole video would cost with its hook made by today's
    /// model; `None` when there is nothing to move.
    pub fn hook_move_total(&self) -> Option<Money> {
        self.hook_move
            .as_ref()
            .map(|estimate| self.spent.saturating_add(estimate.remaining))
    }

    /// Whether the whole video, in its mode, would cost more than its cap.
    pub fn over_cap(&self) -> bool {
        self.cap
            .zip(self.total(self.mode))
            .is_some_and(|(cap, total)| total > cap)
    }
}

/// One scene as the estimate sees it: when it starts, how long it runs,
/// whether it still needs an image or a clip, and its own clip model.
struct PlannedScene {
    start: Duration,
    length: Duration,
    needs_image: bool,
    needs_clip: bool,
    /// The clip a stopped job holds paid for (#297): the one it needs, in
    /// a mode that makes it with the same model.
    paid: Option<crate::clips::PaidAhead>,
    own_model: Option<bardo_domain::ClipModelRef>,
    /// How long the scene before lasts, when its clip extends that one
    /// (#494) with a model that does.
    extends: Option<Duration>,
    /// The final its draft still owes (#617): a draft clip in use or
    /// waiting for review, or one a provider is making, that its model
    /// can still finish or upscale.
    owed_final: Option<PlannedCall>,
}

/// What is left to make before the clips, the same in every mode.
struct VideoWork {
    calls: Vec<PlannedCall>,
    scenes: Vec<PlannedScene>,
    /// How far the channel's clips stretch; `None` when they cover every
    /// scene.
    stretch: Option<StretchLimit>,
    /// Whether the channel makes drafts first (#604): a clip left to make
    /// is then a draft and its final.
    drafts: bool,
    /// The clip model the video picked for itself (#607): it comes before
    /// every mode's.
    own_clip: OwnClip,
    /// The model *Animated hook* makes the video's clips with (#862).
    hook_model: HookModel,
}

/// What a step makes of its video's scenes, so that what is left of the
/// video is said without it (#978). Of the script, the narration and the
/// plan the calls tell; of a scene only the step knows which it is, and a
/// scene made again is not in what is left.
#[derive(Debug, Default)]
pub(crate) struct StepMakes {
    /// The scenes it draws.
    pub(crate) images: Vec<usize>,
    /// The people whose portrait it draws because it was asked to.
    pub(crate) portraits: Vec<usize>,
    /// The scenes whose clip it pays for, each with the final its draft
    /// will owe.
    pub(crate) clips: Vec<(usize, Option<PlannedCall>)>,
    /// The custom scenes it writes.
    pub(crate) pages: Vec<usize>,
}

/// Whether a call for `purpose` makes something a video has once: it is
/// left to make only while the video lacks it.
fn made_once(purpose: CostPurpose) -> bool {
    matches!(
        purpose,
        CostPurpose::Script
            | CostPurpose::ClaimsCheck
            | CostPurpose::DossierCheck
            | CostPurpose::Narration
            | CostPurpose::ScenePlan
    )
}

/// The cap the user typed; `None` when nothing was.
pub(crate) fn typed_cap(typed: &str) -> Result<Option<Money>, ScriptError> {
    match typed.trim() {
        "" => Ok(None),
        typed => {
            let cap = Money::parse(typed).map_err(|error| match error {
                MoneyError::Required | MoneyError::Invalid => ScriptError::CapInvalid,
                error => ScriptError::CapAmount(error),
            })?;
            if cap.is_zero() {
                return Err(ScriptError::CapInvalid);
            }
            Ok(Some(cap))
        }
    }
}

impl Bardo {
    /// How `project` is produced: its own mode, else its channel's (the
    /// default mode when the channel is gone).
    pub fn production_mode(
        &self,
        project: &VideoProject,
    ) -> Result<ProductionMode, RepositoryError> {
        let details = self.video_details(project)?;
        Ok(project
            .production(details.map_or(ProductionMode::default(), |details| details.production())))
    }

    /// Sets the project's own mode, or goes back to the channel's
    /// (`None`). What was made stays; the next clips follow the new mode.
    pub fn set_project_production(
        &self,
        project: VideoProjectId,
        mode: Option<ProductionMode>,
    ) -> Result<VideoProject, ScriptError> {
        let mut project = self.production_project(project)?;
        self.themes.set_project_production(project.id, mode)?;
        project.production = mode;
        Ok(project)
    }

    /// Moves a video from before (#862) to the model today's *Animated
    /// hook* makes its clips with. Clips made already stay.
    pub fn use_new_hook(&self, project: VideoProjectId) -> Result<VideoProject, ScriptError> {
        let mut project = self.production_project(project)?;
        let model = HookModel::default();
        self.themes.set_project_hook_model(project.id, model)?;
        project.hook_model = model;
        Ok(project)
    }

    /// Sets what the video may cost before Bardo asks, from the amount the
    /// user typed; nothing typed takes the cap away. Either way the default
    /// is no longer offered: the user has chosen.
    pub fn set_spend_cap(
        &self,
        project: VideoProjectId,
        typed: &str,
    ) -> Result<VideoProject, ScriptError> {
        let cap = typed_cap(typed)?.map_or(SpendCap::Off, SpendCap::Own);
        // Saving the default as the field shows it leaves the video on the
        // default.
        let saved = self.production_project(project)?;
        let shown = default_spend_cap(self.video_format(&saved)?);
        let cap = match cap {
            SpendCap::Own(amount) if saved.spend_cap == SpendCap::Default && amount == shown => {
                SpendCap::Default
            }
            cap => cap,
        };
        self.save_spend_cap(project, cap)
    }

    /// Gives the video the default cap of its format, which it then
    /// follows: what a new video has, what a video from before default caps
    /// is offered, and the way back from an amount of the user's.
    pub fn use_default_spend_cap(
        &self,
        project: VideoProjectId,
    ) -> Result<VideoProject, ScriptError> {
        self.save_spend_cap(project, SpendCap::Default)
    }

    /// Keeps a video from before default caps without one: the answer
    /// "no" to the offer, after which it is not made again.
    pub fn decline_default_spend_cap(
        &self,
        project: VideoProjectId,
    ) -> Result<VideoProject, ScriptError> {
        self.save_spend_cap(project, SpendCap::Off)
    }

    fn save_spend_cap(
        &self,
        project: VideoProjectId,
        cap: SpendCap,
    ) -> Result<VideoProject, ScriptError> {
        let mut project = self.production_project(project)?;
        self.themes.set_project_spend_cap(project.id, cap)?;
        project.spend_cap = cap;
        Ok(project)
    }

    fn production_project(&self, id: VideoProjectId) -> Result<VideoProject, ScriptError> {
        self.themes
            .project(id)?
            .filter(|project| project.owner == self.profile.id)
            .ok_or(ScriptError::ProjectNotFound)
    }

    /// The project's mode, its estimate in every mode and its cap.
    pub fn production(&self, project: VideoProjectId) -> Result<ProductionView, ScriptError> {
        let project = self.production_project(project)?;
        let _writing = self.writing_for(project.id);
        let channel_mode = self
            .video_details(&project)?
            .map_or(ProductionMode::default(), |details| details.production());
        let mut work = self.video_work(&project)?;
        let models = self.clip_models();
        let channel_model = self.channel_clip_model(&models, &project)?;
        let mut estimates = Vec::with_capacity(ProductionMode::ALL.len());
        for mode in ProductionMode::ALL {
            estimates.push(self.mode_estimate(&work, mode, &models, channel_model.as_ref())?);
        }
        let mode = project.production(channel_mode);
        let moves = mode == ProductionMode::AnimatedHook
            && project.hook_model != HookModel::default()
            && work.own_clip == OwnClip::Follows
            && !project.is_highlight();
        let hook_move = match moves {
            true => {
                work.hook_model = HookModel::default();
                Some(self.mode_estimate(&work, mode, &models, channel_model.as_ref())?)
            }
            false => None,
        };
        let format = self.video_format(&project)?;
        Ok(ProductionView {
            mode,
            hook_model: project.hook_model,
            hook_move,
            own: project.production,
            channel_mode,
            spent: self.project_spend(project.id)?,
            cap: project.spend_cap.amount(format),
            cap_choice: project.spend_cap,
            default_cap: default_spend_cap(format),
            estimates,
        })
    }

    /// What the rest of `project` would cost in its mode besides a step
    /// that sends `calls` and makes `makes`.
    fn remaining_besides(
        &self,
        project: &VideoProject,
        calls: &[PlannedCall],
        makes: &StepMakes,
    ) -> Result<Money, RepositoryError> {
        let _writing = self.writing_for(project.id);
        let mut work = self.video_work_besides(project, makes)?;
        work.calls.retain(|left| {
            !(made_once(left.purpose) && calls.iter().any(|call| call.purpose == left.purpose))
        });
        let models = self.clip_models();
        let channel_model = self.channel_clip_model(&models, project)?;
        let mode = self.production_mode(project)?;
        Ok(self
            .mode_estimate(&work, mode, &models, channel_model.as_ref())?
            .remaining)
    }

    /// What is left to make of `project` before its clips.
    fn video_work(&self, project: &VideoProject) -> Result<VideoWork, RepositoryError> {
        self.video_work_besides(project, &StepMakes::default())
    }

    /// [`Self::video_work`] once a step made `makes`.
    fn video_work_besides(
        &self,
        project: &VideoProject,
        makes: &StepMakes,
    ) -> Result<VideoWork, RepositoryError> {
        // A highlight is made once it is cut: nothing is written, voiced or
        // drawn for it (#709).
        if project.is_highlight() {
            return Ok(VideoWork {
                calls: Vec::new(),
                scenes: Vec::new(),
                stretch: self.channel_clip_stretch(project)?,
                drafts: self.channel_clip_drafts(project)?,
                own_clip: self.own_clip(&self.clip_models(), project.id)?,
                hook_model: project.hook_model,
            });
        }
        let format = self.video_format(project)?;
        let script = self.scripts.script(project.id)?;
        let narration = self.narrations.narration(project.id)?;
        let plan = self.scene_plans.scene_plan(project.id)?;
        let mut calls = Vec::new();
        if script.is_none() {
            calls.push(PlannedCall::new(Provider::Claude, CostPurpose::Script, 1));
            // An ad's script is checked against its claims as it is
            // written.
            if project.is_ad() {
                calls.push(crate::claims_check::check_call_ahead());
            }
            // So is a script whose dossier has a confirmed entry (#438).
            if let Some(dossier) = self.dossier_check_brief(project)? {
                calls.push(dossier.call_ahead());
            }
        }
        let length = match &narration {
            Some(narration) => narration.duration,
            None => length_unsaid(project, format, script.as_ref()),
        };
        if narration.is_none() {
            let characters = match &script {
                Some(script) => script.text().as_str().chars().count(),
                None => (length.as_secs() * CHARS_PER_SECOND) as usize,
            };
            // The provider of the narrator's voice reads it (#575).
            let narrator = self.narrator(project)?;
            calls.extend(self.narration_calls_by(project, narrator.as_ref(), characters)?);
        }
        let (scenes, portraits) = match &plan {
            Some(plan) => {
                let being_made = self.clips_being_made(plan);
                let models = self.clip_models();
                let mut drafts_made = self.finals_of_drafts_being_made(plan, &models);
                // The clips a stopped job holds paid for are in Costs too,
                // and animating their scenes fetches them (#297).
                let mut paid = self.clips_paid_ahead(project, plan)?;
                let now = std::time::SystemTime::now();
                let scenes: Vec<PlannedScene> = plan
                    .scenes()
                    .iter()
                    .enumerate()
                    .map(|(index, scene)| {
                        let made = makes.clips.iter().find(|(of, _)| *of == index);
                        PlannedScene {
                            start: scene.start,
                            length: scene.duration(),
                            // A scene Bardo composes from a product image
                            // (#278) is free: nothing is drawn or animated
                            // for it.
                            needs_image: scene.needs_drawing() && !makes.images.contains(&index),
                            // A clip waiting for review is already paid for,
                            // and so is one a provider is making.
                            needs_clip: made.is_none()
                                && scene.clip().is_none()
                                && scene.pending_clip().is_none()
                                && !being_made.contains(&index)
                                && !scene.is_undrawn(),
                            paid: paid.remove(&index),
                            own_model: scene.clip_model().cloned(),
                            extends: crate::clips::asks_to_extend(scene, index)
                                .then(|| plan.length_before(index)),
                            // The clip waiting for review is the one to finish
                            // next, else the one a provider is making, else
                            // the one in use.
                            // The step's own clip will be the one that waits.
                            owed_final: match (made, scene.pending_clip()) {
                                (Some((_, owed)), _) => owed.clone(),
                                (None, Some(pending)) => Self::final_owed(&models, pending, now),
                                (None, None) if being_made.contains(&index) => {
                                    drafts_made.remove(&index)
                                }
                                (None, None) => scene
                                    .clip()
                                    .and_then(|clip| Self::final_owed(&models, clip, now)),
                            },
                        }
                    })
                    .collect();
                // Its pages still to write, as they usually go (#741).
                calls.extend(self.custom_calls_ahead(project.id, plan, &makes.pages));
                let style = &self.video_look(project)?;
                let look = self.world_book.look_of(project, style);
                // The people, places and objects the missing images show,
                // but those drawn on the way to the step's own.
                let mut shown = makes.images.clone();
                shown.extend(
                    plan.missing_images()
                        .into_iter()
                        .filter(|index| !makes.images.contains(index)),
                );
                let drawn = plan.missing_portraits(&makes.images, style);
                let portraits = plan
                    .missing_portraits(&shown, style)
                    .into_iter()
                    .filter(|member| !drawn.contains(member) && !makes.portraits.contains(member))
                    .count();
                let world = self
                    .world_book
                    .missing_pictures(plan, &shown, &look)
                    .saturating_sub(self.world_book.missing_pictures(plan, &makes.images, &look));
                (scenes, portraits + world)
            }
            None => {
                // Sized as the Scenes stage sizes it, from the narration or
                // from the length it will about have.
                let proposes = self
                    .video_details(project)?
                    .is_some_and(|details| details.propose_composed());
                let custom = self.may_propose_custom(project)?;
                let maps = self.may_propose_maps(project)?;
                let longest = self.cost_book.longest_answer();
                let built_as = project.built_as(format);
                let proposing = |size: ScenePlanSize| {
                    size.built_as(built_as)
                        .proposing_within(proposes, longest)
                        .proposing_custom_within(custom, longest)
                        .proposing_maps_within(maps, longest)
                };
                calls.push(crate::scenes::sized_plan_call(
                    match (&narration, project.is_ad()) {
                        (Some(narration), false) => proposing(ScenePlanSize::of(narration)),
                        (Some(narration), true) => ScenePlanSize::of_ad(narration),
                        (None, false) => proposing(ScenePlanSize::about(length)),
                        (None, true) => ScenePlanSize::about_ad(length),
                    },
                ));
                // An ad has a scene about every 3 seconds, of which its
                // product shots and its end card are composed from the
                // product's own image, when it has one: those are free.
                // Once its narration exists, its plan will have a scene
                // for each of its sentences.
                let typical: Vec<(Duration, Duration, bool)> = match project.product {
                    Some(product) => {
                        let has_image =
                            !crate::ad_scenes::ad_product_images(self.products.as_ref(), product)?
                                .is_empty();
                        match &narration {
                            Some(narration) => ad_scenes_on(narration, has_image),
                            None => typical_ad_scenes(length, has_image),
                        }
                    }
                    None => typical_scenes(length, built_as)
                        .into_iter()
                        .map(|(start, length)| (start, length, false))
                        .collect(),
                };
                let scenes = typical
                    .into_iter()
                    .map(|(start, length, composed)| PlannedScene {
                        start,
                        length,
                        needs_image: !composed,
                        needs_clip: !composed,
                        paid: None,
                        own_model: None,
                        extends: None,
                        owed_final: None,
                    })
                    .collect();
                (scenes, TYPICAL_CAST)
            }
        };
        let images = scenes.iter().filter(|scene| scene.needs_image).count() + portraits;
        if images > 0 {
            // With the picture model in force for the video (#573).
            calls.push(crate::scenes::images_call(
                &self.estimate_picture_model(Some(project.id)),
                images,
            ));
        }
        Ok(VideoWork {
            calls,
            scenes,
            stretch: self.channel_clip_stretch(project)?,
            drafts: self.channel_clip_drafts(project)?,
            own_clip: self.own_clip(&self.clip_models(), project.id)?,
            hook_model: project.hook_model,
        })
    }

    /// `work` plus the clips `mode` makes, priced.
    fn mode_estimate(
        &self,
        work: &VideoWork,
        mode: ProductionMode,
        models: &[ClipModel],
        channel_model: Option<&ClipModel>,
    ) -> Result<ModeEstimate, RepositoryError> {
        let mut calls = work.calls.clone();
        // The pictures' provider first: without its key nothing is drawn.
        let mut missing_key = work
            .calls
            .iter()
            .filter(|call| call.purpose == CostPurpose::SceneImage)
            .map(|call| call.provider)
            .find(|provider| self.work_key_state(*provider) == KeyState::NotSet);
        // A draft already made owes its final in every mode: it was asked
        // for, even on a scene the mode leaves a still (#617).
        calls.extend(
            work.scenes
                .iter()
                .filter_map(|scene| scene.owed_final.clone()),
        );
        let (of_clips, clips) = self.clip_calls_ahead(work, mode, models, channel_model);
        for (call, new_clip) in of_clips {
            if new_clip
                && missing_key.is_none()
                && self.work_key_state(call.provider) == KeyState::NotSet
            {
                missing_key = Some(call.provider);
            }
            calls.push(call);
        }
        let (remaining, partial) = self.cost_book.price(&calls)?;
        Ok(ModeEstimate {
            mode,
            remaining,
            partial,
            clips,
            missing_key,
        })
    }

    /// The calls of the clips `mode` makes of what is left of `work`, each
    /// with whether it makes a new clip, and how many clips those are.
    fn clip_calls_ahead(
        &self,
        work: &VideoWork,
        mode: ProductionMode,
        models: &[ClipModel],
        channel_model: Option<&ClipModel>,
    ) -> (Vec<(PlannedCall, bool)>, usize) {
        let default = match &work.own_clip {
            OwnClip::Is(model, _) => Some(&**model),
            OwnClip::Gone => None,
            OwnClip::Follows => Self::mode_clip_model(mode, work.hook_model, models, channel_model),
        };
        let retired = self.retired_clip_models();
        let mut calls = Vec::new();
        let mut clips = 0;
        for scene in work
            .scenes
            .iter()
            .filter(|scene| scene.needs_clip && mode.animates(scene.start))
        {
            let model = match &scene.own_model {
                Some(own) => bardo_domain::current_clip_model(models, &retired, own)
                    .map(|current| current.model),
                None => default,
            };
            let Some(model) = model else { continue };
            if let Some(paid) = scene.paid.as_ref().filter(|paid| paid.model == model.id) {
                calls.extend(paid.owed_final.clone().map(|call| (call, false)));
                continue;
            }
            clips += 1;
            let provider = model.id.provider();
            // An extension counts the most it may bill (#494).
            let extended = scene.extends.and_then(|before| {
                Some(self.extending(&model.id)?.most_seconds(
                    &model.durations,
                    scene.length,
                    before,
                    work.stretch,
                ))
            });
            let seconds =
                extended.unwrap_or_else(|| model.durations.fit(scene.length, work.stretch).seconds);
            // Drafts first (#617): a draft at its tier's rate, then its
            // final, as the Clips stage makes them.
            match model
                .draft
                .as_ref()
                .filter(|_| work.drafts && extended.is_none())
            {
                Some(tier) => {
                    let draft = PlannedCall::new(provider, CostPurpose::ClipDraft, 1)
                        .with_model(tier.model.model())
                        .with_video_seconds(seconds);
                    calls.push((draft, true));
                    calls.push((crate::clips::draft_final_call(model, tier, seconds), false));
                }
                None => {
                    let clip = PlannedCall::new(provider, CostPurpose::SceneClip, 1)
                        .with_model(model.id.model())
                        .with_video_seconds(seconds);
                    calls.push((clip, true));
                }
            }
        }
        (calls, clips)
    }

    /// The paid calls left of `project` in its mode, stage by stage: what a
    /// run ahead of it would pay for (#507). The final of a draft the video
    /// has already is the user's to ask for, and not in it.
    pub(crate) fn calls_ahead(
        &self,
        project: &VideoProject,
    ) -> Result<Vec<PlannedCall>, RepositoryError> {
        let work = self.video_work(project)?;
        let models = self.clip_models();
        let channel_model = self.channel_clip_model(&models, project)?;
        let mode = self.production_mode(project)?;
        let (clips, _) = self.clip_calls_ahead(&work, mode, &models, channel_model.as_ref());
        let mut calls = work.calls;
        // The check of a plan still to be made (#793).
        if calls
            .iter()
            .any(|call| call.purpose == CostPurpose::ScenePlan)
        {
            calls.extend(self.plan_review_ahead(project, work.scenes.len() as u64)?);
        }
        // The check of the pictures that follows their drawing (#791).
        let drawn = work.scenes.iter().filter(|scene| scene.needs_image);
        calls.extend(self.picture_review_ahead(project, drawn.count())?);
        calls.extend(clips.into_iter().map(|(call, _)| call));
        // And that of the clips that follows their making (#792), of those
        // a stopped job holds paid for too.
        let made = work
            .scenes
            .iter()
            .filter(|scene| scene.needs_clip && mode.animates(scene.start));
        calls.extend(self.clip_review_ahead(project, made.count())?);
        Ok(calls)
    }

    /// The model of `mode`'s clips for scenes without their own, in a
    /// video whose hook is made with `hook`: the mode's, else the channel's.
    pub(crate) fn mode_clip_model<'a>(
        mode: ProductionMode,
        hook: HookModel,
        models: &'a [ClipModel],
        channel_model: Option<&'a ClipModel>,
    ) -> Option<&'a ClipModel> {
        match mode.clip_model(hook) {
            Some(wanted) => models
                .iter()
                .find(|model| model.id == wanted)
                .or(channel_model),
            None => channel_model,
        }
    }

    /// `check_budget` for a job of `project`, with the video's cap: a job
    /// that would take the video's spend past it asks too, with what the
    /// rest of the video would cost. So does a call with no rate, cap or
    /// no cap: what it costs is unknown, and that is said before it runs.
    pub(crate) fn check_video_budget(
        &self,
        project: VideoProjectId,
        calls: &[PlannedCall],
        consent: BudgetConsent,
    ) -> Result<Result<(), SpendEstimate>, RepositoryError> {
        self.check_step_budget(project, calls, &StepMakes::default(), consent)
    }

    /// [`Self::check_video_budget`] for a step that makes `makes` of the
    /// video's scenes.
    pub(crate) fn check_step_budget(
        &self,
        project: VideoProjectId,
        calls: &[PlannedCall],
        makes: &StepMakes,
        consent: BudgetConsent,
    ) -> Result<Result<(), SpendEstimate>, RepositoryError> {
        if consent == BudgetConsent::Confirmed {
            return Ok(Ok(()));
        }
        let _writing = self.writing_for(project);
        let video = self.themes.project(project)?;
        // The video's own project pays, whichever project is open.
        let owner = video
            .as_ref()
            .and_then(|video| video.channel)
            .and_then(|channel| self.project_of_channel(channel));
        let mut estimate = self.estimate_for(owner, calls)?;
        if let Some(project) = video
            && let Some(cap) = project.spend_cap.amount(self.video_format(&project)?)
        {
            let spent = self.project_spend(project.id)?;
            // A clip counts from when its provider accepts it; other jobs
            // still running count once they record what they spent.
            if estimate.passes(spent, cap) {
                estimate.cap = Some(CapReached {
                    cap,
                    spent,
                    step: estimate.total(),
                    rest: self.remaining_besides(&project, calls, makes)?,
                    one_of_several: false,
                });
            }
        }
        Ok(if estimate.asks() {
            Err(estimate)
        } else {
            Ok(())
        })
    }
}

#[cfg(test)]
mod cap_tests;

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use bardo_domain::{ChannelDraft, VideoFormat};

    use super::*;
    use crate::SceneError;
    use crate::scenes::tests::{Harness, done, project};

    /// A harness whose video providers include Kling, as the app's do.
    fn harness() -> Harness {
        let mut h = Harness::new();
        h.more_clips.push(Arc::new(bardo_ai::KlingClips::new()));
        h
    }

    fn remaining(view: &ProductionView, mode: ProductionMode) -> Money {
        view.estimate(mode).unwrap().remaining
    }

    // Before anything is made, from the rate table and the first guesses:
    // Claude writes the script (1,300 tokens in, 8,000 out at US$ 4 and
    // US$ 20 a million: US$ 0.1652) and plans the scenes (3,500 in, and
    // out what a plan of the video's length writes); ElevenLabs reads 15
    // characters a second at US$ 0.08 a thousand; Nano Banana draws a
    // scene every 6 seconds (3, in a Short's first ten) and one portrait at US$ 0.05796 each (1,680
    // image tokens at US$ 30 a million, 40 in at US$ 1.50, 1,000 of thought
    // out at US$ 7.50).
    const SCRIPT: u64 = 165_200;
    const IMAGE: u64 = 57_960;

    /// A plan of `scenes` scenes: 600 tokens once, 160 a scene and 10,000
    /// of thought, at US$ 20 a million, after 3,500 tokens in.
    const fn plan(scenes: u64) -> u64 {
        14_000 + (600 + scenes * 160 + 10_000) * 20
    }

    #[test]
    fn a_short_and_a_long_video_are_priced_from_the_rate_table_before_anything_is_made() {
        let h = harness();
        let app = h.start();
        let long = project(&app);
        let short = project(&app);
        app.set_project_format(short.id, Some(VideoFormat::Short))
            .unwrap();

        // A minute: 900 characters, twelve scenes and a portrait: four of 3
        // seconds, which are the hook, then eight of 6. Kling 3.0 makes any
        // length from 3 seconds up, so the hook pays its 12 seconds and
        // premium all 60, at US$ 0.112. Kling 2.6 makes 5 or 10 at US$ 0.042
        // a second, and a scene of 6 seconds is within what 5 stretches to.
        let view = app.production(short.id).unwrap();
        let economy = SCRIPT + plan(12) + 72_000 + 13 * IMAGE;
        assert_eq!(view.spent, Money::ZERO);
        assert_eq!(
            remaining(&view, ProductionMode::Economy),
            Money::from_micros(economy)
        );
        assert_eq!(
            remaining(&view, ProductionMode::AnimatedHook),
            Money::from_micros(economy + 12 * 112_000)
        );
        assert_eq!(
            remaining(&view, ProductionMode::AllAnimated),
            Money::from_micros(economy + 60 * 42_000)
        );
        assert_eq!(
            remaining(&view, ProductionMode::Premium),
            Money::from_micros(economy + 60 * 112_000)
        );
        let hook = view.estimate(ProductionMode::AnimatedHook).unwrap();
        assert_eq!(hook.clips, 4);
        assert!(!hook.partial);
        assert_eq!(hook.missing_key, Some(Provider::Kling));
        assert_eq!(view.estimate(ProductionMode::Economy).unwrap().clips, 0);

        // Eight minutes: 7,200 characters, 80 scenes and a portrait. Its
        // hook is the scenes at 0 and 6 seconds.
        let view = app.production(long.id).unwrap();
        let economy = SCRIPT + plan(80) + 576_000 + 81 * IMAGE;
        assert_eq!(
            remaining(&view, ProductionMode::Economy),
            Money::from_micros(economy)
        );
        assert_eq!(
            remaining(&view, ProductionMode::AnimatedHook),
            Money::from_micros(economy + 12 * 112_000)
        );
        assert_eq!(
            remaining(&view, ProductionMode::AllAnimated),
            Money::from_micros(economy + 400 * 42_000)
        );
        assert_eq!(
            remaining(&view, ProductionMode::Premium),
            Money::from_micros(economy + 480 * 112_000)
        );
        assert_eq!(view.total(view.mode), Some(remaining(&view, view.mode)));
    }

    #[test]
    fn a_channel_that_covers_every_scene_pays_for_the_longer_clips() {
        let h = harness();
        let app = h.start();
        let short = project(&app);
        app.set_project_format(short.id, Some(VideoFormat::Short))
            .unwrap();
        let stretched = app.production(short.id).unwrap();
        let channel = app
            .channels()
            .unwrap()
            .into_iter()
            .find(|channel| Some(channel.id) == short.channel)
            .unwrap();
        app.update_channel(
            channel.id,
            bardo_domain::ChannelDraft {
                clip_fit: bardo_domain::ClipFit::Cover,
                ..bardo_domain::ChannelDraft::from(&channel.details)
            },
        )
        .unwrap();

        // Each 6 second scene pays for 10 seconds of Kling 2.6 and the
        // last 4 are trimmed; each of 3 still pays for 5.
        let covered = app.production(short.id).unwrap();
        let economy = SCRIPT + plan(12) + 72_000 + 13 * IMAGE;
        assert_eq!(
            remaining(&covered, ProductionMode::AnimatedHook),
            Money::from_micros(economy + 12 * 112_000)
        );
        assert_eq!(
            remaining(&covered, ProductionMode::AllAnimated),
            Money::from_micros(economy + 100 * 42_000)
        );
        assert_eq!(
            remaining(&stretched, ProductionMode::AllAnimated),
            Money::from_micros(economy + 60 * 42_000)
        );
        // A model of any length is asked for what the scene needs either
        // way.
        assert_eq!(
            remaining(&covered, ProductionMode::Premium),
            remaining(&stretched, ProductionMode::Premium)
        );
    }

    #[test]
    fn a_video_from_before_keeps_its_hooks_model_until_it_is_moved() {
        let h = harness();
        let app = h.start();
        let short = project(&app);
        app.set_project_format(short.id, Some(VideoFormat::Short))
            .unwrap();
        let fresh = app.production(short.id).unwrap();
        assert_eq!(fresh.hook_model, HookModel::Kling30);
        assert_eq!(fresh.hook_move, None, "nothing to move");
        let shown = |app: &Bardo| app.video_models(short.id).unwrap().clip_followed;
        assert_eq!(
            shown(&app),
            ProductionMode::AnimatedHook.clip_model(HookModel::Kling30)
        );

        app.themes
            .set_project_hook_model(short.id, HookModel::Kling26)
            .unwrap();
        // Four scenes of 3 seconds, each a clip of 5 from Kling 2.6.
        let before = app.production(short.id).unwrap();
        let economy = SCRIPT + plan(12) + 72_000 + 13 * IMAGE;
        assert_eq!(before.hook_model, HookModel::Kling26);
        assert_eq!(
            before.mode_model(),
            ProductionMode::AnimatedHook.clip_model(HookModel::Kling26)
        );
        assert_eq!(
            shown(&app),
            ProductionMode::AnimatedHook.clip_model(HookModel::Kling26)
        );
        assert_eq!(
            remaining(&before, ProductionMode::AnimatedHook),
            Money::from_micros(economy + 20 * 42_000)
        );
        // Every other mode costs what it did.
        for mode in ProductionMode::ALL {
            if mode != ProductionMode::AnimatedHook {
                assert_eq!(before.estimate(mode), fresh.estimate(mode), "{mode:?}");
            }
        }
        // The offer names what the video would cost once moved.
        assert_eq!(
            before.hook_move_total(),
            fresh.total(ProductionMode::AnimatedHook)
        );

        app.use_new_hook(short.id).unwrap();
        let moved = app.production(short.id).unwrap();
        assert_eq!(moved.hook_model, HookModel::Kling30);
        assert_eq!(moved.hook_move, None);
        assert_eq!(moved.estimates, fresh.estimates);
        assert_eq!(
            shown(&app),
            ProductionMode::AnimatedHook.clip_model(HookModel::Kling30)
        );
        assert!(matches!(
            app.use_new_hook(VideoProjectId::new()),
            Err(ScriptError::ProjectNotFound)
        ));
    }

    #[test]
    fn a_video_whose_clips_the_hook_does_not_decide_is_not_offered_the_new_one() {
        let h = harness();
        let app = h.start();
        let project = project(&app);
        app.themes
            .set_project_hook_model(project.id, HookModel::Kling26)
            .unwrap();
        let offered = |app: &Bardo| app.production(project.id).unwrap().hook_move.is_some();
        assert!(offered(&app));
        for mode in ProductionMode::ALL {
            app.set_project_production(project.id, Some(mode)).unwrap();
            assert_eq!(offered(&app), mode == ProductionMode::AnimatedHook);
        }
        app.set_project_production(project.id, None).unwrap();
        // Its own clip model stands over the mode's.
        let own = app.clip_models()[0].id.clone();
        app.set_video_clip_model(project.id, Some(own)).unwrap();
        assert!(!offered(&app));
    }

    #[test]
    fn a_project_follows_its_channel_until_it_picks_its_own_mode() {
        let h = harness();
        let app = h.start();
        let project = project(&app);
        let view = app.production(project.id).unwrap();
        assert_eq!(view.channel_mode, ProductionMode::AnimatedHook);
        assert_eq!((view.mode, view.own), (ProductionMode::AnimatedHook, None));

        let own = app
            .set_project_production(project.id, Some(ProductionMode::Economy))
            .unwrap();
        assert_eq!(own.production, Some(ProductionMode::Economy));
        assert_eq!(
            app.production(project.id).unwrap().mode,
            ProductionMode::Economy
        );
        app.set_project_production(project.id, None).unwrap();
        assert_eq!(
            app.production(project.id).unwrap().mode,
            ProductionMode::AnimatedHook
        );
        assert!(matches!(
            app.set_project_production(VideoProjectId::new(), None),
            Err(ScriptError::ProjectNotFound)
        ));
    }

    #[test]
    fn the_estimate_counts_only_what_is_left_to_make() {
        let h = harness();
        let app = h.start();
        let (project, plan) = h.planned_project(&app);
        app.set_project_production(project.id, Some(ProductionMode::Economy))
            .unwrap();
        let view = app.production(project.id).unwrap();
        // Only the images are left: one per scene, nobody to portray.
        assert_eq!(
            remaining(&view, ProductionMode::Economy),
            Money::from_micros(plan.scenes().len() as u64 * IMAGE)
        );
        done(
            &app,
            app.generate_scene_images(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
        let view = app.production(project.id).unwrap();
        assert_eq!(remaining(&view, ProductionMode::Economy), Money::ZERO);
        assert_eq!(view.total(ProductionMode::Economy), Some(view.spent));
    }

    #[test]
    fn a_clip_waiting_for_review_is_not_counted_again() {
        // The harness's own clip model, which needs no key.
        let h = Harness::new();
        let app = h.start();
        let (project, plan) = h.drawn_project(&app);
        app.set_project_production(project.id, Some(ProductionMode::ChannelModel))
            .unwrap();
        let clips = |app: &Bardo| {
            app.production(project.id)
                .unwrap()
                .estimate(ProductionMode::ChannelModel)
                .unwrap()
                .clips
        };
        assert_eq!(clips(&app), plan.scenes().len());
        done(
            &app,
            app.generate_scene_clip(project.id, 0, BudgetConsent::Ask)
                .unwrap(),
        );
        assert!(
            app.scenes(project.id).unwrap().plan.unwrap().scenes()[0]
                .pending_clip()
                .is_some()
        );
        assert_eq!(clips(&app), plan.scenes().len() - 1);
    }

    #[test]
    fn animate_missing_follows_the_mode() {
        let h = harness();
        // Thirty seconds of narration over three scenes: the last ones
        // start past the hook.
        *h.speech.length.lock().unwrap() = Duration::from_secs(30);
        let app = h.start();
        let (project, plan) = h.drawn_project(&app);
        let starts: Vec<Duration> = plan.scenes().iter().map(|scene| scene.start).collect();
        let hook: Vec<usize> = (0..starts.len())
            .filter(|&index| starts[index] < bardo_domain::HOOK_LENGTH)
            .collect();
        assert!(!hook.is_empty() && hook.len() < starts.len(), "{starts:?}");

        let view = app.scenes(project.id).unwrap().clips;
        assert_eq!(view.mode, ProductionMode::AnimatedHook);
        assert_eq!(view.missing, hook);
        // Kling 3.0 at 1080p animates the hook of a new video.
        assert_eq!(
            view.default_model.as_ref().map(|model| model.id.model()),
            Some("kling-3.0/1080p")
        );

        app.set_project_production(project.id, Some(ProductionMode::Economy))
            .unwrap();
        assert!(app.scenes(project.id).unwrap().clips.missing.is_empty());
        assert!(matches!(
            app.generate_missing_clips(project.id, BudgetConsent::Ask),
            Err(SceneError::NothingToAnimate)
        ));
        // A scene can still be animated by hand.
        assert!(
            app.scenes(project.id).unwrap().clips.scenes[2]
                .model
                .is_some()
        );

        // Channels from before modes animate every scene with their model.
        let channel = app
            .channels()
            .unwrap()
            .into_iter()
            .find(|channel| Some(channel.id) == project.channel)
            .unwrap();
        app.update_channel(
            channel.id,
            ChannelDraft {
                production: ProductionMode::ChannelModel,
                ..ChannelDraft::from(&channel.details)
            },
        )
        .unwrap();
        app.set_project_production(project.id, None).unwrap();
        let view = app.scenes(project.id).unwrap().clips;
        assert_eq!(view.missing, (0..starts.len()).collect::<Vec<_>>());
        assert_eq!(
            view.default_model.map(|model| model.id),
            app.clip_models().first().map(|model| model.id.clone())
        );
    }

    #[test]
    fn a_new_video_starts_on_the_default_cap_and_a_job_past_it_asks() {
        let h = harness();
        let app = h.start();
        let project = h.narrated_project(&app);
        let view = app.production(project.id).unwrap();
        assert_eq!(view.cap_choice, SpendCap::Default);
        // The harness's channel makes long videos.
        assert_eq!(view.default_cap, bardo_domain::DEFAULT_LONG_CAP);
        assert_eq!(view.cap, Some(view.default_cap));

        // Under the default nothing asks.
        h.answer(crate::scenes::tests::plan_answer());
        done(
            &app,
            app.plan_scenes(project.id, false, BudgetConsent::Ask)
                .unwrap(),
        );
        // Images at a hundred times their price pass it: the job asks,
        // though the user never set a cap.
        app.save_rate(
            Provider::Gemini,
            bardo_ai::gemini::IMAGE_MODEL,
            bardo_domain::Meter::ImageTokens,
            "6000",
        )
        .unwrap();
        let Err(SceneError::OverBudget(estimate)) =
            app.generate_scene_images(project.id, BudgetConsent::Ask)
        else {
            panic!("the images would pass the default cap");
        };
        assert_eq!(estimate.cap.unwrap().cap, view.default_cap);
        assert!(estimate.unpriced.is_empty());

        // Saving the default as the field shows it keeps the video on it;
        // another amount is the user's own, and the default comes back.
        let shown = view.default_cap.to_string();
        assert_eq!(
            app.set_spend_cap(project.id, &shown).unwrap().spend_cap,
            SpendCap::Default
        );
        // So does the field as each language fills it (#782).
        for shown in ["20.00", "20,00", "20", "US$\u{a0}20,00"] {
            assert_eq!(
                app.set_spend_cap(project.id, shown).unwrap().spend_cap,
                SpendCap::Default,
                "{shown}"
            );
        }
        let own = app.set_spend_cap(project.id, "7,50").unwrap().spend_cap;
        assert_eq!(own, SpendCap::Own(Money::from_cents(750)));
        let own = app.set_spend_cap(project.id, "7.50").unwrap().spend_cap;
        assert_eq!(own, SpendCap::Own(Money::from_cents(750)));
        assert_eq!(
            app.set_spend_cap(project.id, &shown).unwrap().spend_cap,
            SpendCap::Own(view.default_cap),
            "typed after an amount of the user's, it is one too"
        );
        let back = app.use_default_spend_cap(project.id).unwrap();
        assert_eq!(back.spend_cap, SpendCap::Default);
    }

    #[test]
    fn a_video_from_before_default_caps_has_none_until_the_offer_is_answered() {
        use bardo_domain::ThemeRepository as _;

        let h = harness();
        let app = h.start();
        let project = h.narrated_project(&app);
        let other = h.narrated_project(&app);
        for id in [project.id, other.id] {
            h.db.set_project_spend_cap(id, SpendCap::NotOffered)
                .unwrap();
        }

        // Offered, and without a cap meanwhile: nothing changes for the
        // video until the user answers.
        let view = app.production(project.id).unwrap();
        assert_eq!(view.cap_choice, SpendCap::NotOffered);
        assert!(view.cap_choice.is_offer_due());
        assert_eq!(view.cap, None);
        assert!(!view.over_cap());

        let taken = app.use_default_spend_cap(project.id).unwrap();
        assert_eq!(taken.spend_cap, SpendCap::Default);
        let view = app.production(project.id).unwrap();
        assert_eq!(view.cap, Some(view.default_cap));
        assert!(!view.cap_choice.is_offer_due());

        // "No" is kept, so the offer is not made again.
        let declined = app.decline_default_spend_cap(other.id).unwrap();
        assert_eq!(declined.spend_cap, SpendCap::Off);
        let view = app.production(other.id).unwrap();
        assert_eq!(view.cap, None);
        assert!(!view.cap_choice.is_offer_due());
    }

    #[test]
    fn a_model_without_a_rate_asks_whatever_the_cap() {
        let h = harness();
        let app = h.start();
        let project = h.narrated_project(&app);
        app.set_spend_cap(project.id, "").unwrap();
        let nameless = PlannedCall::new(Provider::Kling, CostPurpose::SceneClip, 1)
            .with_model("nameless-9")
            .with_video_seconds(5);
        let priced = crate::scenes::images_call(&crate::pictures::default_picture(), 2);

        // No cap and no budget, and it still asks: its price is unknown.
        let estimate = app
            .check_video_budget(
                project.id,
                &[priced.clone(), nameless.clone()],
                BudgetConsent::Ask,
            )
            .unwrap()
            .unwrap_err();
        assert!(estimate.asks() && estimate.is_partial());
        assert_eq!(estimate.cap, None);
        assert!(estimate.over_budget().next().is_none());
        assert_eq!(
            estimate.unpriced,
            [(Provider::Kling, "nameless-9".to_owned())]
        );
        // What has a price is still counted.
        assert_eq!(
            estimate.total(),
            app.estimate(std::slice::from_ref(&priced)).unwrap().total()
        );

        assert!(
            app.check_video_budget(project.id, &[nameless], BudgetConsent::Confirmed)
                .unwrap()
                .is_ok()
        );
        assert!(
            app.check_video_budget(project.id, &[priced], BudgetConsent::Ask)
                .unwrap()
                .is_ok(),
            "a priced call under every limit does not ask"
        );
    }

    #[test]
    fn the_cap_stops_a_job_that_would_pass_it_and_consent_lets_it_go_on() {
        let h = harness();
        let app = h.start();
        let project = h.narrated_project(&app);
        let spent = app.production(project.id).unwrap().spent;

        for typed in ["lots", "0", "-1"] {
            assert!(matches!(
                app.set_spend_cap(project.id, typed),
                Err(ScriptError::CapInvalid)
            ));
        }
        // An amount that could be thousands is refused, and says so.
        let error = app.set_spend_cap(project.id, "1.000").unwrap_err();
        assert_eq!(
            error.message(),
            crate::Text::MoneyError(MoneyError::Ambiguous)
        );
        // A millionth of a dollar more than spent: the plan passes it.
        let typed = spent.saturating_add(Money::from_micros(1)).to_string();
        let capped = app.set_spend_cap(project.id, &typed).unwrap();
        let cap = capped.spend_cap.own().expect("the user's amount");
        assert!(app.production(project.id).unwrap().over_cap());

        h.answer(crate::scenes::tests::plan_answer());
        let Err(SceneError::OverBudget(estimate)) =
            app.plan_scenes(project.id, false, BudgetConsent::Ask)
        else {
            panic!("the plan would pass the cap");
        };
        let reached = estimate.cap.unwrap();
        assert_eq!((reached.cap, reached.spent), (cap, spent));
        assert_eq!(reached.step, estimate.total());
        assert!(estimate.over_budget().next().is_none(), "no budget is set");

        done(
            &app,
            app.plan_scenes(project.id, false, BudgetConsent::Confirmed)
                .unwrap(),
        );
        // Without a cap nothing asks.
        assert_eq!(
            app.set_spend_cap(project.id, " ").unwrap().spend_cap,
            SpendCap::Off
        );
        assert_eq!(app.production(project.id).unwrap().cap, None);
        done(
            &app,
            app.generate_scene_images(project.id, BudgetConsent::Ask)
                .unwrap(),
        );
    }
}
