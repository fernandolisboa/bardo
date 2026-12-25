//! The folder of one run, new for it and gone after it: what the run reads,
//! the two folders it may write, and beside them, where it cannot reach, a
//! lock held while Bardo uses the folder and the name of its container.

use std::fs::File;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cap_std::fs::Dir;

use super::{results, wall};

/// How long the system may hold a run's files after it ended.
const RELEASE: Duration = Duration::from_secs(10);

const PREFIX: &str = "run-";
const LOCK: &str = "in-use";
/// The container's name, then the Python that can remove it.
const CONTAINER: &str = "container.txt";
/// The run's own part, the only one it may read.
const ROOM: &str = "room";
/// What Bardo copied out of the run.
const TAKEN: &str = "taken";

/// The most a run may write: in its room and in the folder Windows gives its
/// container.
pub(super) const MOST_ON_DISK: u64 = 4 << 30;
/// A run ends before the disk has less than this left, however it was
/// filled: a file can hold more than its size says.
const LEAST_FREE: u64 = 1 << 30;
/// More files than this are not counted: that many is too many.
const MOST_FILES: usize = 20_000;

/// What has no more room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Full {
    /// The run's share.
    Room,
    /// The disk itself.
    Disk,
}

pub(super) struct Room {
    folder: PathBuf,
    lock: Option<File>,
    /// The container the run is in, on Windows.
    pub container: String,
    room: Option<Dir>,
}

impl Room {
    /// A room under `rooms` with `files` to read.
    pub fn new(rooms: &Path, files: &[(&str, &[u8])]) -> std::io::Result<Room> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        std::fs::create_dir_all(rooms)?;
        let rooms = plain(rooms.canonicalize()?);
        let me = std::process::id();
        let (folder, count, lock) = loop {
            let count = COUNT.fetch_add(1, Ordering::Relaxed);
            let folder = rooms.join(format!("{PREFIX}{me}-{count}"));
            match std::fs::create_dir(&folder) {
                Ok(()) => {
                    let lock = File::create(folder.join(LOCK))?;
                    // Another Bardo that starts right now may have taken it
                    // for one left behind, before it was locked.
                    if lock.try_lock().is_ok() && folder.join(LOCK).exists() {
                        break (folder, count, lock);
                    }
                }
                // One a killed Bardo of the same process id left.
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let mut room = Room {
            folder,
            lock: Some(lock),
            container: format!("Bardo.Scene.{me}.{count}.{}", now.as_nanos()),
            room: None,
        };
        std::fs::create_dir(room.folder.join(TAKEN))?;
        for folder in ["in/files", "out", "tmp"] {
            std::fs::create_dir_all(room.path().join(folder))?;
        }
        for (name, bytes) in files {
            std::fs::write(room.path().join("in").join(name), bytes)?;
        }
        room.room = Some(results::folder(&room.path())?);
        Ok(room)
    }

    /// The part the run sees.
    pub fn path(&self) -> PathBuf {
        self.folder.join(ROOM)
    }

    /// A place in the room, as Blender is told it.
    pub fn at(&self, place: &str) -> String {
        let mut path = self.path();
        path.extend(place.split('/'));
        path.to_string_lossy().into_owned()
    }

    /// Where Bardo keeps its own copy of a result.
    pub fn taken(&self, name: &str) -> PathBuf {
        self.folder.join(TAKEN).join(name)
    }

    /// The room as it was opened before the run.
    pub fn held(&self) -> &Dir {
        self.room.as_ref().expect("open until the room is dropped")
    }

    /// Writes down the container a run is about to be given, so that it can
    /// be removed whatever happens to this Bardo.
    #[cfg(windows)]
    pub fn name_container(&self, python: &Path) -> std::io::Result<()> {
        use std::io::Write as _;
        let mut file = File::create(self.folder.join(CONTAINER))?;
        write!(file, "{}\n{}", self.container, python.display())?;
        file.sync_all()
    }

    /// The container is gone.
    #[cfg(windows)]
    pub fn container_removed(&self) {
        let _ = std::fs::remove_file(self.folder.join(CONTAINER));
    }

    /// Whether the run wrote more than it may, or the disk has little left.
    pub fn full(&self) -> Option<Full> {
        let mut left = Left {
            bytes: MOST_ON_DISK,
            files: MOST_FILES,
        };
        let own = wall::container_folder(&self.container);
        let folders = [self.path().join("out"), self.path().join("tmp")];
        if folders
            .iter()
            .chain(own.as_ref())
            .any(|folder| !left.holds(folder))
        {
            return Some(Full::Room);
        }
        free(&self.folder)
            .is_some_and(|free| free < LEAST_FREE)
            .then_some(Full::Disk)
    }
}

impl Drop for Room {
    fn drop(&mut self) {
        self.room.take();
        clear(&self.folder, self.lock.take());
    }
}

/// Removes a room whose run ended: its files first, while it is still held
/// as in use. A container that could not be removed keeps its record, for
/// the next start.
fn clear(folder: &Path, lock: Option<File>) {
    for part in [ROOM, TAKEN] {
        let part = folder.join(part);
        let until = Instant::now() + RELEASE;
        while std::fs::remove_dir_all(&part).is_err()
            && std::fs::symlink_metadata(&part).is_ok()
            && Instant::now() < until
        {
            unlock(&part, until);
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    drop(lock);
    if !folder.join(CONTAINER).exists() {
        let _ = std::fs::remove_dir_all(folder);
    }
}

/// A run can take the user's right to a folder it made. Nothing of the run
/// is alive by now, so nothing turns a folder into a link between the look
/// and the change; a link is never gone into. The folders that go without
/// it are left as they are, and what is over at `until` waits for the next
/// start.
#[cfg(windows)]
fn unlock(folder: &Path, until: Instant) {
    let denied = |error: std::io::Error| error.kind() == ErrorKind::PermissionDenied;
    if Instant::now() > until || !std::fs::remove_dir_all(folder).is_err_and(denied) {
        return;
    }
    let system = std::env::var_os("SystemRoot").unwrap_or_default();
    let _ = crate::ffmpeg::hidden(std::process::Command::new(
        Path::new(&system).join("System32").join("icacls.exe"),
    ))
    .arg(folder)
    .args(["/reset", "/L", "/Q"])
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::null())
    .stderr(std::process::Stdio::null())
    .status();
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            unlock(&entry.path(), until);
        }
    }
}

#[cfg(not(windows))]
fn unlock(_: &Path, _: Instant) {}

struct Left {
    bytes: u64,
    files: usize,
}

impl Left {
    /// Takes what is under `folder` from what is left. No link is followed.
    fn holds(&mut self, folder: &Path) -> bool {
        let mut waiting = vec![folder.to_owned()];
        while let Some(folder) = waiting.pop() {
            let entries = match std::fs::read_dir(folder) {
                Ok(entries) => entries,
                // A folder a run closed to the user holds nobody knows what.
                Err(error) if error.kind() == ErrorKind::PermissionDenied => return false,
                Err(_) => continue,
            };
            for entry in entries.flatten() {
                let path = entry.path();
                // Asked of the file itself: a folder on Windows still lists
                // the old size of a file that is being written.
                let Ok(held) = std::fs::symlink_metadata(&path).or_else(|_| entry.metadata())
                else {
                    continue;
                };
                if held.is_dir() {
                    waiting.push(path);
                }
                let (Some(bytes), Some(files)) = (
                    self.bytes.checked_sub(held.len()),
                    self.files.checked_sub(1),
                ) else {
                    return false;
                };
                (self.bytes, self.files) = (bytes, files);
            }
        }
        true
    }
}

fn free(folder: &Path) -> Option<u64> {
    let disks = sysinfo::Disks::new_with_refreshed_list();
    disks
        .list()
        .iter()
        .filter(|disk| folder.starts_with(disk.mount_point()))
        .max_by_key(|disk| disk.mount_point().components().count())
        .map(sysinfo::Disk::available_space)
}

/// Without Windows' `\\?\` prefix, which Blender does not take.
pub(super) fn plain(path: PathBuf) -> PathBuf {
    match path.to_str().and_then(|path| path.strip_prefix(r"\\?\")) {
        Some(short) if !short.starts_with("UNC") => PathBuf::from(short),
        _ => path,
    }
}

/// How old a folder with no lock file has to be to count as left behind:
/// the time between making the folder and its lock is far shorter.
const UNLOCKED: Duration = Duration::from_secs(600);

/// Removes the rooms and the containers a Bardo that was killed left under
/// `rooms`. Those of a Bardo still running are held, and stay.
pub(super) fn sweep(rooms: &Path) {
    for entry in std::fs::read_dir(rooms).into_iter().flatten().flatten() {
        if !entry.file_name().to_string_lossy().starts_with(PREFIX)
            || !entry.file_type().is_ok_and(|kind| kind.is_dir())
        {
            continue;
        }
        let folder = entry.path();
        let held = match File::options()
            .read(true)
            .write(true)
            .open(folder.join(LOCK))
        {
            Ok(lock) if lock.try_lock().is_ok() => Some(lock),
            Ok(_) => continue,
            Err(_) => {
                let old = entry
                    .metadata()
                    .and_then(|data| data.modified())
                    .is_ok_and(|made| made.elapsed().is_ok_and(|age| age > UNLOCKED));
                if !old {
                    continue;
                }
                None
            }
        };
        if let Ok(text) = std::fs::read_to_string(folder.join(CONTAINER))
            && let Some((container, python)) = text.split_once('\n')
            && wall::remove(Path::new(python), container)
        {
            let _ = std::fs::remove_file(folder.join(CONTAINER));
        }
        clear(&folder, held);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_room_goes_with_its_run_and_is_never_shared() {
        let rooms = tempfile::tempdir().unwrap();
        let one = Room::new(rooms.path(), &[("scene.py", b"x")]).unwrap();
        let other = Room::new(rooms.path(), &[]).unwrap();
        assert_ne!(one.path(), other.path());
        assert_ne!(one.container, other.container);
        assert!(one.container.len() <= 64, "Windows takes no longer name");
        assert_eq!(std::fs::read(one.path().join("in/scene.py")).unwrap(), b"x");
        sweep(rooms.path());
        assert!(one.path().exists(), "in use");
        drop((one, other));
        assert_eq!(std::fs::read_dir(rooms.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_room_left_behind_is_removed_at_the_next_start() {
        let rooms = tempfile::tempdir().unwrap();
        let left = rooms.path().join("run-7-1");
        std::fs::create_dir_all(left.join("room/out")).unwrap();
        std::fs::write(left.join(LOCK), "").unwrap();
        // Too young to tell from one being made.
        let young = rooms.path().join("run-7-2");
        std::fs::create_dir(&young).unwrap();
        let other = rooms.path().join("something else");
        std::fs::create_dir(&other).unwrap();
        sweep(rooms.path());
        assert!(!left.exists());
        assert!(young.exists() && other.exists());
    }

    #[test]
    fn a_file_still_being_written_counts() {
        use std::io::Write as _;
        let home = tempfile::tempdir().unwrap();
        let mut open = File::create(home.path().join("open")).unwrap();
        open.write_all(&[0; 90]).unwrap();
        open.flush().unwrap();
        assert!(
            !Left {
                bytes: 80,
                files: 9
            }
            .holds(home.path())
        );
        drop(open);
    }

    #[test]
    fn what_a_run_wrote_is_counted_without_following_links() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir(home.path().join("deep")).unwrap();
        std::fs::write(home.path().join("deep/a"), vec![0; 60]).unwrap();
        std::fs::write(home.path().join("b"), vec![0; 41]).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/usr", home.path().join("link")).unwrap();
        let left = |bytes, files| Left { bytes, files }.holds(home.path());
        assert!(left(1 << 20, 10));
        assert!(!left(100, 10));
        assert!(!left(1 << 20, 2));
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_the_user_may_not_list_is_removed_too() {
        let rooms = tempfile::tempdir().unwrap();
        let room = Room::new(rooms.path(), &[]).unwrap();
        let shut = room.path().join("out").join("shut");
        std::fs::create_dir_all(shut.join("deep")).unwrap();
        let user = std::env::var("USERNAME").unwrap();
        let done = std::process::Command::new("icacls")
            .arg(&shut)
            .args(["/deny", &format!("{user}:(OI)(CI)(RD,DE,DC)")])
            .output()
            .unwrap();
        assert!(done.status.success(), "{done:?}");
        drop(room);
        let icacls = |more: &[&str]| {
            std::process::Command::new("icacls")
                .arg(&shut)
                .args(more)
                .output()
        };
        assert_eq!(
            std::fs::read_dir(rooms.path()).unwrap().count(),
            0,
            "{:?}\n{:?}\n{:?}\n{:?}\n{:?}",
            icacls(&[]),
            std::fs::read_dir(&shut).map(|all| all.count()),
            icacls(&["/reset", "/L"]),
            icacls(&["/reset"]),
            icacls(&["/reset", "/T", "/C"]),
        );
    }
}
