//! Following who speaks (#710, `docs/spec/highlights.md`, *As built*): the
//! last step of making a highlight looks its piece over, on the computer
//! and for nothing, for where the picture changes shot and where the faces
//! are; the editor then frames each shot on who speaks.
//!
//! It never stands in the way of the video. Where the models are not on
//! the computer, or something fails, the windows wait in the middle, the
//! user can still place them shot by shot, and the search can be run again
//! from the video's Highlight stage.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    FOLLOWING_FPS, FOLLOWING_SIDE, FacesSeen, HighlightPiece, HighlightPieceRepository, Job,
    JobFailure, JobFailureKind, JobState, PictureSize, PieceFaces, ProjectFiles, RepositoryError,
    VideoProjectId, VisionError, VisionModels, take_frame_time,
};
use bardo_media::MediaEngine;
use bardo_media::ffmpeg::{MediaError, Monitor};

use crate::highlight_videos::MakingState;
use crate::{Bardo, JobActionError};

/// How much of the search is finding where the shots change.
const SHOTS_SHARE: f32 = 0.15;

/// Why a piece was not looked over to the end.
#[derive(Debug)]
pub(crate) enum NotFollowed {
    Stopped,
    Failed(JobFailure),
}

impl From<RepositoryError> for NotFollowed {
    fn from(error: RepositoryError) -> Self {
        NotFollowed::Failed(JobFailure::unexpected(error.to_string()))
    }
}

fn media(error: &MediaError, path: &Path) -> NotFollowed {
    match error {
        MediaError::Cancelled => NotFollowed::Stopped,
        // Its words name the file, and where the user's files are stays out
        // of what is kept and logged.
        error => NotFollowed::Failed(JobFailure::new(
            JobFailureKind::Media,
            error
                .to_string()
                .replace(&*path.to_string_lossy(), "the highlight's picture"),
        )),
    }
}

fn vision(error: &VisionError) -> NotFollowed {
    NotFollowed::Failed(JobFailure::new(
        JobFailureKind::VisionModels,
        error.to_string(),
    ))
}

/// Looks pieces over, on a background job.
#[derive(Clone)]
pub(crate) struct FaceSearch {
    pub(crate) media: Arc<dyn MediaEngine>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) pieces: Arc<dyn HighlightPieceRepository>,
    pub(crate) vision: Arc<dyn VisionModels>,
}

/// A part of the work of a [`Monitor`]: from this share of it, this much.
struct Part<'a>(&'a dyn Monitor, f32, f32);

impl Monitor for Part<'_> {
    fn should_stop(&self) -> bool {
        self.0.should_stop()
    }

    fn progress(&self, fraction: f32) {
        self.0.progress(self.1 + self.2 * fraction);
    }
}

impl FaceSearch {
    /// Finds the shots and faces of `piece` and keeps them. The shots alone
    /// are kept where the faces cannot be looked for: the user may still
    /// want a window of their own in each.
    pub(crate) fn run(
        &self,
        piece: &HighlightPiece,
        monitor: &dyn Monitor,
    ) -> Result<(), NotFollowed> {
        let path = self.files.path(piece.project, &piece.picture);
        let failed = |error: MediaError| media(&error, &path);
        let picture = self
            .media
            .probe(&path)
            .map_err(failed)?
            .video
            .map(|video| PictureSize::new(video.width, video.height))
            .filter(|size| size.width > 0 && size.height > 0)
            .ok_or_else(|| failed(MediaError::Parse("no picture".into())))?;
        let changes = self
            .media
            .shot_changes(
                &path,
                Duration::ZERO,
                piece.length,
                &path.with_extension("shots"),
                &Part(monitor, 0.0, SHOTS_SHARE),
            )
            .map_err(failed)?;
        let seen = self.look(piece, &path, picture, &changes, monitor);
        let faces = match &seen {
            Ok(faces) => faces.clone(),
            Err(NotFollowed::Stopped) => return Err(NotFollowed::Stopped),
            Err(NotFollowed::Failed(_)) => PieceFaces {
                looked: false,
                ..FacesSeen::new(piece.length, &changes).finish(piece.id, picture, &[])
            },
        };
        self.pieces.save_piece_faces(&faces)?;
        seen.map(drop)
    }

    fn look(
        &self,
        piece: &HighlightPiece,
        path: &Path,
        picture: PictureSize,
        changes: &[Duration],
        monitor: &dyn Monitor,
    ) -> Result<PieceFaces, NotFollowed> {
        let mut follower = self
            .vision
            .face_follower()
            .map_err(|error| vision(&error))?;
        const FPS_MILLI: u32 = FOLLOWING_FPS * 1_000;
        let mut frames = self
            .media
            .rgb_frames(
                path,
                Duration::ZERO,
                piece.length,
                FPS_MILLI,
                looked_at_size(picture),
            )
            .map_err(|error| media(&error, path))?;
        let mut seen = FacesSeen::new(piece.length, changes);
        let monitor = Part(monitor, SHOTS_SHARE, 1.0 - SHOTS_SHARE);
        let mut index = 0;
        while let Some(frame) = frames.next_frame().map_err(|error| media(&error, path))? {
            if monitor.should_stop() {
                return Err(NotFollowed::Stopped);
            }
            let at = take_frame_time(index, FPS_MILLI);
            if seen.starts_shot(at) {
                follower.new_shot();
            }
            seen.look(&frame, at);
            let faces = follower
                .follow(&frame, at)
                .map_err(|error| vision(&error))?;
            seen.saw(at, &faces);
            index += 1;
            monitor.progress(at.as_secs_f32() / piece.length.as_secs_f32().max(f32::EPSILON));
        }
        Ok(seen.finish(piece.id, picture, &piece.words))
    }
}

/// The size a picture is looked at in: no side over [`FOLLOWING_SIDE`],
/// even, its shape kept.
fn looked_at_size(picture: PictureSize) -> (u32, u32) {
    let long = picture.width.max(picture.height);
    let scale = (f64::from(FOLLOWING_SIDE) / f64::from(long.max(1))).min(1.0);
    let even = |side: u32| ((f64::from(side) * scale / 2.0).round() as u32 * 2).max(2);
    (even(picture.width), even(picture.height))
}

/// How the search for who speaks stands in a highlight that is cut.
#[derive(Debug, Clone, PartialEq)]
pub enum FollowingState {
    /// It is being looked over again.
    Working(Box<Job>),
    /// It was looked over: how many windows it has, and whether anyone was
    /// found.
    Followed { shots: usize, anyone: bool },
    /// Nobody was looked for: it failed, was stopped, or was cut before
    /// Bardo did. The windows wait in the middle.
    NotLooked(Option<JobFailure>),
}

impl Bardo {
    /// How following stands in the video; `None` while it has no piece.
    pub(crate) fn following(
        &self,
        project: VideoProjectId,
        piece: Option<&HighlightPiece>,
    ) -> Result<Option<FollowingState>, RepositoryError> {
        let Some(piece) = piece else {
            return Ok(None);
        };
        let job = self.following_job(project);
        if let Some(job) = job
            .as_ref()
            .filter(|job| job.state().is_active() || self.at_work(job))
        {
            return Ok(Some(FollowingState::Working(Box::new(job.clone()))));
        }
        let faces = self.highlight_pieces.piece_faces(piece.id)?;
        Ok(Some(match faces.filter(|faces| faces.looked) {
            Some(faces) => FollowingState::Followed {
                shots: faces.shots.len(),
                anyone: faces.any_face(),
            },
            None => FollowingState::NotLooked(
                job.filter(|job| job.state() == JobState::Failed)
                    .and_then(|job| job.failure().cloned()),
            ),
        }))
    }

    /// Looks for who speaks in a highlight nobody was looked for in.
    pub fn look_for_speakers(&self, project: VideoProjectId) -> Result<(), JobActionError> {
        let stage = self.highlight_stage(project)?;
        let Some(stage) = stage.filter(|stage| stage.making == MakingState::Ready) else {
            return Err(JobActionError::SameWork);
        };
        match stage.following {
            Some(FollowingState::NotLooked(_)) => Ok(self.start_following(project)?),
            _ => Err(JobActionError::SameWork),
        }
    }
}

#[cfg(test)]
mod tests;
