//! Niche research use cases: research a channel's seed niches in a job and
//! show the ranked results with the numbers behind each score (ADR-0004).
//!
//! Results are cached per niche, market and video format (#857): a niche full
//! of Shorts says little to a channel of long videos. A run reuses a result younger
//! than `NicheResearch::CACHE_WINDOW` without calling the provider, unless
//! the user asks for a refresh.

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    ApiKey, Channel, ChannelId, ContentLanguage, Country, Job, JobFailure, JobFailureKind, JobId,
    JobKind, JobState, Market, MarketData, Niche, NicheResearch, NicheResearchRepository,
    NicheScores, NicheSeedError, NicheSeeds, NicheStatistics, ProfileId, Progress, Provider,
    RepositoryError, SecretStore, VideoFormat, rank,
};
use serde::{Deserialize, Serialize};

use crate::jobs::{JobContext, JobHandler};
use crate::{Bardo, KeyState, Text};

#[derive(Debug, thiserror::Error)]
pub enum ResearchError {
    /// The seeds break one or more rules; the screen shows each one.
    #[error("invalid seeds: {0:?}")]
    Invalid(Vec<NicheSeedError>),
    #[error("channel not found")]
    ChannelNotFound,
    /// Research would call YouTube, and no key is saved for it.
    #[error("no YouTube Data API key saved")]
    MissingKey,
    /// Research would call YouTube, and the user has not accepted Bardo's
    /// privacy policy (ADR-0012).
    #[error("the privacy policy is not accepted")]
    PrivacyNotAccepted,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl ResearchError {
    /// What the research screen says.
    pub fn message(&self) -> Text {
        match self {
            ResearchError::Invalid(errors) => {
                errors.first().map_or(Text::ResearchNotStarted, |error| {
                    Text::NicheSeedError(*error)
                })
            }
            ResearchError::ChannelNotFound => Text::ChannelNotFound,
            ResearchError::MissingKey => Text::ResearchMissingKey,
            ResearchError::PrivacyNotAccepted => Text::PrivacyNotAccepted,
            ResearchError::Repository(_) => Text::ResearchNotStarted,
        }
    }

    pub fn seed_errors(&self) -> &[NicheSeedError] {
        match self {
            ResearchError::Invalid(errors) => errors,
            _ => &[],
        }
    }
}

/// A fetched result, with what the screen shows of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NicheResult {
    /// The format it measured; `None` for a result of uploads of any
    /// length, from before research told the formats apart (#857).
    pub format: Option<VideoFormat>,
    pub fetched_at: SystemTime,
    pub statistics: NicheStatistics,
    /// `None` when no recent upload was found.
    pub scores: Option<NicheScores>,
    /// Whether it is recent. A run reuses a fresh result of its own format;
    /// one of any length is never reused.
    pub fresh: bool,
}

/// One seed niche of the channel and its result, if it was researched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NicheRow {
    pub niche: Niche,
    pub result: Option<NicheResult>,
}

/// The research screen for one channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NicheResearchView {
    pub market: Market,
    /// The format the channel makes, which Themes reads the results of.
    pub channel_format: VideoFormat,
    /// The format the rows are for: the channel's, or the one asked for.
    pub format: VideoFormat,
    /// The seeds to show in the editor: the last run's, or the channel's
    /// niche before any run.
    pub seeds: Vec<Niche>,
    /// Researched seeds first, best opportunity on top; then seeds without
    /// a result yet, in seed order.
    pub rows: Vec<NicheRow>,
    /// The channel's latest research job, to show its progress or why it
    /// stopped.
    pub job: Option<Job>,
}

impl NicheResearchView {
    /// When the oldest of the numbers was fetched, if the run asked for at
    /// `asked` is done and measured nothing, since all of them were recent
    /// (#1019).
    pub fn kept_since(&self, asked: SystemTime) -> Option<SystemTime> {
        let done = (self.job.as_ref()).is_some_and(|job| job.state() == JobState::Done);
        let kept = |row: &NicheRow| {
            let result = row.result.as_ref()?;
            // The time of a fetch is kept to the millisecond.
            let before = result.fetched_at + Duration::from_millis(1) <= asked;
            (before && result.fresh && result.format == Some(self.format))
                .then_some(result.fetched_at)
        };
        let ages: Option<Vec<SystemTime>> = self.rows.iter().map(kept).collect();
        ages.filter(|_| done)?.into_iter().min()
    }
}

/// The research job's payload: the market and niches it fetches, fixed at
/// the time the user started it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ResearchPayload {
    channel: String,
    country: String,
    language: String,
    niches: Vec<String>,
    /// The code of the format it measures. A job queued before research
    /// told formats apart has none and measures any length, as it was
    /// asked to.
    #[serde(default)]
    format: Option<String>,
    /// Fetch every niche even when a fresh result is cached.
    refresh: bool,
}

impl ResearchPayload {
    fn new(channel: &Channel, format: VideoFormat, seeds: &NicheSeeds, refresh: bool) -> Self {
        let market = channel.details.market();
        Self {
            channel: channel.id.to_string(),
            country: market.country.code().to_owned(),
            language: market.language.code().to_owned(),
            niches: seeds
                .niches()
                .iter()
                .map(|niche| niche.label().to_owned())
                .collect(),
            format: Some(format.code().to_owned()),
            refresh,
        }
    }

    fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a research payload serializes")
    }

    fn parse(payload: &str) -> Result<Self, JobFailure> {
        serde_json::from_str(payload)
            .map_err(|e| JobFailure::unexpected(format!("invalid research payload: {e}")))
    }

    fn market(&self) -> Result<Market, JobFailure> {
        let country: Country = self.country.parse().map_err(unexpected)?;
        let language: ContentLanguage = self.language.parse().map_err(unexpected)?;
        Ok(Market::new(country, language))
    }

    fn format(&self) -> Result<Option<VideoFormat>, JobFailure> {
        self.format
            .as_deref()
            .map(|code| code.parse().map_err(unexpected))
            .transpose()
    }

    fn niches(&self) -> Result<Vec<Niche>, JobFailure> {
        self.niches
            .iter()
            .map(|label| {
                Niche::new(label)
                    .map_err(|e| JobFailure::unexpected(format!("invalid niche {label:?}: {e:?}")))
            })
            .collect()
    }
}

fn unexpected(error: impl std::fmt::Display) -> JobFailure {
    JobFailure::unexpected(error.to_string())
}

/// Niches a run would fetch: all of them on refresh, otherwise those
/// without a fresh cached result of the format.
fn to_fetch(
    research: &dyn NicheResearchRepository,
    owner: ProfileId,
    niches: &[Niche],
    market: Market,
    format: VideoFormat,
    refresh: bool,
    now: SystemTime,
) -> Result<usize, RepositoryError> {
    if refresh {
        return Ok(niches.len());
    }
    let mut count = 0;
    for niche in niches {
        let fresh = research
            .cached(owner, niche, market, Some(format))?
            .is_some_and(|result| result.is_fresh(now));
        if !fresh {
            count += 1;
        }
    }
    Ok(count)
}

/// Runs research jobs: one checkpoint per niche, so a resumed job skips
/// the niches already fetched.
pub(crate) struct NicheResearchHandler {
    pub(crate) owner: ProfileId,
    pub(crate) research: Arc<dyn NicheResearchRepository>,
    pub(crate) market_data: Arc<dyn MarketData>,
    pub(crate) secrets: Arc<dyn SecretStore>,
}

impl NicheResearchHandler {
    /// Read when the first niche needs fetching, so a run served entirely
    /// from the cache works without a key.
    fn key(&self) -> Result<ApiKey, JobFailure> {
        self.secrets
            .get(self.owner, Provider::YouTubeData)
            .map_err(|e| JobFailure::unexpected(format!("could not read the key: {e}")))?
            .ok_or_else(|| {
                JobFailure::new(
                    JobFailureKind::MissingKey,
                    "no YouTube Data API key is saved",
                )
            })
    }
}

impl JobHandler for NicheResearchHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload = ResearchPayload::parse(payload)?;
        let market = payload.market()?;
        let format = payload.format()?;
        let niches = payload.niches()?;
        let done: usize = match cx.checkpoint() {
            Some(checkpoint) => checkpoint.parse().map_err(|e| {
                JobFailure::unexpected(format!("invalid checkpoint {checkpoint:?}: {e}"))
            })?,
            None => 0,
        };
        let total = niches.len() as u64;
        let mut key = None;

        for (index, niche) in niches.iter().enumerate().skip(done) {
            if cx.should_stop() {
                return Ok(());
            }
            let now = bardo_domain::now();
            let cached = self
                .research
                .cached(self.owner, niche, market, format)
                .map_err(unexpected)?;
            let reuse = !payload.refresh && cached.is_some_and(|result| result.is_fresh(now));
            if !reuse {
                if key.is_none() {
                    key = Some(self.key()?);
                }
                let key = key.as_ref().expect("read above");
                let since = now - NicheResearch::RECENT_WINDOW;
                let sample = self
                    .market_data
                    .recent_uploads(key, niche, market, format, since)
                    .map_err(|failure| {
                        JobFailure::new(
                            failure.kind.into(),
                            format!("{}: {}", niche.label(), failure.detail),
                        )
                    })?;
                let result = NicheResearch {
                    owner: self.owner,
                    niche: niche.clone(),
                    market,
                    format,
                    fetched_at: now,
                    sample,
                };
                self.research.save(&result).map_err(unexpected)?;
            }
            let fetched = index as u64 + 1;
            cx.save_checkpoint(fetched.to_string(), Progress::of(fetched, total))
                .map_err(unexpected)?;
        }
        Ok(())
    }
}

impl Bardo {
    fn own_channel(&self, id: ChannelId) -> Result<Channel, ResearchError> {
        self.channels
            .get(id)?
            .filter(|channel| channel.owner == self.profile.id)
            .ok_or(ResearchError::ChannelNotFound)
    }

    /// The channel's seeds and their results for videos of `format` (the
    /// channel's own without one), ranked, with its latest research job.
    pub fn niche_research(
        &self,
        channel: ChannelId,
        format: Option<VideoFormat>,
    ) -> Result<NicheResearchView, ResearchError> {
        let channel = self.own_channel(channel)?;
        let channel_format = channel.details.format();
        let format = format.unwrap_or(channel_format);
        let market = channel.details.market();
        let mut seeds = self.research.seeds(channel.id)?;
        if seeds.is_empty()
            && let Ok(niche) = Niche::new(channel.details.niche())
        {
            seeds.push(niche);
        }

        let now = bardo_domain::now();
        let mut researched = Vec::new();
        let mut pending = Vec::new();
        for niche in &seeds {
            match self
                .research
                .best_for(self.profile.id, niche, market, format)?
            {
                Some(result) => researched.push(result),
                None => pending.push(NicheRow {
                    niche: niche.clone(),
                    result: None,
                }),
            }
        }
        rank(&mut researched);
        let mut rows: Vec<NicheRow> = researched
            .into_iter()
            .map(|result| NicheRow {
                result: Some(NicheResult {
                    format: result.format,
                    fetched_at: result.fetched_at,
                    statistics: result.statistics(),
                    scores: result.scores(),
                    fresh: result.is_fresh(now),
                }),
                // The seed as typed now, not as typed when fetched.
                niche: seeds
                    .iter()
                    .find(|seed| seed.key() == result.niche.key())
                    .cloned()
                    .unwrap_or(result.niche),
            })
            .collect();
        rows.extend(pending);

        Ok(NicheResearchView {
            market,
            channel_format,
            format,
            seeds,
            rows,
            job: self.latest_research_job(channel.id),
        })
    }

    fn latest_research_job(&self, channel: ChannelId) -> Option<Job> {
        let channel = channel.to_string();
        self.jobs().into_iter().rev().find(|job| {
            job.kind() == JobKind::NicheResearch
                && ResearchPayload::parse(job.payload()).is_ok_and(|p| p.channel == channel)
        })
    }

    /// Searches running research on `entries` (one niche per entry) for
    /// `format` (the channel's own without one) would spend: only niches
    /// without a fresh result of the format cost, unless `refresh` fetches
    /// all. What else the user's project searched today is not known, so
    /// this never says what is left.
    pub fn research_cost<S: AsRef<str>>(
        &self,
        channel: ChannelId,
        format: Option<VideoFormat>,
        entries: &[S],
        refresh: bool,
    ) -> Result<u32, ResearchError> {
        let channel = self.own_channel(channel)?;
        let seeds = NicheSeeds::parse(entries).map_err(ResearchError::Invalid)?;
        let fetches = to_fetch(
            &*self.research,
            self.profile.id,
            seeds.niches(),
            channel.details.market(),
            format.unwrap_or(channel.details.format()),
            refresh,
            bardo_domain::now(),
        )?;
        Ok(fetches as u32 * self.market_data.searches_per_niche())
    }

    /// What running research costs, for `searches` from
    /// [`Bardo::research_cost`].
    pub fn research_cost_text(&self, searches: u32) -> String {
        match searches {
            0 => self.catalog.get(Text::ResearchCostNone).into_owned(),
            1 => self.catalog.get(Text::ResearchCostOne).into_owned(),
            n => self
                .catalog
                .format(Text::ResearchCost, &[("searches", &n.to_string())]),
        }
    }

    /// *Refresh all* with what it costs, for `searches` from
    /// [`Bardo::research_cost`].
    pub fn refresh_research_text(&self, searches: u32) -> String {
        match searches {
            0 => self.catalog.get(Text::RefreshResearch).into_owned(),
            1 => self.catalog.get(Text::RefreshResearchCostOne).into_owned(),
            n => self
                .catalog
                .format(Text::RefreshResearchCost, &[("searches", &n.to_string())]),
        }
    }

    /// Saves `entries` (one niche per entry) as the channel's seeds and
    /// starts a research job for them in the channel's market, over videos
    /// of `format` (the channel's own without one). `refresh` fetches every
    /// niche again, ignoring the cache.
    pub fn run_niche_research<S: AsRef<str>>(
        &self,
        channel: ChannelId,
        format: Option<VideoFormat>,
        entries: &[S],
        refresh: bool,
    ) -> Result<JobId, ResearchError> {
        let channel = self.own_channel(channel)?;
        let seeds = NicheSeeds::parse(entries).map_err(ResearchError::Invalid)?;
        let fetches = to_fetch(
            &*self.research,
            self.profile.id,
            seeds.niches(),
            channel.details.market(),
            format.unwrap_or(channel.details.format()),
            refresh,
            bardo_domain::now(),
        )?;
        if fetches > 0 && !self.profile.accepted_privacy() {
            return Err(ResearchError::PrivacyNotAccepted);
        }
        if fetches > 0
            && self.key_state_for(self.project_of_channel(channel.id), Provider::YouTubeData)
                == KeyState::NotSet
        {
            return Err(ResearchError::MissingKey);
        }
        self.research.set_seeds(channel.id, &seeds)?;
        let payload = ResearchPayload::new(
            &channel,
            format.unwrap_or(channel.details.format()),
            &seeds,
            refresh,
        );
        let job = Job::new(self.profile.id, JobKind::NicheResearch, payload.to_json());
        Ok(self.jobs.enqueue(job)?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Instant;

    use bardo_domain::{
        ChannelDraft, JobRepository, MarketSample, ProviderFailure, ProviderFailureKind, Score,
        UiLanguage,
    };
    use bardo_storage::{Database, MemorySecretStore};

    use super::*;
    use crate::testing::arriving::wait_until;
    use crate::testing::{FakeMarketData, providers_with};
    use crate::{JobSettings, Repositories};

    const KEY: &str = "AIzaSyTestKey0001abcdefghij";
    const PATIENCE: Duration = Duration::from_secs(10);

    struct Harness {
        db: Arc<Database>,
        market: Arc<FakeMarketData>,
        secrets: Arc<MemorySecretStore>,
        closing_wait: Duration,
    }

    impl Harness {
        fn new() -> Self {
            Self {
                db: Arc::new(Database::open_in_memory().unwrap()),
                market: Arc::new(FakeMarketData::default()),
                secrets: Arc::new(MemorySecretStore::default()),
                closing_wait: JobSettings::default().closing_wait,
            }
        }

        fn on_disk(
            path: &std::path::Path,
            market: Arc<FakeMarketData>,
            secrets: Arc<MemorySecretStore>,
        ) -> Self {
            Self {
                db: Arc::new(Database::open(path).unwrap()),
                market,
                secrets,
                closing_wait: Duration::from_secs(60),
            }
        }

        fn start(&self) -> Bardo {
            let repositories = Repositories {
                backups: Arc::new(bardo_storage::MemoryBackups::default()),
                installers: Arc::new(bardo_storage::MemoryInstallers::default()),
                models: Arc::new(bardo_storage::MemoryInstallers::default()),
                installer_runner: Arc::new(bardo_storage::MemoryInstallerRunner::default()),
                youtube_data: Arc::new(crate::testing::FakeYouTubeData::default()),
                profiles: Box::new(Arc::clone(&self.db)),
                tours: Box::new(Arc::clone(&self.db)),
                agent_task: Arc::new(bardo_storage::MemoryAgentTask::default()),
                channels: Arc::clone(&self.db) as _,
                projects: Arc::clone(&self.db) as _,
                jobs: Arc::clone(&self.db) as Arc<dyn JobRepository>,
                themes: Arc::clone(&self.db) as _,
                templates: Arc::clone(&self.db) as _,
                scripts: Arc::clone(&self.db) as _,
                personas: Arc::clone(&self.db) as _,
                products: Arc::clone(&self.db) as _,
                world: Arc::clone(&self.db) as _,
                shown_pictures: Arc::clone(&self.db) as _,
                sharing: Arc::clone(&self.db) as _,
                styles: Arc::clone(&self.db) as _,
                reference_videos: Arc::clone(&self.db) as _,
                source_videos: Arc::clone(&self.db) as _,
                readings: Arc::clone(&self.db) as _,
                footage: Arc::clone(&self.db) as _,
                highlights: Arc::clone(&self.db) as _,
                highlight_pieces: Arc::clone(&self.db) as _,
                commentary_excerpts: Arc::clone(&self.db) as _,
                narrated_parts: Arc::clone(&self.db) as _,
                caption_translations: Arc::clone(&self.db) as _,
                highlight_videos: Arc::clone(&self.db) as _,
                highlight_makings: Arc::clone(&self.db) as _,
                runs_ahead: Arc::clone(&self.db) as _,
                soundtracks: Arc::clone(&self.db) as _,
                word_lists: Arc::clone(&self.db) as _,
                channel_marks: Arc::clone(&self.db) as _,
                dossiers: Arc::clone(&self.db) as _,
                reviews: Arc::clone(&self.db) as _,
                provider_files: Arc::clone(&self.db) as _,
                help: Arc::clone(&self.db) as _,
                packages: Arc::new(bardo_storage::LocalPackages::new(Arc::clone(&self.db))),
                world_files: Arc::new(bardo_storage::MemoryWorldFiles::default()),
                ads: Arc::clone(&self.db) as _,
                end_cards: Arc::clone(&self.db) as _,
                ad_exports: Arc::clone(&self.db) as _,
                narrations: Arc::clone(&self.db) as _,
                captures: Arc::clone(&self.db) as _,
                staging: Arc::clone(&self.db) as _,
                scene_plans: Arc::clone(&self.db) as _,
                scene_chats: Arc::clone(&self.db) as _,
                timelines: Arc::clone(&self.db) as _,
                media_assets: Arc::clone(&self.db) as _,
                media_rights: Arc::clone(&self.db) as _,
                media_pool: Arc::clone(&self.db) as _,
                custom_banks: Arc::clone(&self.db) as _,
                pool_thumbnails: Arc::new(bardo_storage::MemoryPoolThumbnails::default()),
                miniatures: Arc::new(bardo_storage::MemoryMiniatures::default()),
                bank_keys: Arc::new(bardo_storage::MemorySecretStore::default()),
                bridges: Arc::clone(&self.db) as _,
                music_prompts: Arc::clone(&self.db) as _,
                music_tracks: Arc::clone(&self.db) as _,
                thumbnails: Arc::clone(&self.db) as _,
                chapters: Arc::clone(&self.db) as _,
                network_accounts: Arc::clone(&self.db) as _,
                connections: Arc::clone(&self.db) as _,
                renders: Arc::clone(&self.db) as _,
                exports: Arc::clone(&self.db) as _,
                publications: Arc::clone(&self.db) as _,
                cut_suggestions: Arc::clone(&self.db) as _,
                localizations: Arc::clone(&self.db) as _,
                export_files: Arc::new(bardo_storage::MemoryExportFiles::default()),
                costs: Arc::clone(&self.db) as _,
                files: Arc::new(bardo_storage::MemoryProjectFiles::default()),
                folders: Arc::clone(&self.db) as _,
                project_folders: bardo_storage::MemoryProjectFolders::for_database(&self.db),
                removals: Arc::clone(&self.db) as _,
                trash: Arc::new(bardo_storage::MemoryTrash::default()),
                places: crate::test_places(),
                voice_samples: Arc::new(bardo_storage::MemoryVoiceSamples::default()),
                research: Arc::clone(&self.db) as _,
                project_keys: Arc::clone(&self.db) as _,
                secrets: Arc::clone(&self.secrets) as _,
                connection_secrets: Arc::new(MemorySecretStore::default()),
            };
            let mut app = Bardo::start_with(
                repositories,
                providers_with(Arc::clone(&self.market)),
                Some("en-US"),
                JobSettings {
                    retry: bardo_domain::RetryPolicy {
                        max_attempts: 2,
                        first_delay: Duration::from_millis(20),
                        max_delay: Duration::from_millis(20),
                    },
                    closing_wait: self.closing_wait,
                    ..JobSettings::default()
                },
            )
            .unwrap();
            app.accept_privacy_policy().unwrap();
            app
        }

        /// Started with a YouTube key saved.
        fn start_with_key(&self) -> Bardo {
            let mut app = self.start();
            app.save_provider_key(Provider::YouTubeData, KEY).unwrap();
            app
        }
    }

    fn channel(app: &Bardo, niche: &str) -> Channel {
        app.create_channel(ChannelDraft {
            name: "Space Archives".into(),
            niche: niche.into(),
            language: ContentLanguage::Portuguese,
            country: Country::Brazil,
            ..ChannelDraft::default()
        })
        .unwrap()
    }

    fn wait_done(app: &Bardo, id: JobId) -> Job {
        wait_for(app, id, |job| !job.state().is_active())
    }

    fn wait_for(app: &Bardo, id: JobId, matches: impl Fn(&Job) -> bool) -> Job {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(job) = app
                .jobs()
                .into_iter()
                .find(|j| j.id() == id)
                .filter(&matches)
            {
                return job;
            }
            assert!(Instant::now() < deadline, "job {id} never matched");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn labels(view: &NicheResearchView) -> Vec<&str> {
        view.rows.iter().map(|row| row.niche.label()).collect()
    }

    #[test]
    fn before_any_run_the_channel_niche_is_the_only_seed() {
        let h = Harness::new();
        let app = h.start();
        let channel = channel(&app, "space history");

        let view = app.niche_research(channel.id, None).unwrap();
        assert_eq!(
            view.market,
            Market::new(Country::Brazil, ContentLanguage::Portuguese)
        );
        assert_eq!(labels(&view), ["space history"]);
        assert_eq!(view.rows[0].result, None);
        assert_eq!(view.job, None);

        let blank = app
            .create_channel(ChannelDraft {
                name: "No niche".into(),
                ..ChannelDraft::default()
            })
            .unwrap();
        assert!(app.niche_research(blank.id, None).unwrap().seeds.is_empty());
    }

    #[test]
    fn research_runs_as_a_job_and_ranks_the_results() {
        let h = Harness::new();
        h.market.set_views("cold niche", 10);
        h.market.set_views("hot niche", 500_000);
        let app = h.start_with_key();
        let channel = channel(&app, "space history");

        let id = app
            .run_niche_research(channel.id, None, &["cold niche", "hot niche", ""], false)
            .unwrap();
        let job = wait_done(&app, id);
        assert_eq!(job.state(), JobState::Done);
        assert_eq!(job.kind(), JobKind::NicheResearch);

        let view = app.niche_research(channel.id, None).unwrap();
        assert_eq!(labels(&view), ["hot niche", "cold niche"]);
        let seeds: Vec<_> = view.seeds.iter().map(Niche::label).collect();
        assert_eq!(
            seeds,
            ["cold niche", "hot niche"],
            "seeds keep the typed order"
        );
        let hot = view.rows[0].result.as_ref().unwrap();
        assert!(hot.fresh);
        assert_eq!(hot.statistics.median_views, Some(500_000));
        assert!(hot.scores.unwrap().trend > Score::new(50));
        assert_eq!(view.job.map(|job| job.id()), Some(id));

        let calls = h.market.calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].market, channel.details.market());
        assert_eq!(calls[0].key, KEY, "the key comes from the secret store");
        let window = calls[0].since.elapsed().unwrap();
        assert!(
            window >= NicheResearch::RECENT_WINDOW
                && window < NicheResearch::RECENT_WINDOW + PATIENCE
        );
    }

    #[test]
    fn rerunning_within_the_cache_window_makes_no_calls() {
        let h = Harness::new();
        let app = h.start_with_key();
        let channel = channel(&app, "space history");
        let first = app
            .run_niche_research(channel.id, None, &["space history"], false)
            .unwrap();
        wait_done(&app, first);
        assert_eq!(h.market.calls().len(), 1);

        assert_eq!(
            app.research_cost(channel.id, None, &["Space  HISTORY"], false)
                .unwrap(),
            0
        );
        let again = app
            .run_niche_research(channel.id, None, &["Space  HISTORY"], false)
            .unwrap();
        assert_eq!(wait_done(&app, again).state(), JobState::Done);
        assert_eq!(h.market.calls().len(), 1, "served from the cache");
    }

    /// A run that measured nothing says so (#1019), and one that measured
    /// any niche does not.
    #[test]
    fn a_run_that_measured_nothing_says_how_old_its_numbers_are() {
        let h = Harness::new();
        let app = h.start_with_key();
        let channel = channel(&app, "space history");
        let run = |niches: &[&str], refresh| {
            // The time of a fetch is kept to the millisecond.
            std::thread::sleep(Duration::from_millis(3));
            let asked = SystemTime::now();
            let id = (app.run_niche_research(channel.id, None, niches, refresh)).unwrap();
            wait_done(&app, id);
            let view = app.niche_research(channel.id, None).unwrap();
            let fetched = |row: &NicheRow| row.result.as_ref().unwrap().fetched_at;
            let oldest = view.rows.iter().map(fetched).min();
            (view.kept_since(asked), oldest)
        };
        assert_eq!(run(&["space history"], false).0, None);
        let (kept, oldest) = run(&["space history"], false);
        assert!(kept.is_some());
        assert_eq!(kept, oldest);
        assert_eq!(run(&["space history", "deep sea"], false).0, None);
        let (kept, oldest) = run(&["space history", "deep sea"], false);
        assert!(kept.is_some());
        assert_eq!(kept, oldest, "the oldest of the two");
        assert_eq!(run(&["space history", "deep sea"], true).0, None);
        // Of the other length nothing was asked.
        let long = app.niche_research(channel.id, Some(VideoFormat::Long));
        assert_eq!(long.unwrap().kept_since(SystemTime::now()), None);
    }

    #[test]
    fn a_cached_run_works_even_without_a_key() {
        let h = Harness::new();
        let mut app = h.start_with_key();
        let channel = channel(&app, "space history");
        wait_done(
            &app,
            app.run_niche_research(channel.id, None, &["space history"], false)
                .unwrap(),
        );
        app.remove_provider_key(Provider::YouTubeData).unwrap();

        let id = app
            .run_niche_research(channel.id, None, &["space history"], false)
            .unwrap();
        assert_eq!(wait_done(&app, id).state(), JobState::Done);
        assert_eq!(h.market.calls().len(), 1);
    }

    #[test]
    fn refresh_bypasses_the_cache() {
        let h = Harness::new();
        let app = h.start_with_key();
        let channel = channel(&app, "space history");
        wait_done(
            &app,
            app.run_niche_research(channel.id, None, &["a", "b"], false)
                .unwrap(),
        );
        let before = app.niche_research(channel.id, None).unwrap();

        assert_eq!(
            app.research_cost(channel.id, None, &["a", "b"], true)
                .unwrap(),
            2
        );
        let id = app
            .run_niche_research(channel.id, None, &["a", "b"], true)
            .unwrap();
        wait_done(&app, id);

        assert_eq!(h.market.calls().len(), 4);
        let after = app.niche_research(channel.id, None).unwrap();
        let fetched = |view: &NicheResearchView| view.rows[0].result.as_ref().unwrap().fetched_at;
        assert!(fetched(&after) >= fetched(&before));
    }

    #[test]
    fn a_stale_result_is_fetched_again() {
        let h = Harness::new();
        let app = h.start_with_key();
        let channel = channel(&app, "space history");
        let niche = Niche::new("space history").unwrap();
        NicheResearchRepository::save(
            &*h.db,
            &NicheResearch {
                owner: app.profile().id,
                niche: niche.clone(),
                market: channel.details.market(),
                format: Some(channel.details.format()),
                fetched_at: SystemTime::now()
                    - NicheResearch::CACHE_WINDOW
                    - Duration::from_secs(60),
                sample: MarketSample::default(),
            },
        )
        .unwrap();

        let view = app.niche_research(channel.id, None).unwrap();
        assert!(!view.rows[0].result.as_ref().unwrap().fresh);
        assert_eq!(
            app.research_cost(channel.id, None, &["space history"], false)
                .unwrap(),
            1
        );

        wait_done(
            &app,
            app.run_niche_research(channel.id, None, &["space history"], false)
                .unwrap(),
        );
        assert_eq!(h.market.calls().len(), 1);
        assert!(
            app.niche_research(channel.id, None).unwrap().rows[0]
                .result
                .as_ref()
                .unwrap()
                .fresh
        );
    }

    #[test]
    fn a_run_measures_the_channels_format_or_the_other_and_keeps_both() {
        let h = Harness::new();
        let app = h.start_with_key();
        let channel = channel(&app, "space history");
        let (short, long) = (Some(VideoFormat::Short), Some(VideoFormat::Long));
        let run = |format| {
            let id = app
                .run_niche_research(channel.id, format, &["space history"], false)
                .unwrap();
            assert_eq!(wait_done(&app, id).state(), JobState::Done);
        };
        let measured = |format| {
            let view = app.niche_research(channel.id, format).unwrap();
            assert_eq!(view.channel_format, VideoFormat::Short);
            view.rows[0]
                .result
                .as_ref()
                .map(|result| (result.format, result.statistics.median_views))
        };

        h.market.set_views("space history", 100);
        run(None);
        assert_eq!(
            h.market.calls()[0].format,
            short,
            "the channel makes Shorts"
        );
        assert_eq!(measured(None), Some((short, Some(100))));
        assert_eq!(measured(long), None, "a Short's result says nothing of it");
        let cost = |format| {
            app.research_cost(channel.id, format, &["space history"], false)
                .unwrap()
        };
        assert_eq!((cost(None), cost(long)), (0, 1));

        h.market.set_views("space history", 900);
        run(long);
        assert_eq!(h.market.calls()[1].format, long);
        assert_eq!(measured(long), Some((long, Some(900))));
        assert_eq!(measured(None), Some((short, Some(100))), "kept apart");
        assert_eq!((cost(None), cost(long)), (0, 0));
    }

    #[test]
    fn a_result_of_any_length_shows_until_the_format_is_measured() {
        let h = Harness::new();
        let app = h.start_with_key();
        let channel = channel(&app, "space history");
        NicheResearchRepository::save(
            &*h.db,
            &NicheResearch {
                owner: app.profile().id,
                niche: Niche::new("space history").unwrap(),
                market: channel.details.market(),
                format: None,
                fetched_at: SystemTime::now(),
                sample: MarketSample::default(),
            },
        )
        .unwrap();
        let measured = |format| {
            let view = app.niche_research(channel.id, format).unwrap();
            view.rows[0].result.as_ref().unwrap().format
        };
        assert_eq!(measured(None), None);
        assert_eq!(
            app.research_cost(channel.id, None, &["space history"], false)
                .unwrap(),
            1,
            "it is fresh, and still not what the run measures"
        );

        let id = app
            .run_niche_research(channel.id, None, &["space history"], false)
            .unwrap();
        wait_done(&app, id);
        assert_eq!(measured(None), Some(VideoFormat::Short));
        assert_eq!(measured(Some(VideoFormat::Long)), None);
    }

    #[test]
    fn a_job_queued_before_formats_measures_any_length() {
        let payload = ResearchPayload::parse(
            r#"{"channel":"c","country":"US","language":"en","niches":["space"],
                "refresh":false}"#,
        )
        .unwrap();
        assert_eq!(payload.format().unwrap(), None);
    }

    #[test]
    fn the_cost_counts_only_niches_to_fetch() {
        let h = Harness::new();
        let app = h.start_with_key();
        let channel = channel(&app, "space history");
        assert_eq!(
            app.research_cost(channel.id, None, &["a", "b", "A"], false)
                .unwrap(),
            2
        );
        wait_done(
            &app,
            app.run_niche_research(channel.id, None, &["a"], false)
                .unwrap(),
        );
        assert_eq!(
            app.research_cost(channel.id, None, &["a", "b"], false)
                .unwrap(),
            1
        );
    }

    #[test]
    fn the_cost_reads_in_searches_in_both_languages() {
        let h = Harness::new();
        let mut app = h.start();
        let mut said = |language| {
            app.set_ui_language(language).unwrap();
            [0, 1, 3].map(|n| (app.research_cost_text(n), app.refresh_research_text(n)))
        };
        let of = |texts: [(&str, &str); 3]| texts.map(|(a, b)| (a.to_owned(), b.to_owned()));
        assert_eq!(
            said(UiLanguage::EnUs),
            of([
                (
                    "Every niche is cached: running uses no searches.",
                    "Refresh all"
                ),
                (
                    "Uses 1 of the 100 searches YouTube allows a day by default.",
                    "Refresh all (1 search)"
                ),
                (
                    "Uses 3 of the 100 searches YouTube allows a day by default.",
                    "Refresh all (3 searches)"
                ),
            ])
        );
        assert_eq!(
            said(UiLanguage::PtBr),
            of([
                (
                    "Todos os nichos estão em cache: pesquisar não gasta nenhuma busca.",
                    "Atualizar tudo"
                ),
                (
                    "Usa 1 das 100 buscas que o YouTube permite por dia, por padrão.",
                    "Atualizar tudo (1 busca)"
                ),
                (
                    "Usa 3 das 100 buscas que o YouTube permite por dia, por padrão.",
                    "Atualizar tudo (3 buscas)"
                ),
            ])
        );
    }

    #[test]
    fn starting_research_needs_a_key_when_it_would_fetch() {
        let h = Harness::new();
        let app = h.start();
        let channel = channel(&app, "space history");

        let error = app
            .run_niche_research(channel.id, None, &["space history"], false)
            .unwrap_err();
        assert!(matches!(error, ResearchError::MissingKey));
        assert_eq!(error.message(), Text::ResearchMissingKey);
        assert!(app.jobs().is_empty());
        assert!(h.db.seeds(channel.id).unwrap().is_empty(), "nothing saved");
    }

    #[test]
    fn invalid_seeds_are_reported_and_nothing_starts() {
        let h = Harness::new();
        let app = h.start_with_key();
        let channel = channel(&app, "space history");

        let error = app
            .run_niche_research::<&str>(channel.id, None, &["", " "], false)
            .unwrap_err();
        assert_eq!(error.seed_errors(), [NicheSeedError::Required]);
        assert_eq!(
            error.message(),
            Text::NicheSeedError(NicheSeedError::Required)
        );
        assert!(app.jobs().is_empty());
        assert!(matches!(
            app.research_cost::<&str>(channel.id, None, &[], false),
            Err(ResearchError::Invalid(_))
        ));
    }

    #[test]
    fn another_profiles_channel_is_not_found() {
        let h = Harness::new();
        let app = h.start_with_key();
        assert!(matches!(
            app.niche_research(ChannelId::new(), None),
            Err(ResearchError::ChannelNotFound)
        ));
        assert!(matches!(
            app.run_niche_research(ChannelId::new(), None, &["x"], false),
            Err(ResearchError::ChannelNotFound)
        ));
    }

    #[test]
    fn a_spent_quota_fails_the_job_without_retries_and_says_why() {
        let h = Harness::new();
        *h.market.failure.lock().unwrap() = Some(ProviderFailure::new(
            ProviderFailureKind::LimitReached,
            "The request cannot be completed because you have exceeded your quota.",
        ));
        let app = h.start_with_key();
        let channel = channel(&app, "space history");

        let id = app
            .run_niche_research(channel.id, None, &["space history"], false)
            .unwrap();
        let job = wait_done(&app, id);

        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(job.attempts(), 1, "a spent quota is not retried");
        let failure = job.failure().unwrap();
        assert_eq!(failure.kind, JobFailureKind::LimitReached);
        assert!(
            failure.detail.starts_with("space history: "),
            "{}",
            failure.detail
        );
        assert_eq!(app.niche_research(channel.id, None).unwrap().job, Some(job));
    }

    #[test]
    fn an_outage_is_retried() {
        let h = Harness::new();
        *h.market.failure.lock().unwrap() = Some(ProviderFailure::new(
            ProviderFailureKind::Unreachable,
            "timed out",
        ));
        let app = h.start_with_key();
        let channel = channel(&app, "space history");

        let job = wait_done(
            &app,
            app.run_niche_research(channel.id, None, &["x"], false)
                .unwrap(),
        );
        assert_eq!(
            job.failure().unwrap().kind,
            JobFailureKind::ProviderUnavailable
        );
        assert_eq!(job.attempts(), 2);
    }

    #[test]
    fn a_key_removed_before_the_job_runs_fails_it_clearly() {
        let h = Harness::new();
        let app = h.start_with_key();
        let channel = channel(&app, "space history");
        h.secrets
            .delete(app.profile().id, Provider::YouTubeData)
            .unwrap();

        let job = wait_done(
            &app,
            app.run_niche_research(channel.id, None, &["x"], false)
                .unwrap(),
        );
        assert_eq!(job.failure().unwrap().kind, JobFailureKind::MissingKey);
        assert!(h.market.calls().is_empty());
    }

    #[test]
    fn progress_moves_one_niche_at_a_time() {
        let h = Harness::new();
        h.market.gate.hold_after(1);
        let app = h.start_with_key();
        let channel = channel(&app, "space history");

        let id = app
            .run_niche_research(channel.id, None, &["a", "b", "c", "d"], false)
            .unwrap();
        let midway = wait_for(&app, id, |job| job.progress() > Progress::ZERO);
        assert!(midway.progress() < Progress::DONE);
        assert_eq!(midway.state(), JobState::Running);
        h.market.gate.let_go();
        wait_done(&app, id);
    }

    #[test]
    fn closing_mid_run_resumes_without_fetching_done_niches_again() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let market = Arc::new(FakeMarketData::default());
        market.gate.hold_after(2);
        let secrets = Arc::new(MemorySecretStore::default());

        let first = Harness::on_disk(&path, Arc::clone(&market), Arc::clone(&secrets));
        let app = first.start_with_key();
        let channel = channel(&app, "space history");
        let id = app
            .run_niche_research(channel.id, None, &["a", "b", "c", "d", "e", "f"], true)
            .unwrap();
        wait_for(&app, id, |job| job.checkpoint() == Some("2"));
        // The third niche's answer comes once the app has begun to close.
        let closing = app.jobs.probe();
        let answer = {
            let market = Arc::clone(&market);
            std::thread::spawn(move || {
                wait_until("the app is closing", || closing.closing());
                market.gate.let_go();
            })
        };
        drop(app);
        answer.join().unwrap();
        drop(first);
        let fetched_before = market.calls().len();
        assert!(fetched_before < 6);

        let second = Harness::on_disk(&path, Arc::clone(&market), secrets);
        let app = second.start();
        assert_eq!(wait_done(&app, id).state(), JobState::Done);

        let labels: Vec<String> = market.calls().into_iter().map(|call| call.niche).collect();
        for label in ["a", "b", "c", "d", "e", "f"] {
            let times = labels.iter().filter(|l| *l == label).count();
            assert!(times >= 1, "{label} was fetched");
        }
        assert_eq!(
            labels.iter().filter(|l| *l == "a").count(),
            1,
            "done niches are not fetched again"
        );
        assert_eq!(labels.iter().filter(|l| *l == "b").count(), 1);
    }

    #[test]
    fn rows_use_the_seed_as_typed_now() {
        let h = Harness::new();
        let app = h.start_with_key();
        let channel = channel(&app, "space history");
        wait_done(
            &app,
            app.run_niche_research(channel.id, None, &["space history"], false)
                .unwrap(),
        );
        wait_done(
            &app,
            app.run_niche_research(channel.id, None, &["Space History"], false)
                .unwrap(),
        );

        let view = app.niche_research(channel.id, None).unwrap();
        assert_eq!(labels(&view), ["Space History"]);
        assert!(view.rows[0].result.is_some());
    }
}
