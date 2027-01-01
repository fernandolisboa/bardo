//! Archiving and deleting a project or a video (issue #336, ADR-0047 item
//! 7).
//!
//! **Blockers.** Neither may happen while a post waits to go out (in
//! Bardo's schedule, or held on its network for a publish time) or a job
//! for it is queued or running: Bardo lists each, and the user clears it.
//!
//! **Archive** hides a project (from the switcher) or a video (from the
//! Videos list) and holds back every job of it but the metrics sync, so
//! nothing runs or publishes while published posts go on being read. A
//! project archived with *Compress media* packs its video folders into
//! `Videos.zip` (a job that checks the archive before removing them);
//! unarchiving unpacks it first. A starred project keeps its place among
//! the favorites while archived, hidden, so unarchiving gives it back.
//!
//! **Delete** asks for the name, sends the folder to the Recycle Bin (or
//! deletes it at once, as the user chose or as Windows would anyway, which
//! the dialog says beforehand), then removes the records. Deleting a
//! project also disconnects its network accounts. Jobs and cost records
//! keep the names they were saved with, so Costs goes on naming the work
//! until the user forgets the name; amounts never change. A deleted video's
//! theme stays approved, with no video, and may start another.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use bardo_domain::{
    DeletedKind, DeletedWork, Discard, Disposal, Job, JobFailure, JobFailureKind, JobId, JobKind,
    PACKED_VIDEOS, Progress, Project, ProjectFolders, ProjectId, ProjectRepository, ProjectState,
    Publication, RemovalBlock, RepositoryError, UploadStatus, VIDEOS_DIR, VideoProject,
    VideoProjectId, confirms_name,
};
use uuid::Uuid;

use crate::connections::Disconnection;
use crate::jobs::{JobContext, JobHandler};
use crate::{AppError, Bardo, Text};

/// What the user archives or deletes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Removable {
    Project(ProjectId),
    Video(VideoProjectId),
}

#[derive(Debug, thiserror::Error)]
pub enum RemovalError {
    #[error("not found")]
    NotFound,
    /// Something must be cleared first; each reason once.
    #[error("blocked: {0:?}")]
    Blocked(Vec<RemovalBlock>),
    /// The name typed is not the name.
    #[error("the name does not match")]
    NameMismatch,
    /// It is archived already, or not archived when unarchiving.
    #[error("not in that state")]
    WrongState,
    /// The project's folder cannot be reached, so its media cannot be
    /// packed or unpacked now.
    #[error("the project's folder cannot be reached")]
    FolderNotFound,
    /// The folder could not go to the bin or be deleted; nothing was
    /// removed.
    #[error("the folder could not be removed: {0}")]
    FolderNotRemoved(std::io::Error),
    /// The project's records could not be written into its folder before
    /// it went to the bin; nothing was removed. *Delete permanently* needs
    /// no records.
    #[error("the records could not be written: {0}")]
    RecordsNotWritten(bardo_domain::PackageError),
    /// A network account's tokens could not be removed; the records stay,
    /// so the user can try again.
    #[error("an account could not be disconnected")]
    NotDisconnected,
    /// One of the project's own keys could not be removed from Windows
    /// Credential Manager; the records stay, so the user can try again.
    #[error("a project key could not be removed")]
    KeysNotRemoved,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl From<AppError> for RemovalError {
    fn from(error: AppError) -> Self {
        match error {
            AppError::Repository(error) => RemovalError::Repository(error),
        }
    }
}

impl RemovalError {
    /// What the dialog says.
    pub fn message(&self) -> Text {
        match self {
            RemovalError::NotFound => Text::RemovalNotFound,
            RemovalError::Blocked(_) => Text::RemovalBlocked,
            RemovalError::NameMismatch => Text::DeleteNameMismatch,
            RemovalError::WrongState => Text::RemovalWrongState,
            RemovalError::FolderNotFound => Text::FolderNotFound,
            RemovalError::FolderNotRemoved(_) => Text::DeleteFolderNotRemoved,
            RemovalError::NotDisconnected => Text::DeleteNotDisconnected,
            RemovalError::KeysNotRemoved => Text::DeleteKeysNotRemoved,
            RemovalError::RecordsNotWritten(_) => Text::DeleteRecordsNotWritten,
            RemovalError::Repository(_) => Text::RemovalNotSaved,
        }
    }
}

/// What the delete dialog shows before the user confirms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletePreview {
    /// The name to type.
    pub name: String,
    /// The folder that goes; `None` when there is none, or it cannot be
    /// reached (then only the records go).
    pub folder: Option<PathBuf>,
    /// Its size in bytes.
    pub size: u64,
    /// How it would go to the bin.
    pub disposal: Disposal,
    /// What must be cleared first.
    pub blocks: Vec<RemovalBlock>,
    /// For a project: its videos.
    pub videos: usize,
    /// For a project: its network accounts that are connected, which
    /// deleting disconnects.
    pub connected: usize,
    /// For a project: its own API keys, which deleting removes (#343).
    pub keys: usize,
}

/// An archived project as *Archived projects* lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivedProject {
    pub project: Project,
    /// Its videos are packed into `Videos.zip`.
    pub packed: bool,
    /// Its media is being packed or unpacked.
    pub busy: bool,
}

/// What the user deleted, as Costs names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeletedName {
    pub id: Uuid,
    /// `None` once forgotten.
    pub name: Option<String>,
    pub short_id: String,
    pub deleted_at: SystemTime,
}

impl From<&DeletedWork> for DeletedName {
    fn from(deleted: &DeletedWork) -> Self {
        Self {
            id: deleted.id,
            name: deleted.name.clone(),
            short_id: deleted.short_id(),
            deleted_at: deleted.deleted_at,
        }
    }
}

/// The blockers among `publications`.
fn publication_blocks(publications: &[Publication]) -> Vec<RemovalBlock> {
    let mut blocks = Vec::new();
    if publications.iter().any(|publication| {
        publication.due().is_some()
            && publication
                .upload()
                .is_some_and(|upload| matches!(upload.status, UploadStatus::Queued))
    }) {
        blocks.push(RemovalBlock::ScheduledPost);
    }
    if publications.iter().any(Publication::is_scheduled) {
        blocks.push(RemovalBlock::HeldOnNetwork);
    }
    blocks
}

/// The payload's id under `key`, if any.
fn named(job: &Job, key: &str) -> Option<String> {
    let payload = serde_json::from_str::<serde_json::Value>(job.payload()).ok()?;
    payload
        .get(key)
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned)
}

/// A deletion prepared, for a background thread: the network accounts are
/// disconnected (network calls) and the folder discarded off the UI
/// thread.
pub struct Deletion {
    target: Removable,
    folder: Option<PathBuf>,
    discard: Discard,
    deleted: Vec<DeletedWork>,
    disconnections: Vec<Disconnection>,
    /// A project's own keys, removed from the secret store (#343).
    keys: Option<crate::project_keys::KeyRemoval>,
    trash: Arc<dyn bardo_domain::Trash>,
    removals: Arc<dyn bardo_domain::RemovalRepository>,
    /// Writes a project's records into its folder before it goes to the
    /// bin (#342).
    packages: Arc<dyn bardo_domain::ProjectPackages>,
    /// A deleted project's miniatures go with it (#400).
    miniatures: Arc<dyn bardo_domain::Miniatures>,
}

impl Deletion {
    pub fn target(&self) -> Removable {
        self.target
    }

    /// Discards the folder, disconnects the accounts and removes the
    /// records, in that order: a folder that will not go stops it all, and
    /// an account whose tokens stay keeps the records, so it can be tried
    /// again.
    pub fn run(self) -> Result<(), RemovalError> {
        // A project's folder going to the bin takes its records along, so
        // restored it opens again (*Open a project from a folder*).
        if let (Removable::Project(project), Some(folder), Discard::Recycle) =
            (self.target, &self.folder, self.discard)
        {
            self.packages
                .write_records(project, folder)
                .map_err(RemovalError::RecordsNotWritten)?;
        }
        if let Some(folder) = &self.folder
            && let Err(error) = self.trash.discard(folder, self.discard)
        {
            // The project stays: its folder keeps no stale records.
            let _ = std::fs::remove_file(folder.join(bardo_domain::PROJECT_RECORDS));
            return Err(RemovalError::FolderNotRemoved(error));
        }
        let mut disconnected = true;
        for disconnection in self.disconnections {
            if let Err(error) = disconnection.run() {
                tracing::warn!("could not disconnect a deleted project's account: {error}");
                disconnected = false;
            }
        }
        if !disconnected {
            return Err(RemovalError::NotDisconnected);
        }
        // Keys never outlive their project: one that will not go keeps the
        // records, so deleting can be tried again.
        if let Some(keys) = &self.keys
            && keys.run().is_err()
        {
            return Err(RemovalError::KeysNotRemoved);
        }
        match self.target {
            Removable::Video(video) => {
                self.removals.delete_video(video, &self.deleted[0])?;
            }
            Removable::Project(project) => {
                self.removals.delete_project(project, &self.deleted)?;
                // Its miniatures are a cache of its pictures: gone with it.
                self.miniatures
                    .forget(bardo_domain::MiniatureShelf::Project(project));
            }
        }
        tracing::info!(
            kind = ?self.target,
            permanent = self.discard == Discard::Permanent,
            "deleted"
        );
        Ok(())
    }
}

impl Bardo {
    fn removable_project(&self, id: ProjectId) -> Result<Project, RemovalError> {
        self.projects
            .project(id)?
            .filter(|project| project.owner == self.profile.id)
            .ok_or(RemovalError::NotFound)
    }

    fn removable_video(&self, id: VideoProjectId) -> Result<VideoProject, RemovalError> {
        self.themes
            .project(id)?
            .filter(|video| video.owner == self.profile.id)
            .ok_or(RemovalError::NotFound)
    }

    /// The project's videos, in every one of its channels.
    fn videos_of(&self, project: ProjectId) -> Result<Vec<VideoProject>, RemovalError> {
        let mut videos = Vec::new();
        for channel in self.project_channels(project)? {
            videos.extend(self.themes.projects(channel.id)?);
        }
        Ok(videos)
    }

    /// What stops `target` from being archived or deleted now, each reason
    /// once; empty when nothing does.
    pub fn removal_blocks(&self, target: Removable) -> Result<Vec<RemovalBlock>, RemovalError> {
        let (publications, videos, channels, project) = match target {
            Removable::Video(id) => {
                let video = self.removable_video(id)?;
                (
                    self.publications.publications(id)?,
                    vec![video.id],
                    Vec::new(),
                    None,
                )
            }
            Removable::Project(id) => {
                self.removable_project(id)?;
                let channels = self.project_channels(id)?;
                let mut publications = Vec::new();
                for channel in &channels {
                    publications.extend(self.publications.channel_publications(channel.id)?);
                }
                let videos = self.videos_of(id)?.iter().map(|video| video.id).collect();
                let channels = channels.iter().map(|channel| channel.id).collect();
                (publications, videos, channels, Some(id))
            }
        };
        let mut blocks = publication_blocks(&publications);
        let videos: HashSet<String> = videos.iter().map(ToString::to_string).collect();
        let channels: HashSet<String> = channels
            .iter()
            .map(|id: &bardo_domain::ChannelId| id.to_string())
            .collect();
        let busy = self
            .jobs()
            .iter()
            .filter(|job| job.state().is_active())
            .any(|job| {
                let for_project = project.is_some_and(|project| {
                    job.origin().project == Some(project)
                        || named(job, "owner_project") == Some(project.to_string())
                });
                // A media move may be carrying its media.
                for_project
                    || job.kind() == JobKind::MoveMedia
                    || named(job, "project").is_some_and(|id| videos.contains(&id))
                    || named(job, "channel").is_some_and(|id| channels.contains(&id))
            });
        if busy {
            blocks.push(RemovalBlock::ActiveJob);
        }
        // Another project's videos whose media is still in this folder
        // would go with it (deleted) or into its Videos.zip (archived).
        if let Some(project) = project
            && self
                .folder_book
                .folders
                .videos_to_move(self.profile.id)?
                .iter()
                .any(|video| {
                    video.to != project
                        && video
                            .from
                            .as_ref()
                            .is_some_and(|from| from.project == project)
                })
        {
            blocks.push(RemovalBlock::MediaToMove);
        }
        Ok(blocks)
    }

    fn unblocked(&self, target: Removable) -> Result<(), RemovalError> {
        let blocks = self.removal_blocks(target)?;
        if blocks.is_empty() {
            Ok(())
        } else {
            Err(RemovalError::Blocked(blocks))
        }
    }

    /// Archives the project: hidden from the switcher, its jobs held back.
    /// With `compress`, a job packs its videos' folders into `Videos.zip`:
    /// that job, when queued.
    pub fn archive_project(
        &self,
        id: ProjectId,
        compress: bool,
    ) -> Result<Option<JobId>, RemovalError> {
        let mut project = self.removable_project(id)?;
        if !project.is_active() {
            return Err(RemovalError::WrongState);
        }
        self.unblocked(Removable::Project(id))?;
        if compress && self.unreachable_projects().contains(&id) {
            return Err(RemovalError::FolderNotFound);
        }
        project.state = ProjectState::Archived;
        self.projects.save_project(&project)?;
        tracing::info!(compress, "archived a project");
        let job = if compress && project.folder.is_some() {
            let payload = serde_json::json!({ "owner_project": id.to_string() }).to_string();
            Some(
                self.jobs
                    .enqueue(Job::new(self.profile.id, JobKind::PackMedia, payload))?,
            )
        } else {
            None
        };
        self.check_folders();
        Ok(job)
    }

    /// Brings an archived project back, with its star. When its videos
    /// are packed, a job unpacks them first and brings it back once done:
    /// that job. What is open stays open, though the project was the last
    /// one opened when it was archived (#1004).
    pub fn unarchive_project(&self, id: ProjectId) -> Result<Option<JobId>, RemovalError> {
        let mut project = self.removable_project(id)?;
        if project.is_active() {
            return Err(RemovalError::WrongState);
        }
        if self.media_job_for(id).is_some() {
            return Err(RemovalError::Blocked(vec![RemovalBlock::ActiveJob]));
        }
        let packed = self.is_packed(&project);
        if packed && self.unreachable_projects().contains(&id) {
            return Err(RemovalError::FolderNotFound);
        }
        let now = bardo_domain::now();
        match self.open_project_id()? {
            Some(open) => self.projects.mark_opened(open, now)?,
            None if self.loose_open() => {
                self.projects.mark_loose_opened(self.profile.id, now)?;
            }
            None => {}
        }
        if packed {
            let payload = serde_json::json!({ "owner_project": id.to_string() }).to_string();
            let job =
                self.jobs
                    .enqueue(Job::new(self.profile.id, JobKind::UnpackMedia, payload))?;
            return Ok(Some(job));
        }
        project.state = ProjectState::Active;
        self.projects.save_project(&project)?;
        tracing::info!("unarchived a project");
        self.check_folders();
        Ok(None)
    }

    /// Whether the project's videos are packed into `Videos.zip`.
    fn is_packed(&self, project: &Project) -> bool {
        project
            .folder
            .as_ref()
            .is_some_and(|folder| self.folder_book.disk.exists(&folder.join(PACKED_VIDEOS)))
    }

    /// The pack or unpack job of the project that is queued or running.
    fn media_job_for(&self, project: ProjectId) -> Option<Job> {
        let id = project.to_string();
        self.jobs().into_iter().find(|job| {
            matches!(job.kind(), JobKind::PackMedia | JobKind::UnpackMedia)
                && job.state().is_active()
                && named(job, "owner_project").as_deref() == Some(id.as_str())
        })
    }

    /// The archived projects, by name.
    pub fn archived_projects(&self) -> Result<Vec<ArchivedProject>, AppError> {
        Ok(self
            .projects()?
            .into_iter()
            .filter(|project| !project.is_active())
            .map(|project| ArchivedProject {
                packed: self.is_packed(&project),
                busy: self.media_job_for(project.id).is_some(),
                project,
            })
            .collect())
    }

    /// Archives the video: hidden from the Videos list, its jobs held
    /// back, nothing of it published.
    pub fn archive_video(&self, id: VideoProjectId) -> Result<(), RemovalError> {
        self.removable_video(id)?;
        if self.archived_videos().contains(&id) {
            return Err(RemovalError::WrongState);
        }
        self.unblocked(Removable::Video(id))?;
        self.folder_book
            .removals
            .set_video_archived(id, Some(bardo_domain::now()))?;
        self.check_folders();
        Ok(())
    }

    /// Brings an archived video back to the Videos list.
    pub fn unarchive_video(&self, id: VideoProjectId) -> Result<(), RemovalError> {
        self.removable_video(id)?;
        if !self.archived_videos().contains(&id) {
            return Err(RemovalError::WrongState);
        }
        self.folder_book.removals.set_video_archived(id, None)?;
        self.check_folders();
        Ok(())
    }

    /// What deleting the video says: a loose video was never published, a
    /// video with no idea (a loose one moved into a project) has none to
    /// give back, and any other one returns its idea to approved.
    pub fn delete_video_hint(&self, id: VideoProjectId) -> Text {
        match self.themes.project(id) {
            Ok(Some(video)) if video.is_loose() => Text::DeleteLooseVideoHint,
            Ok(Some(video)) if video.theme.is_none() => Text::DeleteVideoNoIdeaHint,
            _ => Text::DeleteVideoHint,
        }
    }

    /// The profile's archived videos.
    pub fn archived_videos(&self) -> HashSet<VideoProjectId> {
        self.folder_book
            .removals
            .archived_videos(self.profile.id)
            .unwrap_or_else(|error| {
                tracing::warn!("could not read the archived videos: {error}");
                HashSet::new()
            })
    }

    /// The folder deleting `target` would discard, when it is there: a
    /// project's own folder (only when its `bardo-project.json` names it),
    /// or a video's folder.
    fn folder_to_discard(&self, target: Removable) -> Result<Option<PathBuf>, RemovalError> {
        let disk = &self.folder_book.disk;
        let folder = match target {
            Removable::Project(id) => {
                let project = self.removable_project(id)?;
                self.check_folders();
                if self.unreachable_projects().contains(&id) {
                    None
                } else {
                    project.folder
                }
            }
            Removable::Video(id) => {
                let video = self.removable_video(id)?;
                let reachable = match self.folder_book.folders.video_folder(video.id)? {
                    Some(folder) => !self.unreachable_projects().contains(&folder.project),
                    None => true,
                };
                reachable.then(|| self.video_folder(video.id))
            }
        };
        Ok(folder.filter(|folder| disk.exists(folder)))
    }

    /// What the delete dialog shows for `target`.
    pub fn delete_preview(&self, target: Removable) -> Result<DeletePreview, RemovalError> {
        let (name, videos, connected, keys) = match target {
            Removable::Project(id) => {
                let project = self.removable_project(id)?;
                let videos = self.videos_of(id)?.len();
                (
                    project.name().to_owned(),
                    videos,
                    self.connected_accounts(id)?.len(),
                    self.project_key_providers(id).len(),
                )
            }
            Removable::Video(id) => (self.removable_video(id)?.title, 0, 0, 0),
        };
        let folder = self.folder_to_discard(target)?;
        let size = match &folder {
            Some(folder) => self.folder_book.disk.size(folder).unwrap_or(0),
            None => 0,
        };
        let disposal = match &folder {
            Some(folder) => self.folder_book.trash.disposal(folder, size),
            None => Disposal::Recycle,
        };
        Ok(DeletePreview {
            name,
            folder,
            size,
            disposal,
            blocks: self.removal_blocks(target)?,
            videos,
            connected,
            keys,
        })
    }

    /// The project's network accounts that hold a connection.
    fn connected_accounts(
        &self,
        project: ProjectId,
    ) -> Result<Vec<bardo_domain::NetworkAccountId>, RemovalError> {
        let mut accounts = Vec::new();
        for channel in self.project_channels(project)? {
            for account in self.network_accounts.list(channel.id)? {
                if self.has_connection(account.id) {
                    accounts.push(account.id);
                }
            }
        }
        Ok(accounts)
    }

    /// Prepares deleting `target` once `typed` is its name, its folder sent
    /// to the bin (or deleted at once with `permanent`). Run the deletion
    /// off the UI thread.
    pub fn deletion(
        &mut self,
        target: Removable,
        typed: &str,
        permanent: bool,
    ) -> Result<Deletion, RemovalError> {
        let now = bardo_domain::now();
        let (name, deleted, accounts) = match target {
            Removable::Project(id) => {
                let project = self.removable_project(id)?;
                let mut deleted = vec![DeletedWork {
                    id: id.as_uuid(),
                    owner: self.profile.id,
                    kind: DeletedKind::Project,
                    name: Some(project.name().to_owned()),
                    project: None,
                    deleted_at: now,
                }];
                deleted.extend(self.videos_of(id)?.into_iter().map(|video| DeletedWork {
                    id: video.id.as_uuid(),
                    owner: self.profile.id,
                    kind: DeletedKind::Video,
                    name: Some(video.title),
                    project: Some(id),
                    deleted_at: now,
                }));
                (
                    project.name().to_owned(),
                    deleted,
                    self.connected_accounts(id)?,
                )
            }
            Removable::Video(id) => {
                let video = self.removable_video(id)?;
                let project = video
                    .channel
                    .and_then(|channel| self.project_of_channel(channel));
                let deleted = vec![DeletedWork {
                    id: id.as_uuid(),
                    owner: self.profile.id,
                    kind: DeletedKind::Video,
                    name: Some(video.title.clone()),
                    project,
                    deleted_at: now,
                }];
                (video.title, deleted, Vec::new())
            }
        };
        if !confirms_name(typed, &name) {
            return Err(RemovalError::NameMismatch);
        }
        self.unblocked(target)?;
        if let Removable::Project(id) = target {
            // Its world items' linked copies elsewhere become independent:
            // the pictures reach them before the folder goes.
            for item in self
                .world_book
                .world
                .characters(self.profile.id, Some(id))?
            {
                if !self.world_book.follow_pictures(item.id) {
                    return Err(RemovalError::FolderNotFound);
                }
            }
        }
        let folder = self.folder_to_discard(target)?;
        let discard = match (&folder, permanent) {
            (_, true) => Discard::Permanent,
            (Some(folder), false) => {
                let size = self.folder_book.disk.size(folder).unwrap_or(0);
                match self.folder_book.trash.disposal(folder, size) {
                    Disposal::Recycle => Discard::Recycle,
                    Disposal::Permanent(_) => Discard::Permanent,
                }
            }
            (None, false) => Discard::Recycle,
        };
        // An account that cannot be disconnected keeps everything, so its
        // tokens are never left behind.
        let disconnections = accounts
            .into_iter()
            .map(|account| self.disconnection(account))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| {
                tracing::warn!("could not prepare disconnecting an account: {error}");
                RemovalError::NotDisconnected
            })?;
        let keys = match target {
            Removable::Project(project) => Some(crate::project_keys::KeyRemoval {
                owner: self.profile.id,
                project,
                providers: self.project_key_providers(project),
                store: Arc::clone(self.provider_keys.store()),
            }),
            Removable::Video(_) => None,
        };
        Ok(Deletion {
            target,
            folder,
            discard,
            deleted,
            disconnections,
            keys,
            trash: Arc::clone(&self.folder_book.trash),
            removals: Arc::clone(&self.folder_book.removals),
            packages: Arc::clone(&self.folder_book.packages),
            miniatures: Arc::clone(&self.miniatures),
        })
    }

    /// Re-reads what jobs wait on after a deletion ran.
    pub fn after_deletion(&mut self) {
        self.check_folders();
        // A deleted project's keys are gone from the store with it.
        let gone: Vec<ProjectId> = self
            .provider_keys
            .project_states()
            .map(|(project, _, _)| project)
            .filter(|project| matches!(self.projects.project(*project), Ok(None)))
            .collect();
        for project in gone {
            self.provider_keys.forget_project(project);
        }
    }

    pub(crate) fn project_of_channel(&self, channel: bardo_domain::ChannelId) -> Option<ProjectId> {
        self.channels
            .get(channel)
            .ok()
            .flatten()
            .map(|channel| channel.project)
    }

    /// What the user deleted, newest first.
    pub fn deleted_work(&self) -> Vec<DeletedWork> {
        self.folder_book
            .removals
            .deleted_work(self.profile.id)
            .unwrap_or_else(|error| {
                tracing::warn!("could not read the deletions: {error}");
                Vec::new()
            })
    }

    /// How Costs names deleted work: "Space (deleted on October 4, 2026)",
    /// or "Deleted project #1a2b3c4d" once its name is forgotten.
    pub fn deleted_name_text(&self, deleted: &DeletedName, kind: DeletedKind) -> String {
        match &deleted.name {
            Some(name) => {
                let date = self
                    .catalog
                    .date_here(&bardo_domain::local_time(deleted.deleted_at, &self.zone));
                self.text_with(Text::DeletedOn, &[("name", name), ("date", &date)])
            }
            None => self.text_with(
                match kind {
                    DeletedKind::Project => Text::DeletedProjectForgotten,
                    DeletedKind::Video => Text::DeletedVideoForgotten,
                },
                &[("id", &deleted.short_id)],
            ),
        }
    }

    /// Forgets a deleted project's or video's name: Costs names it by its
    /// short id from now on. Amounts never change.
    pub fn forget_deleted_name(&self, id: Uuid) -> Result<(), AppError> {
        self.folder_book.removals.forget_name(self.profile.id, id)?;
        // An open Jobs panel reads its rows again, without the name.
        self.jobs.renamed();
        Ok(())
    }

    /// The handler of the pack and unpack jobs.
    pub(crate) fn pack_media_handler(
        book: &crate::folders::FolderBook,
        projects: Arc<dyn ProjectRepository>,
    ) -> PackMediaHandler {
        PackMediaHandler {
            disk: Arc::clone(&book.disk),
            projects,
            unpack: false,
        }
    }
}

/// Packs an archived project's videos into `Videos.zip`
/// (`JobKind::PackMedia`), or unpacks them and brings the project back
/// (`JobKind::UnpackMedia`).
pub(crate) struct PackMediaHandler {
    disk: Arc<dyn ProjectFolders>,
    projects: Arc<dyn ProjectRepository>,
    /// Unpacks rather than packs.
    unpack: bool,
}

impl PackMediaHandler {
    /// The same handler, unpacking.
    pub(crate) fn unpacking(&self) -> Self {
        Self {
            disk: Arc::clone(&self.disk),
            projects: Arc::clone(&self.projects),
            unpack: true,
        }
    }
}

impl JobHandler for PackMediaHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let unexpected = |error: &dyn std::fmt::Display| JobFailure::unexpected(error.to_string());
        let id = serde_json::from_str::<serde_json::Value>(payload)
            .ok()
            .and_then(|payload| {
                payload
                    .get("owner_project")
                    .and_then(serde_json::Value::as_str)
                    .and_then(|id| Uuid::parse_str(id).ok())
            })
            .map(ProjectId::from)
            .ok_or_else(|| unexpected(&"no project in the payload"))?;
        // Deleted, or brought back, since: nothing to do.
        let Some(mut project) = self.projects.project(id).map_err(|e| unexpected(&e))? else {
            return Ok(());
        };
        if project.is_active() {
            return Ok(());
        }
        let Some(folder) = project.folder.clone() else {
            return Ok(());
        };
        let videos = folder.join(VIDEOS_DIR);
        let archive = folder.join(PACKED_VIDEOS);
        let cx = &*cx;
        let mut progress = |done: u64, total: u64| {
            let permille = done.saturating_mul(1000).checked_div(total).unwrap_or(0);
            cx.report_progress(Progress::from_permille(permille.min(999) as u16));
            !cx.should_stop()
        };
        let unpacking = self.unpack;
        let done = if unpacking {
            if self.disk.exists(&archive) {
                self.disk.unpack(&archive, &videos, &mut progress)
            } else {
                Ok(())
            }
        } else {
            self.disk.pack(&videos, &archive, &mut progress)
        };
        match done {
            Ok(()) => {}
            Err(bardo_domain::FolderMoveError::Stopped) => return Ok(()),
            Err(error) => {
                return Err(JobFailure::new(
                    JobFailureKind::Files,
                    format!(
                        "could not {} the videos: {error}",
                        if unpacking { "unpack" } else { "pack" }
                    ),
                ));
            }
        }
        if unpacking {
            project.state = ProjectState::Active;
            self.projects
                .save_project(&project)
                .map_err(|e| unexpected(&e))?;
            tracing::info!("unpacked and unarchived a project");
        }
        cx.report_progress(Progress::from_permille(1000));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bardo_domain::{
        ChannelDraft, CostPurpose, CostRecord, CostRecordId, JobState, Metered, Money,
        PermanentReason, ProjectColor, ProjectDraft, Provider, ThemeStatus,
    };
    use bardo_storage::{Database, MemoryProjectFolders, MemorySecretStore, MemoryTrash};

    use super::*;
    use crate::testing::arriving::ended;
    use crate::{Repositories, testing};

    struct Setup {
        app: Bardo,
        trash: Arc<MemoryTrash>,
        disk: Arc<MemoryProjectFolders>,
    }

    fn setup() -> Setup {
        let db = Arc::new(Database::open_in_memory().unwrap());
        let trash = Arc::new(MemoryTrash::default());
        let repositories = Repositories {
            trash: Arc::clone(&trash) as _,
            ..Repositories::shared(Arc::clone(&db), Arc::new(MemorySecretStore::default()))
        };
        let disk = MemoryProjectFolders::for_database(&db);
        let app = Bardo::start(repositories, testing::providers(), Some("en-US")).unwrap();
        Setup { app, trash, disk }
    }

    fn project(app: &Bardo, name: &str) -> Project {
        app.create_project(ProjectDraft {
            name: name.into(),
            color: ProjectColor::Teal,
        })
        .unwrap()
    }

    fn channel(app: &Bardo, name: &str) -> bardo_domain::Channel {
        app.create_channel(ChannelDraft {
            name: name.into(),
            ..ChannelDraft::default()
        })
        .unwrap()
    }

    /// A video of `channel`, started from an approved theme.
    fn video(app: &Bardo, channel: bardo_domain::ChannelId, title: &str) -> VideoProject {
        let mut theme = bardo_domain::Theme::suggested(
            app.profile().id,
            channel,
            bardo_domain::Niche::new("space history").unwrap(),
            bardo_domain::ThemeIdea::new(title, "The last signal.").unwrap(),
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

    /// A project with a channel and a video whose folder holds a file.
    fn filled(s: &Setup, name: &str) -> (Project, bardo_domain::Channel, VideoProject) {
        let project = project(&s.app, name);
        let channel = channel(&s.app, &format!("{name} channel"));
        let video = video(&s.app, channel.id, "Apollo");
        s.disk.put(&s.app.video_folder(video.id), &["script.json"]);
        (project, channel, video)
    }

    fn cost(app: &Bardo, channel: bardo_domain::ChannelId, video: Option<VideoProjectId>) {
        app.cost_book
            .costs
            .record_cost(&CostRecord {
                id: CostRecordId::new(),
                owner: app.profile().id,
                provider: Provider::Claude,
                model: "claude-test".into(),
                purpose: CostPurpose::Script,
                usage: Metered::default(),
                cost: bardo_domain::Cost::Reported(Money::parse("1.25").unwrap()),
                channel: Some(channel),
                project: video,
                job: None,
                at: SystemTime::now(),
                origin: Default::default(),
                paid_by: bardo_domain::KeyPayer::App,
            })
            .unwrap();
    }

    fn held_job(app: &Bardo, payload: String) -> JobId {
        app.jobs.pause(true);
        app.jobs
            .enqueue(Job::new(app.profile().id, JobKind::Countdown, payload))
            .unwrap()
    }

    #[test]
    fn an_active_job_refuses_archiving_and_deleting_with_its_reason() {
        let mut s = setup();
        let (project, channel, video) = filled(&s, "Space");
        held_job(&s.app, format!("{{\"project\":\"{}\"}}", video.id));
        for target in [Removable::Project(project.id), Removable::Video(video.id)] {
            assert_eq!(
                s.app.removal_blocks(target).unwrap(),
                [RemovalBlock::ActiveJob]
            );
            let error = s.app.deletion(target, "x", false).err().unwrap();
            assert!(matches!(error, RemovalError::NameMismatch));
        }
        let error = s.app.archive_project(project.id, false).unwrap_err();
        assert!(matches!(&error, RemovalError::Blocked(b) if b == &[RemovalBlock::ActiveJob]));
        assert_eq!(error.message(), Text::RemovalBlocked);
        assert!(matches!(
            s.app.archive_video(video.id),
            Err(RemovalError::Blocked(_))
        ));
        assert!(matches!(
            s.app.deletion(Removable::Video(video.id), "Apollo", false),
            Err(RemovalError::Blocked(_))
        ));
        assert!(matches!(
            s.app
                .deletion(Removable::Project(project.id), "space", false),
            Err(RemovalError::Blocked(_))
        ));
        // A job of the channel blocks the project, not another video.
        let other = self::video(&s.app, channel.id, "Mir");
        assert!(
            s.app
                .removal_blocks(Removable::Video(other.id))
                .unwrap()
                .is_empty()
        );
        assert!(s.app.projects().unwrap().iter().all(Project::is_active));
    }

    /// The project archived while open was the last one opened: back, it
    /// would take the place of the one on screen (#1004).
    #[test]
    fn unarchiving_leaves_what_is_open_open() {
        let s = setup();
        let (space, _, _) = filled(&s, "Space");
        let cooking = project(&s.app, "Cooking");
        let open = || s.app.open_project().unwrap().map(|project| project.id);
        s.app.switch_project(space.id).unwrap();
        s.app.archive_project(space.id, false).unwrap();
        assert_eq!(open(), Some(cooking.id));
        s.app.unarchive_project(space.id).unwrap();
        assert_eq!(open(), Some(cooking.id));

        s.app.archive_project(space.id, false).unwrap();
        s.app.open_loose_videos().unwrap();
        s.app.unarchive_project(space.id).unwrap();
        assert!(s.app.loose_open());
    }

    #[test]
    fn an_archived_project_leaves_the_switcher_holds_its_jobs_and_comes_back_starred() {
        let s = setup();
        let (space, channel, _) = filled(&s, "Space");
        let cooking = project(&s.app, "Cooking");
        s.app.star_project(space.id, true).unwrap();
        s.app.star_project(cooking.id, true).unwrap();
        s.app.switch_project(space.id).unwrap();

        assert_eq!(s.app.archive_project(space.id, false).unwrap(), None);
        let list = s.app.project_list("").unwrap();
        assert!(
            list.favorites
                .iter()
                .chain(&list.recent)
                .chain(&list.all)
                .all(|p| p.id != space.id)
        );
        assert_eq!(s.app.open_project().unwrap().unwrap().id, cooking.id);
        let archived = s.app.archived_projects().unwrap();
        assert_eq!(archived.len(), 1);
        assert!(!archived[0].packed);
        assert!(matches!(
            s.app.archive_project(space.id, false),
            Err(RemovalError::WrongState)
        ));
        // Reordering the favorites shown leaves the hidden star in place.
        s.app.move_favorite(cooking.id, 0).unwrap();

        // Nothing of it runs; the metrics sync would.
        let id = s
            .app
            .jobs
            .enqueue(Job::new(
                s.app.profile().id,
                JobKind::Countdown,
                format!("{{\"channel\":\"{}\"}}", channel.id),
            ))
            .unwrap();
        let job = s.app.jobs().into_iter().find(|job| job.id() == id).unwrap();
        assert!(s.app.waits_archived(&job));
        assert!(!s.app.waits_for_folder(&job));
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(
            s.app
                .jobs()
                .into_iter()
                .find(|job| job.id() == id)
                .unwrap()
                .state(),
            JobState::Queued
        );

        assert_eq!(s.app.unarchive_project(space.id).unwrap(), None);
        let list = s.app.project_list("").unwrap();
        let favorites: Vec<ProjectId> = list.favorites.iter().map(|p| p.id).collect();
        assert_eq!(favorites, [cooking.id, space.id]);
        ended(&s.app, id);
    }

    #[test]
    fn jobs_wait_while_archived_except_the_metrics_sync_and_the_media_jobs() {
        assert!(crate::folders::waits_while_archived(JobKind::Render));
        assert!(crate::folders::waits_while_archived(JobKind::Upload));
        assert!(!crate::folders::waits_while_archived(JobKind::MetricsSync));
        assert!(!crate::folders::waits_while_archived(JobKind::PackMedia));
        assert!(!crate::folders::waits_while_archived(JobKind::UnpackMedia));
    }

    #[test]
    fn an_archived_video_leaves_the_list_and_holds_its_jobs() {
        let s = setup();
        let (_, _, video) = filled(&s, "Space");
        s.app.archive_video(video.id).unwrap();
        assert!(s.app.archived_videos().contains(&video.id));
        assert!(matches!(
            s.app.archive_video(video.id),
            Err(RemovalError::WrongState)
        ));
        s.app.jobs.pause(true);
        let id = s
            .app
            .jobs
            .enqueue(Job::new(
                s.app.profile().id,
                JobKind::Countdown,
                format!("{{\"project\":\"{}\"}}", video.id),
            ))
            .unwrap();
        let job = s.app.jobs().into_iter().find(|job| job.id() == id).unwrap();
        assert!(s.app.waits_archived(&job));
        s.app.unarchive_video(video.id).unwrap();
        assert!(s.app.archived_videos().is_empty());
        let job = s.app.jobs().into_iter().find(|job| job.id() == id).unwrap();
        assert!(!s.app.waits_archived(&job));
    }

    #[test]
    fn compressed_media_packs_and_unpacks_with_the_check_before_removal() {
        let s = setup();
        let (space, _, video) = filled(&s, "Space");
        let folder = space.folder.clone().unwrap();
        let video_folder = s.app.video_folder(video.id);
        let archive = folder.join(PACKED_VIDEOS);

        // A check that fails removes nothing; the project stays archived.
        s.disk.fail_next_check();
        let job = s.app.archive_project(space.id, true).unwrap().unwrap();
        assert_eq!(ended(&s.app, job).state(), JobState::Failed);
        assert_eq!(s.disk.files(&video_folder).unwrap(), ["script.json"]);
        assert!(!s.disk.exists(&archive));
        s.app.unarchive_project(space.id).unwrap();

        let job = s.app.archive_project(space.id, true).unwrap().unwrap();
        assert_eq!(ended(&s.app, job).state(), JobState::Done);
        assert_eq!(
            s.disk.archive(&archive).unwrap(),
            std::slice::from_ref(&video_folder)
        );
        assert_eq!(s.disk.files(&video_folder), None);
        assert!(s.app.archived_projects().unwrap()[0].packed);

        let job = s.app.unarchive_project(space.id).unwrap().unwrap();
        assert_eq!(ended(&s.app, job).state(), JobState::Done);
        assert_eq!(s.disk.files(&video_folder).unwrap(), ["script.json"]);
        assert!(!s.disk.exists(&archive));
        assert!(s.app.projects().unwrap().iter().all(Project::is_active));
    }

    #[test]
    fn a_deleted_video_goes_to_the_bin_and_its_theme_may_start_another() {
        let mut s = setup();
        let (_, channel, video) = filled(&s, "Space");
        let folder = s.app.video_folder(video.id);
        let preview = s.app.delete_preview(Removable::Video(video.id)).unwrap();
        assert_eq!(preview.name, "Apollo");
        assert_eq!(preview.folder.as_deref(), Some(folder.as_path()));
        assert_eq!(preview.disposal, Disposal::Recycle);
        assert!(preview.blocks.is_empty());

        let deletion = s
            .app
            .deletion(Removable::Video(video.id), " apollo ", false)
            .unwrap();
        deletion.run().unwrap();
        assert_eq!(s.trash.recycled(), [folder]);
        assert!(s.app.video_projects(channel.id).unwrap().is_empty());

        let theme = s.app.themes.theme(video.theme.unwrap()).unwrap().unwrap();
        assert_eq!(theme.status(), ThemeStatus::Approved);
        assert!(
            s.app
                .themes_without_video(channel.id)
                .unwrap()
                .contains(&theme.id)
        );
        let again = s.app.restart_theme(theme.id).unwrap();
        assert_eq!(again.theme, Some(theme.id));
        assert!(s.app.themes_without_video(channel.id).unwrap().is_empty());
        assert!(
            s.app.restart_theme(theme.id).is_err(),
            "it has a video again"
        );
    }

    #[test]
    fn the_dialog_says_when_a_folder_would_be_deleted_permanently() {
        let mut s = setup();
        let (space, _, video) = filled(&s, "Space");
        let folder = space.folder.clone().unwrap();
        s.trash.removable(&folder);
        let preview = s.app.delete_preview(Removable::Project(space.id)).unwrap();
        assert_eq!(
            preview.disposal,
            Disposal::Permanent(PermanentReason::RemovableDrive)
        );
        assert_eq!(preview.videos, 1);

        let (other, _, other_video) = filled(&s, "Sea");
        let other_folder = other.folder.clone().unwrap();
        s.disk.set_size(&other_folder, 5_000);
        s.trash.bin_room(4_000);
        let preview = s.app.delete_preview(Removable::Project(other.id)).unwrap();
        assert_eq!(preview.size, 5_000);
        assert_eq!(
            preview.disposal,
            Disposal::Permanent(PermanentReason::LargerThanBin)
        );
        // What Windows would delete at once is deleted at once.
        s.app
            .deletion(Removable::Project(other.id), "Sea", false)
            .unwrap()
            .run()
            .unwrap();
        assert_eq!(s.trash.removed(), [other_folder]);
        assert!(s.trash.recycled().is_empty());

        // And the user may choose it.
        let video_folder = s.app.video_folder(video.id);
        s.app
            .deletion(Removable::Video(video.id), "Apollo", true)
            .unwrap()
            .run()
            .unwrap();
        assert!(s.trash.removed().contains(&video_folder));
        assert!(s.app.themes.project(other_video.id).unwrap().is_none());
    }

    #[test]
    fn a_folder_that_will_not_go_deletes_nothing() {
        let mut s = setup();
        let (space, _, _) = filled(&s, "Space");
        s.trash.refuse(space.folder.as_deref().unwrap());
        let error = s
            .app
            .deletion(Removable::Project(space.id), "Space", false)
            .unwrap()
            .run()
            .unwrap_err();
        assert!(matches!(error, RemovalError::FolderNotRemoved(_)));
        assert_eq!(error.message(), Text::DeleteFolderNotRemoved);
        assert!(s.app.projects().unwrap().iter().any(|p| p.id == space.id));
    }

    #[test]
    fn another_projects_media_still_in_the_folder_refuses_archiving_and_deleting() {
        let s = setup();
        let (space, channel, video) = filled(&s, "Space");
        let moon = project(&s.app, "Moon");
        // The media move waits, so the video's media stays in Space's folder.
        s.app.jobs.pause(true);
        s.app.move_channel(channel.id, moon.id).unwrap();
        let blocks = s.app.removal_blocks(Removable::Project(space.id)).unwrap();
        assert!(blocks.contains(&RemovalBlock::MediaToMove), "{blocks:?}");
        assert!(matches!(
            s.app.archive_project(space.id, true),
            Err(RemovalError::Blocked(_))
        ));
        // Nor is the video deleted while its media is on the move.
        assert!(
            s.app
                .removal_blocks(Removable::Video(video.id))
                .unwrap()
                .contains(&RemovalBlock::ActiveJob)
        );
        assert!(
            !s.app
                .removal_blocks(Removable::Project(moon.id))
                .unwrap()
                .contains(&RemovalBlock::MediaToMove)
        );
    }

    #[test]
    fn a_folder_that_cannot_be_reached_is_left_alone() {
        let mut s = setup();
        let (space, _, _) = filled(&s, "Space");
        let folder = space.folder.clone().unwrap();
        s.disk.remove(&folder);
        s.app.check_folders_now();
        let preview = s.app.delete_preview(Removable::Project(space.id)).unwrap();
        assert_eq!(preview.folder, None);
        s.app
            .deletion(Removable::Project(space.id), "Space", false)
            .unwrap()
            .run()
            .unwrap();
        assert!(s.trash.recycled().is_empty() && s.trash.removed().is_empty());
        assert!(s.app.projects().unwrap().iter().all(|p| p.id != space.id));
        assert!(matches!(
            s.app.archive_project(ProjectId::new(), false),
            Err(RemovalError::NotFound)
        ));
    }

    #[test]
    fn deleting_a_project_removes_its_own_keys_and_no_others() {
        use bardo_domain::{ProjectKeyRepository as _, SecretStore as _};

        let db = Arc::new(Database::open_in_memory().unwrap());
        let store = Arc::new(MemorySecretStore::default());
        let repositories = Repositories::shared(Arc::clone(&db), Arc::clone(&store) as _);
        let mut app = Bardo::start(repositories, testing::providers(), Some("en-US")).unwrap();
        let owner = app.profile().id;
        app.save_provider_key(Provider::Claude, "sk-ant-api03-app-key-0001")
            .unwrap();
        let doomed = project(&app, "Doomed");
        let kept = project(&app, "Kept");
        for id in [doomed.id, kept.id] {
            app.save_project_key(id, Provider::Claude, "sk-ant-api03-own-key-0002")
                .unwrap();
        }
        let preview = app.delete_preview(Removable::Project(doomed.id)).unwrap();
        assert_eq!(preview.keys, 1);
        assert_eq!(
            app.delete_preview(Removable::Project(kept.id))
                .unwrap()
                .keys,
            1
        );

        app.deletion(Removable::Project(doomed.id), "Doomed", false)
            .unwrap()
            .run()
            .unwrap();
        app.after_deletion();

        assert!(
            store
                .project_key(owner, doomed.id, Provider::Claude)
                .unwrap()
                .is_none()
        );
        assert!(!db.has_project_key(doomed.id, Provider::Claude).unwrap());
        assert!(
            store
                .project_key(owner, kept.id, Provider::Claude)
                .unwrap()
                .is_some()
        );
        assert!(store.get(owner, Provider::Claude).unwrap().is_some());
        assert!(matches!(
            app.project_keys(kept.id)[0].key.state,
            crate::KeyState::Saved { .. }
        ));
    }

    #[test]
    fn deleting_a_project_removes_its_miniatures_and_no_others() {
        use bardo_domain::{MiniatureShelf, Miniatures as _};

        let db = Arc::new(Database::open_in_memory().unwrap());
        let cache = Arc::new(bardo_storage::MemoryMiniatures::default());
        let repositories = Repositories {
            miniatures: Arc::clone(&cache) as _,
            ..Repositories::shared(Arc::clone(&db), Arc::new(MemorySecretStore::default()))
        };
        let mut app = Bardo::start(repositories, testing::providers(), Some("en-US")).unwrap();
        let doomed = project(&app, "Doomed");
        let kept = project(&app, "Kept");
        let small = |_: &std::path::Path| Some(b"small".to_vec());
        for shelf in [
            MiniatureShelf::Project(doomed.id),
            MiniatureShelf::Project(kept.id),
            MiniatureShelf::Loose,
        ] {
            cache.miniature(shelf, std::path::Path::new("video/scene-1.png"), &small);
        }
        assert_eq!(cache.len(), 3);

        app.deletion(Removable::Project(doomed.id), "Doomed", false)
            .unwrap()
            .run()
            .unwrap();
        app.after_deletion();

        assert_eq!(cache.len(), 2);
        let never = |_: &std::path::Path| -> Option<Vec<u8>> { panic!("still on its shelf") };
        for shelf in [MiniatureShelf::Project(kept.id), MiniatureShelf::Loose] {
            assert!(
                cache
                    .miniature(shelf, std::path::Path::new("video/scene-1.png"), &never)
                    .is_some()
            );
        }
    }

    #[test]
    fn costs_keep_their_totals_and_names_after_a_deletion() {
        let mut s = setup();
        let (space, channel, video) = filled(&s, "Space");
        let (_, sea_channel, sea_video) = filled(&s, "Sea");
        cost(&s.app, channel.id, Some(video.id));
        cost(&s.app, channel.id, None);
        cost(&s.app, sea_channel.id, Some(sea_video.id));
        let job = held_job(&s.app, format!("{{\"project\":\"{}\"}}", video.id));
        s.app.jobs.cancel(job).unwrap();
        let month = s.app.current_month();
        let before = s.app.costs(month).unwrap();

        s.app
            .deletion(Removable::Video(sea_video.id), "Apollo", false)
            .unwrap()
            .run()
            .unwrap();
        s.app
            .deletion(Removable::Project(space.id), "Space", false)
            .unwrap()
            .run()
            .unwrap();

        let after = s.app.costs(month).unwrap();
        assert_eq!(after.total, before.total);
        assert_eq!(after.providers, before.providers);
        assert_eq!(after.projects.len(), 1);
        assert_eq!(after.deleted_projects.len(), 1);
        let deleted = &after.deleted_projects[0];
        assert_eq!(deleted.name.as_deref(), Some("Space"));
        assert_eq!(deleted.amount, Money::parse("2.50").unwrap());
        assert!(deleted.deleted.is_some());
        assert_eq!(after.videos.len(), 2);
        assert!(after.videos.iter().all(|row| row.deleted.is_some()));
        assert!(
            after
                .videos
                .iter()
                .all(|row| row.name.as_deref() == Some("Apollo"))
        );
        let space_channel = after
            .channels
            .iter()
            .find(|row| row.amount == Money::parse("2.50").unwrap());
        assert_eq!(
            space_channel.unwrap().name.as_deref(),
            Some("Space channel")
        );

        let named = |app: &Bardo| {
            let jobs = app.job_groups_for(crate::ProjectFilter::All);
            let job = jobs.finished.iter().find(|one| one.id() == job);
            job.unwrap().origin().project_name.clone()
        };
        assert_eq!(named(&s.app).as_deref(), Some("Space"));
        let read = s.app.jobs_revision();
        s.app.forget_deleted_name(space.id.as_uuid()).unwrap();
        assert!(s.app.jobs_revision() > read, "Jobs reads its rows again");
        assert_eq!(named(&s.app), None);
        let forgotten = s.app.costs(month).unwrap();
        assert_eq!(forgotten.total, before.total);
        let row = &forgotten.deleted_projects[0];
        assert_eq!(row.name, None);
        assert_eq!(
            row.deleted.as_ref().unwrap().short_id,
            bardo_domain::short_id(space.id.as_uuid())
        );
        assert_eq!(row.amount, Money::parse("2.50").unwrap());
        // Its video is forgotten with it; the other project's is not.
        let named: Vec<_> = forgotten
            .videos
            .iter()
            .filter_map(|row| row.name.clone())
            .collect();
        assert_eq!(named, ["Apollo"]);
    }
}
