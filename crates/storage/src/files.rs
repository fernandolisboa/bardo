//! Video folders on disk. A video's media lives in its project's folder,
//! `<project folder>\Videos\<slug>-<short id>` (ADR-0047), as the
//! database says; until it is moved there, in the old projects folder,
//! `<root>\<video id>` (`%LOCALAPPDATA%\Bardo\projects` on Windows).

use std::collections::HashMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use bardo_domain::{ProjectFileError, ProjectFiles, VideoFolders, VideoProjectId};

use crate::StorageError;
use crate::steady::{self, SteadyFile};

/// `%LOCALAPPDATA%\Bardo\projects` on Windows (the platform's local data
/// directory elsewhere), under `Bardo Dev` for a copy built from source.
pub fn default_projects_dir() -> Result<PathBuf, StorageError> {
    Ok(crate::data_home().local()?.join("projects"))
}

/// Video folders: each where the database says, else under one root.
#[derive(Clone)]
pub struct LocalProjectFiles {
    root: PathBuf,
    folders: Option<Arc<dyn VideoFolders>>,
}

impl std::fmt::Debug for LocalProjectFiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalProjectFiles")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

impl LocalProjectFiles {
    /// Every video's folder under `root`, as before project folders.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            folders: None,
        }
    }

    /// Each video's folder where `folders` says, else under `root`.
    pub fn with_folders(root: impl Into<PathBuf>, folders: Arc<dyn VideoFolders>) -> Self {
        Self {
            root: root.into(),
            folders: Some(folders),
        }
    }

    /// The old projects folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Where a video's media is in the old projects folder.
    pub fn old_folder(&self, project: VideoProjectId) -> PathBuf {
        self.root.join(project.to_string())
    }

    /// Where a video's media is now.
    pub fn folder(&self, project: VideoProjectId) -> PathBuf {
        self.folders
            .as_ref()
            .and_then(|folders| folders.video_folder_path(project))
            .unwrap_or_else(|| self.old_folder(project))
    }

    /// The folder of the video's project, when it is gone.
    fn lost(&self, project: VideoProjectId) -> Option<PathBuf> {
        self.folders.as_ref()?.lost_folder(project)
    }

    /// Where what was already in hand waits for a project's folder that is
    /// gone: a picture or a voice may have been paid for by then.
    fn waiting(&self, project: VideoProjectId) -> PathBuf {
        self.old_folder(project).join("waiting")
    }

    /// Where a video's file is: one that waits for the project's folder is
    /// read where it waits, and put in its place once the folder is back.
    fn at(&self, project: VideoProjectId, name: &str) -> PathBuf {
        let folder = self.folder(project);
        let waiting = self.waiting(project);
        if waiting.is_dir() {
            let waits = waiting.join(name);
            if self.lost(project).is_some() {
                if waits.is_file() {
                    return waits;
                }
            } else if let Err(e) = put_back(&waiting, &folder) {
                tracing::warn!("could not put {} back: {e}", waiting.display());
                if waits.is_file() {
                    return waits;
                }
            }
        }
        let place = folder.join(name);
        // A version's were kept before it was saved and had a folder.
        let old = self.old_folder(project).join(name);
        if old != place && !place.exists() && old.is_file() {
            return old;
        }
        place
    }

    /// Where a video's file goes, made if it is not there; never in the
    /// place of a project's folder that is gone.
    fn made(&self, project: VideoProjectId) -> std::io::Result<PathBuf> {
        if let Some(lost) = self.lost(project) {
            let said = format!("the project's folder is not at {}", lost.display());
            return Err(std::io::Error::new(std::io::ErrorKind::NotFound, said));
        }
        let folder = self.folder(project);
        std::fs::create_dir_all(&folder)?;
        Ok(folder)
    }
}

/// Puts the files of `waiting` in `folder`, which may be on another drive,
/// and takes `waiting` away.
fn put_back(waiting: &Path, folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    for entry in std::fs::read_dir(waiting)? {
        let waits = entry?;
        let (from, to) = (waits.path(), folder.join(waits.file_name()));
        if std::fs::rename(&from, &to).is_err() {
            let mut partial = to.clone().into_os_string();
            partial.push(".partial");
            steady::copy(&from, Path::new(&partial))?;
            std::fs::rename(&partial, &to)?;
            std::fs::remove_file(&from)?;
        }
    }
    std::fs::remove_dir(waiting)
}

fn error(name: &str, source: std::io::Error) -> ProjectFileError {
    ProjectFileError {
        name: name.to_owned(),
        source,
    }
}

/// Names are plain file names; anything that could leave the folder is
/// refused.
fn checked(name: &str) -> Result<&str, ProjectFileError> {
    let plain = !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', ':'])
        && Path::new(name).file_name().is_some_and(|n| n == name);
    if plain {
        Ok(name)
    } else {
        Err(error(
            name,
            std::io::Error::new(std::io::ErrorKind::InvalidInput, "not a plain file name"),
        ))
    }
}

impl ProjectFiles for LocalProjectFiles {
    fn write(
        &self,
        project: VideoProjectId,
        name: &str,
        bytes: &[u8],
    ) -> Result<(), ProjectFileError> {
        let name = checked(name)?;
        let folder = match self.lost(project) {
            Some(_) => {
                let waiting = self.waiting(project);
                std::fs::create_dir_all(&waiting).map_err(|e| error(name, e))?;
                waiting
            }
            None => self.made(project).map_err(|e| error(name, e))?,
        };
        // Written beside it, then renamed over it: never half a file.
        let partial = folder.join(format!("{name}.partial"));
        let mut file = SteadyFile::create(&partial).map_err(|e| error(name, e))?;
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .map_err(|e| error(name, e))?;
        drop(file);
        std::fs::rename(&partial, folder.join(name)).map_err(|e| error(name, e))
    }

    fn read(&self, project: VideoProjectId, name: &str) -> Result<Vec<u8>, ProjectFileError> {
        let name = checked(name)?;
        std::fs::read(self.at(project, name)).map_err(|e| error(name, e))
    }

    fn open(
        &self,
        project: VideoProjectId,
        name: &str,
    ) -> Result<Box<dyn std::io::Read + Send>, ProjectFileError> {
        let name = checked(name)?;
        let file = std::fs::File::open(self.at(project, name)).map_err(|e| error(name, e))?;
        Ok(Box::new(file))
    }

    fn copy_in(
        &self,
        project: VideoProjectId,
        name: &str,
        source: &Path,
    ) -> Result<(), ProjectFileError> {
        let name = checked(name)?;
        let folder = self.made(project).map_err(|e| error(name, e))?;
        // Copied beside it, then renamed over it, as `write` does. Bytes
        // only, through a handle of its own: `fs::copy` would carry over a
        // read-only flag, and Windows syncs only a handle open for writing.
        let partial = folder.join(format!("{name}.partial"));
        let copied = std::fs::File::open(source)
            .and_then(|mut original| {
                let mut copy = SteadyFile::create(&partial)?;
                std::io::copy(&mut original, &mut copy)?;
                copy.sync_all()
            })
            .and_then(|()| std::fs::rename(&partial, folder.join(name)));
        if copied.is_err() {
            let _ = std::fs::remove_file(&partial);
        }
        copied.map_err(|e| error(name, e))
    }

    fn copy_from(
        &self,
        from: VideoProjectId,
        name: &str,
        project: VideoProjectId,
    ) -> Result<(), ProjectFileError> {
        let name = checked(name)?;
        self.copy_in(project, name, &self.at(from, name))
    }

    fn exists(&self, project: VideoProjectId, name: &str) -> bool {
        checked(name).is_ok_and(|name| self.at(project, name).is_file())
    }

    fn list(&self, project: VideoProjectId) -> Result<Vec<String>, ProjectFileError> {
        let failed = |e| error(&project.to_string(), e);
        let (folder, old) = (self.folder(project), self.old_folder(project));
        let mut names = names_in(&folder).map_err(failed)?;
        if old != folder {
            let kept = names_in(&old).map_err(failed)?;
            names.extend(kept.into_iter().filter(|name| !folder.join(name).exists()));
        }
        Ok(names)
    }

    fn size(&self, project: VideoProjectId, name: &str) -> Result<u64, ProjectFileError> {
        let name = checked(name)?;
        std::fs::metadata(self.at(project, name))
            .map(|metadata| metadata.len())
            .map_err(|e| error(name, e))
    }

    fn remove(&self, project: VideoProjectId, name: &str) -> Result<(), ProjectFileError> {
        let name = checked(name)?;
        // And the one left where it was copied from, which would be read in
        // its place.
        for path in [self.at(project, name), self.old_folder(project).join(name)] {
            match std::fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(error(name, e)),
                _ => {}
            }
        }
        Ok(())
    }

    fn path(&self, project: VideoProjectId, name: &str) -> PathBuf {
        self.at(project, name)
    }

    fn gather(&self, project: VideoProjectId) {
        let old = self.old_folder(project);
        // A folder that is gone for now leaves them where they are.
        if self.folder(project) == old || self.made(project).is_err() {
            return;
        }
        let names = names_in(&old).unwrap_or_else(|e| {
            tracing::warn!("could not read {}: {e}", old.display());
            Vec::new()
        });
        for name in names {
            let (from, to) = (old.join(&name), self.folder(project).join(&name));
            // What was made since is newer.
            if to.exists() {
                continue;
            }
            let moved = match std::fs::rename(&from, &to) {
                // On another volume.
                Err(e) if e.kind() == std::io::ErrorKind::CrossesDevices => self
                    .copy_in(project, &name, &from)
                    .and_then(|()| std::fs::remove_file(&from).map_err(|e| error(&name, e))),
                moved => moved.map_err(|e| error(&name, e)),
            };
            // It is read where it is (`at`).
            if let Err(e) = moved {
                tracing::warn!(
                    "could not move {} into the video's folder: {e}",
                    from.display()
                );
            }
        }
        // Only once it is empty.
        let _ = std::fs::remove_dir(&old);
    }
}

/// The names of the files in `folder`; none where it is not there.
fn names_in(folder: &Path) -> std::io::Result<Vec<String>> {
    let entries = match std::fs::read_dir(folder) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        entries => entries?,
    };
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_file() {
            names.extend(entry.file_name().into_string());
        }
    }
    Ok(names)
}

/// Project files kept in memory, for tests. Paths point nowhere, unless a
/// test has them on disk too ([`Self::keep_on_disk`]).
#[derive(Debug, Default)]
pub struct MemoryProjectFiles {
    files: Mutex<HashMap<(VideoProjectId, String), Vec<u8>>>,
    root: OnceLock<PathBuf>,
    gathered: Mutex<Vec<VideoProjectId>>,
}

impl MemoryProjectFiles {
    /// Writes each file from now on under `root` as well, for what reads
    /// them by their path.
    pub fn keep_on_disk(&self, root: impl Into<PathBuf>) {
        let _ = self.root.set(root.into());
    }

    /// The videos whose files were gathered, in order.
    pub fn gathered(&self) -> Vec<VideoProjectId> {
        self.gathered
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// The names of a project's files, sorted.
    pub fn names(&self, project: VideoProjectId) -> Vec<String> {
        let files = self.files.lock().unwrap_or_else(|p| p.into_inner());
        let mut names: Vec<_> = files
            .keys()
            .filter(|(p, _)| *p == project)
            .map(|(_, name)| name.clone())
            .collect();
        names.sort();
        names
    }
}

impl ProjectFiles for MemoryProjectFiles {
    fn gather(&self, project: VideoProjectId) {
        self.gathered
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .push(project);
    }

    fn write(
        &self,
        project: VideoProjectId,
        name: &str,
        bytes: &[u8],
    ) -> Result<(), ProjectFileError> {
        let name = checked(name)?;
        if self.root.get().is_some() {
            let path = self.path(project, name);
            path.parent()
                .map_or(Ok(()), std::fs::create_dir_all)
                .and_then(|()| std::fs::write(&path, bytes))
                .map_err(|e| error(name, e))?;
        }
        self.files
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert((project, name.to_owned()), bytes.to_vec());
        Ok(())
    }

    fn read(&self, project: VideoProjectId, name: &str) -> Result<Vec<u8>, ProjectFileError> {
        self.files
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(&(project, name.to_owned()))
            .cloned()
            .ok_or_else(|| error(name, std::io::ErrorKind::NotFound.into()))
    }

    fn open(
        &self,
        project: VideoProjectId,
        name: &str,
    ) -> Result<Box<dyn std::io::Read + Send>, ProjectFileError> {
        Ok(Box::new(std::io::Cursor::new(self.read(project, name)?)))
    }

    /// Reads the source from disk.
    fn copy_in(
        &self,
        project: VideoProjectId,
        name: &str,
        source: &Path,
    ) -> Result<(), ProjectFileError> {
        let bytes = std::fs::read(source).map_err(|e| error(name, e))?;
        self.write(project, name, &bytes)
    }

    fn copy_from(
        &self,
        from: VideoProjectId,
        name: &str,
        project: VideoProjectId,
    ) -> Result<(), ProjectFileError> {
        let bytes = self.read(from, name)?;
        self.write(project, name, &bytes)
    }

    fn size(&self, project: VideoProjectId, name: &str) -> Result<u64, ProjectFileError> {
        self.read(project, name).map(|bytes| bytes.len() as u64)
    }

    fn exists(&self, project: VideoProjectId, name: &str) -> bool {
        self.files
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains_key(&(project, name.to_owned()))
    }

    fn list(&self, project: VideoProjectId) -> Result<Vec<String>, ProjectFileError> {
        Ok(self.names(project))
    }

    fn remove(&self, project: VideoProjectId, name: &str) -> Result<(), ProjectFileError> {
        self.files
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&(project, name.to_owned()));
        if self.root.get().is_some() {
            let _ = std::fs::remove_file(self.path(project, name));
        }
        Ok(())
    }

    fn path(&self, project: VideoProjectId, name: &str) -> PathBuf {
        self.root
            .get()
            .map_or(Path::new("memory"), PathBuf::as_path)
            .join(project.to_string())
            .join(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct OneMoved(VideoProjectId, PathBuf);

    impl VideoFolders for OneMoved {
        fn video_folder_path(&self, video: VideoProjectId) -> Option<PathBuf> {
            (video == self.0).then(|| self.1.clone())
        }

        fn lost_folder(&self, video: VideoProjectId) -> Option<PathBuf> {
            let project = self.1.ancestors().nth(2)?;
            (video == self.0 && !project.is_dir()).then(|| project.to_owned())
        }
    }

    #[test]
    fn a_moved_video_is_read_from_its_project_folder_and_the_rest_from_the_root() {
        let dir = tempfile::tempdir().unwrap();
        let moved = VideoProjectId::new();
        let other = VideoProjectId::new();
        let folder = dir
            .path()
            .join("Space")
            .join("Videos")
            .join("Apollo-01234567");
        let files = LocalProjectFiles::with_folders(
            dir.path().join("projects"),
            Arc::new(OneMoved(moved, folder.clone())),
        );
        // Its project's folder is gone: nothing takes its place, and what
        // was in hand waits for it.
        let source = dir.path().join("photo.png");
        std::fs::write(&source, b"photo").unwrap();
        files.write(moved, "voice.mp3", b"paid").unwrap();
        assert!(!files.exists(moved, "script.json"));
        assert_eq!(files.read(moved, "voice.mp3").unwrap(), b"paid");
        assert!(files.copy_in(moved, "photo.png", &source).is_err());
        assert!(!dir.path().join("Space").exists());
        std::fs::create_dir(dir.path().join("Space")).unwrap();
        assert_eq!(files.path(moved, "voice.mp3"), folder.join("voice.mp3"));
        assert_eq!(std::fs::read(folder.join("voice.mp3")).unwrap(), b"paid");
        assert!(!files.waiting(moved).exists());
        files.write(moved, "script.json", b"moved").unwrap();
        files.write(other, "script.json", b"old").unwrap();
        assert_eq!(std::fs::read(folder.join("script.json")).unwrap(), b"moved");
        assert_eq!(
            std::fs::read(
                dir.path()
                    .join("projects")
                    .join(other.to_string())
                    .join("script.json")
            )
            .unwrap(),
            b"old"
        );
        assert_eq!(files.path(moved, "a.mp4"), folder.join("a.mp4"));
        assert_eq!(
            files.old_folder(moved),
            dir.path().join("projects").join(moved.to_string())
        );
    }

    #[test]
    fn files_kept_before_a_video_had_its_folder_are_brought_into_it() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("projects");
        let (version, other) = (VideoProjectId::new(), VideoProjectId::new());
        // Before it is saved, a video has no folder to name.
        let before = LocalProjectFiles::new(&root);
        for name in ["scene-1.png", "clip-1.mp4"] {
            before.write(version, name, b"copied").unwrap();
        }
        before.write(other, "scene-1.png", b"other").unwrap();

        let folder = dir.path().join("Space").join("Videos").join("Sonda");
        let files =
            LocalProjectFiles::with_folders(&root, Arc::new(OneMoved(version, folder.clone())));
        files.gather(version);
        assert!(
            before.exists(version, "scene-1.png"),
            "they wait while the project's folder is gone"
        );

        std::fs::create_dir(dir.path().join("Space")).unwrap();
        files.write(version, "clip-1.mp4", b"newer").unwrap();
        files.gather(version);
        assert_eq!(files.read(version, "scene-1.png").unwrap(), b"copied");
        assert_eq!(files.read(version, "clip-1.mp4").unwrap(), b"newer");
        assert!(folder.join("scene-1.png").is_file());
        assert!(!before.exists(version, "scene-1.png"));
        assert_eq!(files.read(other, "scene-1.png").unwrap(), b"other");
        files.gather(version);

        // Taken out, the one it replaced does not come back.
        files.remove(version, "clip-1.mp4").unwrap();
        assert!(!files.exists(version, "clip-1.mp4"));
    }

    /// A version made before its files were gathered (issue #1038).
    #[test]
    fn a_file_left_in_the_old_folder_is_read_there() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("projects");
        let version = VideoProjectId::new();
        let before = LocalProjectFiles::new(&root);
        for name in ["scene-1.png", "clip-1.mp4"] {
            before.write(version, name, b"copied").unwrap();
        }
        let space = dir.path().join("Space");
        std::fs::create_dir(&space).unwrap();
        let folder = space.join("Videos").join("Sonda");
        let files = LocalProjectFiles::with_folders(&root, Arc::new(OneMoved(version, folder)));
        files.write(version, "clip-1.mp4", b"newer").unwrap();

        assert_eq!(files.read(version, "scene-1.png").unwrap(), b"copied");
        assert_eq!(files.read(version, "clip-1.mp4").unwrap(), b"newer");
        let mut names = files.list(version).unwrap();
        names.sort();
        assert_eq!(names, ["clip-1.mp4", "scene-1.png"]);
        files.remove(version, "scene-1.png").unwrap();
        assert!(!files.exists(version, "scene-1.png"));
    }

    #[test]
    fn files_live_in_a_folder_per_project() {
        let dir = tempfile::tempdir().unwrap();
        let files = LocalProjectFiles::new(dir.path().join("projects"));
        let project = VideoProjectId::new();
        let other = VideoProjectId::new();

        files.write(project, "narration.mp3", b"first").unwrap();
        files.write(project, "narration.mp3", b"second").unwrap();

        let path = files.path(project, "narration.mp3");
        assert_eq!(
            path,
            dir.path()
                .join("projects")
                .join(project.to_string())
                .join("narration.mp3")
        );
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        assert_eq!(files.read(project, "narration.mp3").unwrap(), b"second");
        assert!(files.exists(project, "narration.mp3"));
        assert!(!files.exists(other, "narration.mp3"));
        assert_eq!(files.size(project, "narration.mp3").unwrap(), 6);
        assert!(files.size(other, "narration.mp3").is_err());
        let leftovers: Vec<_> = std::fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(leftovers, ["narration.mp3"], "no partial file stays");

        files.remove(project, "narration.mp3").unwrap();
        assert!(!files.exists(project, "narration.mp3"));
        files.remove(project, "narration.mp3").unwrap();
        assert!(files.read(project, "narration.mp3").is_err());
    }

    #[test]
    fn names_cannot_leave_the_project_folder() {
        let dir = tempfile::tempdir().unwrap();
        let files = LocalProjectFiles::new(dir.path());
        let project = VideoProjectId::new();
        for name in ["", ".", "..", "../x.mp3", "a/b.mp3", "a\\b.mp3", "C:x.mp3"] {
            assert!(files.write(project, name, b"x").is_err(), "{name}");
            assert!(files.read(project, name).is_err(), "{name}");
            assert!(!files.exists(project, name), "{name}");
            assert!(files.size(project, name).is_err(), "{name}");
        }
    }

    #[test]
    fn memory_files_behave_alike() {
        let files = MemoryProjectFiles::default();
        let project = VideoProjectId::new();
        files.write(project, "b.mp3", b"b").unwrap();
        files.write(project, "a.mp3", b"a").unwrap();
        assert_eq!(files.names(project), ["a.mp3", "b.mp3"]);
        assert_eq!(files.read(project, "a.mp3").unwrap(), b"a");
        assert_eq!(files.size(project, "a.mp3").unwrap(), 1);
        files.remove(project, "a.mp3").unwrap();
        assert!(!files.exists(project, "a.mp3"));
        assert!(files.write(project, "../a.mp3", b"a").is_err());
    }

    #[test]
    fn copying_in_leaves_the_original_and_no_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let original = dir.path().join("My Song.mp3");
        std::fs::write(&original, b"tune").unwrap();
        let files = LocalProjectFiles::new(dir.path().join("projects"));
        let project = VideoProjectId::new();

        files.copy_in(project, "media-1.mp3", &original).unwrap();
        assert_eq!(files.read(project, "media-1.mp3").unwrap(), b"tune");
        assert_eq!(std::fs::read(&original).unwrap(), b"tune");
        let names: Vec<_> = std::fs::read_dir(files.path(project, "x").parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["media-1.mp3"]);

        // A read-only original gives a copy Bardo can still replace.
        let locked = dir.path().join("Locked.wav");
        std::fs::write(&locked, b"riff").unwrap();
        let mut permissions = std::fs::metadata(&locked).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&locked, permissions).unwrap();
        files.copy_in(project, "media-3.wav", &locked).unwrap();
        let copy = std::fs::metadata(files.path(project, "media-3.wav")).unwrap();
        assert!(!copy.permissions().readonly());
        assert_eq!(std::fs::read(&locked).unwrap(), b"riff");
        // Writable again, so the temporary folder goes away on Windows.
        let mut permissions = std::fs::metadata(&locked).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        std::fs::set_permissions(&locked, permissions).unwrap();

        let missing = dir.path().join("gone.mp3");
        assert!(files.copy_in(project, "media-2.mp3", &missing).is_err());
        assert!(!files.exists(project, "media-2.mp3"));
        assert!(files.copy_in(project, "../escape.mp3", &original).is_err());
    }
}
