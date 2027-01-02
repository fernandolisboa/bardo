//! A dossier's media pool (#440, docs/spec/dossier.md *Searching*,
//! *Choosing*, ADR-0056 points 1, 3 and 4): *Search the banks* runs the
//! media terms on every bank switched on, in a free job that keeps each
//! term and bank it searched; what it keeps waits in the pool with its
//! thumbnail. Approving a candidate downloads its file in the media
//! download job, through the fetcher, and the media sidecar reads it with
//! its own demuxer before it becomes found media with its licence record.
//!
//! Nothing here is paid: the banks' own limits are the only ones, and each
//! adapter keeps them. A bank that fails or reaches its limit is left out
//! of the rest of that search, and the tally says why.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

use bardo_domain::{
    AssetSource, BankCode, BankError, BankFailure, BankKey, BankKeys, CandidateFiles, CandidateId,
    CandidateState, FileFormat, FoundKind, Job, JobFailure, JobFailureKind, JobId, JobKind,
    KeyNeed, LeftOutCount, LicenceRecord, LicenceRecordId, LookProblem, MediaAsset, MediaAssetId,
    MediaAssetRepository, MediaBank, MediaCandidate, MediaKind, MediaPoolRepository,
    MediaRightsRepository, PictureSize, PoolError, PoolThumbnails, ProfileId, Progress,
    ProjectFiles, RepositoryError, SearchQuery, SearchTally, Stop, ThemeRepository, VideoProjectId,
    candidate_of, found_credit_line, frame_time, look_problem, sift,
};
use bardo_media::MediaEngine;
use serde::{Deserialize, Serialize};

use crate::custom_banks::BankBook;
use crate::declared_imports::PICTURE_SIDE_MAX;
use crate::jobs::{JobContext, JobHandler};
use crate::scenes::{id, parse, to_json, unexpected};
use crate::{Bardo, Text};

/// The codecs a downloaded picture may have: the ones its formats hold.
const PICTURE_CODECS: [&str; 3] = ["mjpeg", "png", "webp"];

/// The term a bank's *Test search* asks for.
pub const TEST_TERM: &str = "moon";

#[derive(Debug, thiserror::Error)]
pub enum MediaPoolError {
    #[error("video project not found")]
    ProjectNotFound,
    #[error("the candidate is not in the pool")]
    NotFound,
    #[error(transparent)]
    Pool(#[from] PoolError),
    /// The dossier has no media term to search with.
    #[error("no media terms")]
    NoTerms,
    /// No bank is switched on.
    #[error("no media bank is switched on")]
    NoBanks,
    /// The video's pool is being searched already.
    #[error("a search is running")]
    Searching,
    /// The candidate's file is being downloaded already.
    #[error("the file is being downloaded")]
    Downloading,
    /// Only a reviewed candidate has a look line to edit.
    #[error("the candidate is not reviewed")]
    NotReviewed,
    /// A look line is at most 200 characters.
    #[error("the look line is too long")]
    LookTooLong,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl MediaPoolError {
    /// What the Media tab says.
    pub fn message(&self) -> Text {
        match self {
            MediaPoolError::ProjectNotFound => Text::ProjectNotFound,
            MediaPoolError::NotFound | MediaPoolError::Pool(PoolError::NotFound) => {
                Text::PoolNotFound
            }
            MediaPoolError::Pool(PoolError::AlreadyApproved) => Text::PoolAlreadyApproved,
            MediaPoolError::Pool(PoolError::NotOffered) => Text::PoolNotOffered,
            MediaPoolError::Pool(PoolError::NeedsReview) => Text::PoolNeedsReview,
            MediaPoolError::Pool(PoolError::WarnedOfLogo) => Text::PoolWarnedOfLogo,
            MediaPoolError::NotReviewed => Text::ReviewNotYet,
            MediaPoolError::LookTooLong => Text::ReviewLookTooLong,
            MediaPoolError::Pool(PoolError::Downloaded) => Text::PoolDownloaded,
            MediaPoolError::Pool(PoolError::NotApproved) => Text::PoolNotApproved,
            MediaPoolError::NoTerms => Text::PoolNoTerms,
            MediaPoolError::NoBanks => Text::PoolNoBanks,
            MediaPoolError::Searching => Text::PoolSearching,
            MediaPoolError::Downloading => Text::PoolDownloading,
            MediaPoolError::Repository(_) => Text::PoolNotSaved,
        }
    }
}

/// Where a candidate's file is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Download {
    /// Not asked for: the candidate waits, or was rejected.
    None,
    /// Queued or downloading.
    Running,
    /// The last download failed; the Jobs panel says why.
    Failed,
    /// Approved, with no download queued: *Download* asks again.
    Wanted,
    /// In the project, as found media.
    Done,
}

/// A candidate as the pool grid shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct PoolItem {
    pub candidate: MediaCandidate,
    /// Why its look line may not reach a prompt, once reviewed (#441).
    pub look_problem: Option<LookProblem>,
    /// The names of the confirmed entries its review says it illustrates,
    /// as the dossier holds them now.
    pub illustrates: Vec<String>,
    /// Its thumbnail on this computer, while the cache keeps it.
    pub thumbnail: Option<PathBuf>,
    pub download: Download,
    /// Why it cannot be approved now, if it cannot.
    pub not_approvable: Option<PoolError>,
}

/// What stands on a candidate's card where *Approve* would (#460).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// *Approve* is offered: it waits, or it was rejected and may come back.
    Approve,
    /// It cannot be approved now, and this line says why.
    Blocked(Text),
    /// Approved: where its file is.
    File(Download),
}

impl PoolItem {
    /// What the card shows where *Approve* would stand: the button, the
    /// reason it cannot be approved, or where its file is.
    pub fn standing(&self) -> Standing {
        if self.download != Download::None {
            return Standing::File(self.download);
        }
        match self.not_approvable {
            None => Standing::Approve,
            Some(PoolError::NeedsReview) => Standing::Blocked(Text::PoolWaitsReview),
            Some(PoolError::WarnedOfLogo) => Standing::Blocked(Text::PoolWarnedLogoState),
            Some(why) => Standing::Blocked(MediaPoolError::Pool(why).message()),
        }
    }

    /// Whether *Reject* is offered: not twice, and not once its file is in
    /// the project.
    pub fn rejectable(&self) -> bool {
        self.candidate.state != CandidateState::Rejected && self.download != Download::Done
    }

    /// Whether *Download again* is offered: approved, with no download
    /// running and no file yet.
    pub fn retryable(&self) -> bool {
        matches!(self.download, Download::Failed | Download::Wanted)
    }
}

/// A video's media pool as the Media tab shows it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MediaPool {
    /// Ranked: approved first, then waiting; within each, reviewed ones by
    /// fit, best first, then the ones not reviewed yet, oldest first.
    pub shown: Vec<PoolItem>,
    /// Waiting candidates the review warned of a watermark, ranked as
    /// `shown`: hidden unless the user shows hidden ones (#441).
    pub watermarked: Vec<PoolItem>,
    /// A review of this pool is queued or running, with its progress.
    pub reviewing: Option<Progress>,
    /// Rejected candidates, oldest first: they stay rejected.
    pub rejected: Vec<PoolItem>,
    /// Candidates under a licence not offered now (ShareAlike, with *Allow
    /// ShareAlike licences* off): kept, never shown.
    pub hidden: usize,
    /// What the last search found and left out.
    pub tally: SearchTally,
    /// A search of this pool is queued or running, with its progress.
    pub searching: Option<Progress>,
    /// The banks switched on.
    pub banks_on: Vec<BankCode>,
    /// Shown and hidden watermarked candidates without a kept thumbnail.
    pub missing_thumbnails: usize,
}

impl MediaPool {
    /// Whether a bank of the pool's candidates asks to be named and
    /// linked where its results appear (Pexels, Pixabay).
    /// A hidden watermarked candidate counts: the user may show it.
    pub fn shows(&self, bank: BankCode) -> bool {
        self.shown
            .iter()
            .chain(&self.watermarked)
            .any(|item| item.candidate.bank == bank)
    }

    /// The candidate `id`, wherever the pool lists it.
    pub fn item(&self, id: CandidateId) -> Option<&PoolItem> {
        self.shown
            .iter()
            .chain(&self.watermarked)
            .chain(&self.rejected)
            .find(|item| item.candidate.id == id)
    }
}

/// Where `item` ranks in the pool: approved first; then reviewed ones by
/// fit, best first; then the ones not reviewed yet.
fn rank(item: &PoolItem) -> (bool, bool, std::cmp::Reverse<u8>) {
    let candidate = &item.candidate;
    (
        candidate.state != CandidateState::Approved,
        candidate.review.is_none(),
        std::cmp::Reverse(candidate.review.as_ref().map_or(0, |review| review.fit)),
    )
}

/// A media bank as Settings › Media banks shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BankSetting {
    pub bank: BankCode,
    pub on: bool,
    pub key: KeyNeed,
    pub key_saved: bool,
}

/// Why a bank's setting was not changed.
#[derive(Debug, thiserror::Error)]
pub enum BankSettingError {
    /// A bank that needs a key cannot be switched on without one.
    #[error("the bank needs a key")]
    NeedsKey,
    /// The bank needs no key.
    #[error("the bank takes no key")]
    TakesNoKey,
    /// A custom bank's test search has not found results since its
    /// description was added (#443).
    #[error("the bank's test search has not found results yet")]
    NotTested,
    /// Another custom bank has that name.
    #[error("another bank has that name")]
    NameTaken,
    /// No such custom bank.
    #[error("the bank is not there")]
    NoSuchBank,
    #[error(transparent)]
    Key(#[from] bardo_domain::BankKeyError),
    #[error("the key could not be kept: {0}")]
    Secret(#[from] bardo_domain::SecretStoreError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl BankSettingError {
    pub fn message(&self) -> Text {
        match self {
            BankSettingError::NeedsKey => Text::BanksNeedsKey,
            BankSettingError::TakesNoKey => Text::BanksTakesNoKey,
            BankSettingError::NotTested => Text::CustomBankNotTested,
            BankSettingError::NameTaken => Text::CustomBankNameTaken,
            BankSettingError::NoSuchBank => Text::BanksNotSaved,
            BankSettingError::Key(_) => Text::BanksKeyInvalid,
            BankSettingError::Secret(_) | BankSettingError::Repository(_) => Text::BanksNotSaved,
        }
    }
}

/// Whether `bank` is on: the user's switch, else on for a bank that needs
/// no key and off for one that does.
fn switched_on(switches: &[(BankCode, bool)], bank: BankCode) -> bool {
    switches
        .iter()
        .find(|(code, _)| *code == bank)
        .map_or(bank.key() == KeyNeed::None, |(_, on)| *on)
}

/// The key `bank` is searched with: none for a bank that needs none.
fn key_for(
    keys: &dyn BankKeys,
    owner: ProfileId,
    bank: BankCode,
    needs_key: bool,
) -> Result<Option<BankKey>, BankError> {
    if !needs_key {
        return Ok(None);
    }
    match keys.bank_key(owner, bank) {
        Ok(Some(key)) => Ok(Some(key)),
        Ok(None) => Err(BankError::NoKey),
        Err(error) => Err(BankError::Unreachable(format!(
            "the key could not be read: {error}"
        ))),
    }
}

/// A search's payload: the terms, the banks and the ShareAlike choice as
/// they were when the user asked.
#[derive(Debug, Serialize, Deserialize)]
struct SearchPayload {
    project: String,
    terms: Vec<String>,
    banks: Vec<String>,
    share_alike: bool,
}

/// Where a search goes on from: each term (by position) and bank it
/// searched, and what it counted so far.
#[derive(Debug, Default, Serialize, Deserialize)]
struct SearchCheckpoint {
    done: Vec<(usize, String)>,
    added: usize,
    /// The candidates it added, by id (#512).
    #[serde(default)]
    found: Vec<String>,
    /// Licence, networks, hosts, known.
    left_out: [usize; 4],
    failed: Vec<(String, String)>,
}

impl SearchCheckpoint {
    fn did(&self, term: usize, bank: BankCode) -> bool {
        self.done
            .iter()
            .any(|(at, code)| *at == term && *code == bank.code())
    }

    fn failed(&self, bank: BankCode) -> bool {
        self.failed.iter().any(|(code, _)| *code == bank.code())
    }

    fn count(&mut self, left_out: LeftOutCount) {
        self.left_out[0] += left_out.licence;
        self.left_out[1] += left_out.networks;
        self.left_out[2] += left_out.hosts;
        self.left_out[3] += left_out.known;
    }

    fn tally(&self, finished_at: SystemTime) -> SearchTally {
        SearchTally {
            added: self.added,
            left_out: LeftOutCount {
                licence: self.left_out[0],
                networks: self.left_out[1],
                hosts: self.left_out[2],
                known: self.left_out[3],
            },
            failed: self
                .failed
                .iter()
                .filter_map(|(bank, why)| Some((bank.parse().ok()?, BankFailure::from_code(why)?)))
                .collect(),
            finished_at: Some(finished_at),
        }
    }
}

/// Searches the media banks for a video's media terms
/// (`JobKind::MediaSearch`).
pub(crate) struct MediaSearchHandler {
    pub(crate) owner: ProfileId,
    pub(crate) themes: Arc<dyn ThemeRepository>,
    pub(crate) pool: Arc<dyn MediaPoolRepository>,
    pub(crate) thumbnails: Arc<dyn PoolThumbnails>,
    pub(crate) keys: Arc<dyn BankKeys>,
    pub(crate) banks: BankBook,
}

impl JobHandler for MediaSearchHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: SearchPayload = parse(payload)?;
        let project: VideoProjectId = id(&payload.project)?;
        if self.themes.project(project).map_err(unexpected)?.is_none() {
            // Deleted meanwhile: nothing to search for.
            return Ok(());
        }
        // Each bank with the description a custom one is held to, read
        // once for the run. A custom bank removed, replaced (so untested)
        // or switched off since the search was asked for is left out: a
        // description is only searched once its test found results.
        let switches = self.pool.bank_switches(self.owner).map_err(unexpected)?;
        let banks: Vec<(Arc<dyn MediaBank>, Option<bardo_domain::BankDescription>)> = payload
            .banks
            .iter()
            .filter_map(|code| code.parse::<BankCode>().ok())
            .filter_map(|code| match code.custom() {
                Some(id) => {
                    let (adapter, bank) = self.banks.described(id)?;
                    let on = switches.iter().any(|(held, on)| *held == code && *on);
                    (bank.tested && on).then_some((adapter, Some(bank.description)))
                }
                None => Some((self.banks.bank(code)?, None)),
            })
            .collect();
        let mut state: SearchCheckpoint = match cx.checkpoint() {
            Some(checkpoint) => parse(checkpoint)?,
            None => SearchCheckpoint::default(),
        };
        let total = (payload.terms.len() * banks.len()) as u64;
        for (at, term) in payload.terms.iter().enumerate() {
            for (bank, description) in &banks {
                let code = bank.code();
                let needs_key = match description {
                    Some(description) => description.needs_key(),
                    None => code.key() == KeyNeed::Required,
                };
                if state.did(at, code) {
                    continue;
                }
                if cx.should_stop() {
                    return Ok(());
                }
                // A bank that failed sits the rest of this search out.
                let mut added = Vec::new();
                if !state.failed(code) {
                    let searched = key_for(&*self.keys, self.owner, code, needs_key)
                        .and_then(|key| bank.search(&SearchQuery::first(term, code), key.as_ref()));
                    match searched {
                        Ok(results) => {
                            let pool = self.pool.candidates(project).map_err(unexpected)?;
                            let sifted =
                                sift(results, payload.share_alike, &pool, description.as_ref());
                            let now = bardo_domain::now();
                            added = sifted
                                .kept
                                .iter()
                                .map(|kept| candidate_of(project, term, kept, now))
                                .collect();
                            self.pool.add_candidates(&added).map_err(unexpected)?;
                            state.added += added.len();
                            let ids = added.iter().map(|candidate| candidate.id.to_string());
                            state.found.extend(ids);
                            state.count(sifted.left_out);
                        }
                        Err(BankError::Stopped) => return Ok(()),
                        Err(error) => {
                            tracing::info!("{code} did not answer a search: {error}");
                            if let Some(why) = BankFailure::of(&error) {
                                state
                                    .failed
                                    .push((code.code().into_owned(), why.code().into()));
                            }
                        }
                    }
                }
                state.done.push((at, code.code().into_owned()));
                let progress = Progress::of(state.done.len() as u64, total);
                cx.save_checkpoint(to_json(&state), progress)
                    .map_err(unexpected)?;
                // Thumbnails last: one the bank does not give now is
                // fetched again when the pool is shown.
                for candidate in &added {
                    if cx.should_stop() {
                        return Ok(());
                    }
                    match bank.thumbnail(&candidate.files()) {
                        Ok(jpeg) => {
                            if let Err(error) = self.thumbnails.keep(candidate.id, &jpeg) {
                                tracing::warn!("a thumbnail could not be kept: {error}");
                            }
                        }
                        Err(BankError::Limit { .. }) | Err(BankError::Stopped) => break,
                        Err(error) => tracing::info!("a thumbnail was not fetched: {error}"),
                    }
                }
            }
        }
        self.pool
            .save_search_tally(project, &state.tally(bardo_domain::now()))
            .map_err(unexpected)
    }
}

/// The candidates the search `job` added, as far as it got; none for any
/// other job.
pub(crate) fn search_added(job: &Job) -> Vec<CandidateId> {
    if job.kind() != JobKind::MediaSearch {
        return Vec::new();
    }
    job.checkpoint()
        .and_then(|saved| serde_json::from_str::<SearchCheckpoint>(saved).ok())
        .map(|state| state.found)
        .unwrap_or_default()
        .iter()
        .filter_map(|id| uuid::Uuid::parse_str(id).ok())
        .map(CandidateId::from)
        .collect()
}

/// The candidate whose file the download `job` asks for, and its video.
pub(crate) fn download_of(job: &Job) -> Option<(VideoProjectId, CandidateId)> {
    if job.kind() != JobKind::MediaDownload {
        return None;
    }
    let payload: DownloadPayload = serde_json::from_str(job.payload()).ok()?;
    let video = uuid::Uuid::parse_str(&payload.project).ok()?;
    let candidate = uuid::Uuid::parse_str(&payload.candidate).ok()?;
    Some((video.into(), candidate.into()))
}

/// A download's payload.
#[derive(Debug, Serialize, Deserialize)]
struct DownloadPayload {
    project: String,
    candidate: String,
    /// *Allow ShareAlike licences* when it was approved.
    #[serde(default)]
    share_alike: bool,
}

/// What a job says when a bank does not give a file.
fn download_failure(bank: BankCode, error: BankError) -> JobFailure {
    let kind = match &error {
        BankError::NoKey => JobFailureKind::MissingKey,
        BankError::KeyRefused => JobFailureKind::KeyRejected,
        BankError::Limit { .. } => JobFailureKind::LimitReached,
        BankError::Unreachable(_) => JobFailureKind::ProviderUnavailable,
        BankError::Answer(_) => JobFailureKind::UnexpectedAnswer,
        BankError::Refused(_) | BankError::Gone => JobFailureKind::DownloadRefused,
        BankError::Write(_) => JobFailureKind::Files,
        BankError::Stopped => JobFailureKind::CutShort,
    };
    JobFailure::new(kind, format!("{bank}: {error}"))
}

/// Downloads an approved candidate's file (`JobKind::MediaDownload`).
pub(crate) struct MediaDownloadHandler {
    pub(crate) owner: ProfileId,
    pub(crate) pool: Arc<dyn MediaPoolRepository>,
    pub(crate) assets: Arc<dyn MediaAssetRepository>,
    pub(crate) rights: Arc<dyn MediaRightsRepository>,
    pub(crate) files: Arc<dyn ProjectFiles>,
    pub(crate) media: Arc<dyn MediaEngine>,
    pub(crate) keys: Arc<dyn BankKeys>,
    pub(crate) banks: BankBook,
    /// Where a file is written while it downloads, outside the project.
    pub(crate) downloads: PathBuf,
}

impl MediaDownloadHandler {
    fn candidate(
        &self,
        project: VideoProjectId,
        candidate: CandidateId,
    ) -> Result<Option<MediaCandidate>, JobFailure> {
        Ok(self
            .pool
            .candidates(project)
            .map_err(unexpected)?
            .into_iter()
            .find(|held| held.id == candidate))
    }

    /// Reads the downloaded `file` with its own demuxer and makes the found
    /// asset it is: a JPEG, PNG or WebP picture of at most 12,000 pixels a
    /// side, or footage at least a frame long, of the candidate's kind.
    fn read(
        &self,
        candidate: &MediaCandidate,
        file: &str,
        format: FileFormat,
    ) -> Result<MediaAsset, JobFailure> {
        let refused = |why: String| JobFailure::new(JobFailureKind::Media, why);
        if format.kind() != candidate.kind {
            return Err(refused(format!(
                "the bank gave a {} for a {}",
                format.kind().code(),
                candidate.kind.code()
            )));
        }
        let path = self.files.path(candidate.project, file);
        let info = self
            .media
            .probe_downloaded(&path, format.demuxer())
            .map_err(|error| refused(format!("the file cannot be read: {error}")))?;
        let video = info
            .video
            .ok_or_else(|| refused("the file holds no picture".into()))?;
        let (kind, duration) = match format.kind() {
            FoundKind::Picture => {
                if !PICTURE_CODECS.contains(&video.codec.as_str()) {
                    return Err(refused(format!("a picture in {}", video.codec)));
                }
                if video.width > PICTURE_SIDE_MAX || video.height > PICTURE_SIDE_MAX {
                    return Err(refused(format!(
                        "the picture is larger than {PICTURE_SIDE_MAX} pixels on a side"
                    )));
                }
                (MediaKind::Picture, Duration::ZERO)
            }
            FoundKind::Footage => {
                if info.duration < frame_time(1) {
                    return Err(refused("the footage is shorter than a frame".into()));
                }
                (MediaKind::Video, info.duration)
            }
        };
        let name = if candidate.title.is_empty() {
            file.to_owned()
        } else {
            candidate.title.clone()
        };
        Ok(MediaAsset {
            id: MediaAssetId::new(),
            project: candidate.project,
            owner: self.owner,
            kind,
            source: AssetSource::Found,
            file: file.to_owned(),
            name,
            duration,
            picture: Some(PictureSize::new(video.width, video.height)),
            imported_at: bardo_domain::now(),
        })
    }
}

/// The licence record a candidate's downloaded asset keeps.
fn record_of(
    candidate: &MediaCandidate,
    asset: &MediaAsset,
    size: u64,
    checksum: &str,
) -> LicenceRecord {
    // A custom bank's licence is its description's claim, kept with the
    // raw value and the description's name and version (#443).
    let claim = candidate
        .bank
        .custom()
        .and_then(|_| bardo_domain::read_claim(&candidate.raw_licence));
    LicenceRecord {
        id: LicenceRecordId::new(),
        project: candidate.project,
        asset: asset.id,
        bank: match &claim {
            Some((name, _)) => name.clone(),
            None => candidate.bank.code().into_owned(),
        },
        result_id: candidate.result_id.clone(),
        page: candidate.page.clone(),
        raw_licence: candidate.raw_licence.clone(),
        title: candidate.title.clone(),
        author: candidate.author.clone(),
        author_page: candidate.author_page.clone(),
        licence: candidate.licence,
        stated: candidate.stated.clone(),
        mapping: claim.map(|(_, mapping)| mapping),
        credit_line: found_credit_line(candidate),
        conditions: candidate.licence.conditions(),
        found_at: candidate.found_at,
        downloaded_at: bardo_domain::now(),
        size,
        checksum: checksum.to_owned(),
    }
}

impl JobHandler for MediaDownloadHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: DownloadPayload = parse(payload)?;
        let project: VideoProjectId = id(&payload.project)?;
        let wanted: CandidateId = id(&payload.candidate)?;
        let Some(candidate) = self.candidate(project, wanted)? else {
            return Ok(());
        };
        // Rejected meanwhile, downloaded by an earlier run, or a stored row
        // that may not be downloaded (a package carries any row).
        if candidate.downloadable(payload.share_alike).is_err() {
            return Ok(());
        }
        let mut candidate = candidate.cleaned();
        let bank = self
            .banks
            .bank(candidate.bank)
            // A custom bank removed since its candidate was found.
            .ok_or_else(|| {
                JobFailure::new(
                    JobFailureKind::DownloadRefused,
                    format!("{}: the bank was removed", candidate.bank),
                )
            })?;
        let key = key_for(
            &*self.keys,
            self.owner,
            candidate.bank,
            self.banks.needs_key(candidate.bank),
        )
        .map_err(|error| download_failure(candidate.bank, error))?;
        if cx.should_stop() {
            return Ok(());
        }
        // Written outside the project first, under this job's own name: a
        // stopped download starts over, another job never shares the file,
        // and the project only ever sees a whole one.
        std::fs::create_dir_all(&self.downloads)
            .map_err(|error| JobFailure::new(JobFailureKind::Files, error.to_string()))?;
        let part = self.downloads.join(format!("{}.part", cx.id()));
        let written = bardo_storage::SteadyFile::create(&part)
            .map_err(|error| JobFailure::new(JobFailureKind::Files, error.to_string()))
            .and_then(|file| {
                let mut file = std::io::BufWriter::new(file);
                let stop = Stop::when(cx.stopping());
                let downloaded = bank
                    .download(
                        &candidate.files(),
                        key.as_ref(),
                        &mut file,
                        &stop,
                        &mut |_| {},
                    )
                    .map_err(|error| download_failure(candidate.bank, error))?;
                std::io::Write::flush(&mut file)
                    .map_err(|error| JobFailure::new(JobFailureKind::Files, error.to_string()))?;
                Ok(downloaded)
            });
        let downloaded = match written {
            Ok(downloaded) => downloaded,
            Err(failure) => {
                let _ = std::fs::remove_file(&part);
                if failure.kind == JobFailureKind::CutShort && cx.should_stop() {
                    return Ok(());
                }
                return Err(failure);
            }
        };
        // Rejected, or its video deleted, while it downloaded: nothing is
        // kept, and the video's folder is not made again.
        if !self.still_wanted(project, wanted)? {
            let _ = std::fs::remove_file(&part);
            return Ok(());
        }
        // Named by its checksum: the same file is never kept twice.
        let file = format!("{}.{}", downloaded.checksum, downloaded.format.extension());
        if let Some(asset) = self.found_asset(project, &file)? {
            let _ = std::fs::remove_file(&part);
            candidate.asset = Some(asset);
            return self.keep_if_wanted(project, &candidate);
        }
        let copied = self.files.copy_in(project, &file, &part);
        let _ = std::fs::remove_file(&part);
        copied.map_err(|error| JobFailure::new(JobFailureKind::Files, error.to_string()))?;
        let asset = match self.read(&candidate, &file, downloaded.format) {
            Ok(asset) => asset,
            Err(failure) => {
                self.remove_unless_held(project, &file)?;
                // Back in the pool, waiting, unless rejected meanwhile:
                // approving it again downloads it again.
                if self.still_wanted(project, wanted)? {
                    candidate.state = CandidateState::Waiting;
                    self.pool.update_candidate(&candidate).map_err(unexpected)?;
                }
                return Err(failure);
            }
        };
        // Read again: rejected while it was read, it is not kept.
        if !self.still_wanted(project, wanted)? {
            self.remove_unless_held(project, &file)?;
            return Ok(());
        }
        let record = record_of(&candidate, &asset, downloaded.size, &downloaded.checksum);
        let saved = record.check(&asset).map_err(unexpected).and_then(|()| {
            self.rights
                .save_found_asset(&asset, &record)
                .map_err(unexpected)
        });
        if let Err(failure) = saved {
            self.remove_unless_held(project, &file)?;
            return Err(failure);
        }
        candidate.asset = Some(asset.id);
        self.keep_if_wanted(project, &candidate)
    }
}

impl MediaDownloadHandler {
    /// Whether `wanted` is still approved with no file: not rejected, nor
    /// its video deleted, nor downloaded by another job.
    fn still_wanted(
        &self,
        project: VideoProjectId,
        wanted: CandidateId,
    ) -> Result<bool, JobFailure> {
        Ok(self
            .candidate(project, wanted)?
            .is_some_and(|now| now.state == CandidateState::Approved && now.asset.is_none()))
    }

    /// The found asset of `project` whose file is `file`.
    fn found_asset(
        &self,
        project: VideoProjectId,
        file: &str,
    ) -> Result<Option<MediaAssetId>, JobFailure> {
        Ok(self
            .assets
            .media_assets(project)
            .map_err(unexpected)?
            .into_iter()
            .find(|asset| asset.file == file && asset.source == AssetSource::Found)
            .map(|asset| asset.id))
    }

    /// Removes `file` from the project unless a found asset holds it (the
    /// same file, kept by another candidate's download).
    fn remove_unless_held(&self, project: VideoProjectId, file: &str) -> Result<(), JobFailure> {
        if self.found_asset(project, file)?.is_none() {
            let _ = self.files.remove(project, file);
        }
        Ok(())
    }

    /// Saves `candidate` with its asset, unless it was rejected meanwhile;
    /// the asset then stays in the project with its record, as a found
    /// asset any download kept.
    fn keep_if_wanted(
        &self,
        project: VideoProjectId,
        candidate: &MediaCandidate,
    ) -> Result<(), JobFailure> {
        if self.still_wanted(project, candidate.id)? {
            self.pool.update_candidate(candidate).map_err(unexpected)?;
        }
        Ok(())
    }
}

/// Fetches thumbnails the cache no longer keeps (a week went by, or the
/// pool came with a version or a package). It holds no UI state, so the
/// Media tab runs it off the UI thread; nothing is paid.
#[derive(Clone)]
pub struct ThumbnailFetch {
    wanted: Vec<(CandidateId, BankCode, CandidateFiles)>,
    banks: BankBook,
    thumbnails: Arc<dyn PoolThumbnails>,
}

impl ThumbnailFetch {
    /// Fetches each missing thumbnail until `stop` is set; a bank that
    /// fails is not asked again in this run. Returns how many it kept.
    /// Blocks: call it off the UI thread.
    pub fn run(&self, stop: &AtomicBool) -> usize {
        let mut kept = 0;
        let mut failed: Vec<BankCode> = Vec::new();
        for (candidate, code, files) in &self.wanted {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            if failed.contains(code) {
                continue;
            }
            let Some(bank) = self.banks.bank(*code) else {
                continue;
            };
            match bank.thumbnail(files) {
                Ok(jpeg) => {
                    if self.thumbnails.keep(*candidate, &jpeg).is_ok() {
                        kept += 1;
                    }
                }
                Err(error) => {
                    tracing::info!("a thumbnail was not fetched: {error}");
                    if !matches!(error, BankError::Refused(_) | BankError::Gone) {
                        failed.push(*code);
                    }
                }
            }
        }
        kept
    }
}

/// A candidate's larger picture, fetched through the fetcher to look at
/// and never kept. Runs off the UI thread.
#[derive(Clone)]
pub struct CandidatePreview {
    bank: Arc<dyn MediaBank>,
    files: CandidateFiles,
}

impl CandidatePreview {
    /// The preview as a JPEG. Blocks: call it off the UI thread.
    pub fn run(&self) -> Result<Vec<u8>, BankFailure> {
        self.bank
            .preview(&self.files)
            .map_err(|error| BankFailure::of(&error).unwrap_or(BankFailure::Answer))
    }
}

/// A bank's *Test search* in Settings: one small search with the saved
/// key. Runs off the UI thread.
#[derive(Clone)]
pub struct BankTest {
    bank: Arc<dyn MediaBank>,
    key: Option<BankKey>,
    /// A custom bank's description, which its test is of (#443).
    description: Option<bardo_domain::BankDescription>,
}

/// One result a *Test search* found, as Settings lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestResult {
    pub title: String,
    /// The licence Bardo would offer it under, if any (ShareAlike counted
    /// as offered: the test shows how the bank's values are read).
    pub licence: Option<bardo_domain::LicenceCode>,
}

/// What a *Test search* found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestFound {
    pub count: usize,
    /// A custom bank's results a search would leave out: off its
    /// description's hosts, or under a licence it does not map to one
    /// Bardo offers.
    pub left_out: usize,
    /// The first results with their licences.
    pub first: Vec<TestResult>,
}

impl BankTest {
    /// The custom bank's description the test is of, if a custom bank.
    pub fn description(&self) -> Option<&bardo_domain::BankDescription> {
        self.description.as_ref()
    }

    /// What the bank gave for [`TEST_TERM`]. Blocks: call it off the UI
    /// thread.
    pub fn run(&self) -> Result<TestFound, BankFailure> {
        let query = SearchQuery {
            per_page: 3,
            ..SearchQuery::first(TEST_TERM, self.bank.code())
        };
        let mut results = self
            .bank
            .search(&query, self.key.as_ref())
            .map_err(|error| BankFailure::of(&error).unwrap_or(BankFailure::Answer))?;
        // A custom bank's result counts only when a search would keep it:
        // its addresses on the hosts its description lists, its licence
        // one Bardo offers.
        let mut left_out = 0;
        if let Some(description) = &self.description {
            let sifted = bardo_domain::sift(results, true, &[], Some(description));
            let tally = &sifted.left_out;
            left_out = tally.hosts + tally.licence + tally.networks;
            results = sifted.kept.into_iter().map(|(result, ..)| result).collect();
        }
        Ok(TestFound {
            count: results.len(),
            left_out,
            first: results
                .iter()
                .take(3)
                .map(|result| TestResult {
                    title: bardo_domain::clean_credit(&result.title),
                    licence: bardo_domain::pick_licence(&result.stated, true).ok(),
                })
                .collect(),
        })
    }
}

impl Bardo {
    pub(crate) fn pool_video(
        &self,
        video: VideoProjectId,
    ) -> Result<VideoProjectId, MediaPoolError> {
        self.themes
            .project(video)?
            .filter(|project| project.owner == self.profile.id)
            .map(|project| project.id)
            .ok_or(MediaPoolError::ProjectNotFound)
    }

    pub(crate) fn pool_candidate(
        &self,
        video: VideoProjectId,
        candidate: CandidateId,
    ) -> Result<MediaCandidate, MediaPoolError> {
        self.media_pool
            .candidates(video)?
            .into_iter()
            .find(|held| held.id == candidate)
            .ok_or(MediaPoolError::NotFound)
    }

    /// The media pool's jobs of `video`, newest first.
    fn pool_jobs(&self, video: VideoProjectId, kind: JobKind) -> Vec<Job> {
        #[derive(Deserialize)]
        struct Of {
            project: String,
        }
        let project = video.to_string();
        let mut jobs: Vec<Job> = self
            .jobs()
            .into_iter()
            .filter(|job| job.kind() == kind)
            .filter(|job| {
                serde_json::from_str::<Of>(job.payload()).is_ok_and(|of| of.project == project)
            })
            .collect();
        // The queue lists them oldest first.
        jobs.reverse();
        jobs
    }

    fn download_jobs(&self, video: VideoProjectId, candidate: CandidateId) -> Vec<Job> {
        #[derive(Deserialize)]
        struct Of {
            candidate: String,
        }
        let candidate = candidate.to_string();
        self.pool_jobs(video, JobKind::MediaDownload)
            .into_iter()
            .filter(|job| {
                serde_json::from_str::<Of>(job.payload()).is_ok_and(|of| of.candidate == candidate)
            })
            .collect()
    }

    /// The media pool of `video`'s dossier.
    pub fn media_pool(&self, video: VideoProjectId) -> Result<MediaPool, MediaPoolError> {
        let video = self.pool_video(video)?;
        let share_alike = self.profile.allow_share_alike;
        let downloads = self.pool_jobs(video, JobKind::MediaDownload);
        let download_of = |candidate: &MediaCandidate| {
            if candidate.asset.is_some() {
                return Download::Done;
            }
            if candidate.state != CandidateState::Approved {
                return Download::None;
            }
            let id = candidate.id.to_string();
            let last = downloads.iter().find(|job| {
                serde_json::from_str::<DownloadPayload>(job.payload())
                    .is_ok_and(|payload| payload.candidate == id)
            });
            match last.map(Job::state) {
                Some(state) if state.is_active() => Download::Running,
                Some(bardo_domain::JobState::Failed) => Download::Failed,
                _ => Download::Wanted,
            }
        };
        let mut pool = MediaPool {
            tally: self.media_pool.search_tally(video)?,
            searching: self
                .pool_jobs(video, JobKind::MediaSearch)
                .into_iter()
                .find(|job| job.state().is_active())
                .map(|job| job.progress()),
            banks_on: self.banks_switched_on()?,
            ..MediaPool::default()
        };
        let dossier = self.dossiers.dossier(video)?;
        let people = dossier
            .as_ref()
            .map(|dossier| dossier.real_people())
            .unwrap_or_default();
        let names = |ids: &[bardo_domain::DossierEntryId]| -> Vec<String> {
            let Some(dossier) = dossier.as_ref() else {
                return Vec::new();
            };
            ids.iter()
                .filter_map(|id| dossier.entries().iter().find(|entry| entry.id == *id))
                .filter(|entry| entry.state == bardo_domain::EntryState::Confirmed)
                .filter_map(|entry| entry.name.clone())
                .collect()
        };
        for candidate in self.media_pool.candidates(video)? {
            if !candidate.shown(share_alike) {
                pool.hidden += 1;
                continue;
            }
            let (look_problem, illustrates) = match &candidate.review {
                Some(review) => (
                    look_problem(&review.look, &people),
                    names(&review.illustrates),
                ),
                None => (None, Vec::new()),
            };
            let item = PoolItem {
                thumbnail: self.pool_thumbnails.thumbnail(candidate.id),
                download: download_of(&candidate),
                not_approvable: candidate.approvable(share_alike).err(),
                look_problem,
                illustrates,
                candidate,
            };
            if item.candidate.state == CandidateState::Rejected {
                pool.rejected.push(item);
            } else if item.candidate.hidden_for_watermark() {
                pool.missing_thumbnails += usize::from(item.thumbnail.is_none());
                pool.watermarked.push(item);
            } else {
                pool.missing_thumbnails += usize::from(item.thumbnail.is_none());
                pool.shown.push(item);
            }
        }
        // The store gives them oldest first; the sort keeps that order
        // among equals.
        pool.shown.sort_by_key(rank);
        pool.watermarked.sort_by_key(rank);
        pool.reviewing = self
            .review_jobs(video)
            .into_iter()
            .find(|job| job.state().is_active())
            .map(|job| job.progress());
        Ok(pool)
    }

    /// Starts searching the banks switched on for `video`'s media terms:
    /// the ones at `terms`, or all of them when it is empty.
    pub fn search_media_banks(
        &self,
        video: VideoProjectId,
        terms: &[usize],
    ) -> Result<JobId, MediaPoolError> {
        let video = self.pool_video(video)?;
        let dossier = self
            .dossiers
            .dossier(video)?
            .ok_or(MediaPoolError::NoTerms)?;
        let all = dossier.media_terms();
        let chosen: Vec<String> = if terms.is_empty() {
            all.iter().map(|term| term.term.clone()).collect()
        } else {
            terms
                .iter()
                .filter_map(|at| all.get(*at))
                .map(|term| term.term.clone())
                .collect()
        };
        if chosen.is_empty() {
            return Err(MediaPoolError::NoTerms);
        }
        let banks: Vec<String> = self
            .banks_switched_on()?
            .into_iter()
            .map(|bank| bank.code().into_owned())
            .collect();
        if banks.is_empty() {
            return Err(MediaPoolError::NoBanks);
        }
        if self
            .pool_jobs(video, JobKind::MediaSearch)
            .iter()
            .any(|job| job.state().is_active())
        {
            return Err(MediaPoolError::Searching);
        }
        let payload = SearchPayload {
            project: video.to_string(),
            terms: chosen,
            banks,
            share_alike: self.profile.allow_share_alike,
        };
        let job = Job::new(self.profile.id, JobKind::MediaSearch, to_json(&payload));
        Ok(self.jobs.enqueue(job)?)
    }

    /// *Approve*, pressed by the user: `candidate` is approved and its file
    /// starts downloading.
    pub fn approve_candidate(
        &self,
        video: VideoProjectId,
        candidate: CandidateId,
    ) -> Result<JobId, MediaPoolError> {
        let job = self.approve_and_download(video, candidate)?;
        // Of a run ahead's that went back to waiting, it is theirs now.
        self.saw_found(video, candidate)?;
        Ok(job)
    }

    /// Approves `candidate` and starts downloading its file.
    pub(crate) fn approve_and_download(
        &self,
        video: VideoProjectId,
        candidate: CandidateId,
    ) -> Result<JobId, MediaPoolError> {
        let video = self.pool_video(video)?;
        let mut held = self.pool_candidate(video, candidate)?;
        held.approve(self.profile.allow_share_alike)?;
        self.media_pool.update_candidate(&held)?;
        self.enqueue_download(video, candidate)
    }

    /// Downloads an approved candidate's file again, after a download that
    /// failed or was never queued.
    pub fn download_candidate(
        &self,
        video: VideoProjectId,
        candidate: CandidateId,
    ) -> Result<JobId, MediaPoolError> {
        let video = self.pool_video(video)?;
        let held = self.pool_candidate(video, candidate)?;
        held.downloadable(self.profile.allow_share_alike)?;
        self.enqueue_download(video, candidate)
    }

    fn enqueue_download(
        &self,
        video: VideoProjectId,
        candidate: CandidateId,
    ) -> Result<JobId, MediaPoolError> {
        if self
            .download_jobs(video, candidate)
            .iter()
            .any(|job| job.state().is_active())
        {
            return Err(MediaPoolError::Downloading);
        }
        let payload = DownloadPayload {
            project: video.to_string(),
            candidate: candidate.to_string(),
            share_alike: self.profile.allow_share_alike,
        };
        let job = Job::new(self.profile.id, JobKind::MediaDownload, to_json(&payload));
        Ok(self.jobs.enqueue(job)?)
    }

    /// Rejects `candidate`: it stays rejected across searches. A download
    /// on its way is not kept.
    pub fn reject_candidate(
        &self,
        video: VideoProjectId,
        candidate: CandidateId,
    ) -> Result<(), MediaPoolError> {
        let video = self.pool_video(video)?;
        let mut held = self.pool_candidate(video, candidate)?;
        held.reject()?;
        self.media_pool.update_candidate(&held)?;
        self.saw_found(video, candidate)?;
        for job in self.download_jobs(video, candidate) {
            if job.state().is_active() {
                let _ = self.cancel_job(job.id());
            }
        }
        Ok(())
    }

    /// What fetches the thumbnails `video`'s shown candidates are missing,
    /// the hidden watermarked ones included, to run off the UI thread;
    /// `None` when none is.
    pub fn thumbnail_fetch(
        &self,
        video: VideoProjectId,
    ) -> Result<Option<ThumbnailFetch>, MediaPoolError> {
        let pool = self.media_pool(video)?;
        let wanted: Vec<_> = pool
            .shown
            .iter()
            .chain(&pool.watermarked)
            .filter(|item| item.thumbnail.is_none())
            .map(|item| {
                (
                    item.candidate.id,
                    item.candidate.bank,
                    item.candidate.files(),
                )
            })
            .collect();
        Ok((!wanted.is_empty()).then(|| ThumbnailFetch {
            wanted,
            banks: self.banks.clone(),
            thumbnails: Arc::clone(&self.pool_thumbnails),
        }))
    }

    /// What fetches `candidate`'s preview, to run off the UI thread.
    pub fn candidate_preview(
        &self,
        video: VideoProjectId,
        candidate: CandidateId,
    ) -> Result<Option<CandidatePreview>, MediaPoolError> {
        let video = self.pool_video(video)?;
        let held = self.pool_candidate(video, candidate)?;
        Ok(self.banks.bank(held.bank).map(|bank| CandidatePreview {
            bank,
            files: held.files(),
        }))
    }

    /// The built-in media banks, each with its switch and key.
    pub fn media_banks(&self) -> Result<Vec<BankSetting>, RepositoryError> {
        let switches = self.media_pool.bank_switches(self.profile.id)?;
        Ok(BankCode::ALL
            .into_iter()
            .map(|bank| {
                let key_saved = bank.key() == KeyNeed::Required
                    && self
                        .bank_keys
                        .bank_key(self.profile.id, bank)
                        .is_ok_and(|key| key.is_some());
                let on = switched_on(&switches, bank) && (bank.key() == KeyNeed::None || key_saved);
                BankSetting {
                    bank,
                    on,
                    key: bank.key(),
                    key_saved,
                }
            })
            .collect())
    }

    /// Every bank switched on, built-in and custom: the banks a search
    /// asks.
    pub fn banks_switched_on(&self) -> Result<Vec<BankCode>, RepositoryError> {
        let mut on: Vec<BankCode> = self
            .media_banks()?
            .into_iter()
            .filter(|setting| setting.on)
            .map(|setting| setting.bank)
            .collect();
        on.extend(
            self.custom_banks()?
                .into_iter()
                .filter(|setting| setting.on)
                .map(|setting| setting.code()),
        );
        Ok(on)
    }

    /// Whether `bank` is searched with a key, and for a custom bank
    /// whether its test search found results; `None` for a custom bank
    /// the profile does not have.
    fn bank_needs(&self, bank: BankCode) -> Option<(bool, bool)> {
        match bank.custom() {
            Some(id) => self
                .banks
                .custom_bank(id)
                .map(|held| (held.description.needs_key(), held.tested)),
            None => Some((bank.key() == KeyNeed::Required, true)),
        }
    }

    /// Switches `bank` on or off for every search from now on. A custom
    /// bank is switched on only once its test search found results.
    pub fn set_media_bank_on(&self, bank: BankCode, on: bool) -> Result<(), BankSettingError> {
        let (needs_key, tested) = self.bank_needs(bank).ok_or(BankSettingError::NoSuchBank)?;
        if on && !tested {
            return Err(BankSettingError::NotTested);
        }
        if on && needs_key && self.bank_keys.bank_key(self.profile.id, bank)?.is_none() {
            return Err(BankSettingError::NeedsKey);
        }
        Ok(self.media_pool.set_bank_switch(self.profile.id, bank, on)?)
    }

    /// Keeps `text` as `bank`'s key and switches the bank on (a custom
    /// bank only once its test search found results).
    pub fn save_bank_key(&self, bank: BankCode, text: &str) -> Result<(), BankSettingError> {
        let (needs_key, tested) = self.bank_needs(bank).ok_or(BankSettingError::NoSuchBank)?;
        if !needs_key {
            return Err(BankSettingError::TakesNoKey);
        }
        let key = BankKey::parse(text)?;
        self.bank_keys.set_bank_key(self.profile.id, bank, &key)?;
        self.redactor().add_parts(&[key.expose()]);
        if tested {
            self.media_pool
                .set_bank_switch(self.profile.id, bank, true)?;
        }
        Ok(())
    }

    /// Removes `bank`'s key and switches the bank off.
    pub fn remove_bank_key(&self, bank: BankCode) -> Result<(), BankSettingError> {
        self.bank_keys.delete_bank_key(self.profile.id, bank)?;
        Ok(self
            .media_pool
            .set_bank_switch(self.profile.id, bank, false)?)
    }

    /// What runs `bank`'s *Test search*, to run off the UI thread.
    pub fn bank_test(&self, bank: BankCode) -> Result<Option<BankTest>, BankSettingError> {
        let (needs_key, _) = self.bank_needs(bank).ok_or(BankSettingError::NoSuchBank)?;
        let key = if needs_key {
            Some(
                self.bank_keys
                    .bank_key(self.profile.id, bank)?
                    .ok_or(BankSettingError::NeedsKey)?,
            )
        } else {
            None
        };
        Ok(match bank.custom() {
            Some(id) => self.banks.described(id).map(|(held, custom)| BankTest {
                bank: held,
                key,
                description: Some(custom.description),
            }),
            None => self.banks.bank(bank).map(|held| BankTest {
                bank: held,
                key,
                description: None,
            }),
        })
    }
}

#[cfg(test)]
pub(crate) mod testing;

#[cfg(test)]
mod tests;
