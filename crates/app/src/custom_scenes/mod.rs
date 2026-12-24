//! Custom scenes (#741, docs/spec/custom-scenes.md, ADR-0066): a page of
//! HTML a text model writes for one scene, checked on its own frames and
//! filmed by the browser the computer has.
//!
//! - The writing is the domain's state machine
//!   ([`bardo_domain::CodeWriting`]). Here are its models
//!   ([`writing`]), its maker ([`maker`], over the filmer) and what the
//!   models are asked ([`contract`]).
//! - What is paid for is a job of its own (*Custom scenes*,
//!   [`writing::WritingHandler`]): each call is written down before it is
//!   sent, and each answer kept before anything is done with it.
//! - Filming is free, and is another job (*Filming*,
//!   [`filming::FilmingHandler`]): Bardo films again by itself what new
//!   timings or colours left behind.
//! - What the user does with a scene is in [`actions`], and what the
//!   scene planner proposes in [`plan`].

mod actions;
mod contract;
mod cost;
mod filming;
mod maker;
pub(crate) mod plan;
mod room;
#[cfg(test)]
pub(crate) mod testing;
#[cfg(test)]
mod tests;
mod writing;

use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    ChannelRepository, ContentLanguage, CustomState, DossierRepository, FilmedClip,
    GraphicsColours, JobFailure, Narration, NarrationRepository, PageWants, ProfileId,
    ProjectFiles, RepositoryError, Scene, ScenePlan, ScenePlanId, ScenePlanRepository, SceneWords,
    ThemeRepository, TypePair, VideoProject, VideoProjectId,
};
use bardo_media::MediaEngine;

pub use actions::{
    CustomHolds, CustomOrder, CustomSceneError, CustomSceneView, CustomScenesView, WritingEstimate,
};
pub(crate) use cost::writing_calls;
pub(crate) use filming::{FilmingHandler, FilmingWatch};
pub use room::{BrowserTested, FilmRoom, PageFilmer};
pub(crate) use writing::WritingHandler;

use crate::composed_scenes::scene_words;
use crate::costs::PlannedCall;

/// What a scene wants its page filmed with now: its words, the colours of
/// the video's graphics and its length.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Wanted {
    pub words: SceneWords,
    pub colours: GraphicsColours,
    pub length: Duration,
}

impl Wanted {
    pub(crate) fn of(
        scene: &Scene,
        narration: Option<&Narration>,
        colours: GraphicsColours,
    ) -> Self {
        Self {
            words: scene_words(narration, scene),
            colours,
            length: scene.duration(),
        }
    }

    pub(crate) fn wants(&self) -> PageWants<'_> {
        PageWants {
            words: &self.words,
            colours: &self.colours,
            length: self.length,
        }
    }
}

/// The page of `scene` that waits for its clip and that Bardo films by
/// itself: `None` for one already filmed, whose words changed, or that
/// would not film for the very same thing. With `again`, that last one is
/// tried again (*Film now*).
pub(crate) fn to_film(scene: &Scene, wanted: &Wanted, again: bool) -> Option<String> {
    let used = scene
        .custom_scene()
        .filter(|_| scene.is_custom_scene())?
        .in_use()?;
    let fingerprint = used.wanted_fingerprint(&wanted.wants())?;
    let filmed = used
        .clip
        .as_ref()
        .is_some_and(|clip: &FilmedClip| clip.fingerprint == fingerprint);
    let refused = !again
        && used
            .not_filmed
            .as_ref()
            .is_some_and(|not| not.fingerprint == fingerprint);
    (!filmed && !refused).then_some(fingerprint)
}

/// Whether the Scenes stage and the render wait for `scene`.
pub(crate) fn holds(scene: &Scene, wanted: &Wanted) -> bool {
    let has_page = scene.custom_scene().is_some_and(|custom| custom.has_page());
    scene
        .custom_state(&wanted.wants())
        .is_some_and(|state| state.holds(has_page))
}

/// What a video's custom scenes are made in.
#[derive(Debug, Clone)]
pub(crate) struct VideoFacts {
    pub video: VideoProject,
    pub language: ContentLanguage,
    pub colours: GraphicsColours,
    pub faces: TypePair,
}

/// What the jobs of custom scenes, and the app that starts them, read and
/// write.
#[derive(Clone)]
pub(crate) struct CustomStage {
    pub owner: ProfileId,
    pub themes: Arc<dyn ThemeRepository>,
    pub channels: Arc<dyn ChannelRepository>,
    pub dossiers: Arc<dyn DossierRepository>,
    pub plans: Arc<dyn ScenePlanRepository>,
    pub narrations: Arc<dyn NarrationRepository>,
    pub files: Arc<dyn ProjectFiles>,
    pub media: Arc<dyn MediaEngine>,
    pub room: FilmRoom,
}

fn unexpected(error: impl std::fmt::Display) -> JobFailure {
    JobFailure::unexpected(error.to_string())
}

impl CustomStage {
    /// The plan `id` of `project`, while it is still its plan.
    fn plan(
        &self,
        project: VideoProjectId,
        id: ScenePlanId,
    ) -> Result<Option<ScenePlan>, RepositoryError> {
        Ok(self.plans.scene_plan(project)?.filter(|plan| plan.id == id))
    }

    pub(crate) fn facts(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<VideoFacts>, RepositoryError> {
        let Some(video) = self.themes.project(project)? else {
            return Ok(None);
        };
        self.facts_of(video).map(Some)
    }

    pub(crate) fn facts_of(&self, video: VideoProject) -> Result<VideoFacts, RepositoryError> {
        let graphics = crate::composed_scenes::graphics_of(&*self.themes, &*self.channels, &video)?;
        let language = crate::loose::details_of(&*self.themes, &*self.channels, &video)?
            .map(|details| details.language())
            .unwrap_or_default();
        Ok(VideoFacts {
            video,
            language,
            colours: graphics.colours,
            faces: graphics.type_pair,
        })
    }

    fn remove(&self, project: VideoProjectId, files: impl IntoIterator<Item = String>) {
        for file in files {
            crate::proxies::remove_media(self.files.as_ref(), project, &file);
        }
    }
}

/// Where each scene of `plan` stands as a custom scene: `None` for one of
/// another kind.
pub(crate) fn states(
    plan: &ScenePlan,
    narration: Option<&Narration>,
    colours: GraphicsColours,
) -> Vec<Option<CustomState>> {
    plan.scenes()
        .iter()
        .map(|scene| {
            scene
                .is_custom_scene()
                .then(|| Wanted::of(scene, narration, colours))
                .and_then(|wanted| scene.custom_state(&wanted.wants()))
        })
        .collect()
}

/// The calls a job that writes `scene` still makes, usual and at most:
/// what is left of a writing that stopped, a whole one for a scene *To
/// write*, and nothing for any other.
pub(crate) fn scene_calls(scene: &Scene, apart: bool) -> Option<cost::WritingCalls> {
    let custom = scene.custom_scene().filter(|_| scene.is_custom_scene())?;
    match custom.writing() {
        Some(writing) => Some(writing_calls(
            Some(writing),
            writing.change().is_some(),
            apart,
        )),
        None if !custom.has_page() => Some(writing_calls(None, false, apart)),
        None => None,
    }
}

/// The calls of `scenes`, all together: the usual ones.
pub(crate) fn usual_calls<'a>(
    scenes: impl IntoIterator<Item = &'a Scene>,
    apart: bool,
) -> Vec<PlannedCall> {
    scenes
        .into_iter()
        .filter_map(|scene| scene_calls(scene, apart))
        .flat_map(|calls| calls.usual)
        .collect()
}
