//! The review of a narration (#795): what is heard in its audio, compared
//! with the text it read, word by word, on the computer
//! ([`bardo_domain::check_narration`]). No model reads or judges
//! anything: what costs is hearing the audio, by the transcription
//! provider of Settings, and what was heard is kept beside it. A Google
//! voice's narration was heard as it was made (#575), so its review sends
//! nothing.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    ContentLanguage, ContentReview, CostPurpose, HeardNarration, HeardPart, HeardWord, Job,
    JobFailure, JobFailureKind, JobId, Metered, Narration, Progress, ProjectFiles, Provider,
    RepositoryError, ReviewHeld, ReviewKind, ReviewedThing, SpeechTranscriber, TranscriptionExtras,
    TranscriptionProvider, TranscriptionRequest, VideoProject, VideoProjectId, check_narration,
    narration_subject,
};
use serde::{Deserialize, Serialize};

use super::{ReviewHandler, ReviewPayload, ReviewView, unexpected};
use crate::captures::{billed_seconds, planned, provider_failure, transcription_model};
use crate::costs::{BudgetConsent, PaidCall, PlannedCall, SpendEstimate};
use crate::jobs::{JobContext, Work};
use crate::narrations::NarrationError;
use crate::readings::{PAUSE_WINDOW, StretchMonitor, Unfinished, media_failed};
use crate::{Bardo, KeyState};

/// A stretch of a narration as its file keeps what was heard of it.
#[derive(Debug, Serialize, Deserialize)]
struct KeptPart {
    /// Where it ends in the narration, in microseconds.
    end: u64,
    model: String,
    /// Text, start and end in microseconds.
    words: Vec<(String, u64, u64)>,
}

/// What was heard of a narration, as kept beside its audio.
#[derive(Debug, Default, Serialize, Deserialize)]
struct KeptHearing {
    parts: Vec<KeptPart>,
}

fn micros(duration: Duration) -> u64 {
    u64::try_from(duration.as_micros()).unwrap_or(u64::MAX)
}

/// Words as they are kept.
pub(crate) fn kept_words(words: &[HeardWord]) -> Vec<(String, u64, u64)> {
    words
        .iter()
        .map(|word| (word.text.clone(), micros(word.start), micros(word.end)))
        .collect()
}

/// Kept words, `from` into the narration.
pub(crate) fn words_from(kept: &[(String, u64, u64)], from: Duration) -> Vec<HeardWord> {
    kept.iter()
        .map(|(text, start, end)| HeardWord {
            text: text.clone(),
            start: from + Duration::from_micros(*start),
            end: from + Duration::from_micros(*end),
        })
        .collect()
}

/// The file that keeps what was heard of the narration in `audio_file`.
pub(crate) fn heard_file(audio_file: &str) -> String {
    let stem = audio_file
        .rsplit_once('.')
        .map_or(audio_file, |(stem, _)| stem);
    format!("{stem}.heard.json")
}

/// What was heard so far of the narration in `audio_file`; nothing when no
/// one listened, or when what was kept does not read.
fn heard_of(files: &dyn ProjectFiles, project: VideoProjectId, audio_file: &str) -> HeardNarration {
    let file = heard_file(audio_file);
    if !files.exists(project, &file) {
        return HeardNarration::default();
    }
    let kept = files
        .read(project, &file)
        .map_err(|error| error.to_string())
        .and_then(|bytes| {
            serde_json::from_slice::<KeptHearing>(&bytes).map_err(|error| error.to_string())
        })
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "what was heard of a narration does not read");
            KeptHearing::default()
        });
    HeardNarration {
        parts: kept
            .parts
            .into_iter()
            .map(|part| HeardPart {
                end: Duration::from_micros(part.end),
                words: words_from(&part.words, Duration::ZERO),
                model: part.model,
            })
            .collect(),
    }
}

/// Keeps `heard` beside the narration in `audio_file`.
pub(crate) fn keep_heard(
    files: &dyn ProjectFiles,
    project: VideoProjectId,
    audio_file: &str,
    heard: &HeardNarration,
) -> Result<(), JobFailure> {
    let kept = KeptHearing {
        parts: heard
            .parts
            .iter()
            .map(|part| KeptPart {
                end: micros(part.end),
                model: part.model.clone(),
                words: kept_words(&part.words),
            })
            .collect(),
    };
    files
        .write(
            project,
            &heard_file(audio_file),
            &serde_json::to_vec(&kept).map_err(unexpected)?,
        )
        .map_err(unexpected)
}

/// Hearing `sound` of a narration, as one call: the price is by the second.
fn hearing_call(sound: Duration, provider: TranscriptionProvider) -> PlannedCall {
    planned(
        provider.provider(),
        CostPurpose::NarrationReview,
        transcription_model(provider),
        sound,
    )
}

/// The calls that hear what is left of `narration`; none when all of it
/// was heard.
fn calls_left(
    heard: &HeardNarration,
    narration: &Narration,
    provider: TranscriptionProvider,
) -> Vec<PlannedCall> {
    heard
        .missing(narration.duration)
        .map(|from| hearing_call(narration.duration - from, provider))
        .into_iter()
        .collect()
}

impl ReviewPayload {
    fn transcription(&self) -> TranscriptionProvider {
        self.transcription
            .as_deref()
            .map(TranscriptionProvider::from_code)
            .unwrap_or_default()
    }

    fn language(&self) -> ContentLanguage {
        self.language
            .as_deref()
            .and_then(|code| {
                ContentLanguage::ALL
                    .into_iter()
                    .find(|language| language.code() == code)
            })
            .unwrap_or(ContentLanguage::English)
    }
}

impl ReviewHandler {
    /// The narration `payload` is about, while it is the video's.
    fn narration_of(
        &self,
        project: VideoProjectId,
        payload: &ReviewPayload,
    ) -> Result<Option<Narration>, JobFailure> {
        Ok(self
            .narrations
            .narration(project)
            .map_err(unexpected)?
            .filter(|narration| narration_subject(narration) == payload.subject))
    }

    /// Hears what nobody heard yet of the narration `payload` names,
    /// compares it with the text it read and saves where they part. A
    /// narration that is no longer the video's is not heard any further.
    pub(super) fn review_narration(
        &self,
        payload: &ReviewPayload,
        cx: &mut JobContext,
    ) -> Result<(), JobFailure> {
        let project = payload.project_id()?;
        let Some(narration) = self.narration_of(project, payload)? else {
            return Ok(());
        };
        let thing = ReviewedThing::narration(project);
        // An earlier attempt may have saved it and stopped before the queue
        // recorded it as done.
        if self
            .reviews
            .review(&thing)
            .map_err(unexpected)?
            .is_some_and(|saved| saved.job == Some(cx.id()))
        {
            return Ok(());
        }
        let mut heard = heard_of(&*self.files, project, &narration.audio_file);
        while let Some(from) = heard.missing(narration.duration) {
            if cx.should_stop() {
                return Ok(());
            }
            if self.narration_of(project, payload)?.is_none() {
                break;
            }
            let part = match self.hear(payload, project, &narration, from, cx) {
                Ok(part) => part,
                Err(Unfinished::Stopped) => return Ok(()),
                Err(Unfinished::Failed(failure)) => return Err(failure),
            };
            let permille = heard_permille(part.end, &narration);
            heard.parts.push(part);
            // Kept even when the job was cancelled meanwhile: it is paid for.
            keep_heard(&*self.files, project, &narration.audio_file, &heard)?;
            cx.report_progress(Progress::from_permille(permille as u16));
        }
        if self.narration_of(project, payload)?.is_none() {
            // Another took its place while it was heard.
            let _ = self
                .files
                .remove(project, &heard_file(&narration.audio_file));
            return Ok(());
        }
        self.reviews
            .save_review(&ContentReview {
                thing,
                subject: payload.subject.clone(),
                findings: check_narration(
                    narration.text.as_str(),
                    &heard.words(),
                    narration.duration,
                    payload.language(),
                ),
                reviewed_at: crate::publications::whole_millis(bardo_domain::now()),
                model: heard.models().join(" + "),
                job: Some(cx.id()),
            })
            .map_err(unexpected)
    }

    fn transcriber(
        &self,
        provider: TranscriptionProvider,
    ) -> Result<&Arc<dyn SpeechTranscriber>, JobFailure> {
        self.transcribers
            .iter()
            .find(|transcriber| transcriber.provider() == provider.provider())
            .ok_or_else(|| unexpected(format!("no {} transcriber", provider.code())))
    }

    /// Hears `narration` on from `from`: all that is left, or as much as
    /// one request takes, up to a pause.
    fn hear(
        &self,
        payload: &ReviewPayload,
        project: VideoProjectId,
        narration: &Narration,
        from: Duration,
        cx: &JobContext,
    ) -> Result<HeardPart, Unfinished> {
        let provider = payload.transcription();
        let by = provider.provider();
        let transcriber = self.transcriber(provider)?;
        let key = self
            .secrets
            .get(self.owner, by)
            .map_err(|error| unexpected(format!("could not read the key: {error}")))?
            .ok_or_else(|| {
                JobFailure::new(
                    JobFailureKind::MissingKey,
                    format!("no {} key is saved", provider.code()),
                )
            })?;
        let audio_file = self.files.path(project, &narration.audio_file);
        let longest = transcriber.offer().longest;
        let mut end = narration.duration;
        if end - from > longest {
            let mark = from + longest;
            let window = PAUSE_WINDOW.min(longest / 4);
            let pause = self
                .media
                .pause_before(&audio_file, mark, window)
                .map_err(|error| media_failed(&error, &audio_file))?;
            end = pause.clamp(mark - window, mark);
        }
        let length = end - from;
        let done = heard_permille(from, narration);
        let audio = self.sound(&audio_file, from, length, done, cx)?;
        if cx.should_stop() {
            return Err(Unfinished::Stopped);
        }
        let call = hearing_call(length, provider);
        let paying = self.costs.paying_for_project(cx.id(), &call, project)?;
        let answer = transcriber.transcribe(
            &key,
            &TranscriptionRequest {
                audio: &audio,
                file_name: "sound.mp3",
                language: Some(payload.language().code()),
                extras: TranscriptionExtras::default(),
            },
        );
        drop(paying);
        let transcript = answer.map_err(|failure| {
            self.costs
                .record_failed_for_project(&failure, &call, Some(cx.id()), project);
            let billed = failure.billed.is_some();
            let mut failure = provider_failure(by, failure);
            // Paid for already: only the user asks again.
            if billed && failure.kind.is_transient() {
                failure.kind = JobFailureKind::RequestFailed;
            }
            failure
        })?;
        self.costs.record_for_project(
            PaidCall {
                provider: by,
                model: &transcript.model,
                purpose: CostPurpose::NarrationReview,
                usage: Metered::audio_seconds(billed_seconds(length)),
                job: Some(cx.id()),
                reported: None,
            },
            project,
        );
        Ok(HeardPart {
            end,
            words: words_from(&kept_words(&transcript.words), from),
            model: transcript.model,
        })
    }

    /// `length` of the audio at `path` from `from`, as a small MP3, with
    /// the job `done` out of 1000.
    fn sound(
        &self,
        path: &Path,
        from: Duration,
        length: Duration,
        done: f64,
        cx: &JobContext,
    ) -> Result<Vec<u8>, Unfinished> {
        let temporary = |error: std::io::Error| {
            JobFailure::new(
                JobFailureKind::Files,
                format!("could not use a temporary file: {error}"),
            )
        };
        let folder = tempfile::tempdir().map_err(temporary)?;
        let sound = folder.path().join("sound.mp3");
        // Cutting the sound takes no time beside hearing it: the progress
        // is the parts'.
        let monitor = StretchMonitor {
            cx,
            from: done,
            share: 0.0,
        };
        self.media
            .sound_part(path, from, length, &sound, &monitor)
            .map_err(|error| media_failed(&error, path))?;
        Ok(std::fs::read(&sound).map_err(temporary)?)
    }
}

/// How far the job is once `narration` was heard up to `end`, out of 1000.
fn heard_permille(end: Duration, narration: &Narration) -> f64 {
    end.as_secs_f64() / narration.duration.as_secs_f64() * 950.0
}

/// Hearing what is left of a narration, before anything is sent.
#[derive(Debug, Clone, PartialEq)]
pub struct Hearing {
    /// Who would hear it.
    pub provider: Provider,
    pub estimate: SpendEstimate,
}

/// The review of a video's narration, and what can be done about it.
#[derive(Debug, Clone, PartialEq)]
pub struct NarrationCheck {
    /// `None` until it is reviewed.
    pub review: Option<ReviewView>,
    /// What reviewing it now would send; `None` when all of it was heard
    /// already, so nothing is sent.
    pub hearing: Option<Hearing>,
    /// The latest review job, while it is at work or about this narration.
    pub job: Option<Job>,
    /// Why the review that was to follow this narration did not start.
    pub held: Option<ReviewHeld>,
}

impl Bardo {
    /// The provider that would hear a narration now.
    fn hears(&self) -> TranscriptionProvider {
        self.ai_choice().transcription
    }

    /// Whether what hears a narration has its key, on the account that
    /// pays for `video`.
    pub(super) fn hearing_ready(&self, video: VideoProjectId) -> Result<bool, RepositoryError> {
        let payer = self.payer_of(video)?;
        Ok(self.key_state_for(payer, self.hears().provider()) != KeyState::NotSet)
    }

    /// The review that follows the making of a narration about `length`
    /// long, for the estimate of that work; `None` when none does, or when
    /// `voice` is heard as it reads.
    pub(crate) fn narration_review_ahead(
        &self,
        video: &VideoProject,
        voice: Option<Provider>,
        length: Duration,
    ) -> Result<Option<PlannedCall>, RepositoryError> {
        Ok(
            (voice != Some(Provider::Gemini) && self.follows(video, ReviewKind::Narration)?)
                .then(|| hearing_call(length, self.hears())),
        )
    }

    fn narration_review_of(
        &self,
        video: &VideoProject,
        narration: &Narration,
    ) -> Result<(ReviewPayload, Vec<PlannedCall>), RepositoryError> {
        let language = self
            .video_details(video)?
            .map_or(ContentLanguage::English, |details| details.language());
        let provider = self.hears();
        let heard = heard_of(&*self.files, video.id, &narration.audio_file);
        Ok((
            ReviewPayload {
                project: Some(video.id.to_string()),
                owner_project: None,
                review: ReviewKind::Narration.code().to_owned(),
                subject: narration_subject(narration),
                version: false,
                prompt: String::new(),
                transcription: Some(provider.code().to_owned()),
                language: Some(language.code().to_owned()),
                batches: Vec::new(),
                posts: Vec::new(),
                pictures: None,
                clips: None,
                after: None,
            },
            calls_left(&heard, narration, provider),
        ))
    }

    /// The review due after job `after` made `video`'s narration; `None`
    /// when that narration is gone, or was reviewed by hand meanwhile.
    pub(super) fn narration_review_after(
        &self,
        video: &VideoProject,
        after: JobId,
    ) -> Result<Option<(ReviewPayload, Vec<PlannedCall>)>, RepositoryError> {
        let Some(narration) = self
            .narrations
            .narration(video.id)?
            .filter(|narration| narration.job == Some(after))
        else {
            return Ok(None);
        };
        let reviewed = self
            .reviews
            .review(&ReviewedThing::narration(video.id))?
            .is_some_and(|review| review.reads(&narration_subject(&narration)));
        if reviewed {
            return Ok(None);
        }
        self.narration_review_of(video, &narration).map(Some)
    }

    /// The calls a narration's review run again still pays for.
    pub(super) fn narration_review_left(
        &self,
        payload: &ReviewPayload,
        project: VideoProjectId,
    ) -> Option<Vec<PlannedCall>> {
        let narration = self
            .narrations
            .narration(project)
            .ok()?
            .filter(|narration| narration_subject(narration) == payload.subject)?;
        let heard = heard_of(&*self.files, project, &narration.audio_file);
        Some(calls_left(&heard, &narration, payload.transcription()))
    }

    /// The review of `video`'s narration, as the Narration stage shows it.
    pub(crate) fn narration_check(
        &self,
        video: &VideoProject,
        narration: &Narration,
    ) -> Result<NarrationCheck, RepositoryError> {
        let (payload, calls) = self.narration_review_of(video, narration)?;
        let hearing = match calls.first() {
            Some(call) => Some(Hearing {
                provider: call.provider,
                estimate: self.estimate(&calls)?,
            }),
            None => None,
        };
        Ok(NarrationCheck {
            review: self
                .reviews
                .review(&ReviewedThing::narration(video.id))?
                .map(|review| ReviewView::of(&review, &payload.subject)),
            hearing,
            job: self
                .latest_review_job(video.id, ReviewKind::Narration)
                .filter(|job| {
                    self.at_work(job)
                        || ReviewPayload::of(job)
                            .is_some_and(|read| read.subject == payload.subject)
                }),
            held: self
                .review_held(video.id, ReviewKind::Narration)?
                .filter(|(_, after)| narration.job == Some(*after))
                .map(|(held, _)| held),
        })
    }

    /// How many findings of the review of `video`'s narration are open.
    pub(crate) fn open_narration_findings(
        &self,
        video: VideoProjectId,
    ) -> Result<usize, RepositoryError> {
        let Some(narration) = self.narrations.narration(video)? else {
            return Ok(0);
        };
        Ok(self
            .reviews
            .review(&ReviewedThing::narration(video))?
            .filter(|review| review.reads(&narration_subject(&narration)))
            .map_or(0, |review| review.open().count()))
    }

    /// Starts a job that compares the video's narration with the text it
    /// read. What nobody heard of it yet is heard first, by the
    /// transcription provider: past its budget it needs `consent`.
    pub fn check_narration(
        &self,
        project: VideoProjectId,
        consent: BudgetConsent,
    ) -> Result<JobId, NarrationError> {
        let video = self.narration_project(project)?;
        let narration = self
            .narrations
            .narration(video.id)?
            .ok_or(NarrationError::NoNarration)?;
        if self.work_busy(&Work::Review {
            project: video.id.to_string(),
            kind: ReviewKind::Narration.code().to_owned(),
        }) {
            return Err(NarrationError::BeingChecked);
        }
        // What is being made takes its place: hearing this one is wasted.
        if self.narration_busy(video.id) {
            return Err(NarrationError::Busy);
        }
        let (payload, calls) = self.narration_review_of(&video, &narration)?;
        if !calls.is_empty() {
            if !self.files.exists(video.id, &narration.audio_file) {
                return Err(NarrationError::AudioMissing);
            }
            if !self.hearing_ready(video.id)? {
                return Err(NarrationError::MissingTranscriptionKey(self.hears()));
            }
            if let Err(estimate) = self.check_video_budget(video.id, &calls, consent)? {
                return Err(NarrationError::OverBudget(estimate));
            }
        }
        // It takes the place of one that did not start by itself.
        self.forget_held_reviews(video.id, ReviewKind::Narration)?;
        Ok(self.queue_review(&payload)?)
    }

    /// Puts finding `index` of the narration's review aside, or back.
    /// `false` when that review is no longer the one kept.
    pub fn dismiss_narration_finding(
        &self,
        project: VideoProjectId,
        reviewed_at: SystemTime,
        index: usize,
        dismissed: bool,
    ) -> Result<bool, NarrationError> {
        let video = self.narration_project(project)?;
        Ok(self.reviews.dismiss_finding(
            &ReviewedThing::narration(video.id),
            reviewed_at,
            index,
            dismissed,
        )?)
    }
}

#[cfg(test)]
#[path = "narration_tests.rs"]
mod tests;
