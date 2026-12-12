//! Composed scenes (#472, docs/spec/composed-scenes.md, ADR-0057): the
//! graphics a video's composed scenes are drawn in, and which of them wait
//! for their clip (*To compose*). Nothing is drawn yet: #503 makes the
//! clips in the scene images job.

use bardo_domain::{
    Graphics, RepositoryError, ScenePlan, SceneWords, VideoProject, VideoProjectId,
};

use crate::Bardo;

impl Bardo {
    /// The graphics `video`'s composed scenes are drawn in: the copy it
    /// keeps once published or exported, else its own settings' (a loose
    /// video, or one that kept them) or its channel's.
    pub fn video_graphics(&self, video: &VideoProject) -> Result<Graphics, RepositoryError> {
        if let Some(pinned) = self.themes.pinned_graphics(video.id)? {
            return Ok(pinned);
        }
        Ok(self
            .video_details(video)?
            .map(|details| details.graphics())
            .unwrap_or_default())
    }

    /// The composed scenes of `plan` that wait for their clip (*To
    /// compose*): none yet, or one made for another composition, graphics,
    /// frame shape, language, cue times or length than the scene holds
    /// now. A composition this Bardo cannot read keeps the clip it has.
    pub(crate) fn scenes_to_compose(
        &self,
        video: &VideoProject,
        plan: &ScenePlan,
    ) -> Result<Vec<usize>, RepositoryError> {
        Ok(self
            .wanted_fingerprints(video, plan)?
            .into_iter()
            .zip(plan.scenes())
            .enumerate()
            .filter(|(_, (wanted, scene))| scene.needs_composing(wanted.as_deref()))
            .map(|(index, _)| index)
            .collect())
    }

    /// The fingerprint each scene of `plan` wants its composed clip made
    /// for, by what the video holds now: `None` for a scene that is not
    /// composed or whose composition this Bardo cannot read.
    pub(crate) fn wanted_fingerprints(
        &self,
        video: &VideoProject,
        plan: &ScenePlan,
    ) -> Result<Vec<Option<String>>, RepositoryError> {
        if !plan.scenes().iter().any(|scene| scene.is_composed_scene()) {
            return Ok(vec![None; plan.scenes().len()]);
        }
        let graphics = self.video_graphics(video)?;
        let aspect = self.video_format(video)?.aspect();
        let language = self
            .video_details(video)?
            .map(|details| details.language())
            .unwrap_or_default();
        let narration = self.narrations.narration(video.id)?;
        Ok(plan
            .scenes()
            .iter()
            .map(|scene| {
                let words = narration
                    .as_ref()
                    .map_or_else(SceneWords::default, |narration| {
                        SceneWords::of(
                            narration.text.as_str(),
                            &narration.words,
                            scene.start,
                            scene.end,
                        )
                    });
                scene.wanted_fingerprint(&graphics, aspect, language, &words)
            })
            .collect())
    }

    /// Whether composed scenes of `project` wait for their clip: the
    /// render waits for them, as it does for an end card (ADR-0044 point
    /// 5).
    pub(crate) fn scenes_wait_to_compose(
        &self,
        project: VideoProjectId,
    ) -> Result<bool, RepositoryError> {
        let Some(video) = self.themes.project(project)? else {
            return Ok(false);
        };
        let Some(plan) = self.scene_plans.scene_plan(project)? else {
            return Ok(false);
        };
        Ok(!self.scenes_to_compose(&video, &plan)?.is_empty())
    }
}

#[cfg(test)]
mod tests;
