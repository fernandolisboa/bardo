//! Candidates' thumbnails on this computer (#440, docs/spec/dossier.md
//! *Searching*): kept for seven days, never in a project folder, so no
//! package or backup carries them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use bardo_domain::{CandidateId, PoolThumbnails, RepositoryError, THUMBNAIL_CACHE_DAYS};

use crate::boxed;

/// How long a thumbnail is kept.
pub const THUMBNAIL_KEPT: Duration = Duration::from_secs(THUMBNAIL_CACHE_DAYS * 24 * 60 * 60);

/// Where the thumbnails go under `local` (`%LOCALAPPDATA%\Bardo`).
pub fn pool_thumbnails_dir(local: &Path) -> PathBuf {
    local.join("cache").join("thumbnails")
}

/// Where a media bank keeps the answers it must cache (Pixabay's, for a
/// day) under `local`.
pub fn bank_cache_dir(local: &Path) -> PathBuf {
    local.join("cache").join("banks")
}

/// Thumbnails as JPEG files in one folder, named by candidate.
pub struct LocalPoolThumbnails {
    dir: PathBuf,
}

impl LocalPoolThumbnails {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }

    fn file(&self, candidate: CandidateId) -> PathBuf {
        self.dir.join(format!("{candidate}.jpg"))
    }
}

fn fresh(modified: SystemTime, now: SystemTime) -> bool {
    now.duration_since(modified)
        .map_or(true, |age| age < THUMBNAIL_KEPT)
}

impl PoolThumbnails for LocalPoolThumbnails {
    fn keep(&self, candidate: CandidateId, jpeg: &[u8]) -> Result<(), RepositoryError> {
        std::fs::create_dir_all(&self.dir).map_err(boxed)?;
        let file = self.file(candidate);
        let part = file.with_extension("jpg.part");
        std::fs::write(&part, jpeg).map_err(boxed)?;
        std::fs::rename(&part, &file).map_err(boxed)
    }

    fn thumbnail(&self, candidate: CandidateId) -> Option<PathBuf> {
        let file = self.file(candidate);
        let modified = std::fs::metadata(&file).ok()?.modified().ok()?;
        fresh(modified, bardo_domain::now()).then_some(file)
    }

    fn bytes(&self, candidate: CandidateId) -> Option<Vec<u8>> {
        std::fs::read(self.thumbnail(candidate)?).ok()
    }

    fn sweep(&self) {
        let Ok(entries) = std::fs::read_dir(&self.dir) else {
            return;
        };
        let now = bardo_domain::now();
        for entry in entries.flatten() {
            let old = entry
                .metadata()
                .and_then(|metadata| metadata.modified())
                .is_ok_and(|modified| !fresh(modified, now));
            if old {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }
}

/// Thumbnails in memory, for tests: each with when it was kept.
#[derive(Default)]
pub struct MemoryPoolThumbnails {
    kept: Mutex<HashMap<CandidateId, (Vec<u8>, SystemTime)>>,
}

impl MemoryPoolThumbnails {
    /// The bytes kept for `candidate`, however old.
    pub fn bytes(&self, candidate: CandidateId) -> Option<Vec<u8>> {
        let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        kept.get(&candidate).map(|(bytes, _)| bytes.clone())
    }

    /// Makes every thumbnail `by` older.
    pub fn age(&self, by: Duration) {
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        for (_, at) in kept.values_mut() {
            *at -= by;
        }
    }
}

impl PoolThumbnails for MemoryPoolThumbnails {
    fn keep(&self, candidate: CandidateId, jpeg: &[u8]) -> Result<(), RepositoryError> {
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        kept.insert(candidate, (jpeg.to_vec(), bardo_domain::now()));
        Ok(())
    }

    fn thumbnail(&self, candidate: CandidateId) -> Option<PathBuf> {
        let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        let (_, at) = kept.get(&candidate)?;
        fresh(*at, bardo_domain::now())
            .then(|| PathBuf::from(format!("/memory/thumbnails/{candidate}.jpg")))
    }

    fn bytes(&self, candidate: CandidateId) -> Option<Vec<u8>> {
        let kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        let (jpeg, at) = kept.get(&candidate)?;
        fresh(*at, bardo_domain::now()).then(|| jpeg.clone())
    }

    fn sweep(&self) {
        let now = bardo_domain::now();
        let mut kept = self.kept.lock().unwrap_or_else(|e| e.into_inner());
        kept.retain(|_, (_, at)| fresh(*at, now));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thumbnails_are_kept_as_files_and_swept_after_seven_days() {
        let folder = tempfile::tempdir().unwrap();
        let cache = LocalPoolThumbnails::new(pool_thumbnails_dir(folder.path()));
        let candidate = CandidateId::new();
        assert_eq!(cache.thumbnail(candidate), None);
        cache.keep(candidate, b"jpeg").unwrap();
        let file = cache.thumbnail(candidate).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"jpeg");

        // Eight days old: not shown, and swept.
        let old = SystemTime::now() - THUMBNAIL_KEPT - Duration::from_secs(86_400);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(old)
            .unwrap();
        assert_eq!(cache.thumbnail(candidate), None);
        cache.sweep();
        assert!(!file.exists());
    }

    #[test]
    fn memory_thumbnails_age_like_files() {
        let cache = MemoryPoolThumbnails::default();
        let candidate = CandidateId::new();
        cache.keep(candidate, b"jpeg").unwrap();
        assert!(cache.thumbnail(candidate).is_some());
        cache.age(THUMBNAIL_KEPT);
        assert_eq!(cache.thumbnail(candidate), None);
        cache.sweep();
        assert_eq!(cache.bytes(candidate), None);
    }
}
