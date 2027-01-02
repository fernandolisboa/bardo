//! The folder of one run, new for it and gone after it: what the run reads,
//! the two folders it may write, and beside them, where it cannot reach, a
//! lock held while Bardo uses the folder and the name of its container.

use std::fs::File;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use cap_fs_ext::DirExt as _;
use cap_std::fs::Dir;

use super::{results, trial, wall};

/// How long the system may hold a run's files after it ended.
const RELEASE: Duration = Duration::from_secs(10);

const PREFIX: &str = "run-";
const LOCK: &str = "in-use";
/// The container's name, then the Python that can remove it.
const CONTAINER: &str = "container.txt";
/// The name of what a test put in the user's Credential Manager.
const VAULT: &str = "vault.txt";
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
/// Folders in folders beyond this are not counted either.
const DEEPEST: usize = 32;

/// How often what a run wrote is looked at before what cannot be read
/// counts against it, and how long between two looks. Windows refuses a
/// file for a moment while it is being deleted.
const LOOKS: usize = 5;
const BETWEEN_LOOKS: Duration = Duration::from_millis(100);

/// Why a run may write no more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Full {
    /// It wrote its share.
    Room,
    /// The disk itself has little left.
    Disk,
    /// What it wrote cannot be counted, and why: nobody knows how much it
    /// is.
    Uncounted(String),
}

pub(super) struct Room {
    folder: PathBuf,
    lock: Option<File>,
    /// The container the run is in, on Windows.
    pub container: String,
    room: Option<Dir>,
}

/// Where the path that ends `line` begins: at its drive or its first slash,
/// whatever is between them, since a folder's name may have spaces.
fn path_start(line: &str) -> usize {
    let line_start = line.rfind('\n').map_or(0, |at| at + 1);
    let here = &line[line_start..];
    let bytes = here.as_bytes();
    let drive = (0..bytes.len().saturating_sub(2)).rev().find(|&at| {
        bytes[at].is_ascii_alphabetic()
            && bytes[at + 1] == b':'
            && matches!(bytes[at + 2], b'\\' | b'/')
    });
    let slash = || {
        let mut start = None;
        for (at, _) in here.match_indices('/') {
            let opens = at == 0
                || !matches!(bytes[at - 1], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'.' | b'_' | b'-');
            if opens {
                start = Some(at);
            }
        }
        start
    };
    line_start + drive.or_else(slash).unwrap_or(here.len())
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

    /// `text` without the places of this run: its folder, and the one
    /// Windows gives its container, which the user's name is in.
    pub fn without_places(&self, text: &str) -> String {
        let folder = self.folder.to_string_lossy();
        let name = self.folder.file_name().unwrap_or_default();
        let mut text = text.to_owned();
        for shown in [
            folder.to_string(),
            folder.replace('\\', "/"),
            folder.replace('\\', "\\\\"),
        ] {
            text = text.replace(&shown, "");
        }
        // Written another way: cut from where such a path begins.
        for name in [&*name.to_string_lossy(), &self.container] {
            while let Some(at) = text.to_ascii_lowercase().find(&name.to_ascii_lowercase()) {
                let Some(line) = text.get(..at) else { break };
                let begins = path_start(line);
                text.replace_range(begins..at + name.len(), "");
            }
        }
        text
    }

    /// Where Bardo keeps its own copy of a result.
    pub fn taken(&self, name: &str) -> PathBuf {
        self.folder.join(TAKEN).join(name)
    }

    /// The room as it was opened before the run.
    pub fn held(&self) -> &Dir {
        self.room.as_ref().expect("open until the room is dropped")
    }

    /// Writes down what a test is about to put in the user's vault, so that
    /// it is taken away whatever happens to this Bardo.
    pub fn name_in_vault(&self, name: &str) -> std::io::Result<()> {
        std::fs::write(self.folder.join(VAULT), name)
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
    /// For a run that ended: a live one can keep whoever looks waiting.
    pub fn full(&self) -> Option<Full> {
        match self.gauge() {
            Ok(gauge) => gauge.full(),
            Err(error) => Some(Full::Uncounted(error.to_string())),
        }
    }

    /// What measures the run from a thread of its own.
    pub fn gauge(&self) -> std::io::Result<Gauge> {
        Ok(Gauge {
            room: self.held().try_clone()?,
            container: wall::container_folder(&self.container),
            disk: self.folder.clone(),
        })
    }
}

/// Measures what a run wrote.
pub(super) struct Gauge {
    room: Dir,
    /// The folder Windows gives the run's container.
    container: Option<PathBuf>,
    disk: PathBuf,
}

impl Gauge {
    pub fn full(&self) -> Option<Full> {
        let mut looks = 1;
        let counted = loop {
            match self.count() {
                Err(Full::Uncounted(_)) if looks < LOOKS => {
                    looks += 1;
                    std::thread::sleep(BETWEEN_LOOKS);
                }
                counted => break counted,
            }
        };
        if let Err(full) = counted {
            return Some(full);
        }
        free(&self.disk)
            .is_some_and(|free| free < LEAST_FREE)
            .then_some(Full::Disk)
    }

    /// Whether what the run wrote is within its share.
    fn count(&self) -> Result<(), Full> {
        let mut left = Left {
            bytes: MOST_ON_DISK,
            files: MOST_FILES,
        };
        for name in ["out", "tmp"] {
            left.take(&self.room, Path::new(name), 0)?;
        }
        let Some(folder) = &self.container else {
            return Ok(());
        };
        let (Some(all), Some(name)) = (folder.parent(), folder.file_name()) else {
            return Err(Full::Uncounted(format!(
                "{} is no folder",
                folder.display()
            )));
        };
        match results::folder(all) {
            Ok(all) => left.take(&all, Path::new(name), 0),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            Err(error) => Err(uncounted(all, &error)),
        }
    }
}

fn uncounted(what: &Path, error: &std::io::Error) -> Full {
    Full::Uncounted(format!("{}: {error}", what.display()))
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
    /// Takes what is in `parent`'s folder `name` from what is left. No link
    /// is gone into, and what is there under a name that is read as another
    /// counts as too much.
    fn take(&mut self, parent: &Dir, name: &Path, deep: usize) -> Result<(), Full> {
        // What ended between the look and the opening holds nothing.
        let gone = |error: &std::io::Error| error.kind() == ErrorKind::NotFound;
        let (entries, folder) = match parent
            .open_dir_nofollow(name)
            .and_then(|folder| Ok((folder.entries()?, folder)))
        {
            Ok(opened) => opened,
            Err(error) if gone(&error) => return Ok(()),
            Err(error) => return Err(uncounted(name, &error)),
        };
        for entry in entries {
            let entry = entry.map_err(|error| uncounted(name, &error))?;
            let name = entry.file_name();
            // Windows drops these from the end of a name it opens.
            if cfg!(windows) && name.to_string_lossy().ends_with(['.', ' ']) {
                return Err(Full::Room);
            }
            // Asked of the file itself: a folder on Windows still lists the
            // old size of a file that is being written.
            let held = match folder.symlink_metadata(&name) {
                Ok(held) => held,
                Err(error) if gone(&error) => continue,
                Err(error) => return Err(uncounted(Path::new(&name), &error)),
            };
            let (Some(bytes), Some(files)) = (
                self.bytes.checked_sub(held.len()),
                self.files.checked_sub(1),
            ) else {
                return Err(Full::Room);
            };
            (self.bytes, self.files) = (bytes, files);
            if held.is_dir() {
                if deep == DEEPEST {
                    return Err(Full::Room);
                }
                self.take(&folder, Path::new(&name), deep + 1)?;
            }
        }
        Ok(())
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
        if let Ok(name) = std::fs::read_to_string(folder.join(VAULT)) {
            trial::take_from_vault(&name);
        }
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

    fn left(folder: &Path, bytes: u64, files: usize) -> bool {
        let parent = results::folder(folder.parent().unwrap()).unwrap();
        Left { bytes, files }
            .take(&parent, Path::new(folder.file_name().unwrap()), 0)
            .is_ok()
    }

    #[test]
    fn a_file_still_being_written_counts() {
        use std::io::Write as _;
        let home = tempfile::tempdir().unwrap();
        let mut open = File::create(home.path().join("open")).unwrap();
        open.write_all(&[0; 90]).unwrap();
        open.flush().unwrap();
        assert!(!left(home.path(), 80, 9));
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
        assert!(left(home.path(), 1 << 20, 10));
        assert!(!left(home.path(), 100, 10));
        assert!(!left(home.path(), 1 << 20, 2));
    }

    #[test]
    fn what_cannot_be_counted_is_too_much() {
        let rooms = tempfile::tempdir().unwrap();
        let room = Room::new(rooms.path(), &[]).unwrap();
        assert_eq!(room.full(), None);
        // One in another, further than anyone looks.
        let mut deep = room.path().join("tmp");
        deep.extend(std::iter::repeat_n("d", DEEPEST + 2));
        std::fs::create_dir_all(&deep).unwrap();
        assert_eq!(room.full(), Some(Full::Room));
        std::fs::remove_dir_all(room.path().join("tmp").join("d")).unwrap();
        assert_eq!(room.full(), None);
        // A link in place of the folder itself.
        std::fs::remove_dir(room.path().join("tmp")).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("/usr", room.path().join("tmp")).unwrap();
        #[cfg(windows)]
        junction(&std::env::temp_dir(), &room.path().join("tmp"));
        assert!(matches!(room.full(), Some(Full::Uncounted(_))));
    }

    /// CI once said "the disk is full" of a disk that was not: a folder that
    /// could not be read for a moment.
    #[test]
    fn what_cannot_be_read_for_a_moment_is_looked_at_again() {
        let rooms = tempfile::tempdir().unwrap();
        let room = Room::new(rooms.path(), &[]).unwrap();
        let out = room.path().join("out");
        // A file where a folder is expected is refused as one in use is.
        std::fs::remove_dir(&out).unwrap();
        std::fs::write(&out, b"").unwrap();
        let gauge = room.gauge().unwrap();
        assert!(matches!(gauge.count(), Err(Full::Uncounted(_))));
        let back = std::thread::spawn({
            let out = out.clone();
            move || {
                std::thread::sleep(BETWEEN_LOOKS);
                // Windows refuses each while the count has the name open, or
                // while the file is still going.
                let until_done = |act: &dyn Fn() -> std::io::Result<()>| {
                    while act().is_err() {
                        std::thread::sleep(Duration::from_millis(2));
                    }
                };
                until_done(&|| std::fs::remove_file(&out));
                until_done(&|| std::fs::create_dir(&out));
            }
        });
        assert_eq!(gauge.full(), None);
        back.join().unwrap();
        // One that stays so ends the run, and says what it was.
        std::fs::remove_dir(&out).unwrap();
        std::fs::write(&out, b"").unwrap();
        let Some(Full::Uncounted(why)) = gauge.full() else {
            panic!("nobody knows what it holds");
        };
        assert!(why.starts_with("out: "), "{why}");
    }

    #[test]
    fn the_places_of_a_run_are_cut_from_what_is_said() {
        let rooms = tempfile::tempdir().unwrap();
        let room = Room::new(rooms.path(), &[]).unwrap();
        let said = format!("File \"{}\", line 3\nnothing else", room.at("in/a.py"));
        let cut = room.without_places(&said);
        assert!(!cut.contains(&*rooms.path().to_string_lossy()), "{cut}");
        assert!(cut.ends_with("\", line 3\nnothing else"), "{cut}");
        // The container's folder is under the user's own.
        let name = room.container.clone();
        let said = format!("no C:\\Users\\Ana Lima\\Packages\\{name}\\AC\\Temp here");
        assert_eq!(room.without_places(&said), "no \\AC\\Temp here");
        let said = format!("in C:/Users/Ana Lima/Packages/{}/AC", name.to_lowercase());
        assert_eq!(room.without_places(&said), "in /AC");
        assert_eq!(room.without_places("a/b and /c"), "a/b and /c");
    }

    #[cfg(windows)]
    fn junction(to: &Path, at: &Path) {
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([at, to])
            .output()
            .unwrap();
        assert!(made.status.success(), "{made:?}");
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
