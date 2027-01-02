//! The names of a 3D scene, written over its drawn frames by Bardo: free, in
//! seconds and with no Blender. What changes a name, its word or the
//! typeface starts it by itself (*Names over 3D scenes*).

use std::time::Duration;

use bardo_domain::{
    FrameShape, Job, JobFailure, JobFailureKind, JobId, JobKind, PlateOf, Progress,
    RepositoryError, ScenePlan, ScenePlanId, THREE_D_FPS, ThreeDState, VideoProjectId, name_tracks,
};
use bardo_media::composed::ComposeError;
use bardo_media::ffmpeg::Monitor;
use bardo_media::three_d::names::Names;
use serde::{Deserialize, Serialize};

use super::{ThreeDStage, Wanted, unexpected};
use crate::Bardo;
use crate::composed_scenes::JobMonitor;
use crate::jobs::{JobContext, JobHandler};
use crate::scenes::to_json;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct NamesPayload {
    project: String,
    plan: String,
}

/// Runs jobs that write names.
pub(crate) struct NamesHandler {
    pub(crate) stage: ThreeDStage,
}

impl JobHandler for NamesHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: NamesPayload = serde_json::from_str(payload).map_err(unexpected)?;
        let project: VideoProjectId = crate::scenes::id(&payload.project)?;
        let plan_id: ScenePlanId = crate::scenes::id(&payload.plan)?;
        let Some(plan) = self.stage.plan(project, plan_id).map_err(unexpected)? else {
            return Ok(());
        };
        let total = plan.scenes().len();
        let mut failed: Option<JobFailure> = None;
        for index in 0..total {
            if cx.should_stop() {
                return Ok(());
            }
            let monitor = JobMonitor {
                cx: Some(cx),
                done: index,
                total,
            };
            if let Err(failure) = self.stage.write_names(project, plan_id, index, &monitor) {
                failed.get_or_insert(JobFailure::new(
                    failure.kind,
                    format!(
                        "the names of scene {} were not written: {}",
                        index + 1,
                        failure.detail
                    ),
                ));
            }
            cx.report_progress(Progress::of(index as u64 + 1, total as u64));
        }
        failed.map_or(Ok(()), Err)
    }
}

impl ThreeDStage {
    /// Writes the names of scene `index` over its frames when that is all it
    /// waits for. Whether its clip is up to date now.
    pub(super) fn write_names(
        &self,
        project: VideoProjectId,
        plan: ScenePlanId,
        index: usize,
        monitor: &dyn Monitor,
    ) -> Result<bool, JobFailure> {
        let Some((scene, wanted)) = (self.scene_now(project, plan, index)).map_err(unexpected)?
        else {
            return Ok(false);
        };
        let wants = wanted.wants();
        if scene.state(&wants) != ThreeDState::ToName {
            return Ok(false);
        }
        if !scene.writes_names() {
            let taken = self
                .change(project, plan, index, |scene| {
                    scene.plate_is_the_clip(&wanted.wants())
                })
                .map_err(unexpected)?;
            return Ok(taken == Some(true));
        }
        let (Some(ask), Some(plate)) = (scene.names_ask(&wants), scene.plate()) else {
            return Ok(false);
        };
        let grid = match &plate.of {
            PlateOf::Map { ground, .. } => Some(self.grid(project, &ground.file)?),
            PlateOf::Model { .. } | PlateOf::Written { .. } => None,
        };
        let Some(tracks) = name_tracks(&scene, grid.as_ref(), &wants) else {
            return Ok(false);
        };
        let size = plate.size;
        let graphics = wants.graphics;
        let file = format!("named-{}.mp4", uuid::Uuid::new_v4());
        let path = self.files.path(project, &file);
        let written = (|| -> Result<(), ComposeError> {
            let names = Names::of(&tracks, FrameShape::from(wants.aspect), size, graphics)?;
            let from = self.media.video_frames(
                &self.files.path(project, &plate.file),
                Duration::ZERO,
                plate.length(),
                THREE_D_FPS * 1_000,
                size,
            )?;
            let encoder = self.media.encoders()?.for_drawn_clips()?;
            let to = self.media.composed_writer(&path, size, encoder)?;
            names.write(from, plate.frames, to, monitor)
        })();
        if let Err(error) = written {
            let _ = self.files.remove(project, &file);
            let kind = match &error {
                ComposeError::Cancelled => return Ok(false),
                ComposeError::Media(_) => JobFailureKind::Media,
                _ => JobFailureKind::Files,
            };
            return Err(JobFailure::new(kind, error.to_string()));
        }
        let name = file.clone();
        let taken = self
            .change(project, plan, index, |scene| scene.add_names(ask, name))
            .map_err(unexpected);
        // Drawn again meanwhile, or gone: these names are over other frames.
        if !matches!(taken, Ok(Some(true))) {
            self.remove(project, [file]);
            taken?;
            return Ok(false);
        }
        Ok(true)
    }
}

impl Bardo {
    /// Starts writing the names `project`'s 3D scenes wait for, if any does:
    /// what called stands either way.
    pub(crate) fn name_waiting_quietly(&self, project: VideoProjectId) {
        if let Err(error) = self.name_waiting(project) {
            tracing::warn!("could not write the names of a video's 3D scenes: {error}");
        }
    }

    pub(crate) fn name_waiting(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<JobId>, RepositoryError> {
        // A new narration is on its way: its end looks again.
        if self.narration_busy(project) {
            return Ok(None);
        }
        let Some(plan) = self.scene_plans.scene_plan(project)? else {
            return Ok(None);
        };
        let narration = self.narrations.narration(project)?;
        if plan.is_stale(narration.as_ref()) || self.scenes_to_name(&plan)?.is_empty() {
            return Ok(None);
        }
        let waiting = (self.jobs().iter()).any(|job| {
            job.kind() == JobKind::ThreeDNames
                && job.state().is_active()
                && !self.jobs.runs_here(job.id())
                && crate::video_models::video_of_payload(job.payload()) == Some(project)
        });
        // It reads the scenes as it starts.
        if waiting {
            return Ok(None);
        }
        let payload = NamesPayload {
            project: project.to_string(),
            plan: plan.id.to_string(),
        };
        let job = Job::new(self.profile.id, JobKind::ThreeDNames, to_json(&payload));
        self.jobs.enqueue(job).map(Some)
    }

    /// The scenes of `plan` whose frames are up to date and whose names are
    /// not.
    fn scenes_to_name(&self, plan: &ScenePlan) -> Result<Vec<usize>, RepositoryError> {
        if !plan.scenes().iter().any(|scene| scene.is_three_d_scene()) {
            return Ok(Vec::new());
        }
        let Some(look) = self.three_d.look(plan.project)? else {
            return Ok(Vec::new());
        };
        let narration = self.narrations.narration(plan.project)?;
        Ok((plan.scenes().iter().enumerate())
            .filter(|(_, scene)| {
                let wanted = Wanted::of(scene, narration.as_ref(), &look);
                scene.three_d_state(&wanted.wants()) == Some(ThreeDState::ToName)
            })
            .map(|(index, _)| index)
            .collect())
    }
}
