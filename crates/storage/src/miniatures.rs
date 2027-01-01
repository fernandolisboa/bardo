//! The cache of miniatures on this computer (#400,
//! docs/spec/interface-styles.md *Miniatures*): one folder per project
//! under the app's cache folder, never in a project folder, so no backup
//! and no project package carries it.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bardo_domain::{MINIATURE_CACHE_DAYS, MiniatureMaker, MiniatureShelf, Miniatures};

/// How long a miniature nothing asked for is kept.
pub const MINIATURE_KEPT: Duration = Duration::from_secs(MINIATURE_CACHE_DAYS * 24 * 60 * 60);

/// A miniature asked for again is marked as used at most this often.
const MARK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// Where the miniatures go under `local` (`%LOCALAPPDATA%\Bardo`).
pub fn miniatures_dir(local: &Path) -> PathBuf {
    local.join("cache").join("miniatures")
}

/// Miniatures as files, a folder per shelf, each named by its picture's
/// path and modified time.
pub struct LocalMiniatures {
    dir: PathBuf,
}

impl LocalMiniatures {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn shelf(&self, shelf: MiniatureShelf) -> PathBuf {
        match shelf {
            MiniatureShelf::Project(project) => self.dir.join(project.to_string()),
            MiniatureShelf::Loose => self.dir.join("loose"),
        }
    }
}

/// The name of the miniature of the file at `picture` last changed at
/// `modified`, or of its moment `at`: FNV-1a over them and [`MAKING`], so a
/// picture drawn again under the same name gets a miniature of its own.
/// Which making of miniatures a file is of: it goes into the name, so a
/// change of how they are made (a larger box, #408) makes each anew, and
/// the sweep takes the old ones as nothing asks for them.
const MAKING: u8 = 2;

fn name(picture: &Path, modified: SystemTime, at: Option<Duration>) -> String {
    let changed = modified
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let path = picture.to_string_lossy();
    let moment = at.map(|at| at.as_millis().to_le_bytes());
    for byte in path
        .bytes()
        .chain(changed.to_le_bytes())
        .chain([MAKING])
        .chain(moment.into_iter().flatten())
    {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}.jpg")
}

fn kept(modified: SystemTime, now: SystemTime) -> bool {
    now.duration_since(modified)
        .map_or(true, |age| age < MINIATURE_KEPT)
}

impl Miniatures for LocalMiniatures {
    fn frame(
        &self,
        shelf: MiniatureShelf,
        picture: &Path,
        at: Option<Duration>,
        make: MiniatureMaker<'_>,
    ) -> Option<PathBuf> {
        let modified = fs::metadata(picture).ok()?.modified().ok()?;
        let folder = self.shelf(shelf);
        let file = folder.join(name(picture, modified, at));
        if let Ok(made) = fs::metadata(&file).and_then(|made| made.modified()) {
            // Used again: the sweep leaves it for another month.
            let now = bardo_domain::now();
            if now.duration_since(made).is_ok_and(|age| age > MARK_EVERY)
                && let Ok(open) = fs::File::options().write(true).open(&file)
            {
                let _ = open.set_modified(now);
            }
            return Some(file);
        }
        let bytes = make(picture)?;
        fs::create_dir_all(&folder).ok()?;
        // Whole or not at all: a reader never sees it half written.
        // Two screens may make the same one at once: each writes its own.
        static PARTS: AtomicU64 = AtomicU64::new(0);
        let part = file.with_extension(format!(
            "{}-{}.part",
            std::process::id(),
            PARTS.fetch_add(1, Ordering::Relaxed)
        ));
        fs::write(&part, bytes).ok()?;
        match fs::rename(&part, &file) {
            Ok(()) => Some(file),
            Err(error) => {
                tracing::warn!("a miniature was not kept: {error}");
                let _ = fs::remove_file(&part);
                None
            }
        }
    }

    fn forget(&self, shelf: MiniatureShelf) {
        let folder = self.shelf(shelf);
        if let Err(error) = fs::remove_dir_all(&folder)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            tracing::warn!("a project's miniatures were not removed: {error}");
        }
    }

    fn sweep(&self) {
        let Ok(shelves) = fs::read_dir(&self.dir) else {
            return;
        };
        let now = bardo_domain::now();
        for shelf in shelves.flatten() {
            let Ok(files) = fs::read_dir(shelf.path()) else {
                continue;
            };
            let mut left = 0;
            for file in files.flatten() {
                let old = file
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .is_ok_and(|modified| !kept(modified, now));
                if !old || fs::remove_file(file.path()).is_err() {
                    left += 1;
                }
            }
            if left == 0 {
                let _ = fs::remove_dir(shelf.path());
            }
        }
    }
}

/// What a miniature is of: a picture, or a moment of a video.
type Pictured = (MiniatureShelf, PathBuf, Option<Duration>);

/// Miniatures in memory, for tests: one per picture path, made once.
#[derive(Default)]
pub struct MemoryMiniatures {
    made: Mutex<HashMap<Pictured, Vec<u8>>>,
}

impl MemoryMiniatures {
    /// How many miniatures the cache holds.
    pub fn len(&self) -> usize {
        self.made.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Miniatures for MemoryMiniatures {
    fn frame(
        &self,
        shelf: MiniatureShelf,
        picture: &Path,
        at: Option<Duration>,
        make: MiniatureMaker<'_>,
    ) -> Option<PathBuf> {
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        let key = (shelf, picture.to_path_buf(), at);
        if let std::collections::hash_map::Entry::Vacant(slot) = made.entry(key) {
            slot.insert(make(picture)?);
        }
        Some(PathBuf::from("/memory/miniatures").join(picture.file_name()?))
    }

    fn forget(&self, shelf: MiniatureShelf) {
        let mut made = self.made.lock().unwrap_or_else(|e| e.into_inner());
        made.retain(|(of, ..), _| *of != shelf);
    }

    fn sweep(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use bardo_domain::ProjectId;
    use std::cell::Cell;

    struct Setup {
        dir: tempfile::TempDir,
        cache: LocalMiniatures,
    }

    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let cache = LocalMiniatures::new(miniatures_dir(&dir.path().join("local")));
        Setup { dir, cache }
    }

    impl Setup {
        fn picture(&self, name: &str) -> PathBuf {
            let path = self.dir.path().join(name);
            fs::write(&path, b"picture").unwrap();
            path
        }
    }

    fn files_in(folder: &Path) -> usize {
        fs::read_dir(folder).map_or(0, |files| files.count())
    }

    #[test]
    fn each_moment_of_a_video_has_its_own_miniature() {
        let s = setup();
        let video = s.picture("talk.mp4");
        let make = |_: &Path| Some(b"small".to_vec());
        let at = |seconds| {
            s.cache
                .frame(
                    MiniatureShelf::Loose,
                    &video,
                    Some(Duration::from_secs(seconds)),
                    &make,
                )
                .unwrap()
        };
        assert_ne!(at(10), at(20));
        assert_eq!(at(10), at(10));
        let whole = s.cache.miniature(MiniatureShelf::Loose, &video, &make);
        assert_ne!(whole, Some(at(10)));
    }

    #[test]
    fn a_miniature_is_made_once_and_found_again() {
        let s = setup();
        let picture = s.picture("scene-1.png");
        let calls = Cell::new(0);
        let make = |_: &Path| {
            calls.set(calls.get() + 1);
            Some(b"small".to_vec())
        };
        let first = s
            .cache
            .miniature(MiniatureShelf::Loose, &picture, &make)
            .unwrap();
        let second = s
            .cache
            .miniature(MiniatureShelf::Loose, &picture, &make)
            .unwrap();
        assert_eq!(first, second);
        assert_eq!(calls.get(), 1);
        assert_eq!(fs::read(&first).unwrap(), b"small");
        assert!(first.starts_with(s.dir.path().join("local/cache/miniatures/loose")));
    }

    #[test]
    fn a_picture_changed_under_the_same_name_gets_a_new_miniature() {
        let s = setup();
        let picture = s.picture("scene-1.png");
        let make = |_: &Path| Some(b"small".to_vec());
        let first = s
            .cache
            .miniature(MiniatureShelf::Loose, &picture, &make)
            .unwrap();
        let later = SystemTime::now() + Duration::from_secs(5);
        fs::File::options()
            .write(true)
            .open(&picture)
            .unwrap()
            .set_modified(later)
            .unwrap();
        let again = |_: &Path| Some(b"other".to_vec());
        let second = s
            .cache
            .miniature(MiniatureShelf::Loose, &picture, &again)
            .unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read(&second).unwrap(), b"other");
    }

    #[test]
    fn a_missing_or_unreadable_picture_has_no_miniature_and_leaves_nothing() {
        let s = setup();
        let never = |_: &Path| -> Option<Vec<u8>> { panic!("a missing picture is not read") };
        assert!(
            s.cache
                .miniature(
                    MiniatureShelf::Loose,
                    &s.dir.path().join("gone.png"),
                    &never
                )
                .is_none()
        );
        let picture = s.picture("broken.png");
        assert!(
            s.cache
                .miniature(MiniatureShelf::Loose, &picture, &|_| None)
                .is_none()
        );
        assert!(!s.dir.path().join("local").exists());
    }

    #[test]
    fn forgetting_a_project_removes_its_miniatures_and_no_other() {
        let s = setup();
        let (space, sea) = (ProjectId::new(), ProjectId::new());
        let picture = s.picture("scene-1.png");
        let make = |_: &Path| Some(b"small".to_vec());
        let of_space = s
            .cache
            .miniature(MiniatureShelf::Project(space), &picture, &make)
            .unwrap();
        let of_sea = s
            .cache
            .miniature(MiniatureShelf::Project(sea), &picture, &make)
            .unwrap();
        s.cache.forget(MiniatureShelf::Project(space));
        assert!(!of_space.exists());
        assert!(!of_space.parent().unwrap().exists());
        assert!(of_sea.exists());
        // Forgetting what is not there is fine.
        s.cache.forget(MiniatureShelf::Project(space));
    }

    #[test]
    fn the_sweep_removes_what_nothing_asked_for_in_a_month() {
        let s = setup();
        let project = ProjectId::new();
        let make = |_: &Path| Some(b"small".to_vec());
        let old = s
            .cache
            .miniature(MiniatureShelf::Project(project), &s.picture("a.png"), &make)
            .unwrap();
        let fresh = s
            .cache
            .miniature(MiniatureShelf::Loose, &s.picture("b.png"), &make)
            .unwrap();
        let long_ago = SystemTime::now() - MINIATURE_KEPT - Duration::from_secs(60);
        fs::File::options()
            .write(true)
            .open(&old)
            .unwrap()
            .set_modified(long_ago)
            .unwrap();
        s.cache.sweep();
        assert!(!old.exists());
        assert!(!old.parent().unwrap().exists(), "an emptied shelf goes too");
        assert!(fresh.exists());
        assert_eq!(files_in(fresh.parent().unwrap()), 1);
    }

    #[test]
    fn a_miniature_asked_for_again_after_a_day_is_kept_another_month() {
        let s = setup();
        let picture = s.picture("a.png");
        let make = |_: &Path| Some(b"small".to_vec());
        let file = s
            .cache
            .miniature(MiniatureShelf::Loose, &picture, &make)
            .unwrap();
        let almost_gone = SystemTime::now() - MINIATURE_KEPT + Duration::from_secs(3600);
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(almost_gone)
            .unwrap();
        s.cache
            .miniature(MiniatureShelf::Loose, &picture, &make)
            .unwrap();
        let marked = fs::metadata(&file).unwrap().modified().unwrap();
        assert!(SystemTime::now().duration_since(marked).unwrap() < Duration::from_secs(60));
    }

    #[test]
    fn the_memory_cache_makes_each_picture_once_and_forgets_by_shelf() {
        let cache = MemoryMiniatures::default();
        let project = ProjectId::new();
        let make = |_: &Path| Some(b"small".to_vec());
        let picture = Path::new("memory/video/scene-1.png");
        assert!(
            cache
                .miniature(MiniatureShelf::Project(project), picture, &make)
                .is_some()
        );
        cache
            .miniature(MiniatureShelf::Project(project), picture, &|_| {
                panic!("made twice")
            })
            .unwrap();
        cache.miniature(MiniatureShelf::Loose, picture, &make);
        assert_eq!(cache.len(), 2);
        cache.forget(MiniatureShelf::Project(project));
        assert_eq!(cache.len(), 1);
    }
}
