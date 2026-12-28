//! The music and the thumbnail of a video that runs ahead (#865), where the
//! user left *Compose the music* and *Make the thumbnail* on: the music
//! after the narration and before the render, the thumbnail after the post
//! texts and before the export.
//!
//! Each step is taken once in a run ahead, and only for what the video
//! lacks: a track, a text, a background or a picture of the user's is never
//! replaced. The track goes under the voice as *Use this track* puts it,
//! and the picture is made as *Save thumbnail* makes it, off Bardo's
//! window's thread ([`super::RunChecks::Thumbnail`]).

use std::time::SystemTime;

use bardo_domain::{
    HaltReason, Job, JobFailureKind, JobKind, JobState, KeyOf, MediaAssetId, MusicFacts, Network,
    ProjectId, Provider, RepositoryError, RunAhead, RunHalt, RunStep, RunStepKind, Stage,
    StepOutcome, ThumbnailDesign, ThumbnailFacts, Unseen, UnseenThing, VideoProject,
};

use super::render::{RunChecks, RunFound};
use super::{RunAheadChoices, RunForm, Taken, asked, within};
use crate::costs::{BudgetConsent, PlannedCall};
use crate::jobs::running_ahead;
use crate::music_prompts::MusicPromptError;
use crate::music_tracks::{MusicStands, MusicTrackError};
use crate::publications::whole_millis;
use crate::thumbnails::ThumbnailError;
use crate::video_models::video_of_payload;
use crate::{Bardo, Text};

/// A thing the run form offers to make, and why it could not be made now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunExtra {
    pub lacks: Option<ExtraLack>,
}

/// What keeps the music or the thumbnail from being made: the form says it,
/// with the choice off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraLack {
    /// No key is saved for this provider.
    Key(Provider),
    /// ElevenLabs did not let the key compose the last time. It may since,
    /// and only trying tells: the choice can be ticked.
    MusicNotAllowed,
    /// The picture model picked for the video is no longer offered (#573).
    PictureModel,
}

impl RunExtra {
    /// Whether the choice can be ticked.
    pub fn can_tick(&self) -> bool {
        matches!(self.lacks, None | Some(ExtraLack::MusicNotAllowed))
    }

    /// The choice as the form starts with it.
    fn starts(self, remembered: bool) -> bool {
        remembered && self.lacks.is_none()
    }
}

impl RunForm {
    /// *Compose the music*, for a run ahead that renders the video.
    pub fn music_through(&self, last: Stage) -> Option<RunExtra> {
        self.music.filter(|_| within(Stage::Render, last))
    }

    /// *Make the thumbnail*, for a run ahead that exports it.
    pub fn thumbnail_through(&self, last: Stage) -> Option<RunExtra> {
        self.thumbnail.filter(|_| within(Stage::Publish, last))
    }

    /// `choices` with neither where the form does not ask or it cannot be
    /// made.
    pub fn with_extras(&self, choices: RunAheadChoices) -> RunAheadChoices {
        let made = |on: bool, extra: Option<RunExtra>| on && extra.is_some_and(|it| it.can_tick());
        RunAheadChoices {
            music: made(choices.music, self.music_through(choices.last)),
            thumbnail: made(choices.thumbnail, self.thumbnail_through(choices.last)),
            ..choices
        }
    }

    /// The form's own choices, from those `remembered`.
    pub(super) fn starting_extras(&self, remembered: RunAheadChoices) -> RunAheadChoices {
        let starts = |on, extra: Option<RunExtra>| extra.is_some_and(|it| it.starts(on));
        RunAheadChoices {
            music: starts(remembered.music, self.music),
            thumbnail: starts(remembered.thumbnail, self.thumbnail),
            ..remembered
        }
    }

    /// What is remembered of `started`: a choice the form did not ask, or
    /// had off for want of something, stays as it was `before`.
    pub(super) fn extras_to_remember(
        &self,
        started: RunAheadChoices,
        before: RunAheadChoices,
    ) -> RunAheadChoices {
        let kept = |now: bool, before: bool, extra: Option<RunExtra>| match extra {
            Some(extra) if now || extra.lacks.is_none() => now,
            _ => before,
        };
        RunAheadChoices {
            music: kept(
                started.music,
                before.music,
                self.music_through(started.last),
            ),
            thumbnail: kept(
                started.thumbnail,
                before.thumbnail,
                self.thumbnail_through(started.last),
            ),
            ..started
        }
    }
}

impl Bardo {
    /// Whether the video, now at `stage`, would be rendered with no music:
    /// what the form offers it for. A highlight and an ad have a place of
    /// their own for theirs.
    fn may_get_music(&self, video: &VideoProject, stage: Stage) -> Result<bool, RepositoryError> {
        if video.is_highlight() || video.is_ad() || !within(stage, Stage::Render) {
            return Ok(false);
        }
        Ok(match self.music_stands(video)? {
            MusicStands::Lacks => true,
            MusicStands::Waits(track) => self.is_of_a_run(video, track.job)?,
            MusicStands::Has | MusicStands::Composing => false,
        })
    }

    fn is_of_a_run(
        &self,
        video: &VideoProject,
        job: Option<bardo_domain::JobId>,
    ) -> Result<bool, RepositoryError> {
        Ok(!self.runs_that_made(video.id, job)?.is_empty())
    }

    /// Whether the video, now at `stage`, would be exported to YouTube with
    /// a thumbnail still to be made.
    fn may_get_thumbnail(
        &self,
        video: &VideoProject,
        stage: Stage,
    ) -> Result<bool, RepositoryError> {
        if self.thumbnail_facts(video)? == ThumbnailFacts::Nothing {
            return Ok(false);
        }
        if stage == Stage::Publish {
            let export = self.export_facts(video)?;
            let youtube = |network: Network| network == Network::YouTube;
            return Ok(export.files.iter().any(|file| youtube(file.network))
                || (export.write_texts
                    && self
                        .renders
                        .renders(video.id)?
                        .iter()
                        .any(|render| youtube(render.network))));
        }
        // With no account at all, every network gets a file.
        let accounts = self.channel_accounts(video.channel)?;
        Ok(accounts.is_empty()
            || accounts
                .iter()
                .any(|account| account.network == Network::YouTube))
    }

    /// What the form offers to make of the video, now at `stage`.
    pub(super) fn extras_offered(
        &self,
        video: &VideoProject,
        stage: Option<Stage>,
    ) -> Result<(Option<RunExtra>, Option<RunExtra>), RepositoryError> {
        let Some(stage) = stage else {
            return Ok((None, None));
        };
        let _writing = self.writing_for(video.id);
        let lacks = |steps: &[(RunStepKind, Vec<PlannedCall>)]| {
            for (step, calls) in steps {
                if let Some(provider) = self.missing_key(video.id, *step, calls)? {
                    return Ok(Some(ExtraLack::Key(provider)));
                }
            }
            Ok::<_, RepositoryError>(None)
        };
        let music = match self.may_get_music(video, stage)? {
            true => Some(RunExtra {
                lacks: match lacks(&self.music_calls_ahead(video)?)? {
                    None if self.music_was_refused(self.payer_of(video.id)?)? => {
                        Some(ExtraLack::MusicNotAllowed)
                    }
                    lack => lack,
                },
            }),
            false => None,
        };
        let thumbnail = match self.may_get_thumbnail(video, stage)? {
            true => {
                let steps = self.thumbnail_calls_ahead(video)?;
                let draws = steps
                    .iter()
                    .any(|(step, _)| *step == RunStepKind::DrawThumbnail);
                Some(RunExtra {
                    lacks: match lacks(&steps)? {
                        None if draws && !self.picture_model_offered(video.id)? => {
                            Some(ExtraLack::PictureModel)
                        }
                        lack => lack,
                    },
                })
            }
            false => None,
        };
        Ok((music, thumbnail))
    }

    /// Whether ElevenLabs answered that the key `payer` uses may not compose,
    /// the last time it was asked. No request tells it ahead of one that
    /// pays.
    fn music_was_refused(&self, payer: Option<ProjectId>) -> Result<bool, RepositoryError> {
        for job in self.jobs().iter().rev() {
            let composed = job.kind() == JobKind::Music
                && matches!(job.state(), JobState::Done | JobState::Failed)
                && crate::music_tracks::composer_of(job) == Some(Provider::ElevenLabs);
            let Some(video) = composed.then(|| video_of_payload(job.payload())).flatten() else {
                continue;
            };
            if self.payer_of(video)? == payer {
                return Ok(job
                    .failure()
                    .is_some_and(|failure| failure.kind == JobFailureKind::NotAllowed));
            }
        }
        Ok(false)
    }

    /// The paid calls of the music a run ahead would compose, step by step:
    /// none where a track of its own waits already.
    fn music_calls_ahead(
        &self,
        video: &VideoProject,
    ) -> Result<Vec<(RunStepKind, Vec<PlannedCall>)>, RepositoryError> {
        let mut steps = Vec::new();
        if self.music_stands(video)? != MusicStands::Lacks {
            return Ok(steps);
        }
        if self.music_prompts.music_prompt(video.id)?.is_none() {
            let call = self.music_prompt_call_ahead(video)?;
            steps.push((RunStepKind::WriteMusicPrompt, vec![call]));
        }
        let length = match self.music_length_for(video.id)? {
            Some(length) => length,
            None => bardo_domain::music_length(self.length_to_come(video)?),
        };
        let call = crate::music_tracks::music_call(Provider::ElevenLabs, length);
        steps.push((RunStepKind::ComposeMusic, vec![call]));
        Ok(steps)
    }

    /// The paid calls of the thumbnail a run ahead would make, step by step.
    fn thumbnail_calls_ahead(
        &self,
        video: &VideoProject,
    ) -> Result<Vec<(RunStepKind, Vec<PlannedCall>)>, RepositoryError> {
        let facts = self.thumbnail_facts(video)?;
        let mut steps = Vec::new();
        if facts == ThumbnailFacts::ToWrite {
            let call = self.thumbnail_write_call_ahead(video)?;
            steps.push((RunStepKind::WriteThumbnail, vec![call]));
        }
        if matches!(facts, ThumbnailFacts::ToWrite | ThumbnailFacts::ToDraw) {
            let call = self.thumbnail_draw_call_ahead(video.id);
            steps.push((RunStepKind::DrawThumbnail, vec![call]));
        }
        Ok(steps)
    }

    /// Those of the two that `choices` asks for, of a video now `at` a
    /// stage.
    pub(super) fn music_calls_of(
        &self,
        video: &VideoProject,
        choices: &RunAheadChoices,
        at: Option<Stage>,
    ) -> Result<Vec<(RunStepKind, Vec<PlannedCall>)>, RepositoryError> {
        match at {
            Some(at)
                if choices.music
                    && within(Stage::Render, choices.last)
                    && self.may_get_music(video, at)? =>
            {
                self.music_calls_ahead(video)
            }
            _ => Ok(Vec::new()),
        }
    }

    pub(super) fn thumbnail_calls_of(
        &self,
        video: &VideoProject,
        choices: &RunAheadChoices,
        at: Option<Stage>,
    ) -> Result<Vec<(RunStepKind, Vec<PlannedCall>)>, RepositoryError> {
        match at {
            Some(at)
                if choices.thumbnail
                    && within(Stage::Publish, choices.last)
                    && self.may_get_thumbnail(video, at)? =>
            {
                self.thumbnail_calls_ahead(video)
            }
            _ => Ok(Vec::new()),
        }
    }

    /// What a run ahead reads of the video's music before it renders.
    pub(super) fn music_facts(&self, video: &VideoProject) -> Result<MusicFacts, RepositoryError> {
        if video.is_highlight() || video.is_ad() || self.narrations.narration(video.id)?.is_none() {
            return Ok(MusicFacts::default());
        }
        let stands = self.music_stands(video)?;
        let to_place = match &stands {
            MusicStands::Waits(track)
                if !track.must_be_heard() && self.is_of_a_run(video, track.job)? =>
            {
                Some(track.asset)
            }
            _ => None,
        };
        Ok(MusicFacts {
            lacks: stands == MusicStands::Lacks,
            prompted: self.music_prompts.music_prompt(video.id)?.is_some(),
            to_place,
        })
    }

    /// What a run ahead reads of the video's thumbnail before its export.
    pub(super) fn thumbnail_facts(
        &self,
        video: &VideoProject,
    ) -> Result<ThumbnailFacts, RepositoryError> {
        if video.is_highlight() || video.is_ad() || !self.is_long(video)? {
            return Ok(ThumbnailFacts::Nothing);
        }
        let Some(thumbnail) = self.thumbnails.thumbnail(video.id)? else {
            return Ok(ThumbnailFacts::ToWrite);
        };
        let blank = |text: &str| text.trim().is_empty();
        Ok(if thumbnail.file.is_some() {
            // One of the user's, the design of which they may be changing.
            ThumbnailFacts::Nothing
        } else if thumbnail.design.background.is_some() {
            ThumbnailFacts::ToSave
        } else if !blank(&thumbnail.prompt) {
            ThumbnailFacts::ToDraw
        } else if blank(&thumbnail.design.text) {
            ThumbnailFacts::ToWrite
        } else {
            // Writing what to draw from would write over the text.
            ThumbnailFacts::Nothing
        })
    }

    /// Halts at a step the video does without, which could not start. It is
    /// kept as taken, so *Continue* goes on without what it would have made.
    fn not_started(&self, run: &RunAhead, step: &RunStep) -> Result<Taken, RepositoryError> {
        self.note_step(run, step.kind(), step.things(), None)?;
        Ok(Taken::Halted(RunHalt::at(
            HaltReason::NotStarted,
            step.kind(),
        )))
    }

    /// Takes a step of the music or the thumbnail that is a job, asking what
    /// its card asks.
    pub(super) fn take_extra(
        &self,
        run: &RunAhead,
        video: &VideoProject,
        step: &RunStep,
    ) -> Result<Taken, RepositoryError> {
        let kind = step.kind();
        let ask = BudgetConsent::Ask;
        let queued = match step {
            RunStep::WriteMusicPrompt => {
                running_ahead(run.id, || self.generate_music_prompt(video.id, ask))
                    .map_err(ExtraError::from)
            }
            RunStep::ComposeMusic => running_ahead(run.id, || {
                self.generate_music(video.id, Provider::ElevenLabs, ask)
            })
            .map_err(ExtraError::from),
            RunStep::WriteThumbnail => {
                running_ahead(run.id, || self.write_thumbnail(video.id, ask))
                    .map_err(ExtraError::from)
            }
            _ => running_ahead(run.id, || self.draw_thumbnail_background(video.id, ask))
                .map_err(ExtraError::from),
        };
        let reason = match queued {
            Ok(job) => {
                self.note_step(run, kind, step.things(), Some(job))?;
                return Ok(Taken::Yes);
            }
            Err(ExtraError::Busy) => return Ok(Taken::Later),
            Err(ExtraError::Repository(error)) => return Err(error),
            Err(ExtraError::Halts(reason)) => reason,
            Err(ExtraError::NoKey(provider)) => HaltReason::MissingKey {
                provider: KeyOf(self.asked_provider(provider)),
            },
            Err(ExtraError::Other(error)) => {
                tracing::warn!(%error, step = kind.code(), "a run ahead's step did not start");
                return self.not_started(run, step);
            }
        };
        Ok(Taken::Halted(RunHalt::at(reason, kind)))
    }

    /// Puts the track the run ahead composed in the cut. It is listed as
    /// unseen since its job ended.
    pub(super) fn take_music_placing(
        &self,
        run: &RunAhead,
        video: &VideoProject,
        track: MediaAssetId,
    ) -> Result<Taken, RepositoryError> {
        let step = RunStep::PlaceMusic(track);
        match self.place_music_track(video.id, track) {
            Ok(_) => {
                self.note_step(run, step.kind(), step.things(), None)?;
                Ok(Taken::Yes)
            }
            Err(MusicTrackError::Repository(error)) => Err(error),
            Err(error) => {
                tracing::warn!(%error, "a run ahead's music was not placed");
                self.not_started(run, &step)
            }
        }
    }

    /// Makes the thumbnail's picture: with none at hand, asks for it, as for
    /// the check of a cut.
    pub(super) fn take_thumbnail_saving(
        &self,
        run: &RunAhead,
        video: &VideoProject,
        found: Option<RunFound>,
    ) -> Result<Taken, RepositoryError> {
        let step = RunStep::SaveThumbnail;
        let failed = |error: ThumbnailError| match error {
            ThumbnailError::Repository(error) => Err(error),
            error => {
                tracing::warn!(%error, "a run ahead's thumbnail was not made");
                self.not_started(run, &step)
            }
        };
        match found {
            Some(RunFound::Thumbnail(Ok(design))) if self.is_designed(video, &design)? => {
                // Unseen first: Bardo closing in between leaves no picture
                // that nobody looked at taken for the user's.
                self.runs_ahead.note_unseen(&[Unseen {
                    project: video.id,
                    thing: UnseenThing::thumbnail(&design),
                    run: Some(run.id),
                    made_at: whole_millis(SystemTime::now()),
                    seen: None,
                }])?;
                match self.keep_thumbnail(video.id, &design) {
                    Ok(_) => {
                        self.note_step(run, step.kind(), step.things(), None)?;
                        Ok(Taken::Yes)
                    }
                    Err(error) => failed(error),
                }
            }
            Some(RunFound::Thumbnail(Err(error))) => failed(error),
            // Not made yet, or of a design the user changed meanwhile.
            _ => match self.thumbnail_composer(video.id) {
                Ok(composer) => {
                    self.ask_run_check(video.id, RunChecks::Thumbnail(Box::new(composer)));
                    Ok(Taken::Later)
                }
                Err(error) => failed(error),
            },
        }
    }

    fn is_designed(
        &self,
        video: &VideoProject,
        design: &ThumbnailDesign,
    ) -> Result<bool, RepositoryError> {
        Ok(self
            .thumbnails
            .thumbnail(video.id)?
            .is_some_and(|thumbnail| thumbnail.design == *design))
    }

    /// What a run ahead was to make and went on without, once the user said
    /// so: its strip says it for as long as the video lacks it.
    pub(super) fn went_without(
        &self,
        run: &RunAhead,
        video: &VideoProject,
        jobs: &[Job],
    ) -> Result<Vec<Text>, RepositoryError> {
        let taken = self.taken(run, jobs)?;
        // Saving and placing are calls: one that is there and left nothing
        // did not work.
        let gave_up = |of: fn(RunStepKind) -> bool| {
            taken.iter().any(|(step, outcome)| {
                of(step.kind)
                    && step.settled
                    && (step.job.is_none()
                        || matches!(outcome, StepOutcome::Failed | StepOutcome::Cancelled))
            })
        };
        let mut without = Vec::new();
        if gave_up(RunStepKind::is_of_music) && self.music_stands(video)? == MusicStands::Lacks {
            without.push(Text::RunAheadNoMusic);
        }
        if gave_up(RunStepKind::is_of_thumbnail) && self.thumbnail_picture(video)?.is_none() {
            without.push(Text::RunAheadNoThumbnail);
        }
        Ok(without)
    }

    /// Why the form cannot offer the music or the thumbnail, for the line
    /// under its choice.
    pub fn extra_lack_text(&self, lack: ExtraLack) -> String {
        match lack {
            ExtraLack::Key(provider) => self.text_with(
                Text::RunAheadExtraNoKey,
                &[("provider", &self.text(Text::ProviderName(provider)))],
            ),
            ExtraLack::MusicNotAllowed => self.text(Text::RunAheadMusicNotAllowed).into_owned(),
            ExtraLack::PictureModel => self.text(Text::PictureModelNotOffered).into_owned(),
        }
    }
}

/// Why a job of the music or the thumbnail did not start.
enum ExtraError {
    Busy,
    Halts(HaltReason),
    NoKey(Provider),
    Repository(RepositoryError),
    Other(Box<dyn std::error::Error>),
}

impl From<MusicPromptError> for ExtraError {
    fn from(error: MusicPromptError) -> Self {
        match error {
            MusicPromptError::Busy => ExtraError::Busy,
            MusicPromptError::MissingKey(provider) => ExtraError::NoKey(provider),
            MusicPromptError::OverBudget(estimate) => ExtraError::Halts(asked(&estimate)),
            MusicPromptError::Repository(error) => ExtraError::Repository(error),
            error => ExtraError::Other(Box::new(error)),
        }
    }
}

impl From<MusicTrackError> for ExtraError {
    fn from(error: MusicTrackError) -> Self {
        match error {
            MusicTrackError::Busy => ExtraError::Busy,
            MusicTrackError::MissingKey(provider) => ExtraError::NoKey(provider),
            MusicTrackError::OverBudget(estimate) => ExtraError::Halts(asked(&estimate)),
            MusicTrackError::Repository(error) => ExtraError::Repository(error),
            error => ExtraError::Other(Box::new(error)),
        }
    }
}

impl From<ThumbnailError> for ExtraError {
    fn from(error: ThumbnailError) -> Self {
        match error {
            ThumbnailError::Busy => ExtraError::Busy,
            ThumbnailError::MissingKey(provider) => ExtraError::NoKey(provider),
            ThumbnailError::OverBudget(estimate) => ExtraError::Halts(asked(&estimate)),
            ThumbnailError::Repository(error) => ExtraError::Repository(error),
            error => ExtraError::Other(Box::new(error)),
        }
    }
}
