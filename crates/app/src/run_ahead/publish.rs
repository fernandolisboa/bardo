//! The post texts and the export of a video that runs ahead (#509): the
//! texts when the video has none, then every network nothing blocks.
//! Nothing is posted, and an ad's review is left to the user (ADR-0045).
//!
//! Chapters go with the export as from the Publish stage: a run ahead makes
//! none. So does the thumbnail, the user's or the one it made before
//! ([`super::extras`]).

use bardo_domain::{
    CostPurpose, ExportFacts, ExportHold, FileToExport, HaltReason, KeyOf, Network, Provider,
    RepositoryError, RunAhead, RunHalt, RunStep, RunStepKind, Stage, StepKind, VideoMetadata,
    VideoProject, VideoProjectId,
};

use super::{Taken, asked, checker_halt, render};
use crate::claims_check::check_call_ahead;
use crate::costs::{BudgetConsent, PlannedCall};
use crate::export::{ExportBlock, ExportError, ExportTarget};
use crate::jobs::running_ahead;
use crate::placements::hash;
use crate::{Bardo, Text};

fn unread(error: ExportError) -> RepositoryError {
    match error {
        ExportError::Repository(error) => error,
        error => RepositoryError(Box::new(error)),
    }
}

/// The networks to export: those whose file shows the cut as it is and is
/// not exported with its post as it is.
fn left(targets: &[ExportTarget]) -> impl Iterator<Item = &ExportTarget> {
    targets
        .iter()
        .filter(|target| target.render_current && !target.last_current)
}

/// The export `target` would get.
fn to_export(target: &ExportTarget) -> Option<FileToExport> {
    let render = target.render.as_ref().filter(|_| target.can_export())?;
    Some(FileToExport {
        network: target.network,
        made_of: hash(&[&render.id.to_string(), &target.post()?.fingerprint()]),
    })
}

/// Why the networks nothing can be exported for are left out: the first
/// reason, with every network it holds.
fn held(targets: &[ExportTarget]) -> Option<ExportHold> {
    let blocked = |by: ExportBlock| -> Vec<Network> {
        left(targets)
            .filter(|target| target.block() == Some(by))
            .map(|target| target.network)
            .collect()
    };
    let holds = [
        ExportHold::NoText {
            networks: blocked(ExportBlock::NoMetadata),
        },
        ExportHold::Texts {
            networks: blocked(ExportBlock::Problems),
        },
        ExportHold::Credits {
            networks: blocked(ExportBlock::Credits),
        },
    ];
    holds.into_iter().find(|hold| !hold.networks().is_empty())
}

/// Whether a run ahead through `last` reads the posts and exports of a
/// video whose next step is `step`: also at a render, for the files a gate
/// left the others without.
pub(super) fn publishes(step: StepKind, last: Stage) -> bool {
    last == Stage::Publish
        && (render::renders(step)
            || matches!(
                step,
                StepKind::Export
                    | StepKind::ExportAgain
                    | StepKind::ExportRest
                    | StepKind::ResumeExport
            ))
}

impl Bardo {
    /// What a run ahead reads of the video's posts and exports.
    pub(super) fn export_facts(
        &self,
        video: &VideoProject,
    ) -> Result<ExportFacts, RepositoryError> {
        let view = self.export_stage(video.id).map_err(unread)?;
        let shown = view.targets.iter().any(|target| target.render_current);
        Ok(ExportFacts {
            write_texts: shown && self.exports.video_metadata(video.id)?.is_empty(),
            files: left(&view.targets).filter_map(to_export).collect(),
            ad_review: view.ad.is_some_and(|ad| !ad.items.is_empty()),
            held: held(&view.targets),
        })
    }

    /// The posts of the networks the Publish stage shows: a text whose
    /// account is gone has no row there to be looked at on.
    pub(super) fn posts_on_stage(
        &self,
        video: VideoProjectId,
    ) -> Result<Vec<VideoMetadata>, RepositoryError> {
        let mut posts = self.posts_as_shown(video)?;
        if posts.is_empty() {
            return Ok(posts);
        }
        let accounts = self.export_accounts(&self.export_project(video).map_err(unread)?)?;
        posts.retain(|post| {
            accounts
                .iter()
                .any(|account| account.network == post.network)
        });
        Ok(posts)
    }

    /// The paid calls writing the video's post texts makes: none once it
    /// has some, which a run ahead never writes again.
    pub(super) fn post_text_calls(
        &self,
        video: &VideoProject,
    ) -> Result<Vec<PlannedCall>, RepositoryError> {
        if !self.exports.video_metadata(video.id)?.is_empty() {
            return Ok(Vec::new());
        }
        if video.is_highlight() || self.scripts.script(video.id)?.is_some() {
            match self.metadata_calls_ahead(video) {
                Ok(calls) => return Ok(calls),
                Err(ExportError::Repository(error)) => return Err(error),
                // A template that does not read: the step says so itself.
                Err(error) => tracing::warn!(%error, "could not price a run ahead's post texts"),
            }
        }
        // What is not written yet is priced as these usually are.
        let mut calls = vec![PlannedCall::new(Provider::Claude, CostPurpose::Metadata, 1)];
        if video.is_ad() {
            calls.push(check_call_ahead());
        }
        let accounts = self.target_accounts(video)?;
        let said = self.said_ahead(video)?;
        match self.title_order(video, &accounts) {
            Ok(order) => calls.extend(self.title_pick_ahead(order.as_ref(), said)),
            Err(ExportError::Repository(error)) => return Err(error),
            Err(error) => tracing::warn!(%error, "could not price a run ahead's title pick"),
        }
        calls.extend(self.posts_review_ahead(video, accounts.len(), Some(said))?);
        Ok(calls)
    }

    /// Writes every network's post text, as the Publish stage does.
    pub(super) fn take_post_texts(
        &self,
        run: &RunAhead,
        video: &VideoProject,
    ) -> Result<Taken, RepositoryError> {
        let kind = RunStepKind::WritePosts;
        let reason = match running_ahead(run.id, || {
            self.generate_metadata(video.id, BudgetConsent::Ask)
        }) {
            Ok(job) => {
                self.note_step(run, kind, RunStep::WritePosts.things(), Some(job))?;
                return Ok(Taken::Yes);
            }
            Err(ExportError::Busy) => return Ok(Taken::Later),
            Err(ExportError::Repository(error)) => return Err(error),
            Err(ExportError::OverBudget(estimate)) => asked(&estimate),
            Err(ExportError::MissingKey(provider)) => HaltReason::MissingKey {
                provider: KeyOf(self.asked_provider(provider)),
            },
            Err(ExportError::Checker(error)) => checker_halt(error),
            Err(error) => {
                tracing::warn!(%error, "a run ahead's post texts did not start");
                HaltReason::NotStarted
            }
        };
        Ok(Taken::Halted(RunHalt::at(reason, kind)))
    }

    /// Exports `files`, acknowledging nothing: an ad whose review asks for
    /// it does not start.
    pub(super) fn take_export(
        &self,
        run: &RunAhead,
        video: &VideoProject,
        files: &[FileToExport],
    ) -> Result<Taken, RepositoryError> {
        let kind = RunStepKind::Export;
        let view = self.export_stage(video.id).map_err(unread)?;
        let chosen: Vec<Network> = files.iter().map(|file| file.network).collect();
        let reason = match running_ahead(run.id, || self.start_export(&view, &chosen)) {
            Ok(job) => {
                let things = RunStep::Export(files.to_vec()).things();
                self.note_step(run, kind, things, Some(job))?;
                return Ok(Taken::Yes);
            }
            Err(ExportError::AlreadyExporting | ExportError::Rendering) => {
                return Ok(Taken::Later);
            }
            Err(ExportError::Repository(error)) => return Err(error),
            Err(ExportError::NotAcknowledged) => HaltReason::ExportHeld {
                by: ExportHold::AdReview,
            },
            Err(error) => {
                tracing::warn!(%error, "a run ahead's export did not start");
                HaltReason::NotStarted
            }
        };
        Ok(Taken::Halted(RunHalt::at(reason, kind)))
    }

    /// Why an export is held, in a few words.
    pub(super) fn export_hold_text(&self, hold: &ExportHold) -> String {
        let says = match hold {
            ExportHold::AdReview => return self.text(Text::RunHaltExportAdReview).into_owned(),
            ExportHold::NoText { .. } => Text::RunHaltExportNoText,
            ExportHold::Texts { .. } => Text::RunHaltExportTexts,
            ExportHold::Credits { .. } => Text::RunHaltExportCredits,
        };
        let names: Vec<_> = hold
            .networks()
            .iter()
            .map(|network| self.text(Text::NetworkName(*network)))
            .collect();
        self.text_with(says, &[("networks", &names.join(", "))])
    }

    pub(super) fn export_hold_advice(hold: &ExportHold) -> Text {
        match hold {
            ExportHold::AdReview => Text::RunAdviceExportAdReview,
            ExportHold::NoText { .. } => Text::RunAdviceExportNoText,
            ExportHold::Texts { .. } => Text::RunAdviceExportTexts,
            ExportHold::Credits { .. } => Text::RunAdviceExportCredits,
        }
    }

    /// How many things of the video nobody looked at, said before its post
    /// goes out or its export is made: it never keeps either from going.
    pub fn unseen_before_posting(&self, unseen: usize) -> Option<String> {
        match unseen {
            0 => None,
            1 => Some(self.text(Text::UnseenBeforePostingOne).into_owned()),
            n => Some(self.text_with(Text::UnseenBeforePosting, &[("n", &n.to_string())])),
        }
    }
}
