//! Boards of reference videos (#389, `docs/spec/learned-styles.md`):
//! made by the learning job once a ticked reference video is analysed,
//! shown on the style's Reference videos tab, and kept in step with the
//! style's files when a reference video is removed, the style is deleted
//! or made global.
//!
//! A frame board's stills are files of the style's owner's `Boards`
//! folder ([`crate::world::WorldBook::boards_folder`]), written through
//! the same file port as the world's pictures but never listed with
//! them: no picker, pool or request reads that folder.

use std::path::PathBuf;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    BOARD_STILL_LINES, Board, BoardState, BoardStill, LearnedStyle, MAX_BOARD_STILL_BYTES,
    ProjectId, ReferenceVideo, ReferenceVideoId, ReferenceVideoRepository,
};
use bardo_media::MediaEngine;

use crate::Bardo;
use crate::world::WorldBook;

/// A moment of a moments board: what it shows and the address that
/// opens it, rebuilt from the video's id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MomentLink {
    pub at: Duration,
    pub shows: String,
    /// `https://www.youtube.com/watch?v=<id>&t=<seconds>s`.
    pub address: String,
}

/// A still of a frame board, as the screen shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StillView {
    pub at: Duration,
    pub path: PathBuf,
}

/// A reference video's board, as its style shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoardView {
    /// *Make a board* was not ticked.
    NotAsked,
    /// Made once the video is analysed.
    Waiting,
    Frames(Vec<StillView>),
    /// No still could be taken from the file.
    NoStills,
    Moments(Vec<MomentLink>),
    /// The style arrived without it (a copy or a project package).
    LeftBehind,
}

/// Makes `video`'s board once it is analysed, when it was ticked and has
/// none yet: for a link its moments board, for a file up to twelve stills
/// taken from `source` at its moments and written to `owner`'s boards
/// folder. A still that cannot be taken is left out; a board with none
/// says so. Kept before the analysis is saved, so an analysed video
/// never reads as one that arrived without its board.
pub(crate) fn make_board(
    videos: &dyn ReferenceVideoRepository,
    media: &dyn MediaEngine,
    world: &WorldBook,
    owner: Option<ProjectId>,
    video: &ReferenceVideo,
    source: Option<&std::path::Path>,
    now: SystemTime,
) -> Result<(), bardo_domain::RepositoryError> {
    if !video.board || !video.is_analysed() || videos.board(video.id)?.is_some() {
        return Ok(());
    }
    let folder = world.boards_folder(owner);
    let mut stills = Vec::new();
    if !video.is_link() {
        match source.filter(|source| source.is_file()) {
            Some(source) => {
                // A folder out of reach fails the job, to be tried again,
                // rather than keep a board without stills for good.
                if !world.files.reachable(&folder) {
                    return Err(bardo_domain::RepositoryError(
                        "the boards folder cannot be reached".into(),
                    ));
                }
                stills = take_stills(media, world, &folder, video, source);
            }
            None => tracing::warn!("a board's file is gone: it gets no stills"),
        }
    }
    let saved = videos.save_board(
        video.id,
        &Board {
            made_at: now,
            stills: stills.clone(),
        },
    );
    if saved.is_err() {
        // A retry takes them again under new names.
        remove_stills(world, &folder, &stills);
    }
    saved
}

/// Removes `stills`' files from `folder`. A file that will not go only
/// costs disk space.
fn remove_stills(world: &WorldBook, folder: &std::path::Path, stills: &[BoardStill]) {
    for still in stills {
        if let Err(error) = world.files.remove(folder, &still.file) {
            tracing::warn!(%error, "a board still stays on disk");
        }
    }
}

/// The stills of `video`'s moments, taken from `source` and written to
/// `owner`'s boards folder.
fn take_stills(
    media: &dyn MediaEngine,
    world: &WorldBook,
    folder: &std::path::Path,
    video: &ReferenceVideo,
    source: &std::path::Path,
) -> Vec<BoardStill> {
    let scratch = match tempfile::Builder::new().prefix("bardo-board-").tempdir() {
        Ok(scratch) => scratch,
        Err(error) => {
            tracing::warn!(%error, "no room to take a board's stills");
            return Vec::new();
        }
    };
    let mut stills = Vec::new();
    for at in video.board_moments() {
        let still = BoardStill::new(at);
        let taken = scratch.path().join(&still.file);
        let kept = media
            .board_still(source, at, BOARD_STILL_LINES, &taken, MAX_BOARD_STILL_BYTES)
            .map_err(|error| error.to_string())
            .and_then(|()| std::fs::read(&taken).map_err(|error| error.to_string()))
            .and_then(|bytes| {
                world
                    .files
                    .write(folder, &still.file, &bytes)
                    .map_err(|error| error.to_string())
            });
        match kept {
            Ok(()) => stills.push(still),
            Err(error) => tracing::warn!(%error, "a board still was not taken"),
        }
    }
    stills
}

impl Bardo {
    /// `video`'s board as the style's screen shows it.
    pub(crate) fn board_view(&self, style: &LearnedStyle, video: &ReferenceVideo) -> BoardView {
        let kept = match self.reference_videos.board(video.id) {
            Ok(kept) => kept,
            Err(error) => {
                tracing::warn!(%error, "could not read a board");
                None
            }
        };
        match BoardState::of(video, kept.as_ref()) {
            BoardState::NotAsked => BoardView::NotAsked,
            BoardState::Waiting => BoardView::Waiting,
            BoardState::NoStills => BoardView::NoStills,
            BoardState::LeftBehind => BoardView::LeftBehind,
            BoardState::Frames(stills) => {
                let folder = self.world_book.boards_folder(style.owner_project);
                BoardView::Frames(
                    stills
                        .into_iter()
                        .map(|still| StillView {
                            at: still.at,
                            path: self.world_book.files.path(&folder, &still.file),
                        })
                        .collect(),
                )
            }
            BoardState::Moments(times) => {
                let (Some(link), Some(analysed)) = (&video.link, &video.analysed) else {
                    return BoardView::Moments(Vec::new());
                };
                BoardView::Moments(
                    analysed
                        .analysis
                        .moments()
                        .iter()
                        .filter(|moment| times.contains(&moment.at))
                        .map(|moment| MomentLink {
                            at: moment.at,
                            shows: moment.shows.clone(),
                            address: link.address_at(moment.at),
                        })
                        .collect(),
                )
            }
        }
    }

    /// The stills of `video`'s board, read before its rows go so their
    /// files can follow ([`Bardo::remove_board_files`]).
    pub(crate) fn board_stills(&self, video: ReferenceVideoId) -> Vec<BoardStill> {
        match self.reference_videos.board(video) {
            Ok(board) => board.map(|board| board.stills).unwrap_or_default(),
            Err(error) => {
                tracing::warn!(%error, "could not read a board");
                Vec::new()
            }
        }
    }

    /// Removes `stills`' files from `owner`'s boards folder, once their
    /// rows are gone.
    pub(crate) fn remove_board_files(&self, owner: Option<ProjectId>, stills: &[BoardStill]) {
        remove_stills(
            &self.world_book,
            &self.world_book.boards_folder(owner),
            stills,
        );
    }

    /// Copies the files of `style`'s boards from `from`'s boards folder to
    /// `to`'s, as *Make global* moves the style. Refused when either
    /// folder cannot be reached; a file already gone is skipped.
    pub(crate) fn copy_board_files(
        &self,
        style: &LearnedStyle,
        from: Option<ProjectId>,
        to: Option<ProjectId>,
    ) -> Result<(), ()> {
        let stills = self.board_stills_of(style);
        if stills.is_empty() {
            return Ok(());
        }
        let (source, target) = (
            self.world_book.boards_folder(from),
            self.world_book.boards_folder(to),
        );
        let files = &self.world_book.files;
        if !files.reachable(&source) {
            return Err(());
        }
        let mut copied = Vec::new();
        for still in &stills {
            let bytes = match files.read(&source, &still.file) {
                Ok(bytes) => bytes,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => {
                    remove_stills(&self.world_book, &target, &copied);
                    return Err(());
                }
            };
            if files.write(&target, &still.file, &bytes).is_err() {
                remove_stills(&self.world_book, &target, &copied);
                return Err(());
            }
            copied.push(still.clone());
        }
        Ok(())
    }

    /// Removes the files of `style`'s boards from `owner`'s boards folder.
    pub(crate) fn forget_board_files(&self, style: &LearnedStyle, owner: Option<ProjectId>) {
        self.remove_board_files(owner, &self.board_stills_of(style));
    }

    pub(crate) fn board_stills_of(&self, style: &LearnedStyle) -> Vec<BoardStill> {
        self.reference_videos
            .reference_videos(style.id)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|video| self.reference_videos.board(video.id).ok().flatten())
            .flat_map(|board| board.stills)
            .collect()
    }
}
