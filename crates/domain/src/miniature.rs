//! Miniatures (docs/spec/interface-styles.md, *Miniatures*): the small
//! copies of pictures that lists of videos and scenes show, kept in a
//! cache on this computer.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::ProjectId;

/// How long a miniature nothing asked for stays in the cache.
pub const MINIATURE_CACHE_DAYS: u64 = 30;

/// Whose pictures a miniature belongs with: the cache keeps a project's
/// together, so they go when the project does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MiniatureShelf {
    Project(ProjectId),
    /// The videos outside any project.
    Loose,
}

/// Makes the miniature of the picture at a path, as an encoded image;
/// `None` when the picture cannot be read.
pub type MiniatureMaker<'a> = &'a dyn Fn(&Path) -> Option<Vec<u8>>;

/// The cache of miniatures: never in a project folder, so no backup and
/// no project package carries it, and anything in it can be made again.
/// Every method may read or write the disk: none is for the interface
/// thread.
pub trait Miniatures: Send + Sync {
    /// Where the miniature of `picture` is. One made for the file as it
    /// is now (its path and modified time) is reused; otherwise `make`
    /// makes it and the cache keeps it. `None` when the picture is gone
    /// or cannot be read.
    fn miniature(
        &self,
        shelf: MiniatureShelf,
        picture: &Path,
        make: MiniatureMaker<'_>,
    ) -> Option<PathBuf> {
        self.frame(shelf, picture, None, make)
    }

    /// As [`Self::miniature`], of the moment `at` of a video: one file has
    /// a miniature for each of its moments asked for.
    fn frame(
        &self,
        shelf: MiniatureShelf,
        picture: &Path,
        at: Option<Duration>,
        make: MiniatureMaker<'_>,
    ) -> Option<PathBuf>;

    /// Removes every miniature of `shelf`.
    fn forget(&self, shelf: MiniatureShelf);

    /// Removes the miniatures nothing asked for in
    /// [`MINIATURE_CACHE_DAYS`].
    fn sweep(&self);
}
