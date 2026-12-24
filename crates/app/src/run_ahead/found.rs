//! Found media in a video that runs ahead (#512): after the research, the
//! media banks are searched with the dossier's terms, the media review reads
//! what that search added, and the candidates that pass
//! ([`bardo_domain::may_approve_unseen`]) are approved and downloaded, each
//! unseen (ADR-0056 point 1, as ADR-0058 amends it).
//!
//! Only what the run ahead's own search added is read, paid for or approved:
//! a candidate that waited before is the user's to decide on, whatever the
//! review said of it. A search whose record is gone added nothing.

use std::collections::HashSet;
use std::time::SystemTime;

use bardo_domain::{
    CandidateId, CandidateState, Dossier, FOUND_APPROVED_MAX, FoundMediaFacts, HaltReason, Job,
    JobId, KeyOf, MediaCandidate, MediaPoolRepository, Provider, REVIEW_RUN_MAX, RepositoryError,
    RunAhead, RunAheadRepository, RunState, RunStepKind, SeenHow, StepOutcome, Unseen, UnseenKind,
    UnseenThing, VideoProject, VideoProjectId, found_to_approve, may_approve_unseen, read_claim,
};

use super::{Taken, UnseenItem, asked, checker_halt};
use crate::costs::{BudgetConsent, PlannedCall};
use crate::export::{LicenceClaim, licences_shown};
use crate::jobs::running_ahead;
use crate::media_pool::{download_of, search_added};
use crate::media_review::ReviewBrief;
use crate::publications::whole_millis;
use crate::{Bardo, MediaPoolError, MediaReviewError, ReuseNotice, Stage, Text};

/// What a review before posting says of rendered files, over all of them.
#[derive(Default)]
pub(super) struct FilesSay {
    pub reuse: Option<ReuseNotice>,
    pub licences: Vec<String>,
    pub licence_claims: Vec<String>,
}

/// The candidate the download `job` is for, where its step was not noted.
pub(super) fn thing_of(job: &Job) -> Option<String> {
    download_of(job).map(|(_, candidate)| candidate.to_string())
}

/// Gives a version what nobody looked at yet of the found media it carries:
/// its copies are unseen too, each with a state of its own from here on. A
/// copy keeps its bank's id, so it is found again however often this runs.
pub(crate) fn carry_unseen_found(
    runs: &dyn RunAheadRepository,
    pool: &dyn MediaPoolRepository,
    source: VideoProjectId,
    version: VideoProjectId,
) -> Result<(), RepositoryError> {
    let unseen: Vec<Unseen> = runs
        .unseen(source)?
        .into_iter()
        .filter(|unseen| unseen.thing.kind == UnseenKind::FoundMedia)
        .collect();
    if unseen.is_empty() {
        return Ok(());
    }
    let from = pool.candidates(source)?;
    let copies = pool.candidates(version)?;
    let carried: Vec<Unseen> = unseen
        .into_iter()
        .filter_map(|unseen| {
            let source = from
                .iter()
                .find(|candidate| UnseenThing::found(candidate.id) == unseen.thing)?;
            let copy = copies.iter().find(|copy| {
                (copy.bank, copy.kind, &copy.result_id)
                    == (source.bank, source.kind, &source.result_id)
            })?;
            Some(Unseen {
                project: version,
                thing: UnseenThing::found(copy.id),
                run: None,
                ..unseen
            })
        })
        .collect();
    runs.note_unseen(&carried)
}

impl Bardo {
    /// What `run` reads of the video's media pool before its script.
    pub(super) fn found_facts(
        &self,
        run: &RunAhead,
        jobs: &[Job],
    ) -> Result<FoundMediaFacts, RepositoryError> {
        let video = run.project;
        let Some(dossier) = self.dossiers.dossier(video)? else {
            return Ok(FoundMediaFacts::default());
        };
        let can_search = !dossier.media_terms().is_empty() && !self.banks_switched_on()?.is_empty();
        let added: HashSet<CandidateId> = self
            .own_jobs(run, jobs)?
            .into_iter()
            .flat_map(search_added)
            .collect();
        if added.is_empty() {
            return Ok(FoundMediaFacts {
                can_search,
                ..FoundMediaFacts::default()
            });
        }
        let share_alike = self.profile.allow_share_alike;
        let own: Vec<MediaCandidate> = self
            .media_pool
            .candidates(video)?
            .into_iter()
            .filter(|candidate| added.contains(&candidate.id))
            .collect();
        let steps = self.taken(run, jobs)?;
        // One it tried is the user's from there: a file that did not come,
        // or was refused, is not asked for again. A download cancelled
        // before it ran was never tried.
        let tried = |candidate: &MediaCandidate| {
            let id = candidate.id.to_string();
            steps.iter().any(|(step, outcome)| {
                step.kind == RunStepKind::ApproveMedia
                    && *outcome != StepOutcome::NotStarted
                    && step.was_for(&id)
            })
        };
        let noted: HashSet<UnseenThing> = self
            .runs_ahead
            .unseen(video)?
            .into_iter()
            .filter(|unseen| unseen.run == Some(run.id) && unseen.seen.is_none())
            .map(|unseen| unseen.thing)
            .collect();
        // Approved by it, with no file asked for: Bardo closed in between,
        // or it was stopped before the download's turn.
        let mut to_approve: Vec<CandidateId> = own
            .iter()
            .filter(|candidate| {
                candidate.state == CandidateState::Approved
                    && candidate.asset.is_none()
                    && noted.contains(&UnseenThing::found(candidate.id))
                    && !tried(candidate)
            })
            .map(|candidate| candidate.id)
            .collect();
        let had = own.iter().filter(|candidate| tried(candidate)).count() + to_approve.len();
        to_approve.extend(found_to_approve(
            own.iter().filter(|candidate| !tried(candidate)),
            share_alike,
            FOUND_APPROVED_MAX.saturating_sub(had),
        ));
        Ok(FoundMediaFacts {
            can_search,
            to_review: own
                .iter()
                .filter(|candidate| candidate.reviewable(share_alike))
                .take(REVIEW_RUN_MAX)
                .map(|candidate| candidate.id)
                .collect(),
            to_approve,
        })
    }

    /// Why a run ahead that was to use found media went on with none, once it
    /// is past them; `None` while it may still approve some, or did.
    pub(super) fn found_none(
        &self,
        run: &RunAhead,
        jobs: &[Job],
    ) -> Result<Option<Text>, RepositoryError> {
        if !run.choices.found_media {
            return Ok(None);
        }
        let taken: Vec<RunStepKind> = self
            .runs_ahead
            .run_steps(run.id)?
            .iter()
            .map(|step| step.kind)
            .collect();
        // They come last of what it does on the dossier.
        let after = |step: RunStepKind| step.stage() != Stage::Dossier;
        let past = match &run.state {
            RunState::Reached => true,
            RunState::Halted(halt) if halt.at.is_some_and(after) => true,
            _ => taken.iter().copied().any(after),
        };
        if !past || taken.contains(&RunStepKind::ApproveMedia) {
            return Ok(None);
        }
        // The review tells it added some, once the search's own record is gone.
        let added = taken.contains(&RunStepKind::ReviewMedia)
            || self
                .own_jobs(run, jobs)?
                .into_iter()
                .any(|job| !search_added(job).is_empty());
        Ok(Some(if added {
            Text::RunAheadFoundNonePassed
        } else {
            Text::RunAheadFoundNoneAdded
        }))
    }

    /// The title of the found media the download `job` is for.
    pub(super) fn title_of_download(&self, job: &Job) -> Option<String> {
        let (video, candidate) = download_of(job)?;
        let candidate = self.pool_candidate(video, candidate).ok()?;
        (!candidate.title.is_empty()).then_some(candidate.title)
    }

    /// The calls a review of what its search may add makes at most, for a
    /// video whose dossier is still to be researched.
    pub(super) fn found_review_calls_ahead(&self, dossier: &Dossier) -> Vec<PlannedCall> {
        self.review_calls(&ReviewBrief::largest(dossier), REVIEW_RUN_MAX)
    }

    /// Searches every bank that is on with every term of the dossier; free.
    /// `None` when a search of the user's is at work.
    pub(super) fn search_found(
        &self,
        run: &RunAhead,
    ) -> Result<Option<Result<JobId, HaltReason>>, RepositoryError> {
        match running_ahead(run.id, || self.search_media_banks(run.project, &[])) {
            Ok(job) => Ok(Some(Ok(job))),
            Err(MediaPoolError::Searching) => Ok(None),
            Err(MediaPoolError::Repository(error)) => Err(error),
            Err(error) => {
                tracing::warn!(%error, "a run ahead's media search did not start");
                Ok(Some(Err(HaltReason::NotStarted)))
            }
        }
    }

    /// Reviews `candidates`, those its search added. `None` when a review of
    /// the user's is at work.
    pub(super) fn review_found(
        &self,
        run: &RunAhead,
        candidates: &[CandidateId],
    ) -> Result<Option<Result<JobId, HaltReason>>, RepositoryError> {
        let halted = |reason| Ok(Some(Err(reason)));
        match running_ahead(run.id, || {
            self.review_only(run.project, candidates, BudgetConsent::Ask)
        }) {
            Ok(job) => Ok(Some(Ok(job))),
            Err(MediaReviewError::Reviewing) => Ok(None),
            Err(MediaReviewError::OverBudget(estimate)) => halted(asked(&estimate)),
            Err(MediaReviewError::MissingKey) => halted(HaltReason::MissingKey {
                provider: KeyOf(self.asked_provider(Provider::Claude)),
            }),
            Err(MediaReviewError::Checker(error)) => halted(checker_halt(error)),
            Err(
                MediaReviewError::Repository(error)
                | MediaReviewError::Pool(MediaPoolError::Repository(error)),
            ) => Err(error),
            Err(error) => {
                tracing::warn!(%error, "a run ahead's media review did not start");
                halted(HaltReason::NotStarted)
            }
        }
    }

    /// Approves `candidates` and asks for their files, a step for each. They
    /// are noted as unseen first: Bardo closing in between leaves none
    /// approved and taken for looked at.
    pub(super) fn approve_found(
        &self,
        run: &RunAhead,
        candidates: &[CandidateId],
    ) -> Result<Taken, RepositoryError> {
        let now = whole_millis(SystemTime::now());
        let unseen: Vec<Unseen> = candidates
            .iter()
            .map(|candidate| Unseen {
                project: run.project,
                thing: UnseenThing::found(*candidate),
                run: Some(run.id),
                made_at: now,
                seen: None,
            })
            .collect();
        self.runs_ahead.note_unseen(&unseen)?;
        for candidate in candidates {
            let job = match running_ahead(run.id, || self.take_found(run.project, *candidate)) {
                Ok(job) => Some(job),
                Err(MediaPoolError::Repository(error)) => return Err(error),
                // The user decided on it a moment ago, or its licence is no
                // longer offered: it is left as it is.
                Err(error) => {
                    tracing::warn!(%error, "a run ahead's found media was not approved");
                    None
                }
            };
            self.note_step(run, RunStepKind::ApproveMedia, candidate.to_string(), job)?;
        }
        Ok(Taken::Yes)
    }

    /// Approves `candidate`, as it is stored now, under the rule of a run
    /// ahead; one it approved before is only downloaded.
    fn take_found(
        &self,
        video: VideoProjectId,
        candidate: CandidateId,
    ) -> Result<JobId, MediaPoolError> {
        let held = self.pool_candidate(video, candidate)?;
        if held.state == CandidateState::Approved {
            return self.download_candidate(video, candidate);
        }
        if !may_approve_unseen(&held, self.profile.allow_share_alike) {
            return Err(MediaPoolError::NotFound);
        }
        self.approve_and_download(video, candidate)
    }

    /// The user decided on `candidate` themselves.
    pub(crate) fn saw_found(
        &self,
        video: VideoProjectId,
        candidate: CandidateId,
    ) -> Result<(), RepositoryError> {
        self.runs_ahead.mark_seen(
            video,
            &[UnseenThing::found(candidate)],
            whole_millis(SystemTime::now()),
            SeenHow::Edited,
        )
    }

    /// What the unseen list says of `candidate`: its title, its author, its
    /// bank and its licence.
    pub(super) fn found_label(&self, candidate: &MediaCandidate) -> String {
        let title = if candidate.title.is_empty() {
            self.text(Text::PoolUntitled).into_owned()
        } else {
            candidate.title.clone()
        };
        let author = if candidate.author.is_empty() {
            self.bank_name(candidate.bank)
        } else {
            candidate.author.clone()
        };
        self.text_with(
            Text::UnseenFound,
            &[
                ("title", &title),
                ("author", &author),
                ("licence", &self.licence_label(candidate.licence)),
            ],
        )
    }

    /// What a custom bank's description read `candidate`'s licence as.
    pub(super) fn found_claim(&self, candidate: &MediaCandidate) -> Option<String> {
        candidate.bank.custom()?;
        let (_, mapping) = read_claim(&candidate.raw_licence)?;
        Some(self.licence_claim(&LicenceClaim {
            title: candidate.title.clone(),
            description: mapping.description,
            version: mapping.version,
            value: mapping.raw_value,
            licence: candidate.licence,
        }))
    }

    /// What a review before posting says of the rendered files among
    /// `items`: how much of the cut someone else made, what the licences of
    /// what they show ask for, and what a custom bank's description read them
    /// as.
    pub(super) fn reuse_and_licences(
        &self,
        video: &VideoProject,
        items: &[UnseenItem],
    ) -> Result<FilesSay, RepositoryError> {
        let mut shown: Vec<String> = self
            .renders
            .renders(video.id)?
            .into_iter()
            .filter(|render| {
                let file = UnseenThing::render(render.id);
                items.iter().any(|item| item.thing == file)
            })
            .flat_map(|render| render.credits.files)
            .collect();
        shown.sort();
        shown.dedup();
        let attribution = self.attribution_source(video)?.of(&shown);
        let (conditions, claims) = licences_shown(&attribution);
        let licences = conditions
            .into_iter()
            .map(|condition| {
                self.text(Text::LicenceConditionText(condition))
                    .into_owned()
            })
            .collect();
        let licence_claims = claims
            .iter()
            .map(|claim| self.licence_claim(claim))
            .collect();
        // A video without a cut has no file to look at either.
        let reuse = self
            .render_review(video.id)
            .ok()
            .and_then(|review| review.reuse);
        Ok(FilesSay {
            reuse,
            licences,
            licence_claims,
        })
    }
}
