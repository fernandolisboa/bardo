//! How far ahead of the computer's clock a QA build is: a file in the run's
//! folder, so Bardo, its background agent and `bardo-e2e` agree, and a clock
//! moved while Bardo is open is moved for it too.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::FOLDER_VARIABLE;

/// The file, with how many milliseconds ahead the clock is.
const FILE: &str = "clock";
/// The time is read many times while a window is drawn; the file is not.
const KEPT: Duration = Duration::from_millis(100);

fn folder() -> Option<PathBuf> {
    std::env::var_os(FOLDER_VARIABLE).map(PathBuf::from)
}

/// What the file says; `None` when it cannot be read now, as while another
/// program puts a new one in its place.
fn read(folder: &Path) -> Option<Duration> {
    match std::fs::read_to_string(folder.join(FILE)) {
        Ok(text) => text.trim().parse().ok().map(Duration::from_millis),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Some(Duration::ZERO),
        Err(_) => None,
    }
}

/// How far the run's clock was moved.
pub fn clock_ahead() -> Duration {
    static LAST: Mutex<Option<(Instant, Duration)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((at, ahead)) = *last
        && at.elapsed() < KEPT
    {
        return ahead;
    }
    let before = last.map_or(Duration::ZERO, |(_, ahead)| ahead);
    let ahead = folder().map_or(Duration::ZERO, |folder| read(&folder).unwrap_or(before));
    *last = Some((Instant::now(), ahead));
    ahead
}

/// Moves the run's clock to `ahead` of the computer's.
pub fn move_clock(ahead: Duration) -> std::io::Result<()> {
    let folder = folder().ok_or_else(|| std::io::Error::other("no run's folder is set"))?;
    // Read by others meanwhile: never half written.
    let partial = folder.join("clock.partial");
    std::fs::write(&partial, ahead.as_millis().to_string())?;
    std::fs::rename(partial, folder.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_without_a_clock_is_on_time() {
        let folder = tempfile::tempdir().unwrap();
        assert_eq!(read(folder.path()), Some(Duration::ZERO));
        std::fs::write(folder.path().join(FILE), "90000\n").unwrap();
        assert_eq!(read(folder.path()), Some(Duration::from_secs(90)));
        // There, and not to be read as a time: what was known holds.
        std::fs::write(folder.path().join(FILE), "").unwrap();
        assert_eq!(read(folder.path()), None);
    }
}
