//! What the user does with 3D scenes. Everything is free; only drawing
//! takes minutes, and nothing here starts one that was not asked for.

use std::time::SystemTime;

use bardo_domain::{
    DrawFinish, ImportedModel, Job, JobId, JobKind, Make, MapError, ModelError, ModelShot,
    NoSuchScene, ReliefMap, RepositoryError, ScenePlan, SeenHow, StoredThreeDScene, SubjectError,
    ThreeDError, ThreeDScene, ThreeDState, VideoProjectId, WrittenScene,
};

use super::drawing::DrawingPayload;
use super::setup::{Setup, SetupPayload};
use super::{ModelImport, Wanted, files_of, locked};
use crate::blender_room::NotReady;
use crate::scenes::to_json;
use crate::{Bardo, SceneError};

/// Why something of a 3D scene was not done.
#[derive(Debug, thiserror::Error)]
pub enum ThreeDSceneError {
    #[error("an ad has no 3D scenes")]
    InAnAd,
    /// The Blender in force did not pass its test.
    #[error("no Blender that passed its test can draw")]
    NotReady(NotReady),
    #[error(transparent)]
    Map(#[from] MapError),
    #[error(transparent)]
    Model(#[from] ModelError),
    #[error(transparent)]
    Subject(#[from] SubjectError),
    /// There is nothing of that kind to do it with: no map, no ground, no
    /// clip.
    #[error("the scene has nothing to do it with")]
    Nothing,
    #[error("the scene was made by a newer Bardo")]
    Newer,
    /// A job is at it already.
    #[error("a job works on the scene already")]
    AtWork,
    #[error(transparent)]
    Scene(#[from] SceneError),
}

impl From<RepositoryError> for ThreeDSceneError {
    fn from(error: RepositoryError) -> Self {
        Self::Scene(SceneError::Repository(error))
    }
}

impl From<NoSuchScene> for ThreeDSceneError {
    fn from(error: NoSuchScene) -> Self {
        Self::Scene(SceneError::SceneNotFound(error))
    }
}

impl From<ThreeDError> for ThreeDSceneError {
    fn from(error: ThreeDError) -> Self {
        match error {
            ThreeDError::NoSuchScene(index) => NoSuchScene(index).into(),
            ThreeDError::Newer => Self::Newer,
        }
    }
}

impl Bardo {
    /// Changes what scene `index` keeps as a 3D scene and makes it one, as
    /// its form does: what it had stays on it, and the files it no longer
    /// holds go. A drawing of it that runs stops by itself when what it
    /// draws is no longer what the scene wants.
    pub(super) fn change_three_d(
        &self,
        project: VideoProjectId,
        index: usize,
        make: Make,
        change: impl FnOnce(&mut ThreeDScene, &Wanted) -> Result<(), ThreeDSceneError>,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        let video = self.scenes_project(project)?;
        if video.is_ad() {
            return Err(ThreeDSceneError::InAnAd);
        }
        self.scenes_idle(project)?;
        if self.clips_running(project) {
            return Err(SceneError::Busy.into());
        }
        let look = self.three_d.look_of(&video)?;
        let narration = self.narrations.narration(project)?;
        let saving = locked(&self.three_d.saving);
        let mut plan = self.own_plan(project)?;
        let scene = plan.scene(index)?;
        let wanted = Wanted::of(scene, narration.as_ref(), &look);
        let seen = plan.clone();
        let before = scene.three_d_scene().map(files_of).unwrap_or_default();
        let mut changed = Ok(());
        let moved = plan.change_three_d(
            index,
            make,
            |scene| changed = change(scene, &wanted),
            SystemTime::now(),
        )?;
        changed?;
        if moved {
            self.scene_plans.save_three_d_scene(&plan, index)?;
            let after = (plan.scene(index)?.three_d_scene())
                .map(files_of)
                .unwrap_or_default();
            self.three_d
                .remove(project, before.difference(&after).cloned());
        }
        drop(saving);
        self.saw_scene(&seen, index)?;
        self.name_waiting_quietly(project);
        Ok(plan)
    }

    /// Turns scene `index` into a 3D scene of `make`, free and with nothing
    /// started: what it had stays on it.
    pub fn turn_three_d(
        &self,
        project: VideoProjectId,
        index: usize,
        make: Make,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        self.change_three_d(project, index, make, |scene, _| {
            scene.set_make(make);
            Ok(())
        })
    }

    /// Turns 3D scene `index` back into what it was. Its map, its 3D model
    /// and its clip stay on it.
    pub fn leave_three_d(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        self.scenes_idle(project)?;
        if self.clips_running(project) {
            return Err(SceneError::Busy.into());
        }
        let saving = locked(&self.three_d.saving);
        let mut plan = self.own_plan(project)?;
        let seen = plan.clone();
        if plan.leave_three_d(index, SystemTime::now())? {
            self.scene_plans.save_three_d_scene(&plan, index)?;
            drop(saving);
            self.saw_scene(&seen, index)?;
            self.compose_waiting_quietly(project);
            self.film_waiting_quietly(project);
        }
        Ok(plan)
    }

    /// Saves the map of scene `index` as its form made it. What it needs
    /// from the network is only fetched when the user asks.
    pub fn set_scene_map(
        &self,
        project: VideoProjectId,
        index: usize,
        map: ReliefMap,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        map.check()?;
        self.change_three_d(project, index, Make::Map, |scene, _| {
            scene.set_map(map);
            Ok(())
        })
    }

    /// What brings a 3D model's file into `project`, on a background
    /// thread. Give what it returns to [`Self::take_scene_model`].
    pub fn model_import(&self, project: VideoProjectId) -> Result<ModelImport, ThreeDSceneError> {
        if self.scenes_project(project)?.is_ad() {
            return Err(ThreeDSceneError::InAnAd);
        }
        Ok(ModelImport {
            project,
            files: self.files.clone(),
        })
    }

    /// Scene `index` shows `model` from now on. What was chosen for another
    /// stays; its names pointed at the other, and go.
    pub fn take_scene_model(
        &self,
        project: VideoProjectId,
        index: usize,
        model: ImportedModel,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        let file = model.file.clone();
        let taken = self.change_three_d(project, index, Make::Model, |scene, _| {
            let mut shot = ModelShot::new(model);
            if let Some(before) = scene.model() {
                shot.action = before.action;
                shot.light = before.light;
                shot.ground = before.ground;
            }
            scene.set_model(shot);
            Ok(())
        });
        match taken {
            Ok(plan) => {
                self.look_quietly(project, index);
                Ok(plan)
            }
            Err(error) => {
                self.three_d.remove(project, [file]);
                Err(error)
            }
        }
    }

    /// Saves the 3D model of scene `index` as its form made it. Its file is
    /// the scene's: another comes in with [`Self::take_scene_model`].
    pub fn set_scene_model(
        &self,
        project: VideoProjectId,
        index: usize,
        shot: ModelShot,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        shot.check()?;
        let plan = self.change_three_d(project, index, Make::Model, |scene, _| {
            let kept = scene.model().ok_or(ThreeDSceneError::Nothing)?;
            let shot = ModelShot {
                file: kept.file.clone(),
                // It may have been drawn while the form was open.
                look: kept.look.clone(),
                ..shot
            };
            scene.set_model(shot);
            Ok(())
        })?;
        self.look_quietly(project, index);
        Ok(plan)
    }

    /// *Keep this clip*: it is taken as it is for what the scene wants now.
    pub fn keep_three_d_clip(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        self.change_kept(project, index, |scene, wanted| {
            scene.keep_clip(&wanted.wants())
        })
    }

    /// *Use these words*: each word it waits for is the one now in its
    /// place.
    pub fn use_three_d_words(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        self.change_kept(project, index, |scene, wanted| {
            scene.use_words_now(&wanted.words);
            true
        })
    }

    fn change_kept(
        &self,
        project: VideoProjectId,
        index: usize,
        change: impl FnOnce(&mut ThreeDScene, &Wanted) -> bool,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        let make = self.kept_three_d(project, index)?.make();
        self.change_three_d(project, index, make, |scene, wanted| {
            match change(scene, wanted) {
                true => Ok(()),
                false => Err(ThreeDSceneError::Nothing),
            }
        })
    }

    /// What 3D scene `index` keeps.
    fn kept_three_d(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ThreeDScene, ThreeDSceneError> {
        let plan = self.own_plan(project)?;
        let scene = plan.scene(index)?;
        if !scene.is_three_d_scene() {
            return Err(ThreeDSceneError::Nothing);
        }
        match scene.three_d() {
            Some(StoredThreeDScene::Readable(kept)) => Ok((**kept).clone()),
            Some(StoredThreeDScene::Newer { .. }) => Err(ThreeDSceneError::Newer),
            None => Err(ThreeDSceneError::Nothing),
        }
    }

    /// *Fetch the ground*: asks Terrain Tiles for the heights around the
    /// map of scene `index`. The one thing of a map that leaves the
    /// computer, and only here.
    pub fn fetch_ground(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<JobId, ThreeDSceneError> {
        let scene = self.kept_three_d(project, index)?;
        if scene.map().is_none() {
            return Err(ThreeDSceneError::Nothing);
        }
        self.queue_setup(project, index, Setup::Ground)
    }

    /// *Look at it again*: has Blender show how the 3D model of scene
    /// `index` looks.
    pub fn look_at_model(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<JobId, ThreeDSceneError> {
        let scene = self.kept_three_d(project, index)?;
        if scene.model().is_none() {
            return Err(ThreeDSceneError::Nothing);
        }
        (self.blender.may_draw()).map_err(ThreeDSceneError::NotReady)?;
        self.queue_setup(project, index, Setup::Look)
    }

    /// Looks at a 3D model whose picture is missing or of another light or
    /// angle, when something can: it takes seconds.
    fn look_quietly(&self, project: VideoProjectId, index: usize) {
        let stale = self.kept_three_d(project, index).is_ok_and(|scene| {
            scene.model().is_some_and(|shot| {
                shot.look
                    .as_ref()
                    .is_none_or(|look| look.of != shot.looks())
            })
        });
        if stale && let Err(error) = self.look_at_model(project, index) {
            tracing::debug!("the 3D model was not looked at: {error}");
        }
    }

    fn queue_setup(
        &self,
        project: VideoProjectId,
        index: usize,
        what: Setup,
    ) -> Result<JobId, ThreeDSceneError> {
        let plan = self.own_plan(project)?;
        let payload = SetupPayload {
            project: project.to_string(),
            plan: plan.id.to_string(),
            scene: index,
            what,
        };
        // One that is queued reads the scene as it starts. One that runs
        // may have read it before the last change.
        let waits = self.setups_of(&plan).any(|(job, queued)| {
            queued == payload && (what == Setup::Ground || !self.jobs.runs_here(job))
        });
        if waits {
            return Err(ThreeDSceneError::AtWork);
        }
        let job = Job::new(self.profile.id, JobKind::ThreeDSetup, to_json(&payload));
        Ok(self.jobs.enqueue(job)?)
    }

    /// The jobs that get scenes of `plan` ready, at work.
    pub(super) fn setups_of(
        &self,
        plan: &ScenePlan,
    ) -> impl Iterator<Item = (JobId, SetupPayload)> + use<> {
        let id = plan.id.to_string();
        let jobs: Vec<_> = (self.jobs().iter())
            .filter(|job| job.kind() == JobKind::ThreeDSetup && self.at_work(job))
            .filter_map(|job| {
                let payload: SetupPayload = serde_json::from_str(job.payload()).ok()?;
                (payload.plan == id).then_some((job.id(), payload))
            })
            .collect();
        jobs.into_iter()
    }

    /// The scenes of `plan` a drawing job has yet to go through, the one it
    /// is at first, with the job.
    pub(super) fn drawings_of(&self, plan: &ScenePlan) -> Vec<(Job, DrawingPayload)> {
        let id = plan.id.to_string();
        (self.jobs().iter())
            .filter(|job| self.at_work(job))
            .filter_map(|job| Some((job.clone(), DrawingPayload::of(job)?)))
            .filter(|(_, payload)| payload.plan == id)
            .collect()
    }

    /// *Draw it* or *Quick version*: has Blender draw scene `index`, which
    /// takes minutes. One that has its clip is drawn again.
    pub fn draw_three_d_scene(
        &self,
        project: VideoProjectId,
        index: usize,
        finish: DrawFinish,
    ) -> Result<JobId, ThreeDSceneError> {
        self.kept_three_d(project, index)?;
        let drawing = self.check_drawing(project, vec![index], finish)?;
        // Only once nothing else holds it: what was not drawn stays unasked.
        self.let_script_run(project, index)?;
        self.queue_drawing(&drawing)
    }

    /// *Draw 3D scenes (n)*: every scene *To draw*, one after the other. A
    /// script that came from elsewhere is not among them until the user drew
    /// its scene.
    pub fn draw_three_d_scenes(&self, project: VideoProjectId) -> Result<JobId, ThreeDSceneError> {
        let plan = self.own_plan(project)?;
        let scenes = self.three_d_to_draw(&plan)?;
        let drawing = self.check_drawing(project, scenes, DrawFinish::Full)?;
        self.queue_drawing(&drawing)
    }

    /// The drawing of `scenes`, when they can all be drawn now.
    fn check_drawing(
        &self,
        project: VideoProjectId,
        scenes: Vec<usize>,
        finish: DrawFinish,
    ) -> Result<DrawingPayload, ThreeDSceneError> {
        let video = self.scenes_project(project)?;
        if video.is_ad() {
            return Err(ThreeDSceneError::InAnAd);
        }
        let plan = self.own_plan(project)?;
        self.scenes_current(&plan)?;
        (self.blender.may_draw()).map_err(ThreeDSceneError::NotReady)?;
        let look = self.three_d.look_of(&video)?;
        let narration = self.narrations.narration(project)?;
        let at_work: Vec<usize> = (self.drawings_of(&plan).iter())
            .flat_map(|(job, payload)| payload.left(job).to_vec())
            .collect();
        for index in &scenes {
            if at_work.contains(index) {
                return Err(ThreeDSceneError::AtWork);
            }
            let scene = plan.scene(*index)?;
            let wanted = Wanted::of(scene, narration.as_ref(), &look);
            let ready = scene
                .three_d_scene()
                .is_some_and(|scene| scene.plate_ask(&wanted.wants()).is_some());
            if !ready {
                return Err(ThreeDSceneError::Nothing);
            }
        }
        if scenes.is_empty() {
            return Err(ThreeDSceneError::Nothing);
        }
        Ok(DrawingPayload {
            project: project.to_string(),
            plan: plan.id.to_string(),
            scenes,
            quick: finish == DrawFinish::Quick,
        })
    }

    fn queue_drawing(&self, drawing: &DrawingPayload) -> Result<JobId, ThreeDSceneError> {
        let job = Job::new(self.profile.id, JobKind::ThreeDDrawing, to_json(drawing));
        Ok(self.jobs.enqueue(job)?)
    }

    /// The scenes of `plan` that wait to be drawn and that no job is at. One
    /// whose script came from elsewhere waits for the user's own *Draw it*.
    pub(crate) fn three_d_to_draw(&self, plan: &ScenePlan) -> Result<Vec<usize>, RepositoryError> {
        let at_work: Vec<usize> = (self.drawings_of(plan).iter())
            .flat_map(|(job, payload)| payload.left(job).to_vec())
            .collect();
        let states = self.three_d_states(plan)?;
        Ok((states.into_iter().enumerate())
            .filter(|(index, state)| {
                let asks = (plan.scenes()[*index].three_d_scene())
                    .is_some_and(ThreeDScene::waits_for_the_users_draw);
                *state == Some(ThreeDState::ToDraw) && !at_work.contains(index) && !asks
            })
            .map(|(index, _)| index)
            .collect())
    }

    /// *Write the names again*: for a scene whose names could not be
    /// written.
    pub fn write_three_d_names(&self, project: VideoProjectId) -> Result<JobId, ThreeDSceneError> {
        self.name_waiting(project)?.ok_or(ThreeDSceneError::Nothing)
    }

    /// The user did something themselves with the clip a drawing left on
    /// scene `index` of `plan`, or with the script a writing did.
    pub(crate) fn saw_drawn(&self, plan: &ScenePlan, index: usize) -> Result<(), RepositoryError> {
        let Some(scene) = (plan.scenes().get(index)).and_then(|scene| scene.three_d_scene()) else {
            return Ok(());
        };
        let drawn = scene.plate().and_then(|plate| plate.made.as_ref());
        let written = scene.written().into_iter().flat_map(WrittenScene::made);
        for made in drawn.into_iter().chain(written) {
            self.saw_three_d(plan.project, made, SeenHow::Edited)?;
        }
        Ok(())
    }
}
