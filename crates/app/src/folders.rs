//! Project folders from the app (issue #335, ADR-0047 item 3): the base
//! folder, a folder per project made when the project is, where each
//! video's media is, the job that moves media into its project's folder,
//! and a folder that cannot be reached.
//!
//! **A folder that cannot be reached** (moved, renamed, a drive not
//! plugged in) is one whose `bardo-project.json` does not name its
//! project. Until the user locates it, no job of that project starts, in
//! the app or the background agent (`FolderWatch` gates the job queue):
//! its files would read as missing, and a portrait that will not read is
//! let go and drawn again (ADR-0035). A job held back stays queued and
//! starts once the folder is back.
//!
//! **Moving media** (`JobKind::MoveMedia`) takes the database hold that a
//! restore takes (ADR-0010), so no other job starts here and the agent
//! stops, waits for what still runs, then moves each video's folder: a
//! rename on one volume, a copy checked before the original goes across
//! two. A video moved is recorded at once, so a run cut short resumes
//! with the rest.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock, mpsc};
use std::time::{Duration, Instant};

use bardo_domain::{
    ChannelId, ChannelRepository, FolderMoveError, FolderPlaces, FolderRepository, Job, JobFailure,
    JobFailureKind, JobId, JobKind, JobRepository, PROJECT_MANIFEST, Progress, Project,
    ProjectFolders, ProjectId, ProjectManifest, ProjectRepository, RUNNER_ALIVE, RemovalRepository,
    RepositoryError, RunnerRole, Trash, VIDEOS_DIR, VideoProjectId, leaves_room,
    project_folder_name,
};

use crate::jobs::{JobContext, JobGate, JobHandler};
use crate::projects::ProjectError;
use crate::{AppError, Bardo, Text};

/// How long the move's hold on the database lasts without being renewed.
pub const MOVE_HOLD: Duration = Duration::from_secs(2 * 60);

/// A set of projects, and the videos and channels that come with them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Held {
    projects: HashSet<ProjectId>,
    /// Videos whose media or channel is in one of those projects.
    videos: HashSet<VideoProjectId>,
    channels: HashSet<ChannelId>,
}

impl Held {
    /// Whether `job` is for one of these projects: by the video, channel
    /// or project its payload names, where they are now. Only a job that
    /// names none of them goes by the project it was queued for: a
    /// channel moved since takes its jobs along (#348).
    fn holds(&self, job: &Job) -> bool {
        if self.projects.is_empty() && self.videos.is_empty() {
            return false;
        }
        let payload = serde_json::from_str::<serde_json::Value>(job.payload()).ok();
        let named = |key: &str| {
            payload
                .as_ref()?
                .get(key)
                .and_then(serde_json::Value::as_str)
                .and_then(|id| uuid::Uuid::parse_str(id).ok())
        };
        let (video, channel, owner) = (named("project"), named("channel"), named("owner_project"));
        if video.is_none() && channel.is_none() && owner.is_none() {
            return job
                .origin()
                .project
                .is_some_and(|project| self.projects.contains(&project));
        }
        video.is_some_and(|id| self.videos.contains(&VideoProjectId::from(id)))
            || channel.is_some_and(|id| self.channels.contains(&ChannelId::from(id)))
            || owner.is_some_and(|id| self.projects.contains(&ProjectId::from(id)))
    }
}

/// What holds jobs back: projects whose folder cannot be reached, and
/// archived projects and videos (issue #336).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Unreachable {
    /// Projects whose folder was read and cannot be reached: the switcher
    /// and Overview say so.
    lost: HashSet<ProjectId>,
    /// Those and the projects whose folder is not read yet, with their
    /// videos and channels: their jobs wait.
    waiting: Held,
    /// Archived projects, with their videos and channels, and archived
    /// videos.
    archived: Held,
}

/// Whether a job of `kind` waits while its project or video is archived:
/// every one but the metrics sync (published posts go on being read) and
/// the jobs that pack and unpack an archived project's media.
pub(crate) fn waits_while_archived(kind: JobKind) -> bool {
    !matches!(
        kind,
        JobKind::MetricsSync | JobKind::PackMedia | JobKind::UnpackMedia
    )
}

/// How long a folder's `bardo-project.json` may take to read before the
/// folder counts as unreachable: a network share that hangs never holds
/// the window, the job queue or a job longer than this.
pub const FOLDER_READ_LIMIT: Duration = Duration::from_secs(3);

/// How often the project folders are read again in the background.
pub const FOLDER_CHECK_EVERY: Duration = Duration::from_secs(5);

/// What one read of a folder's `bardo-project.json` found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FolderRead {
    /// It answered in time: the manifest, `None` when there is none that
    /// reads.
    Answered(Option<ProjectManifest>),
    /// It did not answer within the limit. The folder is not read again
    /// until that read ends.
    TimedOut,
}

/// Reads folders' `bardo-project.json` each on a thread of its own, within
/// a limit: a read of a share that hangs is left to end on its own, and
/// its folder counts as unreachable meanwhile.
pub(crate) struct FolderReader {
    disk: Arc<dyn ProjectFolders>,
    limit_ms: AtomicU64,
    /// The folders being read, and whether their read passed the limit.
    reading: Arc<Mutex<HashMap<PathBuf, bool>>>,
}

impl FolderReader {
    pub(crate) fn new(disk: Arc<dyn ProjectFolders>) -> Self {
        Self {
            disk,
            limit_ms: AtomicU64::new(FOLDER_READ_LIMIT.as_millis() as u64),
            reading: Arc::default(),
        }
    }

    fn limit(&self) -> Duration {
        Duration::from_millis(self.limit_ms.load(Ordering::Relaxed))
    }

    pub(crate) fn set_limit(&self, limit: Duration) {
        self.limit_ms
            .store(limit.as_millis() as u64, Ordering::Relaxed);
    }

    fn reading(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, bool>> {
        self.reading.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Reads every folder at once and waits for them all, the limit at
    /// most.
    pub(crate) fn read(&self, folders: &[PathBuf]) -> Vec<FolderRead> {
        let deadline = Instant::now() + self.limit();
        let started: Vec<Result<mpsc::Receiver<Option<ProjectManifest>>, FolderRead>> = folders
            .iter()
            .map(|folder| self.start(folder, deadline))
            .collect();
        folders
            .iter()
            .zip(started)
            .map(|(folder, started)| match started {
                Err(read) => read,
                Ok(answer) => {
                    match answer.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                        Ok(manifest) => FolderRead::Answered(manifest),
                        Err(_) => {
                            if let Some(late) = self.reading().get_mut(folder) {
                                *late = true;
                            }
                            tracing::warn!("a project folder did not answer in time");
                            FolderRead::TimedOut
                        }
                    }
                }
            })
            .collect()
    }

    /// Reads one folder, within the limit.
    pub(crate) fn read_one(&self, folder: &Path) -> FolderRead {
        self.read(&[folder.to_path_buf()])
            .pop()
            .unwrap_or(FolderRead::TimedOut)
    }

    /// Starts reading `folder`. A read of it already going within its limit
    /// (another check's) is waited for, until `deadline`, and a fresh read
    /// started once it ends: its answer may be older than what is asked.
    fn start(
        &self,
        folder: &Path,
        deadline: Instant,
    ) -> Result<mpsc::Receiver<Option<ProjectManifest>>, FolderRead> {
        let mut reading = self.reading();
        loop {
            match reading.get(folder) {
                Some(true) => return Err(FolderRead::TimedOut),
                // Read by another check for the whole of this one's limit:
                // no answer in time.
                Some(false) if Instant::now() >= deadline => return Err(FolderRead::TimedOut),
                Some(false) => {
                    drop(reading);
                    std::thread::sleep(Duration::from_millis(5));
                    reading = self.reading();
                }
                None => break,
            }
        }
        reading.insert(folder.to_path_buf(), false);
        drop(reading);
        let (answer, answered) = mpsc::channel();
        let disk = Arc::clone(&self.disk);
        let all = Arc::clone(&self.reading);
        let path = folder.to_path_buf();
        let spawned = std::thread::Builder::new()
            .name("folder-check".into())
            .spawn(move || {
                // Ends the read even if reading panics: else the folder
                // would read as hung until Bardo restarts.
                struct Ended(Arc<Mutex<HashMap<PathBuf, bool>>>, PathBuf);
                impl Drop for Ended {
                    fn drop(&mut self) {
                        self.0
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .remove(&self.1);
                    }
                }
                let ended = Ended(all, path);
                let manifest = disk.manifest(&ended.1);
                drop(ended);
                let _ = answer.send(manifest);
            });
        match spawned {
            Ok(_) => Ok(answered),
            Err(error) => {
                tracing::warn!("could not start a folder check: {error}");
                self.reading().remove(folder);
                Err(FolderRead::TimedOut)
            }
        }
    }
}

/// What the last read of a project's folder found.
#[derive(Debug, Clone)]
struct Seen {
    /// The folder read; a project pointed elsewhere since is read again.
    folder: PathBuf,
    reachable: bool,
    /// When it was found, in the order of checks: an older check never
    /// writes over a newer finding.
    stamp: u64,
}

/// Whether each project's folder can be reached. The disk is read in the
/// background, every `FOLDER_CHECK_EVERY` and whenever the app asks,
/// each folder within `FOLDER_READ_LIMIT`; the job queue and the window
/// only ever read what was found (issue #348).
pub(crate) struct FolderWatch {
    owner: bardo_domain::ProfileId,
    data_home: String,
    projects: Arc<dyn ProjectRepository>,
    channels: Arc<dyn ChannelRepository>,
    folders: Arc<dyn FolderRepository>,
    removals: Arc<dyn RemovalRepository>,
    reader: FolderReader,
    seen: Mutex<HashMap<ProjectId, Seen>>,
    stamps: AtomicU64,
    state: RwLock<Unreachable>,
    /// One recount at a time: a recount that read the database before a
    /// change must never write its stale answer over a later one's.
    checking: Mutex<()>,
    /// Nothing is read in the background
    /// ([`Bardo::check_folders_by_hand`]).
    by_hand: AtomicBool,
    /// Asks the background check to read the folders now.
    ask: Mutex<Option<mpsc::Sender<()>>>,
    /// Told when what is reachable changed: wakes the job queue.
    on_change: OnceLock<Box<dyn Fn() + Send + Sync>>,
}

impl FolderWatch {
    fn seen(&self) -> std::sync::MutexGuard<'_, HashMap<ProjectId, Seen>> {
        self.seen.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn stamp(&self) -> u64 {
        self.stamps.fetch_add(1, Ordering::AcqRel)
    }

    /// Notes what was found of `project`'s `folder`, unless a newer
    /// finding is there.
    fn note(&self, project: ProjectId, folder: &Path, reachable: bool, stamp: u64) {
        let mut seen = self.seen();
        if seen.get(&project).is_some_and(|old| old.stamp > stamp) {
            return;
        }
        seen.insert(
            project,
            Seen {
                folder: folder.to_path_buf(),
                reachable,
                stamp,
            },
        );
    }

    /// Notes that `project`'s folder is `folder` and names it: the app just
    /// made it or read it.
    pub(crate) fn found(&self, project: ProjectId, folder: &Path) {
        let stamp = self.stamp();
        self.note(project, folder, true, stamp);
    }

    /// Whether `project`'s folder was found reachable, unreachable, or not
    /// read yet (`None`). A project with no folder yet keeps its media in
    /// the old projects folder: reachable.
    fn reaches(&self, project: &Project) -> Option<bool> {
        let Some(folder) = &project.folder else {
            return Some(true);
        };
        self.seen()
            .get(&project.id)
            .filter(|seen| &seen.folder == folder)
            .map(|seen| seen.reachable)
    }

    fn answer(&self, project: &Project, read: &FolderRead) -> bool {
        match read {
            FolderRead::Answered(manifest) => manifest
                .as_ref()
                .is_some_and(|manifest| manifest.names(project.id, self.owner, &self.data_home)),
            FolderRead::TimedOut => false,
        }
    }

    /// Reads every project's folder from the disk, each within the limit,
    /// then counts again what waits. True when that changed. Never on the
    /// window's thread nor the job queue's.
    pub(crate) fn probe(&self) -> Result<bool, RepositoryError> {
        let stamp = self.stamp();
        let projects: Vec<(Project, PathBuf)> = self
            .projects
            .projects(self.owner)?
            .into_iter()
            .filter_map(|project| {
                let folder = project.folder.clone()?;
                Some((project, folder))
            })
            .collect();
        let folders: Vec<PathBuf> = projects.iter().map(|(_, folder)| folder.clone()).collect();
        let reads = self.reader.read(&folders);
        for ((project, folder), read) in projects.iter().zip(&reads) {
            self.note(project.id, folder, self.answer(project, read), stamp);
        }
        self.recount()
    }

    /// Whether `project`'s folder can be reached now: read from the disk
    /// on this thread, within the limit, and noted. For a job about to let
    /// go of a file that will not read.
    pub(crate) fn reaches_now(&self, project: ProjectId) -> bool {
        let stamp = self.stamp();
        let found = match self.projects.project(project) {
            Ok(Some(found)) => found,
            Ok(None) => return true,
            Err(error) => {
                tracing::warn!("could not read the project: {error}");
                return false;
            }
        };
        let Some(folder) = found.folder.clone() else {
            return true;
        };
        let read = self.reader.read_one(&folder);
        let reachable = self.answer(&found, &read);
        self.note(found.id, &folder, reachable, stamp);
        if !reachable {
            self.tell_if_changed();
        }
        reachable
    }

    /// [`Self::reaches_now`] for the folder that holds `video`'s media.
    pub(crate) fn reaches_video(&self, video: VideoProjectId) -> bool {
        self.video_project(video)
            .is_none_or(|project| self.reaches_now(project))
    }

    /// The project whose folder holds `video`'s media, if any.
    pub(crate) fn video_project(&self, video: VideoProjectId) -> Option<ProjectId> {
        match self.folders.video_folder(video) {
            Ok(folder) => folder.map(|folder| folder.project),
            Err(error) => {
                tracing::warn!("could not read where the video's media is: {error}");
                None
            }
        }
    }

    /// Counts again, from the database and what was found of the folders,
    /// what waits. Reads no folder. True when that changed.
    pub(crate) fn recount(&self) -> Result<bool, RepositoryError> {
        let _one_at_a_time = self.checking.lock().unwrap_or_else(|p| p.into_inner());
        let all = self.projects.projects(self.owner)?;
        let mut unreachable = Unreachable::default();
        let mut waiting: HashSet<ProjectId> = HashSet::new();
        for project in &all {
            match self.reaches(project) {
                Some(true) => {}
                Some(false) => {
                    unreachable.lost.insert(project.id);
                    waiting.insert(project.id);
                }
                None => {
                    waiting.insert(project.id);
                }
            }
        }
        if !waiting.is_empty() {
            let ids: Vec<ProjectId> = waiting.iter().copied().collect();
            unreachable.waiting.videos = self.folders.videos_in(&ids)?.into_iter().collect();
            unreachable.waiting.channels = self
                .channels
                .list(self.owner)?
                .into_iter()
                .filter(|channel| waiting.contains(&channel.project))
                .map(|channel| channel.id)
                .collect();
        }
        unreachable.waiting.projects = waiting;
        let archived: HashSet<ProjectId> = all
            .iter()
            .filter(|project| !project.is_active())
            .map(|project| project.id)
            .collect();
        let mut videos = self.removals.archived_videos(self.owner)?;
        if !archived.is_empty() {
            let ids: Vec<ProjectId> = archived.iter().copied().collect();
            videos.extend(self.folders.videos_in(&ids)?);
            unreachable.archived.channels = self
                .channels
                .list(self.owner)?
                .into_iter()
                .filter(|channel| archived.contains(&channel.project))
                .map(|channel| channel.id)
                .collect();
        }
        unreachable.archived.projects = archived;
        unreachable.archived.videos = videos;
        let mut state = self.state.write().unwrap_or_else(|p| p.into_inner());
        let changed = *state != unreachable;
        *state = unreachable;
        Ok(changed)
    }

    /// Counts again and, when that changed, wakes the job queue.
    fn tell_if_changed(&self) {
        match self.recount() {
            Ok(true) => self.tell(),
            Ok(false) => {}
            Err(error) => tracing::warn!("could not check the project folders: {error}"),
        }
    }

    fn tell(&self) {
        if let Some(on_change) = self.on_change.get() {
            on_change();
        }
    }

    /// Asks the background check to read the folders now; returns at once.
    pub(crate) fn ask(&self) {
        if let Some(ask) = &*self.ask.lock().unwrap_or_else(|p| p.into_inner()) {
            let _ = ask.send(());
        }
    }

    /// Starts reading the folders in the background, every `every` and
    /// whenever asked, until the watch is dropped.
    fn watch_in_background(self: &Arc<Self>, every: Duration) {
        let (ask, asked) = mpsc::channel::<()>();
        *self.ask.lock().unwrap_or_else(|p| p.into_inner()) = Some(ask);
        let watch = Arc::downgrade(self);
        let spawned = std::thread::Builder::new()
            .name("folder-watch".into())
            .spawn(move || {
                loop {
                    match asked.recv_timeout(every) {
                        Ok(()) => while asked.try_recv().is_ok() {},
                        Err(mpsc::RecvTimeoutError::Timeout) => {}
                        Err(mpsc::RecvTimeoutError::Disconnected) => return,
                    }
                    let Some(watch) = watch.upgrade() else {
                        return;
                    };
                    if watch.by_hand.load(Ordering::Relaxed) {
                        continue;
                    }
                    match watch.probe() {
                        Ok(true) => watch.tell(),
                        Ok(false) => {}
                        Err(error) => {
                            tracing::warn!("could not check the project folders: {error}");
                        }
                    }
                }
            });
        if let Err(error) = spawned {
            tracing::warn!("could not start the folder check: {error}");
        }
    }

    /// Wakes `on_change` whenever what is reachable changes. Set once.
    pub(crate) fn on_change(&self, on_change: Box<dyn Fn() + Send + Sync>) {
        let _ = self.on_change.set(on_change);
    }

    fn read(&self) -> std::sync::RwLockReadGuard<'_, Unreachable> {
        self.state.read().unwrap_or_else(|p| p.into_inner())
    }

    /// The projects whose folder was found unreachable.
    pub(crate) fn unreachable(&self) -> HashSet<ProjectId> {
        self.read().lost.clone()
    }

    /// Those, and the projects whose folder is not read yet.
    pub(crate) fn waiting(&self) -> HashSet<ProjectId> {
        self.read().waiting.projects.clone()
    }

    /// Whether `job` waits for a project folder that cannot be reached.
    pub(crate) fn waits_for_folder(&self, job: &Job) -> bool {
        self.read().waiting.holds(job)
    }

    /// Whether every job of the video would wait: its folder cannot be
    /// reached, or it or its project is archived.
    pub(crate) fn holds_video(&self, video: VideoProjectId) -> bool {
        let state = self.read();
        state.waiting.videos.contains(&video) || state.archived.videos.contains(&video)
    }

    /// Whether `job` waits because its project or video is archived.
    pub(crate) fn waits_archived(&self, job: &Job) -> bool {
        waits_while_archived(job.kind()) && self.read().archived.holds(job)
    }
}

impl JobGate for FolderWatch {
    /// Counts again on the queue's thread, from what the background check
    /// found: no folder is read here.
    fn refresh(&self) {
        if let Err(error) = self.recount() {
            tracing::warn!("could not check the project folders: {error}");
        }
    }

    fn waits(&self, job: &Job) -> bool {
        self.waits_for_folder(job) || self.waits_archived(job)
    }
}

/// The base folder, project folders and the media move.
pub(crate) struct FolderBook {
    pub(crate) folders: Arc<dyn FolderRepository>,
    pub(crate) disk: Arc<dyn ProjectFolders>,
    pub(crate) places: FolderPlaces,
    pub(crate) watch: Arc<FolderWatch>,
    /// Archived videos and deletions (issue #336).
    pub(crate) removals: Arc<dyn RemovalRepository>,
    /// Where a deleted folder goes.
    pub(crate) trash: Arc<dyn Trash>,
    /// Project packages, and the records a deleted project leaves in its
    /// folder (#342).
    pub(crate) packages: Arc<dyn bardo_domain::ProjectPackages>,
}

impl FolderBook {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        owner: bardo_domain::ProfileId,
        folders: Arc<dyn FolderRepository>,
        disk: Arc<dyn ProjectFolders>,
        places: FolderPlaces,
        projects: Arc<dyn ProjectRepository>,
        channels: Arc<dyn ChannelRepository>,
        removals: Arc<dyn RemovalRepository>,
        trash: Arc<dyn Trash>,
        packages: Arc<dyn bardo_domain::ProjectPackages>,
    ) -> Self {
        let watch = Arc::new(FolderWatch {
            owner,
            data_home: places.data_home.clone(),
            projects,
            channels,
            folders: Arc::clone(&folders),
            removals: Arc::clone(&removals),
            reader: FolderReader::new(Arc::clone(&disk)),
            seen: Mutex::default(),
            stamps: AtomicU64::new(1),
            state: RwLock::default(),
            checking: Mutex::default(),
            by_hand: AtomicBool::new(false),
            ask: Mutex::default(),
            on_change: OnceLock::new(),
        });
        // The first read waits, within the limit: the app opens knowing
        // which folders are there.
        if let Err(error) = watch.probe() {
            tracing::warn!("could not check the project folders: {error}");
        }
        watch.watch_in_background(FOLDER_CHECK_EVERY);
        Self {
            folders,
            disk,
            places,
            watch,
            removals,
            trash,
            packages,
        }
    }
}

/// The base folder as Settings › Storage shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BaseFolder {
    pub path: PathBuf,
    /// The user chose it; otherwise it is the default.
    pub chosen: bool,
    /// The default left Documents because a sync client keeps it in the
    /// cloud.
    pub avoided_sync: bool,
    /// It lies in a folder synced to the cloud.
    pub synced: bool,
}

/// Why *Locate…* refused a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum LocateError {
    /// It holds no `bardo-project.json` that reads.
    #[error("not a project folder")]
    NotAProjectFolder,
    /// Its `bardo-project.json` names another project.
    #[error("another project's folder")]
    OtherProject,
    /// Its `bardo-project.json` names this project of another profile or
    /// data home (a source build's, or another user's).
    #[error("another copy of Bardo's folder")]
    OtherCopy,
    /// It did not answer within `FOLDER_READ_LIMIT` (a slow or hung share).
    #[error("the folder did not answer")]
    NoAnswer,
    #[error("project not found")]
    NotFound,
    #[error("could not save")]
    NotSaved,
}

impl LocateError {
    pub const ALL: [LocateError; 6] = [
        LocateError::NotAProjectFolder,
        LocateError::OtherProject,
        LocateError::OtherCopy,
        LocateError::NoAnswer,
        LocateError::NotFound,
        LocateError::NotSaved,
    ];

    pub fn message(self) -> Text {
        Text::LocateRefused(self)
    }
}

/// Why *Make a new folder here* made none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum NewFolderError {
    /// The project's folder can be reached: nothing to replace.
    #[error("the project's folder is there")]
    NotLost,
    /// The place is so deep the files inside would pass the path limit.
    #[error("too deep")]
    TooDeep,
    /// The folder could not be made there.
    #[error("could not make the folder")]
    NotMade,
    #[error("project not found")]
    NotFound,
    #[error("could not save")]
    NotSaved,
}

impl NewFolderError {
    pub const ALL: [NewFolderError; 5] = [
        NewFolderError::NotLost,
        NewFolderError::TooDeep,
        NewFolderError::NotMade,
        NewFolderError::NotFound,
        NewFolderError::NotSaved,
    ];

    pub fn message(self) -> Text {
        Text::NewFolderRefused(self)
    }
}

/// Locates a project's folder or makes it a new one. Reads the disk, each
/// folder's `bardo-project.json` within `FOLDER_READ_LIMIT`, so the window
/// runs it in the background (#348).
#[derive(Clone)]
pub struct FolderDesk {
    owner: bardo_domain::ProfileId,
    data_home: String,
    projects: Arc<dyn ProjectRepository>,
    folders: Arc<dyn FolderRepository>,
    disk: Arc<dyn ProjectFolders>,
    watch: Arc<FolderWatch>,
}

impl FolderDesk {
    fn project(&self, project: ProjectId) -> Result<Option<Project>, RepositoryError> {
        Ok(self
            .projects
            .project(project)?
            .filter(|found| found.owner == self.owner))
    }

    /// Points `project` at `folder`, found again after it moved, once its
    /// `bardo-project.json` names this project of this profile and data
    /// home.
    pub fn locate(&self, project: ProjectId, folder: &Path) -> Result<(), LocateError> {
        let found = self
            .project(project)
            .map_err(|_| LocateError::NotSaved)?
            .ok_or(LocateError::NotFound)?;
        // The file itself may be what the user picked.
        let folder = match folder.file_name() {
            Some(name) if name == PROJECT_MANIFEST => folder.parent().unwrap_or(folder),
            _ => folder,
        };
        let manifest = match self.watch.reader.read_one(folder) {
            FolderRead::Answered(manifest) => manifest.ok_or(LocateError::NotAProjectFolder)?,
            FolderRead::TimedOut => return Err(LocateError::NoAnswer),
        };
        if manifest.project != found.id {
            return Err(LocateError::OtherProject);
        }
        if !manifest.names(found.id, self.owner, &self.data_home) {
            return Err(LocateError::OtherCopy);
        }
        self.folders
            .set_project_folder(found.id, folder)
            .map_err(|_| LocateError::NotSaved)?;
        tracing::info!("located a project's folder");
        self.watch.found(found.id, folder);
        Ok(())
    }

    /// Gives `project`, whose folder cannot be reached and is gone for
    /// good (a dead drive, a backup restored without its media), a new
    /// empty folder in `place`, named for it, with a new
    /// `bardo-project.json`: its jobs start again, and what its videos had
    /// in the old folder is drawn or made again when asked. The old
    /// folder, if it ever comes back, can still be located.
    pub fn make_new(&self, project: ProjectId, place: &Path) -> Result<PathBuf, NewFolderError> {
        let found = self
            .project(project)
            .map_err(|_| NewFolderError::NotSaved)?
            .ok_or(NewFolderError::NotFound)?;
        // Read again, within the limit: a drive plugged back in since the
        // last check keeps its folder.
        if self.watch.reaches_now(found.id) {
            return Err(NewFolderError::NotLost);
        }
        let recorded: Vec<PathBuf> = self
            .projects
            .projects(self.owner)
            .map_err(|_| NewFolderError::NotSaved)?
            .into_iter()
            .filter_map(|project| project.folder)
            .collect();
        let namer = FolderNamer {
            place: place.to_path_buf(),
            recorded,
            disk: Arc::clone(&self.disk),
        };
        let folder = namer.name(found.name(), found.id);
        if !leaves_room(&folder) {
            return Err(NewFolderError::TooDeep);
        }
        let manifest = ProjectManifest {
            project: found.id,
            name: found.name().to_owned(),
            profile: self.owner,
            data_home: self.data_home.clone(),
        };
        self.disk.create(&folder, &manifest).map_err(|error| {
            tracing::warn!("could not make the project's new folder: {error}");
            NewFolderError::NotMade
        })?;
        self.folders
            .set_project_folder(found.id, &folder)
            .map_err(|_| NewFolderError::NotSaved)?;
        self.watch.found(found.id, &folder);
        tracing::info!("made a new folder for a project whose folder is lost");
        Ok(folder)
    }
}

/// Names a new project's folder in a place: its name made safe, with its
/// short id added when the name is taken on the disk or by another
/// project. Reads the disk, so it is asked away from the window's thread.
#[derive(Clone)]
pub struct FolderNamer {
    place: PathBuf,
    recorded: Vec<PathBuf>,
    disk: Arc<dyn ProjectFolders>,
}

impl FolderNamer {
    /// The folder a project called `name`, of id `project`, gets.
    pub fn name(&self, name: &str, project: ProjectId) -> PathBuf {
        let name = project_folder_name(name, project, |name| {
            let path = self.place.join(name);
            self.recorded.contains(&path) || self.disk.exists(&path)
        });
        self.place.join(name)
    }
}

impl Bardo {
    /// The bytes free on the drive that holds `folder`, when it can be told.
    pub(crate) fn free_space(&self, folder: &Path) -> Option<u64> {
        self.folder_book.disk.free_space(folder)
    }

    /// Where new projects' folders go.
    pub fn base_folder(&self) -> BaseFolder {
        let book = &self.folder_book;
        let chosen = book
            .folders
            .base_folder(self.profile.id)
            .unwrap_or_else(|error| {
                tracing::warn!("could not read the base folder: {error}");
                None
            });
        let default = book.places.default_base();
        let path = chosen.clone().unwrap_or_else(|| default.path.clone());
        BaseFolder {
            synced: book.places.is_synced(&path),
            avoided_sync: chosen.is_none() && default.avoided_sync,
            chosen: chosen.is_some(),
            path,
        }
    }

    /// Chooses where new projects' folders go; `None` goes back to the
    /// default. Projects made before keep their folders.
    pub fn set_base_folder(&self, folder: Option<PathBuf>) -> Result<(), AppError> {
        Ok(self
            .folder_book
            .folders
            .set_base_folder(self.profile.id, folder.as_deref())?)
    }

    /// The folder a new project called `name` gets in `place` (the base
    /// folder when `None`): its name made safe, with its short id added when
    /// the name is taken. `project` is the id the project will have.
    ///
    /// Reads the disk: off the window's thread, use `folder_namer`.
    pub fn new_project_folder(
        &self,
        name: &str,
        project: ProjectId,
        place: Option<&Path>,
    ) -> PathBuf {
        self.folder_namer(place).name(name, project)
    }

    /// What names a new project's folder in `place` (the base folder when
    /// `None`), to be asked away from the window's thread: it reads the
    /// disk for a name already taken (#348).
    pub fn folder_namer(&self, place: Option<&Path>) -> FolderNamer {
        let place = place.map_or_else(|| self.base_folder().path, Path::to_path_buf);
        let recorded: Vec<PathBuf> = self
            .projects
            .projects(self.profile.id)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|project| project.folder)
            .collect();
        FolderNamer {
            place,
            recorded,
            disk: Arc::clone(&self.folder_book.disk),
        }
    }

    /// Makes `project`'s folder in `place` (the base folder when `None`)
    /// and points the project at it, before it is saved.
    pub(crate) fn make_project_folder(
        &self,
        project: &mut Project,
        place: Option<&Path>,
    ) -> Result<(), ProjectError> {
        let folder = self.new_project_folder(project.name(), project.id, place);
        if !leaves_room(&folder) {
            return Err(ProjectError::FolderTooDeep);
        }
        let manifest = ProjectManifest {
            project: project.id,
            name: project.name().to_owned(),
            profile: self.profile.id,
            data_home: self.folder_book.places.data_home.clone(),
        };
        self.folder_book
            .disk
            .create(&folder, &manifest)
            .map_err(|error| {
                tracing::warn!("could not make the project's folder: {error}");
                ProjectError::FolderNotMade
            })?;
        self.folder_book.watch.found(project.id, &folder);
        project.folder = Some(folder);
        Ok(())
    }

    /// Gives each project without a folder one under the base folder, and
    /// queues the move of media that is not in its project's folder: the
    /// move queued or under way, if any. Runs as the app opens; what fails
    /// is tried again at the next start.
    pub fn prepare_folders(&self) -> Option<JobId> {
        let projects = match self.projects.projects(self.profile.id) {
            Ok(projects) => projects,
            Err(error) => {
                tracing::warn!("could not read the projects: {error}");
                return None;
            }
        };
        for mut project in projects.into_iter().filter(|p| p.folder.is_none()) {
            if self.make_project_folder(&mut project, None).is_err() {
                continue;
            }
            if let Some(folder) = &project.folder
                && let Err(error) = self
                    .folder_book
                    .folders
                    .set_project_folder(project.id, folder)
            {
                tracing::warn!("could not record the project's folder: {error}");
            }
        }
        self.check_folders();
        self.queue_media_move()
    }

    /// Queues the media move when a video's media is not in its project's
    /// folder and no move is queued or running: the move queued or under
    /// way, if any.
    pub(crate) fn queue_media_move(&self) -> Option<JobId> {
        if self.role != RunnerRole::App {
            return None;
        }
        // Only media that can go somewhere now: its project has a folder
        // and both ends are reachable. Else the move would hold the
        // database for nothing.
        let unreachable = self.folder_book.watch.waiting();
        let waiting = match self.folder_book.folders.videos_to_move(self.profile.id) {
            Ok(videos) => videos.iter().any(|video| {
                !unreachable.contains(&video.to)
                    && video
                        .from
                        .as_ref()
                        .is_none_or(|from| !unreachable.contains(&from.project))
                    && self.project_folder(video.to).is_some()
            }),
            Err(error) => {
                tracing::warn!("could not read where the media is: {error}");
                return None;
            }
        };
        // A move queued reads what to move when it starts. One under way
        // read it already: media that has to move since (a channel moved
        // meanwhile) waits for another move, queued behind it (#348).
        let active = self.media_move().filter(|job| job.state().is_active());
        if let Some(job) = &active
            && (job.state() == bardo_domain::JobState::Queued || !waiting)
        {
            return Some(job.id());
        }
        if !waiting {
            return None;
        }
        let job = Job::new(self.profile.id, JobKind::MoveMedia, "{}");
        match self.jobs.enqueue(job) {
            Ok(id) => {
                tracing::info!("moving media into the project folders");
                Some(id)
            }
            Err(error) => {
                tracing::warn!("could not queue the media move: {error}");
                None
            }
        }
    }

    /// The newest media move.
    pub fn media_move(&self) -> Option<Job> {
        self.jobs()
            .into_iter()
            .rfind(|job| job.kind() == JobKind::MoveMedia)
    }

    /// Counts again what waits for a folder or an archived project, and
    /// asks for the project folders to be read again in the background:
    /// the jobs that waited for a folder that is back start once it is
    /// read. Reads no folder on this thread, so the window may call it.
    pub fn check_folders(&self) {
        let watch = &self.folder_book.watch;
        match watch.recount() {
            Ok(true) => self.jobs.wake(),
            Ok(false) => {}
            Err(error) => tracing::warn!("could not check the project folders: {error}"),
        }
        watch.ask();
    }

    /// Reads every project folder again on this thread, each within
    /// `FOLDER_READ_LIMIT`, and starts the jobs that waited for one that
    /// is back. Not for the window's thread.
    pub fn check_folders_now(&self) {
        match self.folder_book.watch.probe() {
            Ok(true) => self.jobs.wake(),
            Ok(false) => {}
            Err(error) => tracing::warn!("could not check the project folders: {error}"),
        }
    }

    /// From now on the project folders are read only by
    /// [`Self::check_folders_now`], which this calls, and each has `limit`
    /// to answer. For tests: on a busy machine a folder answers late, and
    /// would be lost and found again while a test looks at the screen.
    pub fn check_folders_by_hand(&self, limit: Duration) {
        let watch = &self.folder_book.watch;
        watch.by_hand.store(true, Ordering::Relaxed);
        watch.reader.set_limit(limit);
        self.check_folders_now();
    }

    /// The projects whose folder cannot be reached, as of the last check.
    pub fn unreachable_projects(&self) -> HashSet<ProjectId> {
        self.folder_book.watch.unreachable()
    }

    /// Whether `job` waits for its project's folder.
    pub fn waits_for_folder(&self, job: &Job) -> bool {
        job.state() == bardo_domain::JobState::Queued
            && self.folder_book.watch.waits_for_folder(job)
    }

    /// Whether `job` waits because its project or video is archived.
    pub fn waits_archived(&self, job: &Job) -> bool {
        job.state() == bardo_domain::JobState::Queued && self.folder_book.watch.waits_archived(job)
    }

    /// The project's folder, for *Show folder*.
    pub fn project_folder(&self, project: ProjectId) -> Option<PathBuf> {
        self.projects.project(project).ok().flatten()?.folder
    }

    /// The folder of a video's media, for *Show folder*: in its project's
    /// folder, or the old projects folder before the move.
    pub fn video_folder(&self, video: VideoProjectId) -> PathBuf {
        let folders = &self.folder_book.folders;
        let found = folders.video_folder(video).and_then(|folder| {
            match folder.and_then(|folder| folder.path()) {
                Some(path) => Ok(Some(path)),
                // A loose video's (#341).
                None => folders.loose_folder(video),
            }
        });
        match found {
            Ok(found) => found,
            Err(error) => {
                tracing::warn!("could not read where the video's media is: {error}");
                None
            }
        }
        .unwrap_or_else(|| self.folder_book.places.old_media.join(video.to_string()))
    }

    /// What locates a project's folder or makes it a new one, to be run
    /// away from the window's thread: both read the disk (#348). Call
    /// `folders_changed` on the app once it is done.
    pub fn folder_desk(&self) -> FolderDesk {
        let book = &self.folder_book;
        FolderDesk {
            owner: self.profile.id,
            data_home: book.places.data_home.clone(),
            projects: Arc::clone(&self.projects),
            folders: Arc::clone(&book.folders),
            disk: Arc::clone(&book.disk),
            watch: Arc::clone(&book.watch),
        }
    }

    /// After `FolderDesk` located or made a folder: counts again what
    /// waits, and moves media that can go into it now.
    pub fn folders_changed(&self) {
        self.check_folders();
        let _ = self.queue_media_move();
    }

    /// Points `project` at `folder`, found again after it moved, once its
    /// `bardo-project.json` names this project of this profile and data
    /// home. Reads the disk: the window runs `folder_desk` instead.
    pub fn locate_project_folder(
        &self,
        project: ProjectId,
        folder: &Path,
    ) -> Result<(), LocateError> {
        let located = self.folder_desk().locate(project, folder);
        self.folders_changed();
        located
    }

    /// Gives `project`, whose folder is gone for good, a new empty folder
    /// in `place` (`FolderDesk::make_new`). Reads the disk: the window runs
    /// `folder_desk` instead.
    pub fn make_new_project_folder(
        &self,
        project: ProjectId,
        place: &Path,
    ) -> Result<PathBuf, NewFolderError> {
        let made = self.folder_desk().make_new(project, place);
        self.folders_changed();
        made
    }

    /// The media move's handler.
    pub(crate) fn move_media_handler(
        owner: bardo_domain::ProfileId,
        book: &FolderBook,
        projects: Arc<dyn ProjectRepository>,
        jobs: Arc<dyn JobRepository>,
        tick: Duration,
    ) -> MoveMediaHandler {
        MoveMediaHandler {
            owner,
            folders: Arc::clone(&book.folders),
            disk: Arc::clone(&book.disk),
            old_media: book.places.old_media.clone(),
            data_home: book.places.data_home.clone(),
            projects,
            jobs,
            tick,
        }
    }
}

/// Moves each video's media into its project's folder
/// (`JobKind::MoveMedia`).
pub(crate) struct MoveMediaHandler {
    owner: bardo_domain::ProfileId,
    folders: Arc<dyn FolderRepository>,
    disk: Arc<dyn ProjectFolders>,
    old_media: PathBuf,
    data_home: String,
    projects: Arc<dyn ProjectRepository>,
    jobs: Arc<dyn JobRepository>,
    /// How often it renews the hold and looks whether what runs ended.
    tick: Duration,
}

fn unexpected(error: impl std::fmt::Display) -> JobFailure {
    JobFailure::unexpected(error.to_string())
}

impl JobHandler for MoveMediaHandler {
    fn run(&self, _payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let cx = &*cx;
        // Other jobs end before the hold is taken, so a long render does
        // not keep every other job from starting meanwhile.
        loop {
            if !self.others_running(cx)? {
                break;
            }
            if !cx.sleep(self.tick) {
                return Ok(());
            }
        }
        self.renew_hold()?;
        let moved = self.wait_for_others(cx).and_then(|free| match free {
            true => self.move_all(cx),
            false => Ok(()),
        });
        if let Err(error) = self.jobs.release_hold() {
            tracing::warn!("could not release the database hold: {error}");
        }
        moved
    }
}

impl MoveMediaHandler {
    fn renew_hold(&self) -> Result<(), JobFailure> {
        let now = bardo_domain::now();
        match self.jobs.hold(now, now + MOVE_HOLD) {
            Ok(true) => Ok(()),
            Ok(false) => Err(unexpected("another Bardo holds the database")),
            Err(error) => Err(unexpected(error)),
        }
    }

    /// Whether another job of this profile runs. A move queued after this
    /// one (behind it, for media that has to move since) waits for this
    /// one and is not waited for: two moves never wait on each other.
    fn others_running(&self, cx: &JobContext) -> Result<bool, JobFailure> {
        let jobs = self.jobs.list(self.owner).map_err(unexpected)?;
        // Oldest first.
        let mine = jobs.iter().position(|job| job.id() == cx.id());
        Ok(jobs.iter().enumerate().any(|(at, job)| {
            let behind = job.kind() == JobKind::MoveMedia && mine.is_some_and(|mine| at > mine);
            job.id() != cx.id() && job.state() == bardo_domain::JobState::Running && !behind
        }))
    }

    /// Waits, under the hold, until no other job runs and the background
    /// agent stopped. False when told to stop.
    fn wait_for_others(&self, cx: &JobContext) -> Result<bool, JobFailure> {
        // Free twice in a row, a tick apart: a job whose start was decided
        // just before the hold was taken has saved itself running by then.
        let mut free_once = false;
        loop {
            self.renew_hold()?;
            let now = bardo_domain::now();
            let running = self.others_running(cx)?;
            let agent = self
                .jobs
                .runners(now.checked_sub(RUNNER_ALIVE).unwrap_or(now))
                .map_err(unexpected)?
                .iter()
                .any(|runner| runner.role == RunnerRole::Agent);
            if !running && !agent {
                if free_once {
                    return Ok(true);
                }
                free_once = true;
            } else {
                free_once = false;
            }
            if !cx.sleep(self.tick) {
                return Ok(false);
            }
        }
    }

    /// The project's folder, when it is there and names the project.
    fn reachable(&self, project: ProjectId) -> Result<Option<PathBuf>, JobFailure> {
        let Some(project) = self.projects.project(project).map_err(unexpected)? else {
            return Ok(None);
        };
        Ok(project.folder.filter(|folder| {
            self.disk
                .manifest(folder)
                .is_some_and(|manifest| manifest.names(project.id, self.owner, &self.data_home))
        }))
    }

    fn move_all(&self, cx: &JobContext) -> Result<(), JobFailure> {
        let videos = self
            .folders
            .videos_to_move(self.owner)
            .map_err(unexpected)?;
        let total = videos.len().max(1) as u64;
        let mut renewed = bardo_domain::now();
        let mut failed: Vec<String> = Vec::new();
        for (index, video) in videos.iter().enumerate() {
            if cx.should_stop() {
                return Ok(());
            }
            let index = index as u64;
            // A folder that cannot be reached waits for the next move.
            let Some(target) = self.reachable(video.to)? else {
                continue;
            };
            let from = match &video.from {
                None => match &video.from_loose {
                    Some(loose) => loose.clone(),
                    None => self.old_media.join(video.video.to_string()),
                },
                Some(from) => match self.reachable(from.project)? {
                    Some(folder) => folder.join(VIDEOS_DIR).join(&from.name),
                    None => continue,
                },
            };
            let name = video.folder_name();
            let to = target.join(VIDEOS_DIR).join(&name);
            if from != to {
                let moved = self.disk.move_folder(&from, &to, &mut |done, all| {
                    if renewed.elapsed().unwrap_or_default() >= self.tick
                        && self.renew_hold().is_ok()
                    {
                        renewed = bardo_domain::now();
                    }
                    let within = done.saturating_mul(1000).checked_div(all).unwrap_or(0);
                    let permille = (index * 1000 + within) / total;
                    cx.report_progress(Progress::from_permille(permille.min(999) as u16));
                    !cx.should_stop()
                });
                match moved {
                    Ok(_) => {}
                    Err(FolderMoveError::Stopped) => return Ok(()),
                    Err(error) => {
                        tracing::warn!(video = %video.video, "could not move a video's media: {error}");
                        failed.push(video.title.clone());
                        continue;
                    }
                }
            }
            self.folders
                .set_video_folder(video.video, video.to, &name)
                .map_err(unexpected)?;
            cx.report_progress(Progress::from_permille(
                ((index + 1) * 1000 / total).min(1000) as u16,
            ));
        }
        if failed.is_empty() {
            Ok(())
        } else {
            Err(JobFailure::new(
                JobFailureKind::Files,
                format!("could not move the media of: {}", failed.join(", ")),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Condvar, Mutex};
    use std::time::Instant;
    use std::time::SystemTime;

    use bardo_domain::{
        ChannelDraft, FolderMove, JobState, ProfileId, ProjectColor, ProjectDraft, VideoProject,
    };
    use bardo_storage::{Database, MemoryProjectFolders};

    use super::*;
    use crate::jobs::JobSettings;
    use crate::{Repositories, testing};

    const PATIENCE: Duration = Duration::from_secs(10);

    /// Project folders in memory that can be held inside a move, and that
    /// note whether the database hold was taken whenever a folder moved.
    #[derive(Default)]
    struct Disk {
        inner: MemoryProjectFolders,
        db: Mutex<Option<Arc<Database>>>,
        held_while_moving: Mutex<Vec<bool>>,
        /// While true, a move waits inside, before it copies anything.
        blocked: Mutex<bool>,
        /// While true, reading a `bardo-project.json` hangs, as a network
        /// share that stopped answering does.
        hung: Mutex<bool>,
        /// How many `bardo-project.json` were read.
        reads: std::sync::atomic::AtomicUsize,
        inside: Mutex<bool>,
        changed: Condvar,
    }

    impl Disk {
        fn hang(&self, hung: bool) {
            *self.hung.lock().unwrap() = hung;
            self.changed.notify_all();
        }

        fn reads(&self) -> usize {
            self.reads.load(std::sync::atomic::Ordering::SeqCst)
        }

        fn block(&self, blocked: bool) {
            *self.blocked.lock().unwrap() = blocked;
            self.changed.notify_all();
        }

        fn wait_inside(&self) {
            let deadline = Instant::now() + PATIENCE;
            let mut inside = self.inside.lock().unwrap();
            while !*inside {
                assert!(Instant::now() < deadline, "the move never started");
                inside = self
                    .changed
                    .wait_timeout(inside, Duration::from_millis(10))
                    .unwrap()
                    .0;
            }
        }
    }

    impl ProjectFolders for Disk {
        fn create(&self, folder: &Path, manifest: &ProjectManifest) -> std::io::Result<()> {
            self.inner.create(folder, manifest)
        }

        fn manifest(&self, folder: &Path) -> Option<ProjectManifest> {
            self.reads.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let mut hung = self.hung.lock().unwrap();
            while *hung {
                hung = self.changed.wait(hung).unwrap();
            }
            drop(hung);
            self.inner.manifest(folder)
        }

        fn exists(&self, path: &Path) -> bool {
            self.inner.exists(path)
        }

        fn free_space(&self, path: &Path) -> Option<u64> {
            self.inner.free_space(path)
        }

        fn size(&self, path: &Path) -> std::io::Result<u64> {
            self.inner.size(path)
        }

        fn pack(
            &self,
            videos: &Path,
            archive: &Path,
            progress: &mut dyn FnMut(u64, u64) -> bool,
        ) -> Result<(), FolderMoveError> {
            self.inner.pack(videos, archive, progress)
        }

        fn unpack(
            &self,
            archive: &Path,
            videos: &Path,
            progress: &mut dyn FnMut(u64, u64) -> bool,
        ) -> Result<(), FolderMoveError> {
            self.inner.unpack(archive, videos, progress)
        }

        fn move_folder(
            &self,
            from: &Path,
            to: &Path,
            progress: &mut dyn FnMut(u64, u64) -> bool,
        ) -> Result<FolderMove, FolderMoveError> {
            if let Some(db) = &*self.db.lock().unwrap() {
                let held = JobRepository::holder(&**db, SystemTime::now())
                    .unwrap()
                    .is_some();
                self.held_while_moving.lock().unwrap().push(held);
            }
            *self.inside.lock().unwrap() = true;
            self.changed.notify_all();
            let mut blocked = self.blocked.lock().unwrap();
            while *blocked {
                blocked = self.changed.wait(blocked).unwrap();
            }
            drop(blocked);
            self.inner.move_folder(from, to, progress)
        }
    }

    struct World {
        db: Arc<Database>,
        disk: Arc<Disk>,
    }

    impl World {
        fn new() -> Self {
            let db = Arc::new(Database::open_in_memory().unwrap());
            let disk = Arc::new(Disk::default());
            *disk.db.lock().unwrap() = Some(Arc::clone(&db));
            Self { db, disk }
        }

        fn start(&self) -> Bardo {
            self.start_with(JobSettings::default().max_running)
        }

        fn start_with(&self, max_running: usize) -> Bardo {
            let repositories = Repositories {
                project_folders: Arc::clone(&self.disk) as _,
                ..Repositories::shared(
                    Arc::clone(&self.db),
                    Arc::new(bardo_storage::MemorySecretStore::default()),
                )
            };
            Bardo::start_with(
                repositories,
                testing::providers(),
                Some("en-US"),
                JobSettings {
                    tick: Duration::from_millis(20),
                    max_running,
                    ..JobSettings::default()
                },
            )
            .unwrap()
        }
    }

    fn base() -> PathBuf {
        crate::test_places().default_base().path
    }

    fn draft(name: &str) -> ProjectDraft {
        ProjectDraft {
            name: name.into(),
            color: ProjectColor::Teal,
        }
    }

    fn video(app: &Bardo, channel: ChannelId) -> VideoProject {
        let mut theme = bardo_domain::Theme::suggested(
            app.profile().id,
            channel,
            bardo_domain::Niche::new("space history").unwrap(),
            bardo_domain::ThemeIdea::new("Apollo", "The last signal.").unwrap(),
            SystemTime::now(),
            0,
            None,
        );
        app.themes
            .save_themes(std::slice::from_ref(&theme))
            .unwrap();
        let video = theme.approve(SystemTime::now()).unwrap();
        app.themes.start_project(&theme, &video).unwrap();
        video
    }

    fn channel(app: &Bardo, name: &str) -> bardo_domain::Channel {
        app.create_channel(ChannelDraft {
            name: name.into(),
            ..ChannelDraft::default()
        })
        .unwrap()
    }

    fn wait_for(app: &Bardo, what: &str, matches: impl Fn(&Bardo) -> bool) {
        let deadline = Instant::now() + PATIENCE;
        while !matches(app) {
            assert!(Instant::now() < deadline, "never: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn the_move(app: &Bardo) -> Job {
        app.media_move().expect("a media move")
    }

    /// A channel and a video made while the project could have no folder
    /// (the base folder was too deep), as before project folders.
    fn legacy_video(world: &World) -> (VideoProject, ProjectId) {
        let app = world.start();
        app.set_base_folder(Some(PathBuf::from(format!("/{}", "deep/".repeat(40)))))
            .unwrap();
        let channel = channel(&app, "Space EN");
        let video = video(&app, channel.id);
        assert_eq!(app.project_folder(channel.project), None);
        app.set_base_folder(None).unwrap();
        world.disk.inner.put(
            &crate::test_places().old_media.join(video.id.to_string()),
            &["script.json", "render-1.mp4"],
        );
        (video, channel.project)
    }

    #[test]
    fn a_new_project_gets_its_folder_named_for_it_with_its_manifest() {
        let world = World::new();
        let app = world.start();
        let project = app
            .create_project(draft("Space: the <final> one."))
            .unwrap();
        let folder = base().join("Space_ the _final_ one_");
        assert_eq!(project.folder.as_ref(), Some(&folder));
        assert_eq!(app.project_folder(project.id), Some(folder.clone()));
        assert!(world.disk.exists(&folder.join(VIDEOS_DIR)));
        assert!(world.disk.exists(&folder.join(bardo_domain::WORLD_DIR)));
        let manifest = world.disk.manifest(&folder).unwrap();
        assert!(manifest.names(project.id, app.profile().id, "Bardo"));
        assert_eq!(manifest.name, "Space: the <final> one.");

        // Renaming never moves it.
        let mut renamed = project.clone();
        renamed.details = bardo_domain::ProjectDetails::validate(draft("Sea")).unwrap();
        app.projects.save_project(&renamed).unwrap();
        assert_eq!(app.project_folder(project.id), Some(folder));
    }

    #[test]
    fn a_taken_folder_name_gets_the_short_id_and_a_deep_place_is_refused() {
        let world = World::new();
        let app = world.start();
        world.disk.inner.put(&base().join("Space"), &[]);
        let project = app.create_project(draft("Space")).unwrap();
        let short = bardo_domain::short_id(project.id.as_uuid());
        assert_eq!(project.folder, Some(base().join(format!("Space-{short}"))));

        let deep = PathBuf::from(format!("/{}", "deep/".repeat(40)));
        let refused = app.create_project_in(draft("Sea"), ProjectId::new(), Some(&deep));
        assert!(matches!(refused, Err(ProjectError::FolderTooDeep)));
        assert!(app.projects().unwrap().iter().all(|p| p.name() != "Sea"));

        let place = PathBuf::from("/media/Other");
        let id = ProjectId::new();
        assert_eq!(
            app.new_project_folder("Sea", id, Some(&place)),
            place.join("Sea")
        );
        let sea = app
            .create_project_in(draft("Sea"), id, Some(&place))
            .unwrap();
        assert_eq!(sea.id, id);
        assert_eq!(sea.folder, Some(place.join("Sea")));
    }

    #[test]
    fn the_base_folder_is_the_default_until_chosen_and_says_when_synced() {
        let world = World::new();
        let app = world.start();
        let shown = app.base_folder();
        assert_eq!(shown.path, base());
        assert!(!shown.chosen && !shown.avoided_sync && !shown.synced);
        app.set_base_folder(Some(PathBuf::from("/media/Bardo")))
            .unwrap();
        let shown = app.base_folder();
        assert_eq!(shown.path, PathBuf::from("/media/Bardo"));
        assert!(shown.chosen);
        assert_eq!(
            app.create_project(draft("Space")).unwrap().folder,
            Some(PathBuf::from("/media/Bardo/Space"))
        );
    }

    #[test]
    fn old_media_moves_into_the_video_folder_holding_the_runner_throughout() {
        let world = World::new();
        let (video, project) = legacy_video(&world);
        let old = crate::test_places().old_media.join(video.id.to_string());
        world.disk.block(true);

        let app = world.start();
        let folder = app.project_folder(project).expect("given at start");
        assert!(world.disk.manifest(&folder).is_some());
        world.disk.wait_inside();
        // Nothing else starts while the media moves.
        let other = app
            .start_test_job(crate::jobs::TestJob {
                steps: 1,
                step: Duration::from_millis(1),
                fail_at_step: None,
            })
            .unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let waiting = app.jobs().into_iter().find(|j| j.id() == other).unwrap();
        assert_eq!(waiting.state(), JobState::Queued);
        world.disk.block(false);

        wait_for(&app, "the move ends", |app| {
            the_move(app).state() == JobState::Done
        });
        let to = folder
            .join(VIDEOS_DIR)
            .join(bardo_domain::video_folder_name("Apollo", video.id));
        assert_eq!(
            world.disk.inner.files(&to),
            Some(vec!["script.json".to_owned(), "render-1.mp4".to_owned()])
        );
        assert_eq!(world.disk.inner.files(&old), None);
        assert_eq!(app.video_folder(video.id), to);
        assert_eq!(world.disk.held_while_moving.lock().unwrap().clone(), [true]);
        wait_for(&app, "the hold is released", |_| {
            JobRepository::holder(&*world.db, SystemTime::now())
                .unwrap()
                .is_none()
        });
        wait_for(&app, "the other job runs", |app| {
            app.jobs()
                .iter()
                .any(|j| j.id() == other && j.state() == JobState::Done)
        });
        // Nothing is left to move: no move is queued at the next start.
        drop(app);
        let app = world.start();
        assert!(the_move(&app).state() == JobState::Done);
    }

    #[test]
    fn a_cancelled_move_keeps_the_media_where_it_was_and_resumes() {
        let world = World::new();
        let (video, _) = legacy_video(&world);
        let old = crate::test_places().old_media.join(video.id.to_string());
        world.disk.block(true);
        let app = world.start();
        world.disk.wait_inside();
        let id = the_move(&app).id();
        app.cancel_job(id).unwrap();
        world.disk.block(false);
        wait_for(&app, "the move stops and lets go", |app| {
            the_move(app).state() == JobState::Cancelled
                && JobRepository::holder(&*world.db, SystemTime::now())
                    .unwrap()
                    .is_none()
        });
        assert_eq!(world.disk.inner.files(&old).map(|f| f.len()), Some(2));
        assert_eq!(app.video_folder(video.id), old);

        app.retry_job(id).unwrap();
        wait_for(&app, "the move ends", |app| {
            the_move(app).state() == JobState::Done
        });
        assert_eq!(world.disk.inner.files(&old), None);
        assert_ne!(app.video_folder(video.id), old);
    }

    #[test]
    fn a_moved_channel_s_media_follows_it_into_the_new_project_folder() {
        let world = World::new();
        let app = world.start();
        let channel = channel(&app, "Space EN");
        let video = video(&app, channel.id);
        let from = app.video_folder(video.id);
        assert!(from.starts_with(app.project_folder(channel.project).unwrap()));
        world.disk.inner.put(&from, &["script.json"]);
        let sea = app.create_project(draft("Sea")).unwrap();
        app.move_channel(channel.id, sea.id).unwrap();
        wait_for(&app, "the move ends", |app| {
            the_move(app).state() == JobState::Done
        });
        let to = sea
            .folder
            .unwrap()
            .join(VIDEOS_DIR)
            .join(from.file_name().unwrap());
        assert_eq!(app.video_folder(video.id), to);
        assert_eq!(
            world.disk.inner.files(&to),
            Some(vec!["script.json".to_owned()])
        );
    }

    #[test]
    fn jobs_of_a_project_whose_folder_is_gone_wait_until_it_is_located() {
        let world = World::new();
        let app = world.start();
        let channel = channel(&app, "Space EN");
        let video = video(&app, channel.id);
        let folder = app.project_folder(channel.project).unwrap();
        let manifest = world.disk.manifest(&folder).unwrap();
        world.disk.inner.remove(&folder);
        app.check_folders_now();
        assert!(app.unreachable_projects().contains(&channel.project));

        let job = Job::new(
            app.profile().id,
            JobKind::Countdown,
            format!(r#"{{"project":"{}","steps":1,"step_ms":1}}"#, video.id),
        );
        let id = app.jobs.enqueue(job).unwrap();
        std::thread::sleep(Duration::from_millis(150));
        let waiting = app.jobs().into_iter().find(|j| j.id() == id).unwrap();
        assert_eq!(waiting.state(), JobState::Queued);
        assert!(app.waits_for_folder(&waiting));

        // Found elsewhere: only the folder that names it is taken.
        let moved = PathBuf::from("/media/Space");
        let other_project = ProjectManifest {
            project: ProjectId::new(),
            ..manifest.clone()
        };
        world.disk.inner.put_manifest(&moved, other_project);
        assert_eq!(
            app.locate_project_folder(channel.project, &moved),
            Err(LocateError::OtherProject)
        );
        let source_build = ProjectManifest {
            data_home: "Bardo Dev".into(),
            ..manifest.clone()
        };
        world.disk.inner.put_manifest(&moved, source_build);
        assert_eq!(
            app.locate_project_folder(channel.project, &moved),
            Err(LocateError::OtherCopy)
        );
        let other_profile = ProjectManifest {
            profile: ProfileId::new(),
            ..manifest.clone()
        };
        world.disk.inner.put_manifest(&moved, other_profile);
        assert_eq!(
            app.locate_project_folder(channel.project, &moved),
            Err(LocateError::OtherCopy)
        );
        assert_eq!(
            app.locate_project_folder(channel.project, Path::new("/media/Empty")),
            Err(LocateError::NotAProjectFolder)
        );
        world.disk.inner.put_manifest(&moved, manifest);
        app.locate_project_folder(channel.project, &moved.join(PROJECT_MANIFEST))
            .unwrap();
        assert_eq!(app.project_folder(channel.project), Some(moved.clone()));
        assert!(app.unreachable_projects().is_empty());
        assert!(app.video_folder(video.id).starts_with(&moved));
        wait_for(&app, "the job runs", |app| {
            app.jobs()
                .iter()
                .any(|j| j.id() == id && j.state() == JobState::Done)
        });
    }

    /// A job of `kind` naming `payload`, queued for `origin`.
    fn queued_for(origin: ProjectId, payload: String) -> Job {
        let job = Job::new(ProfileId::new(), JobKind::Countdown, payload);
        let mut record = bardo_domain::JobRecord::from(&job);
        record.origin.project = Some(origin);
        Job::restore(record).unwrap()
    }

    #[test]
    fn a_job_waits_on_the_project_its_channel_is_in_now_not_the_one_it_was_queued_for() {
        let (lost, moved_to) = (ProjectId::new(), ProjectId::new());
        let (channel, video) = (ChannelId::new(), VideoProjectId::new());
        let held = Held {
            projects: HashSet::from([lost]),
            videos: HashSet::new(),
            channels: HashSet::new(),
        };
        // Queued in the lost project; its channel and video moved since.
        let for_channel = queued_for(lost, format!(r#"{{"channel":"{channel}"}}"#));
        let for_video = queued_for(lost, format!(r#"{{"project":"{video}"}}"#));
        assert!(!held.holds(&for_channel));
        assert!(!held.holds(&for_video));
        // Naming nothing, it goes by the project it was queued for.
        assert!(held.holds(&queued_for(lost, "{}".into())));
        assert!(!held.holds(&queued_for(moved_to, "{}".into())));
        // Queued elsewhere, its channel or video now in the lost project.
        let now_lost = Held {
            channels: HashSet::from([channel]),
            videos: HashSet::from([video]),
            ..held
        };
        assert!(now_lost.holds(&queued_for(
            moved_to,
            format!(r#"{{"channel":"{channel}"}}"#)
        )));
        assert!(now_lost.holds(&queued_for(moved_to, format!(r#"{{"project":"{video}"}}"#))));
    }

    #[test]
    fn a_retried_job_of_a_channel_moved_out_of_a_lost_project_runs_in_its_new_one() {
        let world = World::new();
        let app = world.start();
        let channel = channel(&app, "Space EN");
        let lost = channel.project;
        let sea = app.create_project(draft("Sea")).unwrap();
        // Queued while the channel was in the project now lost, it fails
        // (its payload is no test job's).
        let job = Job::new(
            app.profile().id,
            JobKind::Countdown,
            format!(r#"{{"channel":"{}"}}"#, channel.id),
        );
        let id = app.jobs.enqueue(job).unwrap();
        let failed = |app: &Bardo| {
            app.jobs()
                .into_iter()
                .find(|j| j.id() == id && j.state() == JobState::Failed)
        };
        wait_for(&app, "the job fails", |app| failed(app).is_some());
        assert_eq!(failed(&app).unwrap().origin().project, Some(lost));
        let attempts = failed(&app).unwrap().attempts();
        app.move_channel(channel.id, sea.id).unwrap();
        world.disk.inner.remove(&app.project_folder(lost).unwrap());
        app.check_folders_now();
        assert!(app.unreachable_projects().contains(&lost));
        // Retried, it goes by the channel's project now, which is there.
        app.retry_job(id).unwrap();
        let mut retried = app.jobs().into_iter().find(|j| j.id() == id).unwrap();
        retried.retry().ok();
        assert!(!app.waits_for_folder(&retried));
        wait_for(&app, "the retry runs", |app| failed(app).is_some());
        let _ = attempts;
    }

    #[test]
    fn a_lost_project_gets_a_new_empty_folder_and_its_jobs_start_again() {
        let world = World::new();
        let app = world.start();
        let channel = channel(&app, "Space EN");
        let video = video(&app, channel.id);
        let old = app.project_folder(channel.project).unwrap();
        let manifest = world.disk.manifest(&old).unwrap();
        // While the folder is there, there is nothing to replace.
        let place = PathBuf::from("/media/New drive");
        assert_eq!(
            app.make_new_project_folder(channel.project, &place),
            Err(NewFolderError::NotLost)
        );
        world.disk.inner.remove(&old);
        app.check_folders_now();
        let job = Job::new(
            app.profile().id,
            JobKind::Countdown,
            format!(r#"{{"project":"{}","steps":1,"step_ms":1}}"#, video.id),
        );
        let id = app.jobs.enqueue(job).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        let waiting = app.jobs().into_iter().find(|j| j.id() == id).unwrap();
        assert!(app.waits_for_folder(&waiting));

        let deep = PathBuf::from(format!("/{}", "deep/".repeat(40)));
        assert_eq!(
            app.make_new_project_folder(channel.project, &deep),
            Err(NewFolderError::TooDeep)
        );
        assert_eq!(
            app.make_new_project_folder(ProjectId::new(), &place),
            Err(NewFolderError::NotFound)
        );
        let made = app
            .make_new_project_folder(channel.project, &place)
            .unwrap();
        assert_eq!(made, place.join("Space EN"));
        assert_eq!(app.project_folder(channel.project), Some(made.clone()));
        let new = world.disk.manifest(&made).unwrap();
        assert!(new.names(channel.project, app.profile().id, "Bardo"));
        assert!(world.disk.exists(&made.join(VIDEOS_DIR)));
        assert!(app.unreachable_projects().is_empty());
        assert!(app.video_folder(video.id).starts_with(&made));
        wait_for(&app, "the job runs", |app| {
            app.jobs()
                .iter()
                .any(|j| j.id() == id && j.state() == JobState::Done)
        });
        // The old folder, back after all, is still taken by Locate….
        world.disk.inner.put_manifest(&old, manifest);
        app.locate_project_folder(channel.project, &old).unwrap();
        assert_eq!(app.project_folder(channel.project), Some(old));
    }

    #[test]
    fn a_folder_that_hangs_holds_neither_the_window_nor_the_queue_and_counts_as_lost() {
        let world = World::new();
        let app = world.start();
        let project = app.create_project(draft("Space")).unwrap();
        app.folder_book
            .watch
            .reader
            .set_limit(Duration::from_millis(100));
        world.disk.hang(true);
        // The window asks: it returns at once, the folder read elsewhere.
        let asked = Instant::now();
        app.check_folders();
        assert!(asked.elapsed() < Duration::from_millis(50));
        // Read here, it answers within the limit: unreachable.
        let read = Instant::now();
        app.check_folders_now();
        assert!(read.elapsed() < Duration::from_secs(2));
        assert!(app.unreachable_projects().contains(&project.id));
        // A folder still hanging is not read again, so no thread piles up.
        let reads = world.disk.reads();
        app.check_folders_now();
        app.check_folders_now();
        assert_eq!(world.disk.reads(), reads);
        // The queue counts from what was found: it reads no folder.
        JobGate::refresh(&*app.folder_book.watch);
        assert_eq!(world.disk.reads(), reads);
        // The share answers again: the folder is back once read.
        world.disk.hang(false);
        wait_for(&app, "the hung reads end", |app| {
            app.folder_book.watch.reader.reading().is_empty()
        });
        app.check_folders_now();
        assert!(app.unreachable_projects().is_empty());
    }

    #[test]
    fn the_folders_are_read_again_in_the_background_when_the_app_asks() {
        let world = World::new();
        let app = world.start();
        let project = app.create_project(draft("Space")).unwrap();
        let folder = project.folder.clone().unwrap();
        let manifest = world.disk.manifest(&folder).unwrap();
        world.disk.inner.remove(&folder);
        app.check_folders();
        wait_for(&app, "the folder is found lost", |app| {
            app.unreachable_projects().contains(&project.id)
        });
        world.disk.inner.put_manifest(&folder, manifest);
        app.check_folders();
        wait_for(&app, "the folder is found back", |app| {
            app.unreachable_projects().is_empty()
        });
    }

    #[test]
    fn a_channel_moved_while_media_moves_gets_a_move_queued_behind_it() {
        let world = World::new();
        let (_, _) = legacy_video(&world);
        world.disk.block(true);
        let app = world.start();
        world.disk.wait_inside();
        let first = the_move(&app).id();
        let channel = channel(&app, "Ocean EN");
        let video = video(&app, channel.id);
        let sea = app.create_project(draft("Sea")).unwrap();
        let from = app.video_folder(video.id);
        world.disk.inner.put(&from, &["script.json"]);
        app.move_channel(channel.id, sea.id).unwrap();
        let moves: Vec<Job> = app
            .jobs()
            .into_iter()
            .filter(|job| job.kind() == JobKind::MoveMedia)
            .collect();
        assert_eq!(moves.len(), 2, "a second move, behind the first");
        assert_eq!(moves[1].state(), JobState::Queued);
        // Asked again, the queued one stands: no third.
        app.queue_media_move();
        assert_eq!(
            app.jobs()
                .iter()
                .filter(|job| job.kind() == JobKind::MoveMedia)
                .count(),
            2
        );
        world.disk.block(false);
        wait_for(&app, "both moves end", |app| {
            app.jobs()
                .iter()
                .filter(|job| job.kind() == JobKind::MoveMedia)
                .all(|job| job.state() == JobState::Done)
        });
        assert!(app.jobs().iter().any(|j| j.id() == first));
        let to = sea
            .folder
            .unwrap()
            .join(VIDEOS_DIR)
            .join(from.file_name().unwrap());
        assert_eq!(app.video_folder(video.id), to);
        assert_eq!(
            world.disk.inner.files(&to),
            Some(vec!["script.json".to_owned()])
        );
    }

    #[test]
    fn a_move_started_behind_another_waits_for_it_and_is_not_waited_for() {
        // The first move waits for a running job before taking the hold;
        // the second starts meanwhile. Each waiting for the other would
        // never end.
        let world = World::new();
        let app = world.start_with(3);
        let space = channel(&app, "Space EN");
        let ocean = channel(&app, "Ocean EN");
        let (one, two) = (video(&app, space.id), video(&app, ocean.id));
        for video in [one.id, two.id] {
            world
                .disk
                .inner
                .put(&app.video_folder(video), &["script.json"]);
        }
        let sea = app.create_project(draft("Sea")).unwrap();
        app.jobs.hold_test_jobs(Some(0));
        let long = app
            .start_test_job(crate::jobs::TestJob {
                steps: 1,
                step: Duration::from_millis(1),
                fail_at_step: None,
            })
            .unwrap();
        wait_for(&app, "the long job runs", |app| {
            app.jobs()
                .iter()
                .any(|j| j.id() == long && j.state() == JobState::Running)
        });
        app.move_channel(space.id, sea.id).unwrap();
        wait_for(&app, "the first move runs", |app| {
            the_move(app).state() == JobState::Running
        });
        app.move_channel(ocean.id, sea.id).unwrap();
        wait_for(&app, "the second move runs beside it", |app| {
            app.jobs()
                .iter()
                .filter(|j| j.kind() == JobKind::MoveMedia && j.state() == JobState::Running)
                .count()
                == 2
        });
        app.jobs.hold_test_jobs(None);
        wait_for(&app, "both moves end", |app| {
            app.jobs()
                .iter()
                .filter(|job| job.kind() == JobKind::MoveMedia)
                .all(|job| job.state() == JobState::Done)
        });
        let videos = sea.folder.unwrap().join(VIDEOS_DIR);
        assert!(app.video_folder(one.id).starts_with(&videos));
        assert!(app.video_folder(two.id).starts_with(&videos));
    }
}
