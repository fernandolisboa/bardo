//! A channel's and a video's **graphics** as the user edits them (#504,
//! docs/spec/composed-scenes.md § *Graphics*): how many composed scenes a
//! change composes again, the copy a video keeps once it is published or
//! exported, a loose video's own, and the sample frame the forms show.

use bardo_domain::{
    AspectRatio, ChannelDetails, ChannelDraft, ChannelId, ContentLanguage, Graphics,
    PinnedGraphicsRepository, RenderId, RenderRepository, RepositoryError, Scene, ScenePlan,
    ScenePlanRepository, ShownLink, VideoProject, VideoProjectId, VideoSettings,
};

use crate::composed_scenes::ComposedPreview;
use crate::{Bardo, Text};

/// Why a video's graphics could not be changed.
#[derive(Debug, thiserror::Error)]
pub enum GraphicsError {
    #[error("video not found")]
    VideoNotFound,
    /// The video follows its channel: it has no graphics of its own.
    #[error("the video follows its channel's graphics")]
    FollowsChannel,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl GraphicsError {
    pub fn message(&self) -> Text {
        match self {
            GraphicsError::VideoNotFound => Text::GraphicsVideoNotFound,
            GraphicsError::FollowsChannel => Text::GraphicsFollowsChannel,
            GraphicsError::Repository(_) => Text::GraphicsNotSaved,
        }
    }
}

/// What a video's settings show of its graphics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoGraphicsView {
    pub video: VideoProjectId,
    /// What its composed scenes are drawn in now.
    pub now: Graphics,
    /// What its own settings hold, for a loose video or one that was loose
    /// before it moved; `None` for a video that follows its channel.
    pub own: Option<OwnGraphics>,
    /// It keeps the copy from when it was published or exported.
    pub pinned: bool,
    /// How many of its scenes are composed: what a change of its graphics
    /// composes again.
    pub composed: usize,
    /// How many scenes are composed again when it drops that copy: none
    /// when its channel's or settings' graphics are the same, but those
    /// whose character or place has another picture by now.
    pub composed_again: usize,
    pub language: ContentLanguage,
    pub aspect: AspectRatio,
}

/// The graphics a video's own settings hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OwnGraphics {
    pub graphics: Graphics,
    /// Whether the scene planner may propose composed scenes.
    pub propose_composed: bool,
    /// And custom scenes (#741).
    pub propose_custom: bool,
    /// And relief maps (#735).
    pub propose_maps: bool,
}

/// Whether `scene` shows a page of its own, filmed in the video's colours
/// (#741).
fn shows_page(scene: &Scene) -> bool {
    scene.is_custom_scene() && scene.custom_scene().is_some_and(|custom| custom.has_page())
}

/// Whether `scene` has names over a map or a 3D model, written again in the
/// video's typefaces (#735).
fn shows_names(scene: &Scene) -> bool {
    scene.is_three_d_scene()
        && (scene.three_d_scene()).is_some_and(|three_d| {
            three_d.plate().is_some() && three_d.writes_names()
        })
}

/// How many scenes of `plan` follow the graphics: composed, with a
/// composition it can read, custom, with a page, or 3D, with names.
fn composed_scenes(plan: &ScenePlan) -> usize {
    plan.scenes()
        .iter()
        .filter(|scene| {
            let composed = scene.is_composed_scene()
                && scene
                    .composition()
                    .is_some_and(|stored| stored.composition().is_some());
            composed || shows_page(scene) || shows_names(scene)
        })
        .count()
}

/// What the forms' sample says in `language`: a title, a line under it and
/// the labels of its bars. No real figure of the channel's, only shapes to
/// look at.
fn sample_texts(language: ContentLanguage) -> (&'static str, &'static str, [&'static str; 3]) {
    match language {
        ContentLanguage::English => (
            "Deepest dives",
            "Sample figures, in metres",
            ["Blue whale", "Emperor penguin", "Sea lion"],
        ),
        ContentLanguage::Portuguese => (
            "Até onde eles mergulham",
            "Números de exemplo, em metros",
            ["Baleia-azul", "Pinguim-imperador", "Leão-marinho"],
        ),
        ContentLanguage::Spanish => (
            "Hasta dónde bucean",
            "Cifras de ejemplo, en metros",
            ["Ballena azul", "Pingüino emperador", "León marino"],
        ),
        ContentLanguage::German => (
            "Wie tief sie tauchen",
            "Beispielzahlen, in Metern",
            ["Blauwal", "Kaiserpinguin", "Seelöwe"],
        ),
        ContentLanguage::French => (
            "Jusqu’où ils plongent",
            "Chiffres d’exemple, en mètres",
            ["Baleine bleue", "Manchot empereur", "Lion de mer"],
        ),
    }
}

/// The sample frame of `graphics` a form shows, in the channel's language
/// and format, settled: a title over bars, so that every field shows.
/// Drawn off the window's thread with [`ComposedPreview::draw`]; free, and
/// nothing leaves the computer.
pub fn graphics_sample(
    graphics: Graphics,
    language: ContentLanguage,
    aspect: AspectRatio,
) -> ComposedPreview {
    let (title, subtitle, labels) = sample_texts(language);
    let items: Vec<serde_json::Value> = labels
        .into_iter()
        .zip(["562.5", "480", "274.5"])
        .map(|(label, value)| serde_json::json!({ "label": label, "value": value }))
        .collect();
    let bars = bardo_domain::Composition::from_value(&serde_json::json!({
        "format": 1,
        "design": "comparison",
        "items": items,
    }))
    .expect("the sample is a valid composition");
    ComposedPreview::sample((title, subtitle), bars, graphics, language, aspect)
}

impl Bardo {
    /// The videos that follow `channel`'s graphics, with how many composed
    /// scenes each has: not pinned, with no settings of their own and not
    /// archived (the scenes of an archived one wait for *Compose now* on
    /// its Scenes stage).
    fn videos_following(
        &self,
        channel: ChannelId,
    ) -> Result<Vec<(VideoProjectId, usize)>, RepositoryError> {
        let archived = self.archived_videos();
        let mut following = Vec::new();
        for video in self.themes.projects(channel)? {
            if archived.contains(&video.id) {
                continue;
            }
            let composed = self
                .scene_plans
                .scene_plan(video.id)?
                .as_ref()
                .map_or(0, composed_scenes);
            if composed > 0
                && self.themes.pinned_graphics(video.id)?.is_none()
                && self.themes.video_settings(video.id)?.is_none()
            {
                following.push((video.id, composed));
            }
        }
        Ok(following)
    }

    /// How many composed scenes are composed again when `channel`'s
    /// graphics change: what its form says before saving.
    pub fn scenes_following_graphics(&self, channel: ChannelId) -> Result<usize, RepositoryError> {
        Ok(self
            .videos_following(channel)?
            .into_iter()
            .map(|(_, composed)| composed)
            .sum())
    }

    /// Composes again, in the background and for free, every composed
    /// scene of `channel`'s videos that follow its graphics.
    pub(crate) fn recompose_channel(&self, channel: ChannelId) {
        match self.videos_following(channel) {
            Ok(videos) => {
                for (video, _) in videos {
                    self.compose_waiting_quietly(video);
                }
            }
            Err(error) => tracing::warn!("could not compose a channel's scenes again: {error}"),
        }
    }

    /// The graphics `video` reads now, when it has a composed scene: what a
    /// file rendered now shows.
    pub(crate) fn composed_graphics(
        &self,
        video: &VideoProject,
    ) -> Result<Option<Graphics>, RepositoryError> {
        let composed = self.scene_plans.scene_plan(video.id)?.is_some_and(|plan| {
            (plan.scenes().iter()).any(|scene| {
                scene.is_composed_scene() || shows_page(scene) || shows_names(scene)
            })
        });
        match composed {
            true => self.video_graphics(video).map(Some),
            false => Ok(None),
        }
    }

    /// The World's pictures `video`'s composed scenes show now: what a file
    /// rendered now is linked to.
    pub(crate) fn shown_now(
        &self,
        video: VideoProjectId,
    ) -> Result<Vec<ShownLink>, RepositoryError> {
        let mut links: Vec<ShownLink> = Vec::new();
        for (_, link) in self.world_book.shown.scenes_show(video)? {
            if !links.contains(&link) {
                links.push(link);
            }
        }
        Ok(links)
    }

    /// Keeps the graphics of the file going out (`out`) as `video`'s copy,
    /// unless it keeps one already or the file shows no composed scene, and
    /// the World's pictures it `shows` (#825) beside those it keeps: a
    /// picture for a pose it holds none of is added, and none is replaced.
    /// Scenes composed since in others are composed again in these. What
    /// goes out stands even when the copy cannot be kept.
    pub(crate) fn keep_graphics(
        &self,
        video: VideoProjectId,
        out: Option<Graphics>,
        shows: &[ShownLink],
    ) {
        if !shows.is_empty() {
            match self.world_book.shown.hold_pictures(video, shows) {
                Ok(()) => tracing::info!("a video keeps the pictures it went out with"),
                Err(error) => tracing::warn!("could not keep a video's pictures: {error}"),
            }
        }
        let Some(graphics) = out else {
            return;
        };
        let kept = self
            .themes
            .pinned_graphics(video)
            .and_then(|pinned| match pinned {
                Some(_) => Ok(false),
                None => self.themes.pin_graphics(video, &graphics).map(|()| true),
            });
        match kept {
            Ok(true) => {
                tracing::info!("a video keeps the graphics it went out with");
                self.compose_waiting_quietly(video);
            }
            Ok(false) if !shows.is_empty() => self.compose_waiting_quietly(video),
            Ok(false) => {}
            Err(error) => tracing::warn!("could not keep a video's graphics: {error}"),
        }
    }

    /// Keeps the graphics of `render`, the file of `video` a post linked by
    /// hand shows. A file rendered again since it was exported left no
    /// record: the video keeps those it reads now.
    pub(crate) fn keep_linked_graphics(&self, video: &VideoProject, render: RenderId) {
        let out = self.renders.renders(video.id).and_then(|renders| {
            match renders.into_iter().find(|one| one.id == render) {
                Some(render) => Ok((render.graphics, render.shows)),
                None => Ok((self.composed_graphics(video)?, self.shown_now(video.id)?)),
            }
        });
        match out {
            Ok((graphics, shows)) => self.keep_graphics(video.id, graphics, &shows),
            Err(error) => tracing::warn!("could not keep a video's graphics: {error}"),
        }
    }

    fn graphics_video(&self, id: VideoProjectId) -> Result<VideoProject, GraphicsError> {
        self.themes
            .project(id)?
            .filter(|video| video.owner == self.profile.id)
            .ok_or(GraphicsError::VideoNotFound)
    }

    /// The graphics part of `video`'s settings.
    pub fn video_graphics_view(
        &self,
        video: VideoProjectId,
    ) -> Result<VideoGraphicsView, GraphicsError> {
        let video = self.graphics_video(video)?;
        let details = self.video_details(&video)?;
        let own = self.themes.video_settings(video.id)?;
        let pinned = self.themes.pinned_graphics(video.id)?;
        let followed = details
            .as_ref()
            .map(ChannelDetails::graphics)
            .unwrap_or_default();
        let composed = self
            .scene_plans
            .scene_plan(video.id)?
            .as_ref()
            .map_or(0, composed_scenes);
        Ok(VideoGraphicsView {
            video: video.id,
            now: pinned.unwrap_or(followed),
            own: own.map(|own| OwnGraphics {
                graphics: own.details.graphics(),
                propose_composed: own.details.propose_composed(),
                propose_custom: own.details.propose_custom(),
                propose_maps: own.details.propose_maps(),
            }),
            pinned: pinned.is_some(),
            composed,
            composed_again: match pinned {
                Some(kept) if kept != followed => composed,
                Some(_) => self.scenes_showing_others(video.id)?,
                None => 0,
            },
            language: details
                .as_ref()
                .map(ChannelDetails::language)
                .unwrap_or_default(),
            aspect: self.video_format(&video)?.aspect(),
        })
    }

    /// Saves the graphics a video's own settings hold and whether the
    /// planner may propose composed scenes, and composes its scenes again
    /// unless it is pinned. Refused for a video that follows its channel.
    pub fn save_video_graphics(
        &self,
        video: VideoProjectId,
        own: OwnGraphics,
    ) -> Result<(), GraphicsError> {
        let video = self.graphics_video(video)?;
        let held = self
            .themes
            .video_settings(video.id)?
            .ok_or(GraphicsError::FollowsChannel)?;
        let mut draft = ChannelDraft::from(&held.details);
        draft.graphics = Some(own.graphics);
        draft.propose_composed = Some(own.propose_composed);
        draft.propose_custom = Some(own.propose_custom);
        draft.propose_maps = Some(own.propose_maps);
        let details = ChannelDetails::validate(draft)
            .map_err(|errors| RepositoryError(format!("{errors:?}").into()))?;
        if details == held.details {
            return Ok(());
        }
        let changed = details.graphics() != held.details.graphics();
        self.themes
            .save_video_settings(video.id, &VideoSettings { details, ..held })?;
        tracing::info!("changed a video's own graphics");
        if changed {
            self.compose_waiting_quietly(video.id);
        }
        Ok(())
    }

    /// Drops the copy `video` keeps from when it went out: it reads its
    /// channel's graphics again (or its own settings'), and its scenes are
    /// composed again.
    pub fn follow_graphics_again(&self, video: VideoProjectId) -> Result<(), GraphicsError> {
        let video = self.graphics_video(video)?;
        self.themes.unpin_graphics(video.id)?;
        self.world_book.shown.let_pictures_go(video.id)?;
        self.world_book.sweep_shown();
        tracing::info!("a video follows its channel's graphics again");
        self.compose_waiting_quietly(video.id);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
