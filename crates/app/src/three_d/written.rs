//! What the user does with a written 3D scene besides having it written
//! (#736): all of it free. Its writing is shared with custom scenes
//! ([`crate::custom_scenes`]).

use std::path::PathBuf;
use std::time::SystemTime;

use bardo_domain::{ChangeOf, Make, Scene, ScenePlan, SceneSubject, ThreeDScene, VideoProjectId};

use super::{ThreeDSceneError, files_of, locked};
use crate::{Bardo, SceneError};

impl Bardo {
    /// Makes scene `index` a written 3D scene that must show `subject`,
    /// free: what it had stays on it. One that has a script takes the new
    /// subject for its next writing.
    pub fn set_scene_written(
        &self,
        project: VideoProjectId,
        index: usize,
        subject: &str,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        let subject = SceneSubject::new(subject)?;
        self.change_three_d(project, index, Make::Written, |scene, _| {
            scene.set_written_subject(&subject);
            Ok(())
        })
    }

    /// *Use new*: the script that waited is the scene's, which shows it from
    /// now on. Its clip waits for the user.
    pub fn use_new_script(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        self.put_script_in_use(project, index, ThreeDScene::use_new_script)
    }

    /// *Use it anyway*: the attempt's script is the scene's.
    pub fn use_attempt_script(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        self.put_script_in_use(project, index, ThreeDScene::use_attempt_script)
    }

    fn put_script_in_use(
        &self,
        project: VideoProjectId,
        index: usize,
        change: impl FnOnce(&mut ThreeDScene) -> bool,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        self.change_three_d(project, index, Make::Written, |scene, _| {
            match change(scene) {
                true => Ok(()),
                false => Err(ThreeDSceneError::Nothing),
            }
        })
    }

    /// *Keep current*.
    pub fn keep_current_script(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        self.change_written(project, index, |scene| {
            (scene.written_mut()?.keep_current()).then_some(true)
        })
    }

    /// *Discard*, an attempt.
    pub fn discard_script_attempt(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        self.change_written(project, index, |scene| {
            (scene.written_mut()?.discard_attempt()).then_some(true)
        })
    }

    /// *Discard the change*, of a writing that stopped: a scene with no
    /// script of its own goes back to what it was.
    pub fn discard_script_writing(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        self.change_written(project, index, ThreeDScene::discard_writing)
    }

    /// *Go back*: the script before the one in use is the scene's again.
    pub fn go_back_to_script(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        self.change_written(project, index, |scene| scene.go_back().then_some(true))
    }

    /// Changes what scene `index` keeps as a written scene, whatever it
    /// shows. `change` says whether the scene stays what it is, `None` when
    /// there is nothing to do it with.
    fn change_written(
        &self,
        project: VideoProjectId,
        index: usize,
        change: impl FnOnce(&mut ThreeDScene) -> Option<bool>,
    ) -> Result<ScenePlan, ThreeDSceneError> {
        self.scenes_idle(project)?;
        if self.clips_running(project) {
            return Err(SceneError::Busy.into());
        }
        let saving = locked(&self.three_d.saving);
        let mut plan = self.own_plan(project)?;
        let seen = plan.clone();
        if (plan.scene(index)?.three_d()).is_some_and(|kept| kept.scene().is_none()) {
            return Err(ThreeDSceneError::Newer);
        }
        let now = SystemTime::now();
        let scene = (plan.scene_mut(index, now)?.three_d_scene_mut())
            .filter(|scene| scene.written().is_some())
            .ok_or(ThreeDSceneError::Nothing)?;
        let before = files_of(scene);
        let stays = change(scene).ok_or(ThreeDSceneError::Nothing)?;
        let after = files_of(scene);
        if !stays {
            plan.leave_three_d(index, now)?;
        }
        self.scene_plans.save_three_d_scene(&plan, index)?;
        self.three_d
            .remove(project, before.difference(&after).cloned());
        drop(saving);
        self.saw_scene(&seen, index)?;
        // It may show a map or a 3D model again, or its former kind.
        self.name_waiting_quietly(project);
        self.compose_waiting_quietly(project);
        self.film_waiting_quietly(project);
        Ok(plan)
    }

    /// From now on the script of scene `index` may run on this computer,
    /// wherever it came from: the user asked for this very scene.
    pub(crate) fn let_script_run(
        &self,
        project: VideoProjectId,
        index: usize,
    ) -> Result<(), ThreeDSceneError> {
        let plan = self.own_plan(project)?;
        self.three_d.change(project, plan.id, index, |scene| {
            // One it does not show stays marked: nobody spoke of it.
            if scene.waits_for_the_users_draw()
                && let Some(written) = scene.written_mut()
            {
                written.may_run();
            }
        })?;
        Ok(())
    }

    /// Where the frames of a script of `scene` are, in the order they play:
    /// what it looks like while it has no clip.
    pub fn script_frames(
        &self,
        project: VideoProjectId,
        scene: &Scene,
        of: ChangeOf,
    ) -> Vec<PathBuf> {
        let Some(record) =
            (scene.three_d_scene()).and_then(|scene| Some(scene.written()?.record()))
        else {
            return Vec::new();
        };
        let frames = match of {
            ChangeOf::Attempt => record.attempt().map(|attempt| &attempt.frames),
            _ => record.version(of).map(|version| &version.frames),
        };
        (frames.into_iter().flatten())
            .map(|frame| self.files.path(project, &frame.file))
            .collect()
    }
}
