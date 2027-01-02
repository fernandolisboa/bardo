//! Making highlights in a batch (#711, `docs/spec/highlights.md`, *Making
//! highlights*): one confirmation takes every kept highlight as far as the
//! user asked, each by itself.
//!
//! A batch is no job of its own. Each highlight becomes a video at once,
//! and its cut, its render and its posts are the jobs those stages have;
//! Bardo's window starts the next one whenever one ends, and when it opens
//! ([`Bardo::advance_batches`]). What comes next is read from how those
//! jobs stand, so a restart between two steps starts nothing twice, and a
//! paid answer lost on the way fails its job as anywhere (ADR-0030). A step
//! that cannot go on stops its own video, with the reason, and no other.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    BatchOptions, BlockedNetwork, Channel, FoundIn, Highlight, HighlightId, HighlightMaking,
    HighlightState, HighlightVideo, Job, JobKind, JobState, KeyOf, MakingGoal, MakingHalt,
    MakingProgress, MakingStep, NetworkAccountId, NextMove, OptionSet, OptionSetId, Persona,
    ProjectId, Provider, ReadText, RenderPreset, RepositoryError, SourceRange, SourceVideo,
    SourceVideoId, SpendCap, StepStanding, StepStandings, TemplateValues, TemplateVariable,
    TranscriptionProvider, VideoFormat, VideoProjectId, next_move, option_set_name, piece_range,
};

use crate::control_videos::ControlPlayer;
use crate::costs::{BudgetConsent, CapReached, PlannedCall, SpendEstimate};
use crate::export::metadata_call;
use crate::highlight_videos::{
    MakingState, NewHighlightVideo, has_file, making_failure, post_values, with_post_rules,
};
use crate::highlight_voices::{self, voice_calls_ahead};
use crate::highlights::{HighlightError, said_in};
use crate::jobs::work::Work;
use crate::narrated_parts::{PartsDue, sentences_ahead};
use crate::readings::{ReadingPayload, reading_failure};
use crate::render::{CheckFound, RenderChecks, RenderError, RenderReview};
use crate::{Bardo, ExportError, KeyState, Text};

/// What stays free on the drive whatever a step makes, for the records and
/// for everything else on the computer.
const DISK_SPARE: u64 = 300 * 1024 * 1024;
/// The bytes a second of the voice file takes: FLAC at 48 kHz.
const VOICE_BYTES: u64 = 110_000;
/// The bits a second of sound a rendered file has.
const FILE_SOUND_BITS: u64 = 192_000;
/// The characters said in a second, where nobody read them yet.
const CHARS_PER_SECOND: u64 = 16;
/// The bytes of a narrated part: half a minute of MP3.
const NARRATED_BYTES: u64 = 512 * 1024;

/// What a batch takes, before anything is made.
#[derive(Debug, Clone, PartialEq)]
pub struct BatchPlan {
    /// The kept highlights with no video yet, as they come in the source.
    pub highlights: Vec<HighlightId>,
    /// The sound of them nobody has read: without its words a video has no
    /// captions there. Zero when all is read.
    pub unread: Duration,
    /// How many of them have some.
    pub unread_in: usize,
    pub provider: TranscriptionProvider,
    /// The sound sent to make their voices, and what that costs of the
    /// estimate; zero when none is.
    pub voices: Duration,
    pub voices_cost: SpendEstimate,
    /// Who reads what a narrator says around them, and what writing and
    /// reading it costs of the estimate at most; `None` when nobody does.
    pub narrator: Option<Persona>,
    pub narration_cost: SpendEstimate,
    /// What translating their captions costs of the estimate; nothing when
    /// they stay in the language spoken.
    pub captions_cost: SpendEstimate,
    /// Every paid step of every one of them.
    pub estimate: SpendEstimate,
    /// How many files each is rendered into.
    pub files: usize,
    /// The keys nobody saved, each with the step that needs it.
    pub missing_keys: Vec<(MakingStep, Provider)>,
    /// The bytes it writes, and the bytes free where they go, when that can
    /// be told.
    pub disk: u64,
    pub free: Option<u64>,
    /// Who writes its posts: the channel's text model, or `None` for
    /// Settings'.
    pub writer: Option<bardo_domain::TextModelRef>,
}

impl BatchPlan {
    /// Not all of it fits where it goes.
    pub fn short_of_disk(&self) -> bool {
        self.free
            .is_some_and(|free| free < self.disk.saturating_add(DISK_SPARE))
    }
}

/// A render of a batch, waiting for what its review checks.
pub struct BatchReview {
    pub project: VideoProjectId,
    review: RenderReview,
    checks: RenderChecks,
}

impl BatchReview {
    /// What checking needs: run it off the UI thread and give what it found
    /// to [`Bardo::batch_reviewed`].
    pub fn checks(&self) -> RenderChecks {
        self.checks.clone()
    }
}

/// How a video made of a highlight stands.
#[derive(Debug, Clone, PartialEq)]
pub enum MadeState {
    /// A step is at work; its job, unless it is only still stopping.
    Working(MakingStep, Option<Box<Job>>),
    /// The step comes once the videos before it leave room for it.
    Waiting(MakingStep),
    Halted(MakingHalt),
    /// As far as it was asked to go, or as far as it is by itself.
    Made(MakingGoal),
    /// Made outside a batch, and not cut.
    NotCut,
}

/// A video made of one of a source's highlights.
#[derive(Debug, Clone, PartialEq)]
pub struct MadeVideo {
    pub project: VideoProjectId,
    pub highlight: Option<HighlightId>,
    pub title: String,
    /// Where it starts in the source.
    pub start: Duration,
    pub length: Duration,
    pub format: VideoFormat,
    pub state: MadeState,
    /// The networks a quality gate left without a file.
    pub blocked: Vec<BlockedNetwork>,
    /// Nobody watched it to the end yet.
    pub to_watch: bool,
    /// There is something to play of it.
    pub plays: bool,
    /// A batch stopped at it, and it can be taken on to its goal.
    pub can_go_on: bool,
}

/// What a player of a made video shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Played {
    /// The file rendered for a network.
    Render,
    /// Not rendered yet: the highlight in its piece, as it was filmed.
    Piece,
}

/// A player of a made video, waiting at its start.
pub struct ResultPlayer {
    pub player: ControlPlayer,
    pub played: Played,
    /// From where to where it plays.
    pub range: SourceRange,
}

/// The jobs of every video's steps, read once for a whole pass: the list
/// is long, and what a job holds is read from its payload.
struct StepJobs(HashMap<(MakingStep, String), Job>);

impl StepJobs {
    fn of(&self, project: VideoProjectId, step: MakingStep) -> Option<&Job> {
        self.0.get(&(step, project.to_string()))
    }
}

/// The room on the drives a pass writes to: each is asked for once, and
/// what the steps at work still write is kept free for them.
#[derive(Default)]
struct Room(HashMap<PathBuf, (Option<u64>, u64)>);

/// What starting a step came to.
enum Started {
    Yes,
    /// Something else is at it: it is tried again when that ends.
    Later,
    Halted(MakingHalt),
}

impl Bardo {
    /// The options a batch of the source starts from: the last its channel
    /// used, or those of a first batch.
    pub fn batch_options(&self, source: SourceVideoId) -> Result<BatchOptions, HighlightError> {
        let source = self.own_source(source)?;
        let channel = self.highlight_channel(&source)?.map(|channel| channel.id);
        match self
            .highlight_makings
            .last_options(self.profile.id, channel)?
        {
            Some(batch) => self.still_there(batch, source.owner_project),
            None => {
                let seen = (self.to_make(source.id)?.iter())
                    .any(|highlight| highlight.found_in == FoundIn::Picture);
                Ok(BatchOptions::first(seen))
            }
        }
    }

    /// `batch` without the narrator or the soundtrack it names when that is
    /// gone, or not to be used here, and for everyone heard: a person's
    /// number says who they are in one source only.
    pub fn still_there(
        &self,
        mut batch: BatchOptions,
        project: Option<ProjectId>,
    ) -> Result<BatchOptions, HighlightError> {
        let sound = &mut batch.options.sound;
        sound.voice.speaker = None;
        if let Some(narrator) = sound.voice.narrator
            && !self
                .voice_narrators(project)?
                .iter()
                .any(|persona| persona.id == narrator)
        {
            sound.voice.narrator = None;
        }
        let narration = &mut batch.options.narration;
        if let Some(narrator) = narration.narrator
            && !self
                .part_narrators(project)?
                .iter()
                .any(|persona| persona.id == narrator)
        {
            narration.narrator = None;
        }
        if let Some(id) = sound.soundtrack
            && self.usable_soundtrack(id).is_err()
        {
            sound.soundtrack = None;
        }
        Ok(batch)
    }

    pub fn option_sets(&self) -> Result<Vec<OptionSet>, RepositoryError> {
        self.highlight_makings.option_sets(self.profile.id)
    }

    /// Saves `batch` under `name`, in the place of the options that have it.
    pub fn save_option_set(
        &self,
        name: &str,
        batch: &BatchOptions,
    ) -> Result<OptionSetId, HighlightError> {
        let name = option_set_name(name).ok_or(HighlightError::OptionsName)?;
        Ok(self
            .highlight_makings
            .save_option_set(self.profile.id, &name, batch)?)
    }

    pub fn delete_option_set(&self, id: OptionSetId) -> Result<(), RepositoryError> {
        self.highlight_makings
            .delete_option_set(self.profile.id, id)
    }

    /// The kept highlights of `source` that are no video yet.
    pub(crate) fn to_make(&self, source: SourceVideoId) -> Result<Vec<Highlight>, HighlightError> {
        let made = self.made_highlights(source)?;
        let mut kept: Vec<Highlight> = self
            .highlights
            .highlights(source)?
            .into_iter()
            .filter(|highlight| {
                highlight.state == HighlightState::Kept
                    && !made.iter().any(|(id, _)| *id == highlight.id)
            })
            .collect();
        kept.sort_by_key(|highlight| highlight.stretch.start);
        Ok(kept)
    }

    /// The channel a batch of `source` makes videos of; `None` for loose
    /// ones.
    fn batch_channel(&self, source: &SourceVideo) -> Result<Option<Channel>, HighlightError> {
        let channel = self.highlight_channel(source)?;
        if channel.is_none() && source.owner_project.is_some() {
            return Err(HighlightError::NoChannel);
        }
        Ok(channel)
    }

    /// What making every kept highlight of `source` takes: every paid step,
    /// the keys it needs and the disk it fills. Sends nothing.
    pub fn batch_plan(
        &self,
        source: SourceVideoId,
        batch: &BatchOptions,
        hear: bool,
    ) -> Result<BatchPlan, HighlightError> {
        let source = self.own_source(source)?;
        let channel = self.batch_channel(&source)?;
        let highlights = self.to_make(source.id)?;
        // The videos will be the channel's, and follow its text model.
        let _writing = match &channel {
            Some(channel) => self.writing_for_channel(channel.id)?,
            None => crate::writing_with(None),
        };
        let (text, _) = self.whole_reading(&source)?;
        let provider = self.ai_choice().transcription;
        let mut plan = BatchPlan {
            writer: crate::text_choice::writing_now(),
            highlights: highlights.iter().map(|highlight| highlight.id).collect(),
            unread: Duration::ZERO,
            unread_in: 0,
            provider,
            voices: Duration::ZERO,
            voices_cost: SpendEstimate::default(),
            narrator: None,
            narration_cost: SpendEstimate::default(),
            captions_cost: SpendEstimate::default(),
            estimate: SpendEstimate::default(),
            files: 0,
            missing_keys: Vec::new(),
            disk: 0,
            free: self.free_space(&self.batch_folder(&source)),
        };
        let mut calls = Vec::new();
        let mut voice_calls = Vec::new();
        let mut part_calls = Vec::new();
        let mut caption_calls = Vec::new();
        let mut cap = None;
        for highlight in &highlights {
            let new =
                self.new_highlight_video(highlight, &source, channel.as_ref(), &batch.options)?;
            let (unread, hearing) = self.unheard(&source, highlight.stretch, provider)?;
            plan.unread += unread;
            plan.unread_in += usize::from(!unread.is_zero());
            let mut its = if hear { hearing } else { Vec::new() };
            if let Some(order) = &new.video.voice {
                let (sound, voice) = voice_calls_ahead(
                    order,
                    &text.words,
                    (highlight.stretch, source.file.facts.length),
                    if hear { unread } else { Duration::ZERO },
                );
                plan.voices += sound;
                voice_calls.extend(voice.iter().cloned());
                its.extend(voice);
                plan.disk += voice_bytes(highlight.stretch);
            }
            let ahead = if hear { unread } else { Duration::ZERO };
            let sentences = sentences_ahead(highlight, &text, ahead, CHARS_PER_SECOND);
            let (said, narrator) = self.part_calls_ahead(
                &new,
                &batch.options.narration,
                &sentences,
                source.owner_project,
            )?;
            part_calls.extend(said.iter().cloned());
            its.extend(said);
            plan.narrator = plan.narrator.or(narrator);
            let channels = match (&channel, &new.loose) {
                (Some(channel), _) => channel.details.language(),
                (None, Some(loose)) => loose.details.language(),
                (None, None) => Default::default(),
            };
            if let Some(call) = self.translation_ahead(&new, highlight, &sentences, channels) {
                caption_calls.push(call.clone());
                its.push(call);
            }
            if batch.goal.writes_posts() {
                its.extend(self.posts_calls_ahead(&new, &text, unread)?);
            }
            // Each video keeps its own cap: one that would pass it is asked
            // about with the rest.
            let spends = self.estimate_for(source.owner_project, &its)?.total();
            if cap.is_none()
                && let Some(most) = SpendCap::Default.amount(batch.options.format)
                && spends > most
            {
                cap = Some(CapReached {
                    cap: most,
                    spent: Default::default(),
                    step: spends,
                    // All of it is made at once.
                    rest: Default::default(),
                    one_of_several: highlights.len() > 1,
                });
            }
            calls.append(&mut its);
            plan.disk += piece_bytes(&source, highlight.stretch);
            if batch.goal.renders() {
                let presets = self.batch_presets(&new)?;
                plan.files = presets.len();
                plan.disk += render_bytes(&presets, highlight.stretch.length());
            }
        }
        let unset =
            |provider| self.key_state_for(source.owner_project, provider) == KeyState::NotSet;
        if hear && !plan.unread.is_zero() && unset(provider.provider()) {
            plan.missing_keys
                .push((MakingStep::Cut, provider.provider()));
        }
        if !voice_calls.is_empty() && unset(highlight_voices::PROVIDER) {
            plan.missing_keys
                .push((MakingStep::Voice, highlight_voices::PROVIDER));
        }
        if let Some(narrator) = &plan.narrator {
            let voice = narrator.details.voice().provider();
            for (provider, shown) in [
                (Provider::Claude, self.claude_route.choice.text().provider()),
                (voice, voice),
            ] {
                if unset(provider) {
                    plan.missing_keys.push((MakingStep::Narration, shown));
                }
            }
        }
        if !caption_calls.is_empty() && unset(Provider::Claude) {
            plan.missing_keys.push((
                MakingStep::Captions,
                self.claude_route.choice.text().provider(),
            ));
        }
        plan.captions_cost = self.estimate_for(source.owner_project, &caption_calls)?;
        plan.narration_cost = self.estimate_for(source.owner_project, &part_calls)?;
        if batch.goal.writes_posts() && !highlights.is_empty() && unset(Provider::Claude) {
            plan.missing_keys.push((
                MakingStep::Posts,
                self.claude_route.choice.text().provider(),
            ));
        }
        plan.voices_cost = self.estimate_for(source.owner_project, &voice_calls)?;
        plan.estimate = self.estimate_for(source.owner_project, &calls)?;
        plan.estimate.cap = cap;
        Ok(plan)
    }

    /// Where a batch of `source` writes.
    fn batch_folder(&self, source: &SourceVideo) -> PathBuf {
        source
            .owner_project
            .and_then(|project| self.project_folder(project))
            .unwrap_or_else(|| self.loose_videos_folder())
    }

    /// The presets the files of a new video are rendered in: its channel's
    /// accounts', else the first network's in its own shape, as the review
    /// ticks them.
    fn batch_presets(&self, new: &NewHighlightVideo) -> Result<Vec<RenderPreset>, RepositoryError> {
        let format = new.video_format();
        let targets = self.target_accounts(&new.project)?;
        let presets = |accounts: bool| {
            targets
                .iter()
                .filter(move |target| target.is_file_target() != accounts)
                .map(move |target| target.render_preset(format))
        };
        let of_accounts: Vec<RenderPreset> = presets(true).collect();
        if !of_accounts.is_empty() {
            return Ok(of_accounts);
        }
        Ok(presets(false)
            .find(|preset| preset.aspect == format.aspect())
            .into_iter()
            .collect())
    }

    /// The calls that write the posts of a video not made yet, as long as
    /// the request will be, and review them where that follows by itself
    /// (#796).
    fn posts_calls_ahead(
        &self,
        new: &NewHighlightVideo,
        text: &ReadText,
        unread: Duration,
    ) -> Result<Vec<PlannedCall>, HighlightError> {
        let mut words = said_in(text, new.video.stretch);
        words.push_str(&" ".repeat((unread.as_secs() * CHARS_PER_SECOND) as usize));
        // A loose video has no settings to read before it is saved: what
        // they would say is a few words.
        let mut values: TemplateValues = TemplateVariable::ALL
            .into_iter()
            .map(|variable| (variable, String::new()))
            .collect();
        let accounts = self.target_accounts(&new.project)?;
        if let Ok(known) = self.metadata_values(&new.project, &accounts) {
            values.extend(known);
        }
        values.extend(post_values(
            &words,
            &new.video.opening,
            &new.video.credit,
            &new.project.title,
        ));
        let template = self
            .metadata_template(&new.project)
            .map_err(|error| match error {
                ExportError::Template(error) => HighlightError::Template(error),
                ExportError::Repository(error) => HighlightError::Repository(error),
                _ => HighlightError::NotFound,
            })?;
        let mut rendered = template
            .body
            .render(&values)
            .map_err(|missing| HighlightError::Repository(RepositoryError(Box::new(missing))))?;
        rendered.instructions = with_post_rules(&rendered.instructions);
        let mut calls = vec![metadata_call(&rendered)];
        calls.extend(self.posts_review_ahead(
            &new.project,
            accounts.len(),
            Some(words.chars().count()),
        )?);
        Ok(calls)
    }

    /// Makes every kept highlight of `source` a video and takes each as far
    /// as `batch` says, once the user confirmed the plan. Past a budget, a
    /// spend cap or with a call nobody can price, that needs `consent`.
    /// Returns how many it makes; the first steps start with
    /// [`Bardo::advance_batches`].
    pub fn start_batch(
        &self,
        source: SourceVideoId,
        batch: &BatchOptions,
        hear: bool,
        consent: BudgetConsent,
    ) -> Result<usize, HighlightError> {
        let plan = self.batch_plan(source, batch, hear)?;
        if plan.highlights.is_empty() {
            return Err(HighlightError::NothingKept);
        }
        let source = self.own_source(source)?;
        if source.file.is_awaited() {
            return Err(HighlightError::NoFileYet);
        }
        if !has_file(&source) {
            return Err(HighlightError::FileMissing);
        }
        if let Some((step, provider)) = plan.missing_keys.first() {
            return Err(match step {
                MakingStep::Cut => HighlightError::MissingVoiceKey(plan.provider),
                MakingStep::Voice => HighlightError::NoVoiceKey,
                MakingStep::Narration if *provider == narrated_by(&plan) => {
                    HighlightError::NoPartVoiceKey(*provider)
                }
                MakingStep::Narration => HighlightError::NoPartWriterKey,
                MakingStep::Captions => HighlightError::NoTranslatorKey,
                MakingStep::Render | MakingStep::Posts => HighlightError::MissingKey(*provider),
            });
        }
        if consent == BudgetConsent::Ask && plan.estimate.asks() {
            return Err(HighlightError::OverBudget(plan.estimate));
        }
        let channel = self.batch_channel(&source)?;
        let asked_at = crate::publications::whole_millis(bardo_domain::now());
        let mut started = 0;
        for highlight in self.to_make(source.id)? {
            let new =
                self.new_highlight_video(&highlight, &source, channel.as_ref(), &batch.options)?;
            let making = HighlightMaking {
                project: new.project.id,
                owner: self.profile.id,
                goal: batch.goal,
                hear: hear.then_some(plan.provider),
                over_budget: consent == BudgetConsent::Confirmed,
                progress: MakingProgress::Going,
                left_out: Vec::new(),
                past: None,
                to_watch: true,
                asked_at,
            };
            started += usize::from(self.save_new_video(&new, Some(&making))?);
        }
        self.highlight_makings.save_last_options(
            self.profile.id,
            channel.map(|channel| channel.id),
            batch,
        )?;
        tracing::info!(started, goal = batch.goal.code(), "started a batch");
        Ok(started)
    }

    /// Whether a batch is still to cut `project`, whose latest making is
    /// `job`.
    pub(crate) fn batch_cuts(
        &self,
        project: VideoProjectId,
        job: Option<&Job>,
    ) -> Result<bool, RepositoryError> {
        Ok(self
            .highlight_makings
            .highlight_making(project)?
            .is_some_and(|making| {
                making.progress == MakingProgress::Going
                    && job.is_none_or(|job| Some(job.id()) == making.past)
            }))
    }

    fn step_jobs(&self) -> StepJobs {
        #[derive(serde::Deserialize)]
        struct Of {
            project: String,
            #[serde(default)]
            following: bool,
        }
        let mut latest = HashMap::new();
        for job in self.jobs().into_iter().rev() {
            let step = match job.kind() {
                JobKind::HighlightMaking => MakingStep::Cut,
                JobKind::HighlightVoice => MakingStep::Voice,
                JobKind::NarratedPart => MakingStep::Narration,
                JobKind::CaptionTranslation => MakingStep::Captions,
                JobKind::Render => MakingStep::Render,
                JobKind::Metadata => MakingStep::Posts,
                _ => continue,
            };
            if let Ok(of) = serde_json::from_str::<Of>(job.payload())
                && !of.following
            {
                latest.entry((step, of.project)).or_insert(job);
            }
        }
        StepJobs(latest)
    }

    /// How each step of a batch's video stands, by its own jobs.
    fn standings(
        &self,
        making: &HighlightMaking,
        jobs: &StepJobs,
    ) -> Result<StepStandings, RepositoryError> {
        let project = making.project;
        let of_job = |job: Option<&Job>| match job {
            None => StepStanding::NotStarted,
            Some(job) if self.at_work(job) => StepStanding::Working,
            Some(job) if Some(job.id()) == making.past => StepStanding::NotStarted,
            Some(job) => match job.state() {
                JobState::Done => StepStanding::Done,
                JobState::Cancelled => StepStanding::Stopped,
                _ => StepStanding::Failed,
            },
        };
        let cut_job = jobs.of(project, MakingStep::Cut).cloned();
        let cut = match self.making_state_of(project, cut_job)? {
            MakingState::Waiting | MakingState::Unfinished(None) => StepStanding::NotStarted,
            MakingState::Working(_) | MakingState::Stopping => StepStanding::Working,
            MakingState::Ready => StepStanding::Done,
            MakingState::Unfinished(Some(job)) if Some(job.id()) == making.past => {
                StepStanding::NotStarted
            }
            MakingState::Unfinished(Some(job)) if job.state() == JobState::Cancelled => {
                StepStanding::Stopped
            }
            MakingState::Unfinished(Some(_)) => StepStanding::Failed,
        };
        // A job taken off the list leaves what it made.
        let render = match of_job(jobs.of(project, MakingStep::Render)) {
            StepStanding::NotStarted
                if making.past.is_none() && !self.renders.renders(project)?.is_empty() =>
            {
                StepStanding::Done
            }
            standing => standing,
        };
        let posts = match of_job(jobs.of(project, MakingStep::Posts)) {
            StepStanding::Working => StepStanding::Working,
            _ if !self.exports.video_metadata(project)?.is_empty() => StepStanding::Done,
            StepStanding::Done => StepStanding::Failed,
            standing => standing,
        };
        let video = self.highlight_videos.highlight_video(project)?;
        let voice = match &video {
            Some(video) if !self.voice_is_done(video)? => {
                of_job(jobs.of(project, MakingStep::Voice))
            }
            _ => StepStanding::Done,
        };
        let captions = match &video {
            Some(video) if cut == StepStanding::Done && self.captions_wait(video)? => {
                match of_job(jobs.of(project, MakingStep::Captions)) {
                    // What it translated is not what is left: nothing more
                    // is asked for by itself.
                    StepStanding::Done => StepStanding::Failed,
                    standing => standing,
                }
            }
            _ => StepStanding::Done,
        };
        let narration = match self.parts_due(project)? {
            PartsDue::None => StepStanding::Done,
            PartsDue::Reading => StepStanding::ToRead,
            PartsDue::Step(.., job) => match of_job(job.as_deref()) {
                // What it made is not there: it is not made again unasked.
                StepStanding::Done => StepStanding::Failed,
                standing => standing,
            },
        };
        Ok(StepStandings {
            cut,
            voice,
            captions,
            narration,
            render,
            posts,
        })
    }

    /// Takes every batch one step on, wherever one is due: call it when
    /// Bardo opens and whenever a job starts, ends or is stopped. Of the
    /// renders due, the first comes back for its review to be checked off
    /// the UI thread, unless one is being checked already.
    pub fn advance_batches(&self, checking: bool) -> Option<BatchReview> {
        let makings = match self.highlight_makings.makings_going(self.profile.id) {
            Ok(makings) => makings,
            Err(error) => {
                tracing::warn!(%error, "could not read the batches");
                return None;
            }
        };
        if makings.is_empty() {
            return None;
        }
        let jobs = self.step_jobs();
        let archived = self.archived_videos();
        let mut room = Room::default();
        let mut waiting = Vec::new();
        for making in makings {
            // Its jobs would wait in the queue, and the others for them: it
            // goes on once it is back.
            if archived.contains(&making.project)
                || self.folder_book.watch.holds_video(making.project)
            {
                continue;
            }
            match self.standings(&making, &jobs) {
                Ok(standings) => {
                    let next = next_move(making.goal, &standings);
                    if let NextMove::Wait(step) = next
                        && step != MakingStep::Posts
                    {
                        // What it wrote so far is not free any more.
                        let done = jobs
                            .of(making.project, step)
                            .map_or(0, |job| u64::from(job.progress().percent()));
                        let left = self.step_bytes(&making, step) / 100 * (100 - done.min(100));
                        self.reserve(&mut room, &making, left);
                    }
                    waiting.push((making, next));
                }
                Err(error) => tracing::warn!(%error, "could not read a batch's video"),
            }
        }
        let mut review = None;
        for (making, next) in waiting {
            let halt = match next {
                NextMove::Wait(_) => continue,
                NextMove::Reached => {
                    self.keep_progress(making, MakingProgress::Reached);
                    continue;
                }
                NextMove::Stopped(step) => MakingHalt::Stopped { step },
                NextMove::ToRead(_) => MakingHalt::TextToRead,
                NextMove::Failed(step) => {
                    // Only what really did not fit is put on the disk.
                    let needed = self.step_bytes(&making, step);
                    let full = step != MakingStep::Posts
                        && self
                            .room_for(&mut room, &making)
                            .0
                            .is_some_and(|free| free < needed);
                    if full {
                        MakingHalt::DiskFull { step, needed }
                    } else {
                        MakingHalt::Failed { step }
                    }
                }
                NextMove::Start(MakingStep::Render) if checking || review.is_some() => continue,
                NextMove::Start(step) => {
                    if self.step_waits(&making, step) {
                        continue;
                    }
                    let needed = self.step_bytes(&making, step);
                    let short = step != MakingStep::Posts && {
                        let (free, reserved) = self.room_for(&mut room, &making);
                        let needed = needed.saturating_add(*reserved).saturating_add(DISK_SPARE);
                        free.is_some_and(|free| free < needed)
                    };
                    if short {
                        MakingHalt::DiskFull { step, needed }
                    } else {
                        let started = match step {
                            MakingStep::Cut => self.start_batch_cut(&making),
                            MakingStep::Voice => self.start_batch_voice(&making),
                            MakingStep::Narration => self.start_batch_narration(&making),
                            MakingStep::Captions => self.start_batch_captions(&making),
                            MakingStep::Render => match self.batch_review(making.project) {
                                Ok(found) => {
                                    review = Some(found);
                                    Started::Yes
                                }
                                Err(error) => refused_render(&error),
                            },
                            MakingStep::Posts => self.start_batch_posts(&making),
                        };
                        match started {
                            Started::Yes => {
                                self.reserve(&mut room, &making, needed);
                                continue;
                            }
                            Started::Later => continue,
                            Started::Halted(halt) => halt,
                        }
                    }
                }
            };
            self.keep_progress(making, MakingProgress::Halted(halt));
        }
        review
    }

    /// Whether a batch still takes a video on.
    pub fn batches_go_on(&self) -> bool {
        self.highlight_makings
            .makings_going(self.profile.id)
            .is_ok_and(|makings| !makings.is_empty())
    }

    fn keep_progress(&self, making: HighlightMaking, progress: MakingProgress) {
        tracing::info!(%progress, "a highlight of a batch");
        let making = HighlightMaking { progress, ..making };
        if let Err(error) = self.highlight_makings.save_making(&making) {
            tracing::warn!(%error, "could not keep how a batch's video stands");
        }
    }

    /// The source a highlight's video was made from, while it is there.
    pub(crate) fn source_of(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<SourceVideo>, RepositoryError> {
        let video = self.highlight_videos.highlight_video(project)?;
        match video.and_then(|video| video.source) {
            Some(source) => self.source_videos.source_video(source),
            None => Ok(None),
        }
    }

    /// The bytes the step writes for the video; none where it cannot be
    /// told.
    fn step_bytes(&self, making: &HighlightMaking, step: MakingStep) -> u64 {
        let bytes = || -> Result<u64, RepositoryError> {
            let Some(video) = self.highlight_videos.highlight_video(making.project)? else {
                return Ok(0);
            };
            Ok(match step {
                MakingStep::Cut => match video.source {
                    Some(id) => self
                        .source_videos
                        .source_video(id)?
                        .map_or(0, |source| piece_bytes(&source, video.stretch)),
                    None => 0,
                },
                MakingStep::Render => match self.themes.project(making.project)? {
                    Some(project) => {
                        let new = NewHighlightVideo {
                            project,
                            loose: None,
                            parts: Vec::new(),
                            video,
                        };
                        render_bytes(&self.batch_presets(&new)?, new.video.stretch.length())
                    }
                    None => 0,
                },
                MakingStep::Voice => voice_bytes(video.stretch),
                MakingStep::Narration => 2 * NARRATED_BYTES,
                MakingStep::Captions | MakingStep::Posts => 0,
            })
        };
        bytes().unwrap_or_default()
    }

    /// The bytes free where the video is, and those promised there to the
    /// steps at work.
    fn room_for<'a>(
        &self,
        room: &'a mut Room,
        making: &HighlightMaking,
    ) -> &'a mut (Option<u64>, u64) {
        let folder = self.video_folder(making.project);
        // The videos of one project are side by side.
        let beside = folder
            .parent()
            .map_or_else(|| folder.clone(), Path::to_path_buf);
        room.0
            .entry(beside)
            .or_insert_with(|| (self.free_space(&folder), 0))
    }

    fn reserve(&self, room: &mut Room, making: &HighlightMaking, bytes: u64) {
        if bytes > 0 {
            self.room_for(room, making).1 += bytes;
        }
    }

    /// Whether something else at work holds the step back. Asked first: it
    /// is the usual answer, and costs neither the disk nor a review.
    fn step_waits(&self, making: &HighlightMaking, step: MakingStep) -> bool {
        match step {
            // One at a time: what one hears of the file the next need not.
            MakingStep::Cut if making.hear.is_some() => {
                matches!(self.source_of(making.project), Ok(Some(source))
                    if self.work_busy(&Work::Reading(source.file.fingerprint.clone())))
            }
            MakingStep::Render => {
                self.export_job(making.project)
                    .is_some_and(|job| job.state().is_active())
                    || self.project_uploading(making.project)
            }
            MakingStep::Cut
            | MakingStep::Voice
            | MakingStep::Narration
            | MakingStep::Captions
            | MakingStep::Posts => false,
        }
    }

    fn start_batch_cut(&self, making: &HighlightMaking) -> Started {
        let start = || -> Result<Started, RepositoryError> {
            let away = Started::Halted(MakingHalt::SourceAway);
            let Some(video) = self.highlight_videos.highlight_video(making.project)? else {
                return Ok(away);
            };
            let source = match video.source {
                Some(id) => self.source_videos.source_video(id)?,
                None => None,
            };
            let Some(source) = source.filter(has_file) else {
                return Ok(away);
            };
            let mut reading = None;
            if let Some(provider) = making.hear
                && let (unread, calls) = self.unheard(&source, video.stretch, provider)?
                && !unread.is_zero()
            {
                if let Some(halt) =
                    self.cannot_pay(making, MakingStep::Cut, provider.provider(), &calls)?
                {
                    return Ok(Started::Halted(halt));
                }
                reading = Some(ReadingPayload::new(
                    &source,
                    video.stretch,
                    provider,
                    Some(making.project),
                ));
            }
            self.start_making(making.project, reading)?;
            Ok(Started::Yes)
        };
        start().unwrap_or_else(|error| {
            tracing::warn!(%error, "a batch's cut did not start");
            Started::Halted(MakingHalt::NotStarted {
                step: MakingStep::Cut,
            })
        })
    }

    fn start_batch_voice(&self, making: &HighlightMaking) -> Started {
        let step = MakingStep::Voice;
        let order = match self.highlight_videos.highlight_video(making.project) {
            Ok(Some(HighlightVideo {
                voice: Some(order), ..
            })) => order,
            _ => return Started::Later,
        };
        let made = self
            .piece_of(making.project)
            .and_then(|piece| self.order_for(&piece, order))
            .and_then(|order| self.make_voice(making.project, &order, consent_of(making)));
        match made {
            Ok(()) => Started::Yes,
            Err(HighlightError::VoiceBusy) => Started::Later,
            Err(HighlightError::OverBudget(_)) => Started::Halted(MakingHalt::OverBudget { step }),
            Err(HighlightError::NoVoiceKey) => Started::Halted(MakingHalt::MissingKey {
                step,
                provider: KeyOf(highlight_voices::PROVIDER),
            }),
            Err(error) => {
                tracing::warn!(%error, "a batch's voice did not start");
                Started::Halted(MakingHalt::NotStarted { step })
            }
        }
    }

    fn start_batch_narration(&self, making: &HighlightMaking) -> Started {
        let step = MakingStep::Narration;
        let halted = Started::Halted(MakingHalt::NotStarted { step });
        let (place, part) = match self.parts_due(making.project) {
            Ok(PartsDue::Step(place, part, _)) => (place, part),
            Ok(_) => return Started::Later,
            Err(error) => {
                tracing::warn!(%error, "what a batch's narrator says could not be read");
                return halted;
            }
        };
        match self.start_batch_part(making.project, place, part, consent_of(making)) {
            Ok(()) => Started::Yes,
            Err(HighlightError::PartBusy) => Started::Later,
            Err(HighlightError::OverBudget(_)) => Started::Halted(MakingHalt::OverBudget { step }),
            Err(HighlightError::NoPartWriterKey) => {
                let _writing = self.writing_for(making.project);
                Started::Halted(MakingHalt::MissingKey {
                    step,
                    provider: KeyOf(self.claude_route.choice.text().provider()),
                })
            }
            Err(HighlightError::NoPartVoiceKey(provider)) => {
                Started::Halted(MakingHalt::MissingKey {
                    step,
                    provider: KeyOf(provider),
                })
            }
            Err(error) => {
                tracing::warn!(%error, "what a batch's narrator says did not start");
                halted
            }
        }
    }

    fn start_batch_captions(&self, making: &HighlightMaking) -> Started {
        let step = MakingStep::Captions;
        match self.translate_captions(making.project, consent_of(making)) {
            Ok(()) => Started::Yes,
            Err(HighlightError::CaptionsBusy) => Started::Later,
            Err(HighlightError::OverBudget(_)) => Started::Halted(MakingHalt::OverBudget { step }),
            Err(HighlightError::NoTranslatorKey) => {
                let _writing = self.writing_for(making.project);
                Started::Halted(MakingHalt::MissingKey {
                    step,
                    provider: KeyOf(self.claude_route.choice.text().provider()),
                })
            }
            Err(error) => {
                tracing::warn!(%error, "a batch's captions were not translated");
                Started::Halted(MakingHalt::NotStarted { step })
            }
        }
    }

    /// Has a batch take `project` on again once the user has what its
    /// narrator says read aloud, or removes it: its estimate was agreed to.
    pub(crate) fn batch_goes_on_with(
        &self,
        project: VideoProjectId,
    ) -> Result<(), RepositoryError> {
        match self.highlight_makings.highlight_making(project)? {
            Some(making) if making.progress == MakingProgress::Halted(MakingHalt::TextToRead) => {
                self.keep_progress(making, MakingProgress::Going);
            }
            _ => {}
        }
        Ok(())
    }

    /// Why `calls` of a step are not sent, if they are not.
    fn cannot_pay(
        &self,
        making: &HighlightMaking,
        step: MakingStep,
        provider: Provider,
        calls: &[PlannedCall],
    ) -> Result<Option<MakingHalt>, RepositoryError> {
        let _writing = self.writing_for(making.project);
        if self.key_state_for(self.payer_of(making.project)?, provider) == KeyState::NotSet {
            return Ok(Some(MakingHalt::MissingKey {
                step,
                provider: KeyOf(provider),
            }));
        }
        Ok(self
            .check_video_budget(making.project, calls, consent_of(making))?
            .is_err()
            .then_some(MakingHalt::OverBudget { step }))
    }

    /// The project whose keys pay for the video.
    pub(crate) fn payer_of(
        &self,
        video: VideoProjectId,
    ) -> Result<Option<ProjectId>, RepositoryError> {
        Ok(self
            .themes
            .project(video)?
            .and_then(|video| video.channel)
            .and_then(|channel| self.project_of_channel(channel)))
    }

    fn batch_review(&self, project: VideoProjectId) -> Result<BatchReview, RenderError> {
        let review = self.render_review(project)?;
        Ok(BatchReview {
            project,
            checks: self.render_checks(&review),
            review,
        })
    }

    fn start_batch_posts(&self, making: &HighlightMaking) -> Started {
        let step = MakingStep::Posts;
        let _writing = self.writing_for(making.project);
        match self.generate_metadata(making.project, consent_of(making)) {
            Ok(_) => Started::Yes,
            Err(ExportError::Busy) => Started::Later,
            Err(ExportError::OverBudget(_)) => Started::Halted(MakingHalt::OverBudget { step }),
            Err(ExportError::MissingKey(_)) => Started::Halted(MakingHalt::MissingKey {
                step,
                provider: KeyOf(self.claude_route.choice.text().provider()),
            }),
            Err(error) => {
                tracing::warn!(%error, "a batch's posts did not start");
                Started::Halted(MakingHalt::NotStarted { step })
            }
        }
    }

    /// Renders a batch's video for every network its review ticks and no
    /// gate blocks, once `found` is known. The one confirmation of the batch
    /// stands for the review the user gives other videos (ADR-0065).
    pub fn batch_reviewed(&self, batch: BatchReview, found: Result<CheckFound, RenderError>) {
        // Stopped, deleted or taken further by hand while it was checked.
        let making = match self.highlight_makings.highlight_making(batch.project) {
            Ok(Some(making)) if making.progress == MakingProgress::Going => making,
            _ => return,
        };
        let review = match found {
            Ok(found) => batch.review.checked(&found),
            Err(error) => {
                if let Started::Halted(halt) = refused_render(&error) {
                    self.keep_progress(making, MakingProgress::Halted(halt));
                }
                return;
            }
        };
        let (chosen, left_out) = chosen_files(&review);
        let making = HighlightMaking { left_out, ..making };
        let halt = if chosen.is_empty() {
            Some(if making.left_out.is_empty() {
                MakingHalt::NotStarted {
                    step: MakingStep::Render,
                }
            } else {
                MakingHalt::Gates
            })
        } else {
            match self.start_render(&review, &chosen) {
                Ok(_) => None,
                Err(error) => match refused_render(&error) {
                    Started::Halted(halt) => Some(halt),
                    _ => None,
                },
            }
        };
        self.keep_progress(
            making,
            halt.map_or(MakingProgress::Going, MakingProgress::Halted),
        );
    }

    /// The paid calls that are left of a video that halted.
    fn batch_calls_left(
        &self,
        making: &HighlightMaking,
        standings: &StepStandings,
    ) -> Result<Vec<PlannedCall>, HighlightError> {
        let mut calls = Vec::new();
        let video = self
            .highlight_videos
            .highlight_video(making.project)?
            .ok_or(HighlightError::NotFound)?;
        let project = self
            .themes
            .project(making.project)?
            .ok_or(HighlightError::NotFound)?;
        let source = match video.source {
            Some(id) => self.source_videos.source_video(id)?,
            None => None,
        };
        let cut = standings.cut == StepStanding::Done;
        let mut unread = Duration::ZERO;
        let mut text = ReadText::default();
        if let Some(source) = &source {
            text = self.whole_reading(source)?.0;
            if !cut {
                let hearing;
                let provider = making.hear.unwrap_or_default();
                (unread, hearing) = self.unheard(source, video.stretch, provider)?;
                if making.hear.is_some() {
                    calls.extend(hearing);
                }
            }
        }
        if standings.voice != StepStanding::Done
            && let Some(order) = &video.voice
        {
            // What of it is paid for already is known once it starts.
            let piece = self.highlight_pieces.highlight_piece(making.project)?;
            let (_, voice) = match (&piece, &source) {
                (Some(piece), _) => voice_calls_ahead(
                    order,
                    &piece.words,
                    (piece.stretch, piece.length),
                    Duration::ZERO,
                ),
                (None, Some(source)) => voice_calls_ahead(
                    order,
                    &text.words,
                    (video.stretch, source.file.facts.length),
                    if making.hear.is_some() {
                        unread
                    } else {
                        Duration::ZERO
                    },
                ),
                (None, None) => Default::default(),
            };
            calls.extend(voice);
        }
        if standings.narration != StepStanding::Done {
            calls.extend(self.part_calls_to_go(making.project)?);
        }
        if standings.captions != StepStanding::Done {
            calls.extend(self.translation_calls_to_go(making.project)?);
        }
        if making.goal.writes_posts() && standings.posts != StepStanding::Done {
            let new = NewHighlightVideo {
                project,
                loose: None,
                parts: Vec::new(),
                video,
            };
            calls.extend(self.posts_calls_ahead(&new, &text, unread)?);
        }
        Ok(calls)
    }

    /// Takes a video that halted on again, from the step it stopped at, with
    /// a new job: what the one before heard is kept with the reading. What
    /// is left to pay is checked first; past a budget it needs `consent`.
    pub fn continue_batch(
        &self,
        project: VideoProjectId,
        consent: BudgetConsent,
    ) -> Result<(), HighlightError> {
        let making = self
            .highlight_makings
            .highlight_making(project)?
            .filter(|making| making.owner == self.profile.id)
            .ok_or(HighlightError::NotFound)?;
        if !matches!(making.progress, MakingProgress::Halted(_)) {
            return Ok(());
        }
        let jobs = self.step_jobs();
        let standings = self.standings(&making, &jobs)?;
        let left = self.batch_calls_left(&making, &standings)?;
        if let Err(estimate) = self.check_video_budget(project, &left, consent)? {
            return Err(HighlightError::OverBudget(estimate));
        }
        let next = next_move(making.goal, &standings);
        let past = match next {
            NextMove::Failed(MakingStep::Narration) | NextMove::Stopped(MakingStep::Narration) => {
                match self.parts_due(project)? {
                    PartsDue::Step(.., job) => job.map(|job| job.id()),
                    _ => making.past,
                }
            }
            NextMove::Failed(step) | NextMove::Stopped(step) => jobs.of(project, step).map(Job::id),
            // One still stopping is over with too, once it has stopped.
            NextMove::Wait(step) => jobs
                .of(project, step)
                .filter(|job| !job.state().is_active())
                .map(Job::id)
                .or(making.past),
            NextMove::Start(_) | NextMove::ToRead(_) | NextMove::Reached => making.past,
        };
        // A render that stays keeps what it left out.
        let left_out = if standings.render == StepStanding::Done {
            making.left_out.clone()
        } else {
            Vec::new()
        };
        Ok(self.highlight_makings.save_making(&HighlightMaking {
            progress: MakingProgress::Going,
            left_out,
            over_budget: making.over_budget || consent == BudgetConsent::Confirmed,
            past,
            ..making
        })?)
    }

    /// Takes every halted video of the source on again: all of them, or
    /// none while what is left to pay goes past a budget and the user did
    /// not agree.
    pub fn continue_batches(
        &self,
        source: SourceVideoId,
        consent: BudgetConsent,
    ) -> Result<(), HighlightError> {
        let source = self.own_source(source)?;
        let archived = self.archived_videos();
        let halted: Vec<HighlightMaking> = self
            .highlight_makings
            .makings_of(source.id)?
            .into_iter()
            .filter(|making| {
                matches!(making.progress, MakingProgress::Halted(halt) if halt != MakingHalt::TextToRead)
                    && !archived.contains(&making.project)
            })
            .collect();
        let mut left = Vec::new();
        let jobs = self.step_jobs();
        for making in &halted {
            let calls = self.batch_calls_left(making, &self.standings(making, &jobs)?)?;
            // Each video's posts are written by its own channel's model.
            let _writing = self.writing_for(making.project);
            left.extend(calls.iter().map(|call| self.cost_book.routed(call)));
        }
        // Every call already says who takes it: one left to Claude stays
        // Claude's here, whoever writes for the rest of the app.
        let writing = crate::writing_with(Some(crate::text_choice::claude()));
        if let Err(estimate) = self.check_budget_for(source.owner_project, &left, consent)? {
            return Err(HighlightError::OverBudget(estimate));
        }
        drop(writing);
        let mut refused = None;
        for making in halted {
            // One that cannot go on leaves the others to.
            if let Err(error) = self.continue_batch(making.project, consent) {
                refused.get_or_insert(error);
            }
        }
        refused.map_or(Ok(()), Err)
    }

    /// Stops the videos of the source a batch still takes on: what is made
    /// stays, and each goes on from there when asked.
    pub fn stop_batches(&self, source: SourceVideoId) -> Result<(), HighlightError> {
        let source = self.own_source(source)?;
        let jobs = self.step_jobs();
        for making in self.highlight_makings.makings_of(source.id)? {
            if making.progress != MakingProgress::Going {
                continue;
            }
            let step = match next_move(making.goal, &self.standings(&making, &jobs)?) {
                NextMove::Wait(step)
                | NextMove::Start(step)
                | NextMove::Failed(step)
                | NextMove::ToRead(step)
                | NextMove::Stopped(step) => step,
                NextMove::Reached => {
                    self.keep_progress(making, MakingProgress::Reached);
                    continue;
                }
            };
            let project = making.project;
            // Kept first: the job that ends must not start the next one.
            self.keep_progress(making, MakingProgress::Halted(MakingHalt::Stopped { step }));
            if let Some(job) = self.step_job(project, step)
                && job.state().is_active()
                && let Err(error) = self.cancel_job(job.id())
            {
                tracing::warn!(%error, "a batch's job was not stopped");
            }
        }
        Ok(())
    }

    fn step_job(&self, project: VideoProjectId, step: MakingStep) -> Option<Job> {
        match step {
            MakingStep::Cut => self.making_job(project),
            MakingStep::Voice => self.highlight_voice_job(project),
            MakingStep::Narration => match self.parts_due(project) {
                Ok(PartsDue::Step(.., job)) => job.map(|job| *job),
                _ => None,
            },
            MakingStep::Render => self.latest_render_job(project),
            MakingStep::Captions => self.latest_job_of(JobKind::CaptionTranslation, project),
            MakingStep::Posts => self.metadata_job(project),
        }
    }

    /// The videos made of the source's highlights, as they come in it.
    pub fn made_videos(&self, source: SourceVideoId) -> Result<Vec<MadeVideo>, HighlightError> {
        let source = self.own_source(source)?;
        let makings = self.highlight_makings.makings_of(source.id)?;
        let archived = self.archived_videos();
        let jobs = self.step_jobs();
        let mut made = Vec::new();
        for video in self.highlight_videos.highlight_videos_of(source.id)? {
            if archived.contains(&video.project) {
                continue;
            }
            let Some(project) = self.themes.project(video.project)? else {
                continue;
            };
            let making = makings.iter().find(|making| making.project == project.id);
            let cut = self.highlight_pieces.highlight_piece(project.id)?.is_some();
            let (state, can_go_on) = self.made_state(project.id, making, &jobs)?;
            made.push(MadeVideo {
                project: project.id,
                highlight: video.highlight,
                format: project.format(VideoFormat::Short),
                title: project.title,
                start: video.stretch.start,
                length: video.stretch.length(),
                state,
                can_go_on,
                blocked: making.map_or_else(Vec::new, |making| making.left_out.clone()),
                to_watch: making.is_some_and(|making| making.to_watch),
                plays: cut,
            });
        }
        Ok(made)
    }

    fn made_state(
        &self,
        project: VideoProjectId,
        making: Option<&HighlightMaking>,
        jobs: &StepJobs,
    ) -> Result<(MadeState, bool), RepositoryError> {
        // One made by itself is asked for nothing: it is as far as it is.
        let by_itself = HighlightMaking {
            project,
            owner: self.profile.id,
            goal: MakingGoal::Posts,
            hear: None,
            over_budget: false,
            progress: MakingProgress::Reached,
            left_out: Vec::new(),
            past: None,
            to_watch: false,
            asked_at: SystemTime::UNIX_EPOCH,
        };
        let making = making.unwrap_or(&by_itself);
        let standings = self.standings(making, jobs)?;
        let next = next_move(making.goal, &standings);
        let halted = matches!(making.progress, MakingProgress::Halted(_));
        // The user may have taken a step by hand since: what stopped it is
        // over, and the rest is still to ask for.
        let can_go_on = halted
            && !matches!(
                next,
                NextMove::Reached | NextMove::Wait(_) | NextMove::ToRead(_)
            );
        if let MakingProgress::Halted(halt) = making.progress
            && still_holds(&halt, &standings)
        {
            // A text that waits is for the user to read, on the video itself.
            return Ok((MadeState::Halted(halt), halt != MakingHalt::TextToRead));
        }
        let working =
            |step| MadeState::Working(step, jobs.of(project, step).cloned().map(Box::new));
        Ok((
            match (making.progress, next) {
                (_, NextMove::Wait(step)) => working(step),
                (MakingProgress::Going, NextMove::Start(step)) => MadeState::Waiting(step),
                (MakingProgress::Going, NextMove::Failed(step)) => {
                    MadeState::Halted(MakingHalt::Failed { step })
                }
                (MakingProgress::Going, NextMove::ToRead(_)) => {
                    MadeState::Halted(MakingHalt::TextToRead)
                }
                (MakingProgress::Going, NextMove::Stopped(step)) => {
                    MadeState::Halted(MakingHalt::Stopped { step })
                }
                _ if standings.cut != StepStanding::Done => MadeState::NotCut,
                _ if standings.render != StepStanding::Done => MadeState::Made(MakingGoal::Edit),
                _ if standings.posts != StepStanding::Done => MadeState::Made(MakingGoal::Render),
                _ => MadeState::Made(MakingGoal::Posts),
            },
            can_go_on,
        ))
    }

    /// What a batch's video halted for; `None` while it goes on, and for a
    /// video of no batch.
    pub(crate) fn batch_halted(
        &self,
        project: VideoProjectId,
    ) -> Result<Option<MakingHalt>, RepositoryError> {
        let Some(making) = self.highlight_makings.highlight_making(project)? else {
            return Ok(None);
        };
        Ok(match making.progress {
            MakingProgress::Halted(halt)
                if still_holds(&halt, &self.standings(&making, &self.step_jobs())?) =>
            {
                Some(halt)
            }
            _ => None,
        })
    }

    /// [`Self::batch_halted`], in the user's language.
    pub fn batch_halt(&self, project: VideoProjectId) -> Result<Option<String>, RepositoryError> {
        let halt = self.batch_halted(project)?;
        Ok(halt.map(|halt| self.halt_text(project, &halt)))
    }

    /// Whether a batch's video halted for the user to read what its
    /// narrator says.
    pub(crate) fn waits_for_text(&self, project: VideoProjectId) -> Result<bool, RepositoryError> {
        let halt = MakingHalt::TextToRead;
        Ok(match self.highlight_makings.highlight_making(project)? {
            Some(making) if making.progress == MakingProgress::Halted(halt) => {
                still_holds(&halt, &self.standings(&making, &self.step_jobs())?)
            }
            _ => false,
        })
    }

    /// Why a made video stopped, in the user's language.
    pub fn halt_text(&self, project: VideoProjectId, halt: &MakingHalt) -> String {
        let text = |text| self.text(text).into_owned();
        match halt {
            MakingHalt::Failed { step } => {
                let failure = self
                    .step_job(project, *step)
                    .and_then(|job| job.failure().cloned());
                let step_text = text(Text::BatchFailed(*step));
                match (step, failure) {
                    (_, None) => step_text,
                    (MakingStep::Cut, Some(failure)) => {
                        format!("{step_text} {}", text(making_failure(&failure)))
                    }
                    (_, Some(failure)) => {
                        format!("{step_text} {}", text(reading_failure(failure.kind)))
                    }
                }
            }
            MakingHalt::Stopped { step } => text(Text::BatchStopped(*step)),
            MakingHalt::TextToRead => text(Text::BatchTextToRead),
            MakingHalt::Gates => text(Text::BatchGates),
            MakingHalt::OverBudget { step } => text(Text::BatchOverBudget(*step)),
            MakingHalt::DiskFull { step, needed } => self.text_with(
                Text::BatchDiskFull(*step),
                &[("size", &self.size_text(*needed))],
            ),
            MakingHalt::MissingKey { step, provider } => self.text_with(
                Text::BatchMissingKey(*step),
                &[("provider", &self.text(Text::ProviderName(provider.0)))],
            ),
            MakingHalt::SourceAway => text(Text::HighlightFileAway),
            MakingHalt::NotStarted { .. } => text(Text::BatchNotStarted),
        }
    }

    /// Whether a video is still to be watched.
    pub fn set_to_watch(
        &self,
        project: VideoProjectId,
        to_watch: bool,
    ) -> Result<(), RepositoryError> {
        self.highlight_makings.set_to_watch(project, to_watch)
    }

    /// A player of a made video: the file rendered last, or the highlight in
    /// its piece while there is none.
    pub fn result_player(&self, project: VideoProjectId) -> Result<ResultPlayer, HighlightError> {
        let project = self
            .themes
            .project(project)?
            .filter(|project| project.owner == self.profile.id)
            .ok_or(HighlightError::NotFound)?;
        let shape = project.format(Default::default()).aspect();
        // The one in the video's own shape, the newest of those.
        let mut renders = self.renders.renders(project.id)?;
        renders.sort_by_key(|render| (render.preset.aspect == shape, render.rendered_at));
        let there = renders
            .into_iter()
            .rfind(|render| self.files.exists(project.id, &render.file));
        if let Some(render) = there {
            return Ok(ResultPlayer {
                player: ControlPlayer::waiting(
                    Arc::clone(&self.media),
                    Arc::clone(&self.audio),
                    self.render_path(&render),
                    render.duration,
                    render.preset.dimensions(),
                    Duration::ZERO,
                ),
                played: Played::Render,
                range: SourceRange {
                    start: Duration::ZERO,
                    end: render.duration,
                },
            });
        }
        let piece = self
            .highlight_pieces
            .highlight_piece(project.id)?
            .ok_or(HighlightError::NotFound)?;
        if !self.files.exists(project.id, &piece.picture) {
            return Err(HighlightError::FileMissing);
        }
        // A piece is as large as the source it is cut from.
        let size = match self.highlight_pieces.piece_faces(piece.id)? {
            Some(faces) => (faces.picture.width, faces.picture.height),
            None => self.source_of(project.id)?.map_or((1920, 1080), |source| {
                (source.file.facts.width, source.file.facts.height)
            }),
        };
        Ok(ResultPlayer {
            player: ControlPlayer::waiting_with_sound(
                Arc::clone(&self.media),
                Arc::clone(&self.audio),
                (
                    self.files.path(project.id, &piece.picture),
                    self.files.path(project.id, &piece.voice),
                ),
                piece.length,
                size,
                piece.stretch.start,
            ),
            played: Played::Piece,
            range: piece.stretch,
        })
    }
}

/// Whether what stopped a video still does: the user may have taken the
/// step by hand since.
fn still_holds(halt: &MakingHalt, standings: &StepStandings) -> bool {
    !matches!(
        standings.of(halt.step()),
        StepStanding::Done | StepStanding::Working
    )
}

/// The provider of the voice that reads what a plan's narrator says.
fn narrated_by(plan: &BatchPlan) -> Provider {
    plan.narrator
        .as_ref()
        .map_or(Provider::ElevenLabs, |narrator| {
            narrator.details.voice().provider()
        })
}

fn consent_of(making: &HighlightMaking) -> BudgetConsent {
    if making.over_budget {
        BudgetConsent::Confirmed
    } else {
        BudgetConsent::Ask
    }
}

/// What a refused render comes to: one that something else holds back is
/// tried again when that ends.
fn refused_render(error: &RenderError) -> Started {
    match error {
        RenderError::AlreadyRendering
        | RenderError::Exporting
        | RenderError::Uploading
        // The cut was edited while it was checked: it is checked again.
        | RenderError::CutChanged
        | RenderError::NotChecked => Started::Later,
        error => {
            tracing::warn!(%error, "a batch's render did not start");
            Started::Halted(MakingHalt::NotStarted {
                step: MakingStep::Render,
            })
        }
    }
}

/// The files a batch renders of a checked review, and the networks a gate
/// leaves without one: what the review ticks, or with no account the first
/// file that can be made in the cut's own shape.
fn chosen_files(review: &RenderReview) -> (Vec<NetworkAccountId>, Vec<BlockedNetwork>) {
    let can = review.renderable();
    let with_accounts = review.targets.iter().any(|target| !target.file_only);
    let asked: Vec<_> = if with_accounts {
        review
            .targets
            .iter()
            .filter(|target| !target.file_only && !target.last_current)
            .collect()
    } else {
        let own_shape = |target: &&crate::RenderTarget| target.preset.aspect == review.cut.aspect;
        let first = review
            .targets
            .iter()
            .filter(own_shape)
            .find(|target| can.contains(&target.account));
        match first {
            Some(first) => vec![first],
            None => review.targets.iter().filter(own_shape).collect(),
        }
    };
    let blocked = asked
        .iter()
        .filter_map(|target| BlockedNetwork::of(target.network, &target.gates))
        .collect();
    let chosen = asked
        .iter()
        .map(|target| target.account)
        .filter(|account| can.contains(account))
        .collect();
    (chosen, blocked)
}

/// The bytes a piece of `stretch` takes, its voice file included, as the
/// source is on average.
fn piece_bytes(source: &SourceVideo, stretch: SourceRange) -> u64 {
    let length = source.file.facts.length;
    let piece = piece_range(stretch, length).length();
    let share = piece.as_secs_f64() / length.as_secs_f64().max(1.0);
    // A busier part than the average, and the keyframe it starts at.
    let picture = source.file.size as f64 * share.min(1.0) * 1.25;
    picture as u64 + piece.as_secs() * VOICE_BYTES
}

/// The bytes another voice takes for a piece of `stretch`.
fn voice_bytes(stretch: SourceRange) -> u64 {
    (stretch.length() + 2 * bardo_domain::PIECE_SPARE).as_secs() * VOICE_BYTES
}

fn render_bytes(presets: &[RenderPreset], length: Duration) -> u64 {
    presets
        .iter()
        .map(|preset| {
            let bits = u64::from(preset.bitrate.kbps()) * 1_000 + FILE_SOUND_BITS;
            bits / 8 * length.as_secs().max(1)
        })
        .sum()
}

#[cfg(test)]
pub(crate) mod tests;
