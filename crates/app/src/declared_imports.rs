//! Declared imports (#439, docs/spec/dossier.md *Declared import*,
//! ADR-0056 point 6): pictures and footage the user brings in for a
//! video's dossier with the basis they declare (the publisher's content
//! rules, a press kit, permission granted, their own, or something else),
//! a credit line and a notice. Bardo keeps the declaration and its time
//! and shows what it asks; it does not judge it.
//!
//! Footage imported in the editor is the user's own; the Media tab lists
//! it with *Declare another basis*. Declared footage reaches the media bin
//! and the timeline whatever its basis, and its credit line and notice
//! reach every post that uses it (#442); pictures wait for found scenes
//! (#444), and the editor refuses an edit that would bring one onto the
//! cut.
//!
//! Copying and reading a file takes a while, so the Media tab runs it off
//! the UI thread with a [`DeclaredImport`], as the editor runs a
//! `MediaImport`: nothing is paid and nothing needs resuming.

use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use bardo_domain::{
    AssetSource, CommentaryExcerpt, Declaration, DeclarationDraft, DeclarationError, ExcerptSound,
    MediaAsset, MediaAssetId, MediaAssetRepository, MediaKind, MediaRightsRepository, Picture,
    PictureSize, ProfileId, ProjectFiles, RenderAttribution, RepositoryError, SavedTimeline,
    TimelineRepository, VideoProjectId, creditable, declarable, frame_time, reaches_the_bin,
};
use bardo_media::MediaEngine;
use bardo_media::ffmpeg::MediaError;

use crate::footage::FootageLook;
use crate::{Bardo, Text};

/// The most pixels a declared picture may have on a side, as for a
/// downloaded one (docs/spec/dossier.md *The fetcher*).
pub const PICTURE_SIDE_MAX: u32 = 12_000;

/// The codecs a still picture may have: JPEG, PNG and WebP.
const PICTURE_CODECS: [&str; 3] = ["mjpeg", "png", "webp"];

#[derive(Debug, thiserror::Error)]
pub enum DeclaredImportError {
    #[error("video project not found")]
    ProjectNotFound,
    #[error("media asset not found")]
    AssetNotFound,
    /// Only footage imported the usual way, or a declared import, can
    /// declare a basis.
    #[error("this file's basis cannot be declared")]
    NotDeclarable,
    #[error(transparent)]
    Declaration(#[from] DeclarationError),
    /// Commentary or criticism takes footage only (#479).
    #[error("only footage can be declared as commentary")]
    FootageOnly,
    /// Found scenes (from 0) show the file whole, which commentary does not
    /// (#479).
    #[error("found scenes show the file: {0:?}")]
    ShownByScenes(Vec<usize>),
    /// The clips on the cut could not become excerpts.
    #[error("the cut could not be saved: {0}")]
    Cut(#[from] crate::EditorError),
    /// The file is on the cut: removing it would leave the cut without it.
    #[error("the file is still on the cut")]
    StillOnTheCut,
    #[error("the file cannot be read")]
    Unreadable,
    /// Not a JPEG, PNG or WebP picture or footage ffmpeg can play.
    #[error("not a picture or footage Bardo can use: {0}")]
    Unsupported(String),
    #[error("the picture is larger than {PICTURE_SIDE_MAX} pixels on a side")]
    TooLarge,
    #[error("ffmpeg is not installed")]
    NoFfmpeg,
    #[error("the file could not be copied into the project: {0}")]
    NotCopied(String),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl DeclaredImportError {
    /// What the Media tab says.
    pub fn message(&self) -> Text {
        match self {
            DeclaredImportError::ProjectNotFound => Text::ProjectNotFound,
            DeclaredImportError::AssetNotFound | DeclaredImportError::NotDeclarable => {
                Text::DeclaredNotDeclarable
            }
            DeclaredImportError::Declaration(error) => declaration_message(*error),
            DeclaredImportError::FootageOnly => Text::DeclaredFootageOnly,
            DeclaredImportError::ShownByScenes(_) => Text::DeclaredShownByScenes,
            DeclaredImportError::Cut(error) => error.message(),
            DeclaredImportError::StillOnTheCut => Text::DeclaredRemoveOnCut,
            DeclaredImportError::Unreadable => Text::MediaImportUnreadable,
            DeclaredImportError::Unsupported(_) => Text::DeclaredUnsupported,
            DeclaredImportError::TooLarge => Text::DeclaredTooLarge,
            DeclaredImportError::NoFfmpeg => Text::EditorFfmpegMissing,
            DeclaredImportError::NotCopied(_) | DeclaredImportError::Repository(_) => {
                Text::MediaImportNotSaved
            }
        }
    }
}

/// What the Media tab says about a declaration it cannot keep.
pub fn declaration_message(error: DeclarationError) -> Text {
    match error {
        DeclarationError::NotConfirmed => Text::DeclaredNotConfirmed,
        DeclarationError::Address => Text::DeclaredNeedsAddress,
        DeclarationError::GrantedBy => Text::DeclaredNeedsGrantedBy,
        DeclarationError::What => Text::DeclaredNeedsWhat,
        DeclarationError::Work => Text::DeclaredNeedsWork,
        DeclarationError::WorkTooLong => Text::DeclaredWorkTooLong,
        DeclarationError::DetailTooLong
        | DeclarationError::CreditLineTooLong
        | DeclarationError::NoticeTooLong => Text::DeclaredTooLong,
        DeclarationError::CreditLine => Text::DeclaredNeedsCredit,
    }
}

/// A declared import as the Media tab lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeclaredItem {
    pub asset: MediaAsset,
    pub declaration: Declaration,
    /// It is on the cut (only a declared *my own* can be).
    pub on_cut: bool,
    /// How many excerpts for commentary are of it, on the cut or not (#479):
    /// they go with it.
    pub excerpts: usize,
}

impl DeclaredItem {
    /// It waits out of the media bin and the timeline (a picture, until
    /// found scenes).
    pub fn held_back(&self) -> bool {
        !reaches_the_bin(&self.asset, Some(&self.declaration))
    }
}

/// Footage imported the usual way, the user's own until they declare
/// another basis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnFootage {
    pub asset: MediaAsset,
    /// On the cut.
    pub on_cut: bool,
}

/// Footage with a credit that can show in its corner while it plays (#442,
/// *Credit on screen while it plays*): found footage and declared imports
/// other than the user's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreditItem {
    pub asset: MediaAsset,
    /// The line the corner shows, in the video's language.
    pub line: String,
    pub on_screen: bool,
}

/// The Media tab of a video's dossier.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DossierMedia {
    /// Declared imports, oldest declaration first.
    pub declared: Vec<DeclaredItem>,
    /// Footage imported in the editor with no declaration, oldest first.
    pub own_footage: Vec<OwnFootage>,
    /// Footage whose credit can show on screen, in the bin's order.
    pub credits: Vec<CreditItem>,
}

/// Whether `file` is on `saved`, on any track.
fn on_cut(saved: Option<&SavedTimeline>, file: &str) -> bool {
    saved.is_some_and(|saved| {
        saved
            .video
            .iter()
            .any(|item| matches!(&item.picture, Picture::Footage(f) if f == file))
            || saved
                .narration_items
                .iter()
                .chain(&saved.music_items)
                .chain(&saved.sfx_items)
                .any(|item| item.file == file)
    })
}

/// The files of `project` that wait out of the media bin: pictures, until
/// found scenes turn them into footage (#444).
pub(crate) fn held_back_files(
    assets: &[MediaAsset],
    rights: &bardo_domain::MediaRights,
) -> Vec<String> {
    assets
        .iter()
        .filter(|asset| {
            let declaration = rights
                .declarations
                .iter()
                .find(|declaration| declaration.asset == asset.id);
            !reaches_the_bin(asset, declaration)
        })
        .map(|asset| asset.file.clone())
        .collect()
}

/// Imports files with a declaration into one video project. It holds no UI
/// state, so the Media tab moves it to a background thread.
#[derive(Clone)]
pub struct DeclaredImport {
    owner: ProfileId,
    project: VideoProjectId,
    media: Arc<dyn MediaEngine>,
    files: Arc<dyn ProjectFiles>,
    rights: Arc<dyn MediaRightsRepository>,
    look: FootageLook,
}

impl DeclaredImport {
    /// Checks `draft`, copies the file at `path` into the project folder,
    /// reads the copy with ffmpeg and records it with its declaration; a
    /// copy that is not a picture or footage is removed again. Blocks:
    /// call it off the UI thread.
    pub fn run(
        &self,
        path: &Path,
        draft: &DeclarationDraft,
    ) -> Result<MediaAsset, DeclaredImportError> {
        let id = MediaAssetId::new();
        // The declaration is checked first: nothing is copied for one that
        // cannot be kept.
        let declaration = Declaration::new(id, self.project, draft, SystemTime::now())?;
        if !path.is_file() || std::fs::File::open(path).is_err() {
            return Err(DeclaredImportError::Unreadable);
        }
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let file = MediaAsset::file_name(id, &name);
        self.files
            .copy_in(self.project, &file, path)
            .map_err(|error| DeclaredImportError::NotCopied(error.to_string()))?;
        let asset = self.read(id, file.clone(), name).and_then(|asset| {
            if !draft.basis.takes(asset.kind) {
                return Err(DeclaredImportError::FootageOnly);
            }
            self.rights.save_declared_import(&asset, &declaration)?;
            Ok(asset)
        });
        match &asset {
            Ok(asset) => self.look.note(asset),
            Err(_) => {
                let _ = self.files.remove(self.project, &file);
            }
        }
        asset
    }

    /// The asset the copy `file` makes: a JPEG, PNG or WebP picture, or
    /// footage at least a frame long.
    fn read(
        &self,
        id: MediaAssetId,
        file: String,
        name: String,
    ) -> Result<MediaAsset, DeclaredImportError> {
        let copy = self.files.path(self.project, &file);
        let info = self.media.probe(&copy).map_err(|error| match error {
            MediaError::NotFound { .. } => DeclaredImportError::NoFfmpeg,
            MediaError::Io(_) | MediaError::Spawn { .. } => DeclaredImportError::Unreadable,
            other => DeclaredImportError::Unsupported(other.to_string()),
        })?;
        let Some(video) = info.video else {
            return Err(DeclaredImportError::Unsupported("no picture".into()));
        };
        let picture = PictureSize::new(video.width, video.height);
        let still = info.duration < frame_time(1) && info.audio.is_none();
        let kind = if still {
            if !PICTURE_CODECS.contains(&video.codec.as_str()) {
                return Err(DeclaredImportError::Unsupported(video.codec));
            }
            if video.width > PICTURE_SIDE_MAX || video.height > PICTURE_SIDE_MAX {
                return Err(DeclaredImportError::TooLarge);
            }
            MediaKind::Picture
        } else if info.duration < frame_time(1) {
            return Err(DeclaredImportError::Unsupported("too short".into()));
        } else {
            MediaKind::Video
        };
        Ok(MediaAsset {
            id,
            project: self.project,
            owner: self.owner,
            kind,
            source: AssetSource::Imported,
            file,
            name,
            duration: if kind == MediaKind::Picture {
                std::time::Duration::ZERO
            } else {
                info.duration
            },
            picture: Some(picture),
            imported_at: SystemTime::now(),
        })
    }
}

impl Bardo {
    fn own_video(&self, id: VideoProjectId) -> Result<VideoProjectId, DeclaredImportError> {
        self.themes
            .project(id)?
            .filter(|project| project.owner == self.profile.id)
            .map(|project| project.id)
            .ok_or(DeclaredImportError::ProjectNotFound)
    }

    /// What imports a file with a declaration into `video`, to run off the
    /// UI thread.
    pub fn declared_import(
        &self,
        video: VideoProjectId,
    ) -> Result<DeclaredImport, DeclaredImportError> {
        Ok(DeclaredImport {
            owner: self.profile.id,
            project: self.own_video(video)?,
            media: Arc::clone(&self.media),
            files: Arc::clone(&self.files),
            rights: Arc::clone(&self.media_rights),
            look: self.footage_look(),
        })
    }

    /// The Media tab of `video`'s dossier: its declared imports and the
    /// footage imported the usual way.
    pub fn dossier_media(
        &self,
        video: VideoProjectId,
    ) -> Result<DossierMedia, DeclaredImportError> {
        let video = self.own_video(video)?;
        let assets = self.media_assets.media_assets(video)?;
        let rights = self.media_rights.media_rights(video)?;
        let saved = self.timelines.saved_timeline(video)?;
        let excerpts = self.commentary_excerpts.commentary_excerpts(video)?;
        // A found scene showing it puts it on the cut too (#444).
        let plan = self.scene_plans.scene_plan(video)?;
        let shown =
            |asset: &MediaAsset| plan.as_ref().is_some_and(|plan| plan.shows_found(asset.id));
        let mut declared: Vec<DeclaredItem> = rights
            .declarations
            .iter()
            .filter_map(|declaration| {
                let asset = assets.iter().find(|asset| asset.id == declaration.asset)?;
                Some(DeclaredItem {
                    on_cut: on_cut(saved.as_ref(), &asset.file) || shown(asset),
                    excerpts: excerpts
                        .iter()
                        .filter(|excerpt| excerpt.asset == asset.id)
                        .count(),
                    asset: asset.clone(),
                    declaration: declaration.clone(),
                })
            })
            .collect();
        declared.sort_by_key(|item| item.declaration.declared_at);
        let own_footage = assets
            .iter()
            .filter(|asset| asset.source == AssetSource::Imported && asset.kind == MediaKind::Video)
            .filter(|asset| {
                rights
                    .declarations
                    .iter()
                    .all(|declaration| declaration.asset != asset.id)
            })
            .map(|asset| OwnFootage {
                on_cut: on_cut(saved.as_ref(), &asset.file) || shown(asset),
                asset: asset.clone(),
            })
            .collect();
        let language = self
            .themes
            .project(video)?
            .map(|project| self.video_details(&project))
            .transpose()?
            .flatten()
            .map(|details| details.language())
            .unwrap_or_default();
        let credits = assets
            .iter()
            .filter(|asset| asset.kind == MediaKind::Video && creditable(asset, &rights))
            .filter_map(|asset| {
                let attribution = RenderAttribution::of(
                    std::slice::from_ref(&asset.file),
                    &assets,
                    &rights,
                    false,
                );
                let credit = attribution.credits.first()?;
                Some(CreditItem {
                    line: RenderAttribution::on_screen_line(credit, language),
                    on_screen: rights.on_screen.contains(&asset.id),
                    asset: asset.clone(),
                })
            })
            .collect();
        Ok(DossierMedia {
            declared,
            own_footage,
            credits,
        })
    }

    /// Turns *Credit on screen while it plays* on or off for footage
    /// `asset` of `video`. Renders made before keep what they showed; the
    /// next render follows.
    pub fn set_credit_on_screen(
        &self,
        video: VideoProjectId,
        asset: MediaAssetId,
        on: bool,
    ) -> Result<(), DeclaredImportError> {
        let video = self.own_video(video)?;
        let assets = self.media_assets.media_assets(video)?;
        let rights = self.media_rights.media_rights(video)?;
        let asset = assets
            .iter()
            .find(|found| found.id == asset)
            .filter(|found| found.kind == MediaKind::Video && creditable(found, &rights))
            .ok_or(DeclaredImportError::AssetNotFound)?;
        self.media_rights
            .set_credit_on_screen(video, asset.id, on)?;
        Ok(())
    }

    /// The imported asset `asset` of `video`, if a basis can be declared
    /// for it: a picture or footage the user brought in.
    fn declarable_asset(
        &self,
        video: VideoProjectId,
        asset: MediaAssetId,
    ) -> Result<MediaAsset, DeclaredImportError> {
        let asset = self
            .media_assets
            .media_assets(video)?
            .into_iter()
            .find(|candidate| candidate.id == asset)
            .ok_or(DeclaredImportError::AssetNotFound)?;
        if asset.source != AssetSource::Imported || !declarable(asset.kind) {
            return Err(DeclaredImportError::NotDeclarable);
        }
        Ok(asset)
    }

    /// Declares `draft`'s basis for imported asset `asset` of `video`, in
    /// place of any before it, with the time it was confirmed. Footage on
    /// the cut keeps its place: its credit follows the new basis, and as
    /// commentary each of its clips becomes an excerpt (#479).
    pub fn declare_basis(
        &self,
        video: VideoProjectId,
        asset: MediaAssetId,
        draft: &DeclarationDraft,
    ) -> Result<Declaration, DeclaredImportError> {
        let video = self.own_video(video)?;
        let asset = self.declarable_asset(video, asset)?;
        let declaration = Declaration::new(asset.id, video, draft, SystemTime::now())?;
        if declaration.basis.is_commentary() {
            if !draft.basis.takes(asset.kind) {
                return Err(DeclaredImportError::FootageOnly);
            }
            let shown: Vec<usize> = (self.scene_plans.scene_plan(video)?.iter())
                .flat_map(|plan| plan.scenes().iter().enumerate())
                .filter(|(_, scene)| scene.found().is_some_and(|found| found.asset == asset.id))
                .map(|(index, _)| index)
                .collect();
            if !shown.is_empty() {
                return Err(DeclaredImportError::ShownByScenes(shown));
            }
            self.name_excerpts(video, &asset)?;
        }
        self.media_rights.declare(&declaration)?;
        Ok(declaration)
    }

    /// Makes each clip of footage `asset` on the cut that names no excerpt
    /// one of its own, with nothing said of it yet. A cut the scenes or the
    /// narration left behind is left alone: it starts over when opened.
    fn name_excerpts(
        &self,
        video: VideoProjectId,
        asset: &MediaAsset,
    ) -> Result<(), DeclaredImportError> {
        if !on_cut(self.timelines.saved_timeline(video)?.as_ref(), &asset.file) {
            return Ok(());
        }
        let view = self.editor_view(video)?;
        let (Some(mut timeline), Some(basis), false) =
            (view.timeline, view.basis, view.cut_outdated)
        else {
            return Ok(());
        };
        let mut excerpts = Vec::new();
        timeline.name_excerpts(&asset.file, |stretch, placing| {
            let now = SystemTime::now();
            // The cut goes on sounding as it did.
            let excerpt = CommentaryExcerpt {
                sound: ExcerptSound::default(),
                ..CommentaryExcerpt::picked(video, asset.id, stretch, placing, now)
            };
            let id = excerpt.id;
            excerpts.push(excerpt);
            id
        });
        if !excerpts.is_empty() {
            self.commentary_excerpts
                .save_commentary_excerpts(&excerpts)?;
            self.save_cut(video, &timeline, basis)?;
        }
        Ok(())
    }

    /// What the Media tab says of `error`, with the scenes it names.
    pub fn declared_error_text(&self, error: &DeclaredImportError) -> String {
        match error {
            DeclaredImportError::ShownByScenes(scenes) => {
                let numbers: Vec<String> =
                    scenes.iter().map(|index| (index + 1).to_string()).collect();
                self.text_with(
                    Text::DeclaredShownByScenes,
                    &[("scenes", &numbers.join(", "))],
                )
            }
            other => self.text(other.message()).into_owned(),
        }
    }

    /// Removes declared import `asset` of `video`, its declaration and its
    /// file. One on the cut is refused: it is taken off the cut first.
    pub fn remove_declared_import(
        &self,
        video: VideoProjectId,
        asset: MediaAssetId,
    ) -> Result<(), DeclaredImportError> {
        let video = self.own_video(video)?;
        let asset = self.declarable_asset(video, asset)?;
        let declared = self
            .media_rights
            .media_rights(video)?
            .declarations
            .iter()
            .any(|declaration| declaration.asset == asset.id);
        if !declared {
            return Err(DeclaredImportError::NotDeclarable);
        }
        // Nor while a found scene shows it (#444).
        let shown = self
            .scene_plans
            .scene_plan(video)?
            .is_some_and(|plan| plan.shows_found(asset.id));
        if shown || on_cut(self.timelines.saved_timeline(video)?.as_ref(), &asset.file) {
            return Err(DeclaredImportError::StillOnTheCut);
        }
        self.stop_footage_reading(&asset)?;
        self.media_rights.remove_media_asset(video, asset.id)?;
        // The record is gone; a file left behind is only space.
        if let Err(error) = self.files.remove(video, &asset.file) {
            tracing::warn!("could not remove a declared import's file: {error}");
        }
        for made in crate::proxies::made_from(&asset.file) {
            let _ = self.files.remove(video, &made);
        }
        Ok(())
    }

    /// Whether media under a ShareAlike licence are offered (Settings ›
    /// Dossier).
    pub fn allow_share_alike(&self) -> bool {
        self.profile.allow_share_alike
    }

    /// Turns *Allow ShareAlike licences* on or off.
    pub fn set_allow_share_alike(&mut self, on: bool) -> Result<(), crate::AppError> {
        let updated = bardo_domain::UserProfile {
            allow_share_alike: on,
            ..self.profile.clone()
        };
        self.profiles.save(&updated)?;
        self.profile = updated;
        Ok(())
    }
}

#[cfg(test)]
mod tests;
