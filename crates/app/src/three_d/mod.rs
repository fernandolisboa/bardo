//! 3D scenes (#735, docs/spec/3d-scenes.md, ADR-0067): relief maps and 3D
//! models the user's own Blender draws, for free.
//!
//! - What a scene keeps and where it stands is the domain's
//!   ([`bardo_domain::ThreeDScene`]); what Blender is told is the media's
//!   (`bardo_media::three_d`).
//! - Getting ready takes seconds and is a job of its own (*3D scenes*,
//!   [`setup::SetupHandler`]): the ground of a map, fetched when the user
//!   asks, or a look at a 3D model.
//! - Drawing takes minutes, so it never starts by itself
//!   ([`drawing::DrawingHandler`]): the user starts it, or a run ahead they
//!   started.
//! - Names are written over the drawn frames by Bardo, by itself, in seconds
//!   and with no Blender ([`names`]).
//! - A written scene is a script a text model wrote: it is written as a
//!   custom scene is ([`crate::custom_scenes`]), and what the user does with
//!   it for free is in [`written`].
//! - What the user does with a scene is in [`actions`], and what the scene
//!   planner proposes in [`plan`].

mod actions;
mod drawing;
mod form;
mod import;
mod names;
pub(crate) mod plan;
#[cfg(test)]
mod plan_tests;
mod screen;
mod setup;
#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
pub(crate) mod tests;
mod written;

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use bardo_banks::ElevationTiles;
use bardo_domain::{
    AspectRatio, ChannelRepository, Graphics, GroundGrid, JobFailure, JobFailureKind, Narration,
    NarrationRepository, ProjectFiles, RepositoryError, Scene, ScenePlan, ScenePlanId,
    ScenePlanRepository, SceneWords, ThemeRepository, ThreeDScene, ThreeDWants, VideoProject,
    VideoProjectId,
};
use bardo_media::MediaEngine;
use bardo_media::blender::{DrawError, Failure};

pub use actions::ThreeDSceneError;
pub(crate) use drawing::DrawingHandler;
pub use form::{
    LabelDraft, MapDraft, ModelDraft, ModelFileDraft, NameDraft, PlaceDraft, RouteDraft, ThreeDCue,
    ThreeDDraft, ThreeDField, ThreeDProblems, ThreeDValue, WaterDraft,
};
pub use import::{ModelImport, ModelImportError};
pub(crate) use names::NamesHandler;
pub use screen::{
    MapDrawn, MapPreview, ThreeDHold, ThreeDHolds, ThreeDNotDrawn, ThreeDSceneView,
    ThreeDScenesView, ThreeDWork, place_on_map, point_on_map,
};
pub(crate) use setup::SetupHandler;

use crate::BlenderRoom;
use crate::blender_room::{NotReady, Ready};
use crate::composed_scenes::scene_words;

/// What a scene wants its clip made with now.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Wanted {
    pub words: SceneWords,
    pub look: VideoLook,
    pub length: Duration,
}

/// What of a video every 3D scene is drawn in.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct VideoLook {
    pub graphics: Graphics,
    pub aspect: AspectRatio,
}

impl VideoLook {
    /// The size of the video's render.
    pub(crate) fn size(&self) -> (u32, u32) {
        size_of(self.aspect)
    }
}

/// The size a video of `aspect` is rendered at.
pub(crate) fn size_of(aspect: AspectRatio) -> (u32, u32) {
    match aspect {
        AspectRatio::Landscape => (1920, 1080),
        AspectRatio::Vertical => (1080, 1920),
    }
}

impl Wanted {
    pub(crate) fn of(scene: &Scene, narration: Option<&Narration>, look: &VideoLook) -> Self {
        Self {
            words: scene_words(narration, scene),
            look: look.clone(),
            length: scene.duration(),
        }
    }

    pub(crate) fn wants(&self) -> ThreeDWants<'_> {
        ThreeDWants {
            words: &self.words,
            graphics: &self.look.graphics,
            aspect: self.look.aspect,
            length: self.length,
        }
    }
}

/// What the jobs of 3D scenes, and the app that starts them, read and write.
#[derive(Clone)]
pub(crate) struct ThreeDStage {
    pub themes: Arc<dyn ThemeRepository>,
    pub channels: Arc<dyn ChannelRepository>,
    pub plans: Arc<dyn ScenePlanRepository>,
    pub narrations: Arc<dyn NarrationRepository>,
    pub files: Arc<dyn ProjectFiles>,
    pub media: Arc<dyn MediaEngine>,
    pub room: BlenderRoom,
    pub tiles: Arc<dyn ElevationTiles>,
    /// Held while a scene is read, changed and saved: a drawing takes
    /// minutes, and the user goes on with the other scenes meanwhile.
    pub saving: Arc<Mutex<()>>,
    /// Held by the job Blender works for, so that another gives its place in
    /// the queue back instead of waiting in it.
    pub blender: Arc<Mutex<()>>,
}

pub(crate) fn locked(mutex: &Mutex<()>) -> MutexGuard<'_, ()> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn unexpected(error: impl std::fmt::Display) -> JobFailure {
    JobFailure::unexpected(error.to_string())
}

/// How long a job that needs Blender waits for the one Blender works for.
pub(crate) const TURN: Duration = Duration::from_secs(5);

impl ThreeDStage {
    /// The plan `id` of `project`, while it is still its plan.
    fn plan(
        &self,
        project: VideoProjectId,
        id: ScenePlanId,
    ) -> Result<Option<ScenePlan>, RepositoryError> {
        Ok(self.plans.scene_plan(project)?.filter(|plan| plan.id == id))
    }

    pub(crate) fn look(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<VideoLook>, RepositoryError> {
        let Some(video) = self.themes.project(project)? else {
            return Ok(None);
        };
        self.look_of(&video).map(Some)
    }

    pub(crate) fn look_of(&self, video: &VideoProject) -> Result<VideoLook, RepositoryError> {
        let details = crate::loose::details_of(&*self.themes, &*self.channels, video)?;
        let format = video.format(details.map(|details| details.format()).unwrap_or_default());
        Ok(VideoLook {
            graphics: crate::composed_scenes::graphics_of(&*self.themes, &*self.channels, video)?,
            aspect: format.aspect(),
        })
    }

    /// Scene `index` of `plan` with what it wants now; `None` when it is no
    /// 3D scene that can be read any more.
    fn scene_now(
        &self,
        project: VideoProjectId,
        plan: ScenePlanId,
        index: usize,
    ) -> Result<Option<(ThreeDScene, Wanted)>, RepositoryError> {
        let (Some(plan), Some(look)) = (self.plan(project, plan)?, self.look(project)?) else {
            return Ok(None);
        };
        let narration = self.narrations.narration(project)?;
        // Timed for a narration that is gone: made once it is fitted.
        if plan.is_stale(narration.as_ref()) {
            return Ok(None);
        }
        Ok(plan.scenes().get(index).and_then(|scene| {
            let three_d = scene.three_d_scene().filter(|_| scene.is_three_d_scene())?;
            Some((
                three_d.clone(),
                Wanted::of(scene, narration.as_ref(), &look),
            ))
        }))
    }

    /// Changes what scene `index` keeps of its 3D scene, saves it and
    /// removes the files it no longer holds. `None` when the plan or the
    /// scene is gone.
    fn change<T>(
        &self,
        project: VideoProjectId,
        plan: ScenePlanId,
        index: usize,
        change: impl FnOnce(&mut ThreeDScene) -> T,
    ) -> Result<Option<T>, RepositoryError> {
        let _saving = locked(&self.saving);
        let Some(mut plan) = self.plan(project, plan)? else {
            return Ok(None);
        };
        let Ok(scene) = plan.scene_mut(index, bardo_domain::now()) else {
            return Ok(None);
        };
        let Some(three_d) = scene.three_d_scene_mut() else {
            return Ok(None);
        };
        let before = files_of(three_d);
        let changed = change(three_d);
        let after = files_of(three_d);
        self.plans.save_three_d_scene(&plan, index)?;
        self.remove(project, before.difference(&after).cloned());
        Ok(Some(changed))
    }

    fn remove(&self, project: VideoProjectId, files: impl IntoIterator<Item = String>) {
        for file in files {
            crate::proxies::remove_media(self.files.as_ref(), project, &file);
        }
    }

    /// The grid of heights in `file`, read as what came from elsewhere.
    fn grid(&self, project: VideoProjectId, file: &str) -> Result<GroundGrid, JobFailure> {
        let bytes = (self.files.read(project, file)).map_err(files_failed)?;
        GroundGrid::read(&bytes)
            .map_err(|error| JobFailure::new(JobFailureKind::Files, format!("the ground: {error}")))
    }

    /// The Blender that draws now, or the failure that says what it needs.
    pub(crate) fn ready(&self) -> Result<Ready, JobFailure> {
        self.room.ready().map_err(|not| {
            let detail = match not {
                NotReady::Test => "Blender has to be tested in Settings first".to_owned(),
                NotReady::Card(card) => format!("{card} did not pass the test of Blender"),
            };
            JobFailure::new(JobFailureKind::Blender, detail)
        })
    }
}

pub(crate) fn files_of(scene: &ThreeDScene) -> HashSet<String> {
    scene.files().map(str::to_owned).collect()
}

fn files_failed(error: impl std::fmt::Display) -> JobFailure {
    JobFailure::new(JobFailureKind::Files, error.to_string())
}

/// Why a run of Blender gave nothing, as a job says it. `None` when it was
/// stopped.
pub(crate) fn failure_of(error: &DrawError) -> Option<JobFailure> {
    let kind = match error {
        DrawError::Cancelled => return None,
        DrawError::CannotBeDrawn(_) => JobFailureKind::NotDrawn,
        DrawError::CannotRun(Failure::DiskFull) => JobFailureKind::DiskFull,
        DrawError::Files(_) => JobFailureKind::Files,
        DrawError::CannotRun(_) => JobFailureKind::Blender,
        DrawError::Media(_) => JobFailureKind::Media,
    };
    Some(JobFailure::new(kind, error.to_string()))
}
