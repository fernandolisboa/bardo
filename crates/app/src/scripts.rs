//! Script use cases (PRD stories 29-30, 43): Claude writes a video
//! project's script from the script template, filled with the channel,
//! niche, theme and the channel's default persona, or the user writes it
//! (#983); the user edits it freely. An ad project's script is written from
//! the ad script template instead, filled with its product, its angle and
//! its brief, and the job that writes it checks its claims
//! (`claims_check`). Regenerating puts the new script up for review next to
//! the current one, which stays until the user accepts the new one. Every
//! generation records its provenance.
//!
//! Generating calls Claude, so it runs as a job. The template is rendered
//! when the job starts: the job sends exactly the prompt it records, even if
//! the template is edited while it runs.

use std::sync::Arc;
use std::time::SystemTime;

use bardo_domain::{
    AdRepository, ApiKey, Channel, ChannelId, CheckedScript, CostPurpose, DossierUse,
    GeneratedScript, Generation, GenerationId, Job, JobFailure, JobFailureKind, JobId, JobKind,
    JobState, Money, MoneyError, NoPendingScript, ProfileId, Provider, RepositoryError, Script,
    ScriptFieldError, ScriptNote, ScriptNoteTooLong, ScriptRepository, ScriptText, SecretStore,
    SeenHow, Stop, TemplateBody, TemplateKind, TemplateUsed, TemplateValues, TemplateVariable,
    TemplateVersion, TemplateVersionId, TextEffort, TextFormat, TextGenerator, TextRequest,
    TypedText, UiLanguage, UnsavedText, VideoProject, VideoProjectId,
};
use serde::{Deserialize, Serialize};

use crate::ad_briefs::{ScriptBrief, unset_ad_values};
use crate::ads::{as_data, with_ad_rules, with_concept_rules};
use crate::claims_check::{
    CheckBrief, ScriptClaims, check_call_ahead, from_millis, millis, settle_checks,
};
use crate::content_review::{ScriptNotes, settle_script_reviews};
use crate::costs::{BudgetConsent, CostBook, PaidCall, PlannedCall, SpendEstimate};
use crate::dossier_check::{DossierCheckBrief, settle_dossier_checks};
use crate::jobs::{JobContext, JobHandler, Work};
use crate::{Bardo, Catalog, KeyState, TemplateError, Text};

/// What a variable says when the channel left it blank, so the prompt
/// never reads as cut off.
pub(crate) const NOT_SET: &str = "not set";
/// The narrator when the channel has no default persona.
pub(crate) const NO_PERSONA: &str = "no persona chosen yet; a clear, engaging documentary narrator";
/// What a prompt says of the script of a video that has none.
pub(crate) const NO_SCRIPT: &str = "no script yet";
/// What a script's request says above the first line of its idea.
const FIRST_LINE_HEADING: &str = "\
How this video opens. Its idea was approved with this first line: the script starts with it and \
goes on from it. You may tighten the wording, never replace it with another opening, nor put a \
greeting or a preamble before it";

#[derive(Debug, thiserror::Error)]
pub enum ScriptError {
    /// The typed text breaks a rule; the editor shows it.
    #[error("invalid script: {0:?}")]
    Invalid(ScriptFieldError),
    #[error("channel not found")]
    ChannelNotFound,
    #[error("video project not found")]
    ProjectNotFound,
    /// The project has no script yet: generate or write one first.
    #[error("the project has no script yet")]
    NoScript,
    #[error(transparent)]
    NothingToReview(#[from] NoPendingScript),
    /// Generation calls this provider, and no key is saved for it.
    #[error("no {0} key saved")]
    MissingKey(Provider),
    /// The model picked for the AI checks cannot do them (#787).
    #[error(transparent)]
    Checker(#[from] crate::CheckerError),
    /// A script of the project is being generated.
    #[error("a script is already being generated for this project")]
    Busy,
    /// The generation would reach a provider's budget; the screen asks
    /// before starting it with `BudgetConsent::Confirmed`.
    #[error("over budget")]
    OverBudget(SpendEstimate),
    /// The typed spend cap is not an amount above zero.
    #[error("invalid spend cap")]
    CapInvalid,
    /// The typed spend cap could be read two ways, or is out of range:
    /// said as such, so the user knows what to retype.
    #[error("unusable spend cap: {0}")]
    CapAmount(MoneyError),
    /// An ad project's script is written once its brief is confirmed.
    #[error("the brief is not confirmed yet")]
    BriefNotConfirmed,
    /// The brief was confirmed and has since lost what confirming needs:
    /// a claim, an answer about a claim that changed in the product, or
    /// the call to action.
    #[error("the brief is incomplete")]
    BriefNotReady,
    /// Only an ad project's script is checked against claims.
    #[error("the project is not an ad")]
    NotAnAd,
    /// The note on what should change is too long (#854).
    #[error(transparent)]
    NoteTooLong(#[from] ScriptNoteTooLong),
    /// No review of the script has a finding left open, or the script
    /// changed since it was reviewed (#790).
    #[error("no open finding on the script as it reads now")]
    NoOpenNotes,
    /// A script is checked against its video's dossier once the dossier
    /// has a confirmed entry (#438).
    #[error("the dossier has no confirmed entry")]
    NoConfirmedEntries,
    #[error(transparent)]
    Template(#[from] TemplateError),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

impl From<crate::checker::CheckHeld> for ScriptError {
    fn from(held: crate::checker::CheckHeld) -> Self {
        ScriptError::Checker(held.into())
    }
}

impl ScriptError {
    /// What the projects screen says.
    pub fn message(&self) -> Text {
        match self {
            ScriptError::Invalid(error) => Text::ScriptFieldError(*error),
            ScriptError::ChannelNotFound => Text::ChannelNotFound,
            ScriptError::ProjectNotFound => Text::ProjectNotFound,
            ScriptError::NoScript => Text::ScriptMissing,
            ScriptError::NothingToReview(_) => Text::ScriptNothingToReview,
            ScriptError::MissingKey(_) => Text::ScriptMissingKey,
            ScriptError::Checker(error) => error.message(),
            ScriptError::Busy => Text::ScriptBusy,
            ScriptError::OverBudget(_) => Text::BudgetReachedTitle,
            ScriptError::CapInvalid => Text::SpendCapInvalid,
            ScriptError::CapAmount(error) => Text::MoneyError(*error),
            ScriptError::BriefNotConfirmed => Text::ScriptBriefFirst,
            ScriptError::BriefNotReady => Text::ScriptBriefNotReady,
            ScriptError::NotAnAd => Text::BriefNotAnAd,
            ScriptError::NoConfirmedEntries => Text::ScriptDossierNoEntries,
            ScriptError::NoOpenNotes => Text::ScriptReviewNoNotes,
            ScriptError::NoteTooLong(_) => Text::ScriptNoteTooLong,
            ScriptError::Template(error) => error.message(),
            ScriptError::Repository(_) => Text::ScriptNotSaved,
        }
    }

    pub fn field_error(&self) -> Option<ScriptFieldError> {
        match self {
            ScriptError::Invalid(error) => Some(*error),
            _ => None,
        }
    }
}

/// A video project's script screen.
#[derive(Debug, Clone, PartialEq)]
pub struct ScriptView {
    pub project: VideoProject,
    /// `None` until the first script is generated or written.
    pub script: Option<Script>,
    /// Whether the user may write its first script themselves (#983); an
    /// ad's still waits for its brief.
    pub takes_own: bool,
    /// The project's latest script job: writing it, or checking its
    /// claims.
    pub job: Option<Job>,
    /// The template version the next generation uses.
    pub template: TemplateVersion,
    /// What generating the script would cost.
    pub estimate: SpendEstimate,
    /// What writing it again with a note would cost, for a note as long as
    /// one may be (#854); `None` before a script is written.
    pub noted_estimate: Option<SpendEstimate>,
    /// The note the new script waiting for review was written with.
    pub pending_note: Option<String>,
    /// The note of the latest writing, and its job, when that ended with no
    /// script: it is the user's to send again.
    pub unused_note: Option<(JobId, String)>,
    /// What the video cost so far, every step included.
    pub spent: Money,
    /// Where the brief stands, for an ad project: its script is written
    /// once the brief is confirmed, and reads it.
    pub brief: Option<crate::BriefStanding>,
    /// The claims checks of an ad project's scripts; `None` for any other
    /// project, and before a script is written.
    pub claims: Option<ScriptClaims>,
    /// Where the Dossier stage stands; `None` for an ad, which has none.
    pub dossier: Option<crate::DossierStanding>,
    /// The dossier checks of the video's scripts (#438); `None` for an
    /// ad, a video with no dossier, and before a script is written.
    pub dossier_check: Option<crate::ScriptDossierCheck>,
    /// The AI reviews of the video's scripts (#790); `None` before one is
    /// written.
    pub reviews: Option<crate::ScriptReviews>,
    /// What says how long the script runs as it is typed (#853).
    pub pace: crate::ScriptPace,
}

/// The script job's payload: the rendered prompt and where it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct ScriptPayload {
    project: String,
    template: String,
    template_number: u32,
    instructions: String,
    prompt: String,
    /// For an ad: when the brief the prompt was rendered from last
    /// changed, in Unix milliseconds. A brief changed after that marks
    /// the script this job writes, however late the job runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    brief_at: Option<u64>,
    /// For an ad: what the claims check of the script reads of the brief,
    /// as it was when the prompt was rendered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    check: Option<CheckBrief>,
    /// For a video whose dossier has a confirmed entry: what the dossier
    /// check of the script reads, as it was when the prompt was rendered
    /// (#438).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    dossier: Option<DossierCheckBrief>,
    /// What the user asked to change, when the script is written again
    /// with a note of theirs (#854). The prompt holds it already.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

impl ScriptPayload {
    fn to_json(&self) -> String {
        serde_json::to_string(self).expect("a script payload serializes")
    }

    fn parse(payload: &str) -> Result<Self, JobFailure> {
        serde_json::from_str(payload)
            .map_err(|e| JobFailure::unexpected(format!("invalid script payload: {e}")))
    }

    fn project(&self) -> Result<VideoProjectId, JobFailure> {
        uuid::Uuid::parse_str(&self.project)
            .map(VideoProjectId::from)
            .map_err(unexpected)
    }

    fn template(&self) -> Result<TemplateUsed, JobFailure> {
        Ok(TemplateUsed {
            id: uuid::Uuid::parse_str(&self.template)
                .map(TemplateVersionId::from)
                .map_err(unexpected)?,
            number: self.template_number,
        })
    }
}

fn unexpected(error: impl std::fmt::Display) -> JobFailure {
    JobFailure::unexpected(error.to_string())
}

/// Runs script generation jobs.
pub(crate) struct ScriptHandler {
    pub(crate) owner: ProfileId,
    pub(crate) scripts: Arc<dyn ScriptRepository>,
    /// Where an ad script's claims check is kept.
    pub(crate) ads: Arc<dyn AdRepository>,
    /// Where a video's dossier and the dossier checks of its scripts are
    /// kept (#438).
    pub(crate) dossiers: Arc<dyn bardo_domain::DossierRepository>,
    /// The AI reviews of a video's scripts (#790), which follow them.
    pub(crate) reviews: Arc<dyn bardo_domain::ContentReviewRepository>,
    /// The post texts a check of an ad's posts reads (#282).
    pub(crate) exports: Arc<dyn bardo_domain::ExportRepository>,
    pub(crate) text: Arc<dyn TextGenerator>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) costs: CostBook,
}

impl ScriptHandler {
    pub(crate) fn key(&self) -> Result<ApiKey, JobFailure> {
        self.secrets
            .get(self.owner, Provider::Claude)
            .map_err(|e| JobFailure::unexpected(format!("could not read the key: {e}")))?
            .ok_or_else(|| {
                JobFailure::new(
                    JobFailureKind::MissingKey,
                    "no key is saved for the text provider",
                )
            })
    }
}

impl JobHandler for ScriptHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        if cx.kind() == JobKind::ClaimsCheck {
            return self.check_on_request(payload, cx.id(), &cx.stop());
        }
        if cx.kind() == JobKind::DossierCheck {
            return self.check_dossier_on_request(payload, cx.id(), &cx.stop());
        }
        let (id, stop) = (cx.id(), cx.stop());
        self.generate(payload, id, &stop, cx)
    }
}

/// The script `job` wrote in an earlier attempt, while it is still one of
/// the project's: the new one waiting for review, or the one the current
/// script came from.
fn written_by(
    scripts: &dyn ScriptRepository,
    project: VideoProjectId,
    job: JobId,
) -> Result<Option<ScriptText>, RepositoryError> {
    let by_job = |generated: &GeneratedScript| generated.generation().job == Some(job);
    Ok(scripts.script(project)?.and_then(|script| {
        if let Some(pending) = script.pending().filter(|pending| by_job(pending)) {
            Some(pending.text().clone())
        } else {
            script
                .source()
                .filter(|source| by_job(source))
                .map(|source| source.text().clone())
        }
    }))
}

/// What a script job's checkpoint reads once its script is saved.
const WRITTEN: &str = "written";

/// Where a script job notes that it wrote its script: the job's
/// checkpoint, or a plain flag for a handler run outside the queue. The
/// note outlives the script, which the user may put aside while the job
/// waits to run again.
pub(crate) trait WroteScript {
    fn wrote(&self) -> bool;
    fn note_written(&mut self);
}

impl WroteScript for JobContext {
    fn wrote(&self) -> bool {
        self.checkpoint() == Some(WRITTEN)
    }

    fn note_written(&mut self) {
        if let Err(error) =
            self.save_checkpoint(WRITTEN, bardo_domain::Progress::from_permille(500))
        {
            tracing::warn!(job = %self.id(), "could not note that a job wrote its script: {error}");
        }
    }
}

impl WroteScript for bool {
    fn wrote(&self) -> bool {
        *self
    }

    fn note_written(&mut self) {
        *self = true;
    }
}

impl ScriptHandler {
    /// Generates the script `job` asked for and saves it; an ad's script
    /// is then checked against the claims of its brief.
    fn generate(
        &self,
        payload: &str,
        job: JobId,
        stop: &Stop,
        noted: &mut dyn WroteScript,
    ) -> Result<(), JobFailure> {
        let payload = ScriptPayload::parse(payload)?;
        let project = payload.project()?;
        let brief_at = payload.brief_at.map(from_millis);
        let check = payload.check.clone();
        let dossier = payload.dossier.clone();
        // An earlier attempt of this job may have saved its script and
        // stopped before its check, or before the queue recorded it as
        // done.
        let text = match written_by(&*self.scripts, project, job).map_err(unexpected)? {
            Some(text) => text,
            // It wrote one, and the user put it aside since: the job
            // neither writes another nor checks one nobody kept.
            None if noted.wrote() => return Ok(()),
            None => {
                let text = self.write(payload, project, job, stop)?;
                noted.note_written();
                text
            }
        };
        if let Some(check) = check {
            self.check_claims(
                project,
                &text,
                &check,
                brief_at.unwrap_or_else(bardo_domain::now),
                job,
                stop,
            )?;
        }
        match dossier {
            Some(_) => self.check_dossier(project, &text, job, stop),
            None => Ok(()),
        }
    }

    /// Has Claude write the script and saves it: the project's first, or
    /// a new one beside the current. Returns its text.
    fn write(
        &self,
        payload: ScriptPayload,
        project: VideoProjectId,
        job: JobId,
        stop: &Stop,
    ) -> Result<ScriptText, JobFailure> {
        let key = self.key()?;
        let request = TextRequest {
            model: bardo_domain::TextModel::Main,
            effort: TextEffort::Careful,
            answer_tokens: None,
            instructions: payload.instructions.clone(),
            prompt: payload.prompt.clone(),
            images: Vec::new(),
            format: TextFormat::Prose,
        };
        let call = PlannedCall::text(CostPurpose::Script, &request);
        let paying = self.costs.paying_for_project(job, &call, project)?;
        let generated = self
            .text
            .generate_until(&key, &request, stop)
            .map_err(|failure| {
                // An answer that was lost or cut may still have been billed.
                self.costs
                    .record_failed_for_project(&failure, &call, Some(job), project);
                JobFailure::new(
                    failure.kind.into(),
                    crate::text_choice::failed_detail(&failure),
                )
            });
        drop(paying);
        let generated = generated?;
        self.costs.record_for_project(
            PaidCall {
                provider: generated.provider,
                model: &generated.model,
                purpose: CostPurpose::Script,
                usage: generated.usage.into(),
                job: Some(job),
                reported: None,
            },
            project,
        );
        let writer = crate::text_choice::provider_name(generated.provider);
        let now = bardo_domain::now();
        let generation = Generation {
            id: GenerationId::new(),
            owner: self.owner,
            project,
            provider: generated.provider,
            model: generated.model,
            template: payload.template()?,
            instructions: payload.instructions,
            prompt: payload.prompt,
            output: generated.text,
            usage: generated.usage,
            generated_at: now,
            job: Some(job),
        };
        let generated = GeneratedScript::new(generation).map_err(|error| {
            JobFailure::new(
                JobFailureKind::UnexpectedAnswer,
                format!("{writer}: the script is not usable ({error:?})"),
            )
        })?;

        let text = generated.text().clone();
        // Read again: the user may have edited the script meanwhile, and
        // their text must survive.
        let script = match self.scripts.script(project).map_err(unexpected)? {
            Some(mut script) => {
                script.offer(generated);
                script
            }
            None => Script::first(generated, now),
        };
        self.scripts.save_script(&script).map_err(unexpected)?;
        // The check of a new script this one replaced is no script's now.
        settle_checks(&*self.ads, project, &script).map_err(unexpected)?;
        settle_dossier_checks(&*self.dossiers, project, &script).map_err(unexpected)?;
        settle_script_reviews(&*self.reviews, project, &script).map_err(unexpected)?;
        Ok(text)
    }
}

/// The user's own note that `job` writes a script with (#854).
fn note_of(job: &Job) -> Option<String> {
    if job.kind() == JobKind::ScriptGeneration {
        ScriptPayload::parse(job.payload()).ok()?.note
    } else {
        crate::localization::note_of(job)
    }
}

/// The note of the latest job that writes `project`'s script, when the job
/// failed or was cancelled with no script written.
fn unused_note(
    jobs: &[Job],
    project: VideoProjectId,
    script: Option<&Script>,
) -> Option<(JobId, String)> {
    let id = project.to_string();
    let job = jobs.iter().rev().find(|job| {
        (job.kind() == JobKind::ScriptGeneration
            && ScriptPayload::parse(job.payload()).is_ok_and(|payload| payload.project == id))
            || crate::localization::adapts_again(job, &id)
    })?;
    let wrote = job.checkpoint() == Some(WRITTEN)
        || script.is_some_and(|script| {
            let by = |written: &GeneratedScript| written.generation().job == Some(job.id());
            script.pending().is_some_and(by) || script.source().is_some_and(by)
        });
    let stopped = matches!(job.state(), JobState::Failed | JobState::Cancelled);
    (stopped && !wrote)
        .then(|| note_of(job))
        .flatten()
        .map(|note| (job.id(), note))
}

/// The Claude call that writes a script from `rendered`.
fn script_call(rendered: &bardo_domain::RenderedPrompt) -> PlannedCall {
    PlannedCall::new(Provider::Claude, CostPurpose::Script, 1)
        .with_prompt(&rendered.instructions, &rendered.prompt)
}

/// Adds the first line of the video's idea to `prompt` when `template` can
/// place it and does not (#859), so a template the user edited opens on it
/// too. With none, or for an ad, `prompt` is left exactly as it was.
fn add_unplaced_first_line(prompt: &mut String, template: &TemplateBody, line: Option<&str>) {
    let Some(line) = line else {
        return;
    };
    let variable = TemplateVariable::FirstLine;
    if !template.kind().variables().contains(&variable) || template.uses(variable) {
        return;
    }
    *prompt = format!(
        "{}\n\n{FIRST_LINE_HEADING}:\n<first_line>\n{line}\n</first_line>",
        prompt.trim_end()
    );
}

/// One opening per line, or "none yet".
fn openings_or_none(openings: &[String]) -> String {
    if openings.is_empty() {
        return "none yet".to_owned();
    }
    openings
        .iter()
        .map(|opening| format!("- {opening}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// `value`, or `NOT_SET` when blank.
pub(crate) fn or_not_set(value: &str) -> String {
    if value.trim().is_empty() {
        NOT_SET.to_owned()
    } else {
        value.to_owned()
    }
}

impl Bardo {
    pub(crate) fn own_project(&self, id: VideoProjectId) -> Result<VideoProject, ScriptError> {
        self.themes
            .project(id)?
            .filter(|project| project.owner == self.profile.id)
            .ok_or(ScriptError::ProjectNotFound)
    }

    /// The project's latest script job; for a version, adapting it again
    /// counts too, and for an ad, checking its claims.
    fn latest_script_job(&self, project: VideoProjectId) -> Option<Job> {
        let id = project.to_string();
        self.jobs().into_iter().rev().find(|job| {
            (job.kind() == JobKind::ScriptGeneration
                && ScriptPayload::parse(job.payload()).is_ok_and(|p| p.project == id))
                || crate::localization::adapts_again(job, &id)
                || Self::checks_claims_of(job, &id)
                || Self::checks_dossier_of(job, &id)
        })
    }

    /// What a failed or cancelled script job, or claims check, still pays
    /// for when it is run again: the script it has yet to write and the
    /// check it has yet to make. `None` when `job` is neither, or nothing
    /// of it is left to pay for.
    pub(crate) fn script_calls_left(
        &self,
        job: &Job,
    ) -> Option<(VideoProjectId, Vec<PlannedCall>)> {
        if job.kind() == JobKind::ClaimsCheck {
            return self.check_call_left(job);
        }
        if job.kind() == JobKind::DossierCheck {
            return self.dossier_check_call_left(job);
        }
        if job.kind() != JobKind::ScriptGeneration {
            return None;
        }
        let payload = ScriptPayload::parse(job.payload()).ok()?;
        let project = payload.project().ok()?;
        let mut calls = match written_by(&*self.scripts, project, job.id()).ok()? {
            Some(text) => {
                let mut calls = Vec::new();
                if let Some(check) = payload.check.as_ref()
                    && self.check_left(project, &text, job.id())
                {
                    calls.push(check.call(&text, bardo_domain::CheckedScript::Current));
                }
                if payload.dossier.is_some()
                    && let Some(brief) = self.dossier_check_left(project, &text, job.id())
                {
                    calls.push(brief.call(&text));
                }
                if calls.is_empty() {
                    return None;
                }
                calls
            }
            // It wrote its script, which was put aside since.
            None if job.checkpoint() == Some(WRITTEN) => return None,
            None => {
                let mut calls = vec![
                    PlannedCall::new(Provider::Claude, CostPurpose::Script, 1)
                        .with_prompt(&payload.instructions, &payload.prompt),
                ];
                if payload.check.is_some() {
                    calls.push(check_call_ahead());
                }
                if let Some(dossier) = payload.dossier.as_ref() {
                    calls.push(dossier.call_ahead());
                }
                calls
            }
        };
        // The review that follows it by itself (#790).
        if self.review_due_after(job.id(), bardo_domain::ReviewKind::Script) {
            calls.push(crate::content_review::call_ahead(None));
        }
        Some((project, calls))
    }

    /// The template a project's script is written from: the ad script
    /// template for an ad, the script template for every other project.
    fn script_template(&self, project: &VideoProject) -> Result<TemplateVersion, ScriptError> {
        Ok(self.channel_template(
            if project.is_ad() {
                TemplateKind::AdScript
            } else {
                TemplateKind::Script
            },
            project.channel,
        )?)
    }

    /// The facts an ad script template is filled with: the channel's and
    /// the video's, as any script's, and the ad's own from `brief`. What
    /// the user typed, a page said or a model wrote goes in as data.
    pub(crate) fn ad_script_values(
        &self,
        project: &VideoProject,
        brief: Option<&ScriptBrief>,
    ) -> Result<TemplateValues, ScriptError> {
        let mut values = self.script_values(project)?;
        for typed in [
            TemplateVariable::ChannelName,
            TemplateVariable::ChannelNiche,
            TemplateVariable::Persona,
            TemplateVariable::ThemeTitle,
            TemplateVariable::ThemeAngle,
        ] {
            if let Some(value) = values.get_mut(&typed) {
                *value = as_data(value);
            }
        }
        values.extend(match brief {
            Some(brief) => {
                let english = Catalog::load(UiLanguage::EnUs);
                brief.values(&english.get(Text::ProductKindName(brief.product.brief.kind())))
            }
            None => unset_ad_values(),
        });
        Ok(values)
    }

    /// The facts a script template is filled with, in English as providers
    /// read them best.
    pub(crate) fn script_values(
        &self,
        project: &VideoProject,
    ) -> Result<TemplateValues, ScriptError> {
        // A loose video's own settings stand in for its channel's (#341).
        let details = self
            .video_details(project)?
            .ok_or(ScriptError::ProjectNotFound)?;
        let angle = self.video_angle(project)?;
        let english = Catalog::load(UiLanguage::EnUs);
        let details = &details;
        // A loose video has no channel to name.
        let channel_name = if project.is_loose() {
            String::new()
        } else {
            details.name().to_owned()
        };
        // The project's own persona, else the channel's default.
        let persona = self
            .narrator(project)?
            .map(|persona| persona.details.describe());
        let format = project.format(details.format());
        let mut values = TemplateValues::from([
            (TemplateVariable::ChannelName, or_not_set(&channel_name)),
            (TemplateVariable::ChannelNiche, or_not_set(details.niche())),
            (
                TemplateVariable::ChannelThemes,
                or_not_set(&details.themes().join("; ")),
            ),
            (
                TemplateVariable::AestheticNotes,
                or_not_set(details.aesthetic_notes()),
            ),
            (
                TemplateVariable::Language,
                english
                    .get(Text::ContentLanguageName(details.language()))
                    .into_owned(),
            ),
            (
                TemplateVariable::Country,
                english
                    .get(Text::CountryName(details.country()))
                    .into_owned(),
            ),
            (
                TemplateVariable::Persona,
                persona.unwrap_or_else(|| NO_PERSONA.to_owned()),
            ),
            (TemplateVariable::Niche, project.niche.label().to_owned()),
            (TemplateVariable::ThemeTitle, project.title.clone()),
            (TemplateVariable::ThemeAngle, or_not_set(&angle)),
            (
                TemplateVariable::TargetLength,
                project.target_length(format).to_owned(),
            ),
            (
                TemplateVariable::ScriptShape,
                project.script_shape(format).to_owned(),
            ),
            (
                TemplateVariable::ScenePace,
                project.scene_pace(format).to_owned(),
            ),
            (
                TemplateVariable::VideoFormat,
                format.title_context().to_owned(),
            ),
            (
                TemplateVariable::FrameShape,
                format.frame_shape().to_owned(),
            ),
            (
                TemplateVariable::VisualStyle,
                crate::styles::style_for_planner(&self.video_look(project)?),
            ),
        ]);
        // The sections of the style in use (#383): each its text, or a
        // line saying none is in use.
        crate::style_in_use::insert_style_values(&mut values, &self.style_lines(project)?);
        // The dossier's confirmed entries (#435), or a line saying there
        // is none. The scene plan gives the planner's own.
        crate::dossiers::insert_dossier_value(
            &mut values,
            self.dossier_text(project, DossierUse::Script)?.as_deref(),
        );
        Ok(values)
    }

    /// The project's script as a prompt quotes it (#855), or a line saying
    /// there is none. A highlight has no script of the user's, and what
    /// people say in it is not one.
    pub(crate) fn quoted_script(&self, project: &VideoProject) -> Result<String, RepositoryError> {
        if project.is_highlight() {
            return Ok(NO_SCRIPT.to_owned());
        }
        Ok(self
            .scripts
            .script(project.id)?
            .map_or_else(|| NO_SCRIPT.to_owned(), |s| as_data(s.text().as_str())))
    }

    /// The channel's video projects, newest first.
    pub fn video_projects(&self, channel: ChannelId) -> Result<Vec<VideoProject>, ScriptError> {
        let channel: Channel = self
            .channels
            .get(channel)?
            .filter(|channel| channel.owner == self.profile.id)
            .ok_or(ScriptError::ChannelNotFound)?;
        Ok(self.themes.projects(channel.id)?)
    }

    /// The project's script screen.
    pub fn script(&self, project: VideoProjectId) -> Result<ScriptView, ScriptError> {
        let _writing = self.writing_for(project);
        let project = self.own_project(project)?;
        // A version is adapted again from what it carried.
        let (template, estimate, brief) = match self.localizations.localization(project.id)? {
            Some(localization) => {
                let (template, estimate) = self.adaptation_estimate(&project, &localization)?;
                (template, estimate, None)
            }
            None => {
                let (template, calls, brief) = self.first_script_calls(&project, None)?;
                (template, self.estimate(&calls)?, brief)
            }
        };
        let script = self.scripts.script(project.id)?;
        let noted_estimate = script
            .as_ref()
            .map(|script| {
                let most = "x".repeat(ScriptNote::MAX_CHARS);
                let note = ScriptNote::new(&most)?.expect("a note of letters is not blank");
                let notes = ScriptNotes::Own {
                    script: script.text().clone(),
                    note,
                };
                Ok::<_, ScriptError>(
                    self.estimate(&self.script_calls_with(&project, Some(&notes))?)?,
                )
            })
            .transpose()?;
        let jobs = self.jobs();
        let pending_note = script
            .as_ref()
            .and_then(|script| script.pending()?.generation().job)
            .and_then(|id| note_of(jobs.iter().find(|job| job.id() == id)?));
        Ok(ScriptView {
            takes_own: self.takes_own_script(&project)?,
            noted_estimate,
            pending_note,
            unused_note: unused_note(&jobs, project.id, script.as_ref()),
            claims: self.script_claims(&project, script.as_ref(), brief.as_ref())?,
            dossier_check: self.script_dossier_check(&project, script.as_ref())?,
            brief: self.brief_standing(&project, script.as_ref())?,
            dossier: self.dossier_standing(&project)?,
            reviews: self.script_reviews(&project, script.as_ref())?,
            pace: self.script_pace(&project)?,
            script,
            job: self.latest_script_job(project.id),
            estimate,
            spent: self.project_spend(project.id)?,
            template,
            project,
        })
    }

    /// The template the script of a project that is no version is written
    /// from, the paid calls that takes, and what it reads of an ad's brief.
    fn first_script_calls(
        &self,
        project: &VideoProject,
        notes: Option<&ScriptNotes>,
    ) -> Result<(TemplateVersion, Vec<PlannedCall>, Option<ScriptBrief>), ScriptError> {
        let template = self.script_template(project)?;
        let (rendered, brief) = self.render_script(project, &template, notes)?;
        // An ad's script is checked by the job that writes it, and so is a
        // script whose dossier has a confirmed entry.
        let mut calls = vec![script_call(&rendered)];
        if project.is_ad() {
            calls.push(check_call_ahead());
        }
        if let Some(dossier) = self.dossier_check_brief(project)? {
            calls.push(dossier.call_ahead());
        }
        calls.extend(self.script_review_ahead(project, None)?);
        Ok((template, calls, brief))
    }

    /// The paid calls writing the project's script takes: what
    /// `generate_script` would check now.
    pub(crate) fn script_calls_ahead(
        &self,
        project: &VideoProject,
    ) -> Result<Vec<PlannedCall>, ScriptError> {
        self.script_calls_with(project, None)
    }

    /// `script_calls_ahead`, with the notes a writing starts from (#790,
    /// #854).
    pub(crate) fn script_calls_with(
        &self,
        project: &VideoProject,
        notes: Option<&ScriptNotes>,
    ) -> Result<Vec<PlannedCall>, ScriptError> {
        match self.localizations.localization(project.id)? {
            Some(localization) => self.adaptation_calls_ahead(project, &localization, notes),
            None => Ok(self.first_script_calls(project, notes)?.1),
        }
    }

    /// The project's script template (`script_template`) filled with its
    /// facts. An ad's request carries the rules of every ad after the
    /// template's instructions, and those of a concept for a product that
    /// is one, whatever the template says; with it, what it read of the
    /// ad's brief. With `notes`, the script is written again from them
    /// (#790, #854): they come last, under the same rules.
    pub(crate) fn render_script(
        &self,
        project: &VideoProject,
        template: &TemplateVersion,
        notes: Option<&ScriptNotes>,
    ) -> Result<(bardo_domain::RenderedPrompt, Option<ScriptBrief>), ScriptError> {
        let brief = self.script_brief(project)?;
        let first_line = self.video_first_line(project)?.map(|line| as_data(&line));
        let values = if project.is_ad() {
            self.ad_script_values(project, brief.as_ref())?
        } else {
            let mut values = self.script_values(project)?;
            // Read for the script alone: nothing else opens the video.
            if template.body.uses(TemplateVariable::PastOpenings) {
                values.insert(
                    TemplateVariable::PastOpenings,
                    openings_or_none(&self.past_openings(project)?),
                );
            }
            values.insert(
                TemplateVariable::FirstLine,
                or_not_set(first_line.as_deref().unwrap_or_default()),
            );
            values
        };
        let mut rendered = template.body.render(&values).map_err(|missing| {
            // Every variable of the kind has a value above.
            ScriptError::Repository(RepositoryError(Box::new(missing)))
        })?;
        if project.is_ad() {
            rendered.instructions = with_ad_rules(&rendered.instructions);
            if brief.as_ref().is_some_and(ScriptBrief::is_concept) {
                rendered.instructions = with_concept_rules(&rendered.instructions);
            }
            // The rules speak of the numbered claims: an edited template
            // that left them out still sends them.
            let fixed = brief
                .as_ref()
                .map(|brief| brief.fixed_for(&template.body))
                .unwrap_or_default();
            if !fixed.is_empty() {
                rendered.prompt = format!("{}\n\n{fixed}", rendered.prompt);
            }
        }
        add_unplaced_first_line(&mut rendered.prompt, &template.body, first_line.as_deref());
        // The Script and Narration sections of the style in use (#383),
        // when the template does not place them. An ad has none.
        crate::style_in_use::add_unplaced_style(
            &mut rendered.prompt,
            &template.body,
            &self.style_lines(project)?,
        );
        // The dossier's confirmed entries (#435), likewise. An ad has none.
        crate::dossiers::add_unplaced_dossier(
            &mut rendered.prompt,
            &template.body,
            self.dossier_text(project, DossierUse::Script)?.as_deref(),
        );
        if let Some(notes) = notes {
            rendered.prompt = format!("{}\n\n{}", rendered.prompt, notes.block(false));
        }
        Ok((rendered, brief))
    }

    /// When the request that wrote `script` read its project's brief: the
    /// time its job kept, else when the answer arrived. The user read it for
    /// a script they wrote, up to when they last saved it.
    pub(crate) fn script_read_brief_at(&self, script: &Script) -> SystemTime {
        let Some(generation) = script.generation() else {
            return script.updated_at;
        };
        generation
            .job
            .and_then(|id| self.jobs().into_iter().find(|job| job.id() == id))
            .and_then(|job| ScriptPayload::parse(job.payload()).ok())
            .and_then(|payload| payload.brief_at)
            .map_or(generation.generated_at, from_millis)
    }

    /// Starts a job in which Claude writes the project's script from its
    /// current template: the ad script template for an ad, whose script
    /// the job then checks against the brief's claims, and the script
    /// template for every other project. With a script already there, the
    /// new one waits for review. Past Claude's budget it needs `consent`.
    pub fn generate_script(
        &self,
        project: VideoProjectId,
        consent: BudgetConsent,
    ) -> Result<JobId, ScriptError> {
        self.write_script(project, None, consent)
    }

    /// Has the script written again with what the user says should change
    /// (#854): the writer gets the current script as saved and `note`,
    /// under the rules of any writing. A blank note asks for what
    /// [`Self::generate_script`] does.
    pub fn rewrite_script(
        &self,
        project: VideoProjectId,
        note: &str,
        consent: BudgetConsent,
    ) -> Result<JobId, ScriptError> {
        let Some(note) = ScriptNote::new(note)? else {
            return self.generate_script(project, consent);
        };
        let script = self.own_script(project)?.text().clone();
        self.write_script(project, Some(&ScriptNotes::Own { script, note }), consent)
    }

    /// [`Self::generate_script`], from what should change in the script it
    /// has when there is anything (#790, #854).
    pub(crate) fn write_script(
        &self,
        project: VideoProjectId,
        notes: Option<&ScriptNotes>,
        consent: BudgetConsent,
    ) -> Result<JobId, ScriptError> {
        let _writing = self.writing_for(project);
        let project = self.own_project(project)?;
        if self.work_busy(&Work::Script(project.id.to_string())) {
            return Err(ScriptError::Busy);
        }
        // The video's own project pays, whichever project is open: a run
        // ahead goes on while the user is elsewhere (#506).
        if self.key_state_for(self.payer_of(project.id)?, Provider::Claude) == KeyState::NotSet {
            return Err(ScriptError::MissingKey(Provider::Claude));
        }
        if let Some(localization) = self.localizations.localization(project.id)? {
            return self.adapt_version_again(&project, &localization, notes, consent);
        }
        self.brief_allows_script(&project)?;
        let template = self.script_template(&project)?;
        let (rendered, brief) = self.render_script(&project, &template, notes)?;
        let mut calls = vec![script_call(&rendered)];
        if brief.is_some() {
            calls.push(check_call_ahead());
        }
        let dossier = self.dossier_check_brief(&project)?;
        if let Some(dossier) = &dossier {
            calls.push(dossier.call_ahead());
        }
        calls.extend(self.script_review_ahead(&project, None)?);
        // Both keys are asked for before anything is sent (#787).
        self.checks_ready(self.payer_of(project.id)?, &calls)?;
        if let Err(estimate) = self.check_video_budget(project.id, &calls, consent)? {
            return Err(ScriptError::OverBudget(estimate));
        }
        let payload = ScriptPayload {
            project: project.id.to_string(),
            template: template.id.to_string(),
            template_number: template.number,
            instructions: rendered.instructions,
            prompt: rendered.prompt,
            brief_at: brief.as_ref().map(|brief| millis(brief.brief.changed_at())),
            check: brief.as_ref().map(CheckBrief::of),
            dossier,
            note: notes.and_then(ScriptNotes::own),
        };
        let job = Job::new(
            self.profile.id,
            JobKind::ScriptGeneration,
            payload.to_json(),
        );
        self.note_due_review(
            &project,
            bardo_domain::ReviewKind::Script,
            job.id(),
            consent,
        )?;
        Ok(self.jobs.enqueue(job)?)
    }

    /// An ad's first script waits for its brief, whoever writes it.
    fn brief_allows_script(&self, project: &VideoProject) -> Result<(), ScriptError> {
        if let Some(brief) = self.brief_standing(project, None)? {
            if !brief.confirmed {
                return Err(ScriptError::BriefNotConfirmed);
            }
            // Confirmed once is not ready now: a claim the product
            // rejected since waits for an answer before a script reads it.
            if !brief.ready {
                return Err(ScriptError::BriefNotReady);
            }
        }
        Ok(())
    }

    fn own_script(&self, project: VideoProjectId) -> Result<Script, ScriptError> {
        let project = self.own_project(project)?;
        self.scripts
            .script(project.id)?
            .ok_or(ScriptError::NoScript)
    }

    /// Replaces the script's text with the user's.
    pub fn edit_script(&self, project: VideoProjectId, text: &str) -> Result<Script, ScriptError> {
        let mut script = self.own_script(project)?;
        let text = ScriptText::new(text).map_err(ScriptError::Invalid)?;
        if script.edit(text, bardo_domain::now()) {
            self.saw_script(&script, SeenHow::Edited)?;
            self.scripts.save_script(&script)?;
        }
        Ok(script)
    }

    /// A version is adapted from its original, and a video made of a
    /// highlight has no script.
    fn takes_own_script(&self, project: &VideoProject) -> Result<bool, ScriptError> {
        Ok(!project.is_highlight() && self.localizations.localization(project.id)?.is_none())
    }

    /// Whether the user may write the first script of `project` themselves
    /// as things stand (#983): an ad waits for its brief.
    pub fn may_write_script(&self, project: VideoProjectId) -> Result<(), ScriptError> {
        let project = self.own_project(project)?;
        if !self.takes_own_script(&project)? {
            return Err(ScriptError::NoScript);
        }
        self.brief_allows_script(&project)
    }

    /// Saves the text the user has for the script: over the one there is, or
    /// as the project's first, which then has no generation behind it (#983).
    pub fn save_script_text(
        &self,
        project: VideoProjectId,
        text: &str,
    ) -> Result<Script, ScriptError> {
        let video = self.own_project(project)?;
        if self.scripts.script(video.id)?.is_some() {
            return self.edit_script(project, text);
        }
        let text = ScriptText::new(text).map_err(ScriptError::Invalid)?;
        self.may_write_script(project)?;
        let script = Script::written(video.id, video.owner, text, bardo_domain::now());
        self.scripts.save_script(&script)?;
        Ok(script)
    }

    /// Every text of the video typed and neither saved nor discarded
    /// (#951). Only the screen that shows their fields reads them: what
    /// spends, checks, renders or publishes goes by what is saved.
    pub fn unsaved_texts(
        &self,
        project: VideoProjectId,
    ) -> Result<Vec<(TypedText, UnsavedText)>, ScriptError> {
        let project = self.own_project(project)?;
        Ok(self.scripts.unsaved_texts(project.id)?)
    }

    /// Keeps what is typed in `field` until it is saved or discarded;
    /// `None` once it was.
    pub fn keep_unsaved_text(
        &self,
        project: VideoProjectId,
        field: TypedText,
        unsaved: Option<&UnsavedText>,
    ) -> Result<(), ScriptError> {
        let project = self.own_project(project)?;
        Ok(self.scripts.keep_unsaved_text(project.id, field, unsaved)?)
    }

    /// Makes the regenerated script the current one. Its claims check
    /// comes with it, and the check of the script it replaces goes.
    pub fn accept_script(&self, project: VideoProjectId) -> Result<Script, ScriptError> {
        let mut script = self.own_script(project)?;
        let replaced = script.clone();
        script.accept(bardo_domain::now())?;
        // The user read the new one to take it.
        self.saw_script(&replaced, SeenHow::Replaced)?;
        self.saw_script(&script, SeenHow::Edited)?;
        self.scripts.save_script(&script)?;
        settle_checks(&*self.ads, project, &script)?;
        settle_dossier_checks(&*self.dossiers, project, &script)?;
        settle_script_reviews(&*self.reviews, project, &script)?;
        // A new script accepted without a check of its own does not keep
        // the check of the script it replaced.
        if self
            .ads
            .claims_check(project, CheckedScript::Current)?
            .is_some_and(|check| !check.reads(script.text()))
        {
            self.ads
                .drop_claims_check(project, CheckedScript::Current)?;
        }
        if self
            .dossiers
            .dossier_check(project, CheckedScript::Current)?
            .is_some_and(|check| !check.reads(script.text()))
        {
            self.dossiers
                .drop_dossier_check(project, CheckedScript::Current)?;
        }
        let reviewed = bardo_domain::ReviewedThing::script(project, CheckedScript::Current);
        if self
            .reviews
            .review(&reviewed)?
            .is_some_and(|review| !review.reads(script.text().as_str()))
        {
            self.reviews.drop_review(&reviewed)?;
        }
        Ok(script)
    }

    /// Drops the regenerated script and keeps the current one, with its
    /// claims check.
    pub fn reject_script(&self, project: VideoProjectId) -> Result<Script, ScriptError> {
        let mut script = self.own_script(project)?;
        script.reject()?;
        self.scripts.save_script(&script)?;
        settle_checks(&*self.ads, project, &script)?;
        settle_dossier_checks(&*self.dossiers, project, &script)?;
        settle_script_reviews(&*self.reviews, project, &script)?;
        Ok(script)
    }
}

#[cfg(test)]
mod note_tests;

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use bardo_domain::{
        ChannelDraft, ContentLanguage, Country, JobState, ProviderFailure, ProviderFailureKind,
        TokenUsage, VideoFormat, VideoLength,
    };
    use bardo_storage::{Database, MemorySecretStore};

    use super::*;
    use crate::testing::{FakeDecisionEngine, FakeKeyChecker, FakeMarketData, FakeTextGenerator};
    use crate::{JobSettings, Providers, Repositories};

    const CLAUDE_KEY: &str = "sk-ant-api03-test-key-0001";
    const PATIENCE: Duration = Duration::from_secs(10);

    struct Harness {
        db: Arc<Database>,
        text: Arc<FakeTextGenerator>,
        secrets: Arc<MemorySecretStore>,
    }

    impl Harness {
        fn new() -> Self {
            Self::with_db(Arc::new(Database::open_in_memory().unwrap()))
        }

        fn with_db(db: Arc<Database>) -> Self {
            Self {
                db,
                text: Arc::default(),
                secrets: Arc::default(),
            }
        }

        fn start(&self) -> Bardo {
            let providers = Providers {
                key_checker: Arc::new(FakeKeyChecker::default()),
                market_data: Arc::new(FakeMarketData::default()),
                video_stats: Arc::new(crate::testing::FakeVideoStats::default()),
                text: Arc::clone(&self.text) as _,
                researcher: Arc::new(crate::product_sheets::testing::FakeResearcher::default()),
                others: Default::default(),
                analyst: Arc::new(crate::style_learning::testing::FakeAnalyst::default()),
                openai_analyst: Arc::new(crate::style_learning::testing::FakeAnalyst::openai()),
                decisions: vec![Arc::new(FakeDecisionEngine::default())],
                voices: crate::testing::FakeVoiceLibrary::both(),
                reader: Arc::new(crate::testing::FakeReader::default()),
                speech: Arc::new(crate::testing::FakeSpeech::default()),
                previews: Arc::new(crate::testing::NoPreviews),
                aligner: Arc::new(crate::narration_import::testing::FakeAligner::default()),
                transcribers: crate::captures::testing::FakeTranscriber::both(),
                voice_changer: Arc::new(crate::captures::testing::FakeVoiceChanger::default()),
                voice_isolator: Arc::new(crate::captures::testing::FakeVoiceIsolator::default()),
                dubber: Arc::new(crate::highlight_voices::testing::FakeDubber::default()),
                vision: Arc::new(crate::take_analysis::testing::FakeVision::default()),
                cutter: Arc::new(crate::product_cutouts::testing::FakeCutter::default()),
                images: Arc::new(crate::testing::FakeImages::default()),
                music: crate::testing::FakeMusic::both(),
                clips: vec![Arc::new(crate::testing::FakeClips::default())],
                takes: vec![Arc::new(crate::testing::FakeTakes::default())],
                audio: Arc::new(crate::narrations::testing::FakeAudioOutput::default()),
                media: Arc::new(crate::editor::testing::FakeMedia::default()),
                sign_ins: Vec::new(),
                plans: Vec::new(),
                claude_code: Arc::new(crate::claude_plan::testing::FakeClaudeCode::default()),
                antigravity: Arc::new(crate::google_plan::testing::FakeAntigravity::default()),
                consent: Arc::new(crate::connections::testing::NoConsent),
                filming: crate::custom_scenes::testing::room(&Arc::default()),
                blender: crate::BlenderRoom::none(),
                elevation: crate::three_d::testing::no_tiles(),
                uploaders: Vec::new(),
                analytics: Vec::new(),
                post_insights: Vec::new(),
                releases: Arc::new(crate::updates::testing::FakeReleases::default()),
                credit_lookup: Arc::new(crate::source_videos::testing::FakeLookup::default()),
                banks: Vec::new(),
                custom_banks: crate::custom_banks::testing::none(),
            };
            Bardo::start_with(
                Repositories::shared(Arc::clone(&self.db), Arc::clone(&self.secrets) as _),
                providers,
                Some("en-US"),
                JobSettings {
                    retry: bardo_domain::RetryPolicy {
                        max_attempts: 2,
                        first_delay: Duration::from_millis(20),
                        max_delay: Duration::from_millis(20),
                    },
                    ..JobSettings::default()
                },
            )
            .unwrap()
        }

        fn start_with_key(&self) -> Bardo {
            let mut app = self.start();
            app.save_provider_key(Provider::Claude, CLAUDE_KEY).unwrap();
            app
        }

        /// Queues Claude's next answers as plain scripts.
        fn answer(&self, scripts: &[&str]) {
            let mut answers = self.text.answers.lock().unwrap();
            answers.extend(scripts.iter().map(|script| (*script).to_owned()));
        }
    }

    /// A channel with a project started from an approved theme.
    fn project(app: &Bardo) -> VideoProject {
        let channel = app
            .create_channel(ChannelDraft {
                name: "Space Archives".into(),
                niche: "space history".into(),
                themes: vec!["lost missions".into(), "cold war".into()],
                language: ContentLanguage::Portuguese,
                country: Country::Brazil,
                ..ChannelDraft::default()
            })
            .unwrap();
        let mut theme = bardo_domain::Theme::suggested(
            app.profile().id,
            channel.id,
            bardo_domain::Niche::new("space history").unwrap(),
            bardo_domain::ThemeIdea::new(
                "The probe that never came home",
                "A tense retelling of the last signal.",
            )
            .unwrap(),
            SystemTime::now(),
            0,
            None,
        );
        app.themes
            .save_themes(std::slice::from_ref(&theme))
            .unwrap();
        let project = theme.approve(SystemTime::now()).unwrap();
        app.themes.start_project(&theme, &project).unwrap();
        project
    }

    fn wait_done(app: &Bardo, id: JobId) -> Job {
        let deadline = Instant::now() + PATIENCE;
        loop {
            if let Some(job) = app
                .jobs()
                .into_iter()
                .find(|j| j.id() == id && !j.state().is_active())
            {
                return job;
            }
            assert!(Instant::now() < deadline, "job {id} never finished");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn generate(app: &Bardo, project: &VideoProject) -> Job {
        let id = app.generate_script(project.id, BudgetConsent::Ask).unwrap();
        wait_done(app, id)
    }

    fn script(app: &Bardo, project: &VideoProject) -> Script {
        app.script(project.id).unwrap().script.unwrap()
    }

    #[test]
    fn generating_writes_the_script_with_its_provenance() {
        let h = Harness::new();
        h.answer(&["  Era uma vez uma sonda.\n"]);
        *h.text.usage.lock().unwrap() = TokenUsage {
            input_tokens: 812,
            output_tokens: 2_431,
            cached_input_tokens: 0,
        };
        let app = h.start_with_key();
        let project = project(&app);
        assert_eq!(app.script(project.id).unwrap().script, None);

        let job = generate(&app, &project);
        assert_eq!(job.state(), JobState::Done, "{:?}", job.failure());
        assert_eq!(job.kind(), JobKind::ScriptGeneration);

        let view = app.script(project.id).unwrap();
        assert_eq!(view.job.as_ref().map(Job::id), Some(job.id()));
        let script = view.script.unwrap();
        assert_eq!(script.text().as_str(), "Era uma vez uma sonda.");
        assert_eq!(script.pending(), None);
        let generation = script.generation().unwrap();
        let request = &h.text.requests()[0];
        assert_eq!(h.text.unstoppable(), 0, "the job hands over its stop");
        assert_eq!(
            request.effort,
            TextEffort::Careful,
            "the whole video is built on the script"
        );
        assert_eq!(generation.provider, Provider::Claude);
        assert_eq!(generation.model, "claude-fake");
        assert_eq!(generation.prompt, request.prompt);
        assert_eq!(generation.instructions, request.instructions);
        assert_eq!(generation.template.id, view.template.id);
        assert_eq!(generation.template.number, 1);
        assert_eq!(generation.usage.output_tokens, 2_431);
        assert_eq!(generation.job, Some(job.id()));
        assert_eq!(generation.project, project.id);
    }

    #[test]
    fn the_prompt_is_the_template_filled_with_the_projects_facts() {
        let h = Harness::new();
        h.answer(&["Script."]);
        let app = h.start_with_key();
        let project = project(&app);
        generate(&app, &project);

        let request = &h.text.requests()[0];
        assert_eq!(request.format, TextFormat::Prose);
        assert!(
            request
                .instructions
                .contains("Write in Portuguese; the audience's country is Brazil"),
            "{}",
            request.instructions
        );
        for fact in [
            "Channel: Space Archives",
            "Recurring channel themes: lost missions; cold war",
            "Aesthetic notes: not set",
            "Narrator: no persona chosen yet",
            "Video niche: space history",
            "Video title: The probe that never came home",
            "Angle: A tense retelling of the last signal.",
        ] {
            assert!(request.prompt.contains(fact), "{fact}: {}", request.prompt);
        }
        assert!(!request.prompt.contains("{{"), "{}", request.prompt);
    }

    #[test]
    fn the_narrator_is_the_channels_default_persona() {
        let h = Harness::new();
        h.answer(&["Script."]);
        let app = h.start_with_key();
        let project = project(&app);
        let persona = app
            .personas()
            .unwrap()
            .into_iter()
            .find(|p| p.details.name() == "Documentary Narrator (en-US)")
            .unwrap();
        let channel = app.channels.get(project.channel.unwrap()).unwrap().unwrap();
        app.update_channel(
            channel.id,
            ChannelDraft {
                default_persona: Some(persona.id),
                ..ChannelDraft::from(&channel.details)
            },
        )
        .unwrap();

        generate(&app, &project);
        let prompt = &h.text.requests()[0].prompt;
        assert!(
            prompt.contains(&format!("Narrator: {}", persona.details.describe())),
            "{prompt}"
        );
        assert!(prompt.contains("Voice: Wyatt."), "{prompt}");
        assert!(prompt.contains("Tone: Sober, measured"), "{prompt}");
        assert!(!prompt.contains("no persona chosen"), "{prompt}");
    }

    #[test]
    fn the_videos_own_persona_shapes_its_script() {
        let h = Harness::new();
        h.answer(&["Script."]);
        let app = h.start_with_key();
        let project = project(&app);
        let storyteller = app
            .personas()
            .unwrap()
            .into_iter()
            .find(|p| p.details.name() == "Dramatic Storyteller (en-US)")
            .unwrap();
        app.set_project_persona(project.id, Some(storyteller.id))
            .unwrap();

        generate(&app, &project);
        let prompt = &h.text.requests()[0].prompt;
        assert!(
            prompt.contains(&format!("Narrator: {}", storyteller.details.describe())),
            "{prompt}"
        );
    }

    #[test]
    fn every_script_variable_has_a_value() {
        let h = Harness::new();
        let app = h.start_with_key();
        let project = project(&app);
        let every: String = TemplateKind::Script
            .variables()
            .iter()
            .map(|variable| variable.placeholder())
            .collect();
        let version = app.save_template(TemplateKind::Script, "", &every).unwrap();
        let (sent, _) = app.render_script(&project, &version, None).unwrap();
        assert!(!sent.prompt.contains("{{"), "{}", sent.prompt);
    }

    #[test]
    fn a_short_and_a_long_video_are_asked_for_in_different_shapes() {
        let h = Harness::new();
        let app = h.start_with_key();
        let project = project(&app);
        let template = app.current_template(TemplateKind::Script).unwrap();
        let sent = |project: &VideoProject| {
            let (sent, _) = app.render_script(project, &template, None).unwrap();
            sent.prompt
        };
        let of = |format, length| VideoProject {
            format: Some(format),
            length,
            ..project.clone()
        };
        let short = sent(&of(VideoFormat::Short, None));
        assert!(short.contains(VideoFormat::Short.script_shape()), "{short}");
        assert!(!short.contains(VideoFormat::Long.script_shape()));
        let long = sent(&of(VideoFormat::Long, None));
        assert!(long.contains(VideoFormat::Long.script_shape()), "{long}");
        // Its own length is never over three minutes: a Short's shape.
        for length in VideoLength::ALL {
            let own = sent(&of(VideoFormat::Long, Some(length)));
            assert!(own.contains(VideoFormat::Short.script_shape()), "{own}");
            assert!(!own.contains(VideoFormat::Long.script_shape()));
        }
    }

    /// A project beside `other`, whose idea opens with `line`.
    fn opening_with(app: &Bardo, other: &VideoProject, line: &str) -> VideoProject {
        let mut theme = bardo_domain::Theme::suggested(
            app.profile().id,
            other.channel.unwrap(),
            other.niche.clone(),
            bardo_domain::ThemeIdea::opening_with("The second probe", "", line).unwrap(),
            SystemTime::now(),
            0,
            None,
        );
        let project = theme.approve(SystemTime::now()).unwrap();
        app.themes.start_project(&theme, &project).unwrap();
        project
    }

    #[test]
    fn a_script_opens_on_its_ideas_first_line_with_any_template() {
        let h = Harness::new();
        let app = h.start_with_key();
        let plain = project(&app);
        let line = "The radio went <quiet> at 3:12.";
        let opened = opening_with(&app, &plain, line);
        let sent = |project: &VideoProject, template: &TemplateVersion| {
            let (sent, _) = app.render_script(project, template, None).unwrap();
            sent.prompt
        };

        let default = app.current_template(TemplateKind::Script).unwrap();
        let block = "<first_line>\nThe radio went &lt;quiet> at 3:12.\n</first_line>";
        let prompt = sent(&opened, &default);
        assert!(prompt.ends_with(block), "{prompt}");
        assert!(prompt.contains("never replace it with another opening"));
        // An idea without one asks what it always asked.
        assert!(!sent(&plain, &default).contains("first_line"));

        // An edited template that does not place it gets it too.
        let edited = app
            .save_template(TemplateKind::Script, "", "About {{theme_title}}.")
            .unwrap();
        assert!(sent(&opened, &edited).ends_with(block));
        assert_eq!(
            sent(&plain, &edited),
            "About The probe that never came home."
        );

        // One that places it decides where it goes, once.
        let placed = app
            .save_template(TemplateKind::Script, "", "Open on: {{first_line}}")
            .unwrap();
        assert_eq!(
            sent(&opened, &placed),
            "Open on: The radio went &lt;quiet> at 3:12."
        );
        assert_eq!(sent(&plain, &placed), format!("Open on: {NOT_SET}"));
    }

    #[test]
    fn generation_uses_the_current_template_version() {
        let h = Harness::new();
        h.answer(&["Script."]);
        let app = h.start_with_key();
        let project = project(&app);
        let version = app
            .save_template(
                TemplateKind::Script,
                "Be brief.",
                "One line about {{theme_title}}.",
            )
            .unwrap();

        generate(&app, &project);
        let request = &h.text.requests()[0];
        assert_eq!(request.instructions, "Be brief.");
        assert_eq!(
            request.prompt,
            "One line about The probe that never came home."
        );
        let generation = script(&app, &project).generation().unwrap().clone();
        assert_eq!(generation.template.id, version.id);
        assert_eq!(generation.template.number, 2);
    }

    #[test]
    fn edits_are_saved_and_keep_the_provenance() {
        let h = Harness::new();
        h.answer(&["Draft one."]);
        let app = h.start_with_key();
        let project = project(&app);
        generate(&app, &project);
        let source = script(&app, &project).source().cloned();

        let edited = app
            .edit_script(project.id, "  Draft one, tightened by hand.\n")
            .unwrap();
        assert_eq!(edited.text().as_str(), "Draft one, tightened by hand.");
        let stored = script(&app, &project);
        assert_eq!(stored.text(), edited.text());
        assert!(stored.is_edited());
        assert_eq!(stored.source(), source.as_ref());

        let error = app.edit_script(project.id, " ").unwrap_err();
        assert_eq!(error.field_error(), Some(ScriptFieldError::TextRequired));
        assert_eq!(
            error.message(),
            Text::ScriptFieldError(ScriptFieldError::TextRequired)
        );
        assert_eq!(script(&app, &project).text(), edited.text());
    }

    #[test]
    fn regenerating_keeps_the_current_script_until_accepted() {
        let h = Harness::new();
        h.answer(&["Draft one.", "Draft two.", "Draft three."]);
        let app = h.start_with_key();
        let project = project(&app);
        generate(&app, &project);
        app.edit_script(project.id, "Draft one, edited.").unwrap();

        generate(&app, &project);
        let waiting = script(&app, &project);
        assert_eq!(waiting.text().as_str(), "Draft one, edited.");
        assert_eq!(
            waiting.pending().map(|p| p.text().as_str()),
            Some("Draft two.")
        );

        let kept = app.reject_script(project.id).unwrap();
        assert_eq!(kept.text().as_str(), "Draft one, edited.");
        assert_eq!(kept.pending(), None);

        generate(&app, &project);
        let accepted = app.accept_script(project.id).unwrap();
        assert_eq!(accepted.text().as_str(), "Draft three.");
        let stored = script(&app, &project);
        assert_eq!(stored.text(), accepted.text());
        assert_eq!(stored.source(), accepted.source());
        assert_eq!(stored.pending(), None);
        assert!(matches!(
            app.accept_script(project.id),
            Err(ScriptError::NothingToReview(_))
        ));
    }

    #[test]
    fn an_edit_while_regenerating_survives() {
        let h = Harness::new();
        h.answer(&["Draft one.", "Draft two."]);
        let app = h.start_with_key();
        let project = project(&app);
        generate(&app, &project);

        h.text.hold();
        let id = app.generate_script(project.id, BudgetConsent::Ask).unwrap();
        let deadline = Instant::now() + PATIENCE;
        while h.text.requests().len() < 2 {
            assert!(Instant::now() < deadline, "Claude was never asked");
            std::thread::sleep(Duration::from_millis(2));
        }
        app.edit_script(project.id, "Edited during the call.")
            .unwrap();
        h.text.let_go();
        assert_eq!(wait_done(&app, id).state(), JobState::Done);

        let script = script(&app, &project);
        assert_eq!(script.text().as_str(), "Edited during the call.");
        assert_eq!(
            script.pending().map(|p| p.text().as_str()),
            Some("Draft two.")
        );
    }

    #[test]
    fn an_empty_answer_fails_the_job_and_changes_nothing() {
        let h = Harness::new();
        h.answer(&["   "]);
        let app = h.start_with_key();
        let project = project(&app);

        let job = generate(&app, &project);
        assert_eq!(job.state(), JobState::Failed);
        assert_eq!(
            job.failure().unwrap().kind,
            JobFailureKind::UnexpectedAnswer
        );
        assert_eq!(app.script(project.id).unwrap().script, None);
    }

    #[test]
    fn a_declined_request_fails_without_retrying() {
        let h = Harness::new();
        *h.text.failure.lock().unwrap() = Some(ProviderFailure::new(
            ProviderFailureKind::Declined,
            "refused",
        ));
        let app = h.start_with_key();
        let project = project(&app);

        let job = generate(&app, &project);
        assert_eq!(job.state(), JobState::Failed);
        let failure = job.failure().unwrap();
        assert_eq!(failure.kind, JobFailureKind::Declined);
        assert_eq!(failure.detail, "Claude: refused");
        assert_eq!(h.text.requests().len(), 1);
    }

    #[test]
    fn generating_needs_a_claude_key_and_one_job_at_a_time() {
        let h = Harness::new();
        let mut app = h.start();
        let project = project(&app);
        let error = app
            .generate_script(project.id, BudgetConsent::Ask)
            .unwrap_err();
        assert!(matches!(error, ScriptError::MissingKey(Provider::Claude)));
        assert_eq!(error.message(), Text::ScriptMissingKey);
        assert!(app.jobs().is_empty());

        app.save_provider_key(Provider::Claude, CLAUDE_KEY).unwrap();
        h.text.hold();
        let id = app.generate_script(project.id, BudgetConsent::Ask).unwrap();
        let again = app
            .generate_script(project.id, BudgetConsent::Ask)
            .unwrap_err();
        assert!(matches!(again, ScriptError::Busy));
        assert_eq!(again.message(), Text::ScriptBusy);
        h.text.let_go();
        wait_done(&app, id);
        assert!(app.generate_script(project.id, BudgetConsent::Ask).is_ok());
    }

    fn stage(app: &Bardo, project: &VideoProject, stage: crate::Stage) -> crate::StageStatus {
        let stages = crate::project_stages(
            &app.script(project.id).unwrap(),
            &app.narration(project.id).unwrap(),
            &app.scenes(project.id).unwrap(),
            &app.render_summary(project.id).unwrap(),
            &app.export_summary(project.id).unwrap(),
        );
        stages.into_iter().find(|of| of.stage == stage).unwrap()
    }

    #[test]
    fn a_script_of_your_own_needs_no_key_and_comes_from_no_generation() {
        let h = Harness::new();
        let app = h.start();
        let project = project(&app);
        assert!(app.script(project.id).unwrap().takes_own);
        assert_eq!(
            stage(&app, &project, crate::Stage::Narration).state,
            crate::StageState::Locked
        );
        for (text, error) in [
            (" \n", ScriptFieldError::TextRequired),
            (
                "é".repeat(ScriptText::MAX_CHARS + 1).as_str(),
                ScriptFieldError::TextTooLong,
            ),
        ] {
            let refused = app.save_script_text(project.id, text).unwrap_err();
            assert_eq!(refused.field_error(), Some(error));
        }
        assert_eq!(app.script(project.id).unwrap().script, None);

        app.save_script_text(project.id, " Mine. All of it.\n")
            .unwrap();
        let view = app.script(project.id).unwrap();
        let mine = view.script.unwrap();
        assert_eq!(mine.text().as_str(), "Mine. All of it.");
        assert_eq!(mine.generation(), None);
        assert_eq!(view.job, None, "nothing starts by itself");
        assert!(view.noted_estimate.is_some(), "it can be rewritten");
        assert_ne!(
            stage(&app, &project, crate::Stage::Narration).state,
            crate::StageState::Locked
        );
        assert!(app.jobs().is_empty());
        assert_eq!(view.spent, Money::ZERO);
        let costs = app.costs(app.current_month()).unwrap();
        assert!(costs.providers.iter().all(|of| of.spent == Money::ZERO));

        // Saved again, it is still the user's and not an edited one.
        app.save_script_text(project.id, "Mine. Tightened.")
            .unwrap();
        let mine = script(&app, &project);
        assert_eq!(mine.text().as_str(), "Mine. Tightened.");
        assert!(!mine.is_edited() && mine.generation().is_none());
    }

    #[test]
    fn one_generated_after_a_script_of_your_own_waits_beside_it() {
        let h = Harness::new();
        h.answer(&["Claude's one.", "Claude's two."]);
        let app = h.start_with_key();
        let project = project(&app);
        app.save_script_text(project.id, "Mine.").unwrap();

        assert_eq!(generate(&app, &project).state(), JobState::Done);
        let waiting = script(&app, &project);
        assert_eq!(waiting.text().as_str(), "Mine.");
        assert_eq!(waiting.pending().unwrap().text().as_str(), "Claude's one.");
        app.reject_script(project.id).unwrap();
        let kept = script(&app, &project);
        assert_eq!(kept.text().as_str(), "Mine.");
        assert_eq!((kept.pending(), kept.generation()), (None, None));

        assert_eq!(generate(&app, &project).state(), JobState::Done);
        app.accept_script(project.id).unwrap();
        let taken = script(&app, &project);
        assert_eq!(taken.text().as_str(), "Claude's two.");
        assert_eq!(taken.generation().unwrap().output, "Claude's two.");
    }

    #[test]
    fn edits_and_reviews_need_a_script() {
        let h = Harness::new();
        let app = h.start_with_key();
        let project = project(&app);
        assert!(matches!(
            app.edit_script(project.id, "Text."),
            Err(ScriptError::NoScript)
        ));
        assert!(matches!(
            app.accept_script(project.id),
            Err(ScriptError::NoScript)
        ));
        assert_eq!(ScriptError::NoScript.message(), Text::ScriptMissing);
    }

    #[test]
    fn other_profiles_cannot_reach_projects() {
        let h = Harness::new();
        let app = h.start_with_key();
        let project = project(&app);
        assert!(matches!(
            app.script(VideoProjectId::new()),
            Err(ScriptError::ProjectNotFound)
        ));
        assert!(matches!(
            app.video_projects(ChannelId::new()),
            Err(ScriptError::ChannelNotFound)
        ));
        let ids: Vec<_> = app
            .video_projects(project.channel.unwrap())
            .unwrap()
            .iter()
            .map(|p| p.id)
            .collect();
        assert_eq!(ids, [project.id]);
    }

    #[test]
    fn a_resumed_job_does_not_generate_twice() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bardo.db");
        let first = Harness::with_db(Arc::new(Database::open(&path).unwrap()));
        first.answer(&["Draft one."]);
        let app = first.start_with_key();
        let project = project(&app);
        let id = app.generate_script(project.id, BudgetConsent::Ask).unwrap();
        assert_eq!(wait_done(&app, id).state(), JobState::Done);
        let saved = script(&app, &project);

        // Replays the job as if the app had stopped right after saving.
        let payload = app
            .jobs()
            .into_iter()
            .find(|job| job.id() == id)
            .unwrap()
            .payload()
            .to_owned();
        let handler = ScriptHandler {
            owner: app.profile().id,
            scripts: Arc::clone(&first.db) as _,
            ads: Arc::clone(&first.db) as _,
            dossiers: Arc::clone(&first.db) as _,
            reviews: Arc::clone(&first.db) as _,
            exports: Arc::clone(&first.db) as _,
            text: Arc::clone(&first.text) as _,
            secrets: Arc::clone(&first.secrets) as _,
            costs: crate::costs::CostBook {
                owner: app.profile().id,
                costs: Arc::clone(&first.db) as _,
                themes: Arc::clone(&first.db) as _,
                in_flight: std::sync::Arc::default(),
                spent: std::sync::Arc::default(),
                route: Default::default(),
            },
        };
        handler
            .generate(&payload, id, &Stop::never(), &mut false)
            .unwrap();
        assert_eq!(first.text.requests().len(), 1, "Claude is asked once");
        assert_eq!(script(&app, &project), saved);
    }

    /// Prices the fake Claude model at $4 / $20 per million tokens and
    /// makes each answer cost $1 + $1.
    fn price_claude(h: &Harness, app: &Bardo) {
        use bardo_domain::Meter;
        app.save_rate(Provider::Claude, "claude-fake", Meter::InputTokens, "4")
            .unwrap();
        app.save_rate(Provider::Claude, "claude-fake", Meter::OutputTokens, "20")
            .unwrap();
        *h.text.usage.lock().unwrap() = TokenUsage {
            input_tokens: 250_000,
            output_tokens: 50_000,
            cached_input_tokens: 0,
        };
    }

    fn dollars(text: &str) -> Money {
        Money::parse(text).unwrap()
    }

    #[test]
    fn generating_a_script_records_its_cost_per_video_channel_and_month() {
        let h = Harness::new();
        h.answer(&["Era uma vez uma sonda."]);
        let app = h.start_with_key();
        price_claude(&h, &app);
        let project = project(&app);

        assert_eq!(generate(&app, &project).state(), JobState::Done);

        let month = app.current_month();
        let costs = app.costs(month).unwrap();
        assert_eq!(costs.total, dollars("2"));
        let claude = costs
            .providers
            .iter()
            .find(|p| p.provider == Provider::Claude)
            .unwrap();
        assert_eq!(claude.spent, dollars("2"));
        assert_eq!(claude.budget, None);
        assert_eq!(costs.channels.len(), 1);
        assert_eq!(costs.channels[0].name.as_deref(), Some("Space Archives"));
        assert_eq!(costs.channels[0].amount, dollars("2"));
        assert_eq!(costs.videos.len(), 1);
        assert_eq!(
            costs.videos[0].name.as_deref(),
            Some(project.title.as_str())
        );
        assert_eq!(costs.videos[0].channel.as_deref(), Some("Space Archives"));
        assert_eq!(costs.videos[0].amount, dollars("2"));
        assert!(costs.unpriced.is_empty());
        assert_eq!(app.script(project.id).unwrap().spent, dollars("2"));

        let before = app.costs(month.previous()).unwrap();
        assert_eq!(before.total, Money::ZERO);
        assert!(before.videos.is_empty());
    }

    #[test]
    fn a_model_without_a_rate_counts_as_nothing_and_is_named() {
        let h = Harness::new();
        h.answer(&["Era uma vez uma sonda."]);
        *h.text.usage.lock().unwrap() = TokenUsage {
            input_tokens: 800,
            output_tokens: 2_400,
            cached_input_tokens: 0,
        };
        let app = h.start_with_key();
        let project = project(&app);

        assert_eq!(generate(&app, &project).state(), JobState::Done);

        let costs = app.costs(app.current_month()).unwrap();
        assert_eq!(costs.total, Money::ZERO);
        assert_eq!(
            costs.unpriced,
            vec![(Provider::Claude, "claude-fake".to_owned())]
        );

        // A rate added later prices the calls that had none.
        app.save_rate(
            Provider::Claude,
            "claude",
            bardo_domain::Meter::OutputTokens,
            "10",
        )
        .unwrap();
        app.save_rate(
            Provider::Claude,
            "claude",
            bardo_domain::Meter::InputTokens,
            "0",
        )
        .unwrap();
        let costs = app.costs(app.current_month()).unwrap();
        assert_eq!(costs.total, dollars("0.024"));
        assert!(costs.unpriced.is_empty());
        assert_eq!(app.script(project.id).unwrap().spent, dollars("0.024"));
    }

    #[test]
    fn the_estimate_shows_before_generating_and_learns_from_past_scripts() {
        let h = Harness::new();
        h.answer(&["Era uma vez uma sonda."]);
        let app = h.start_with_key();
        let project = project(&app);

        let first = app.script(project.id).unwrap().estimate;
        assert!(!first.is_partial());
        assert_eq!(first.providers.len(), 1);
        assert!(first.total() > Money::ZERO);

        price_claude(&h, &app);
        generate(&app, &project);
        app.accept_script(project.id).ok();

        // 50,000 output tokens at Opus's $20 per million is $1.
        let learned = app.script(project.id).unwrap().estimate;
        assert!(learned.total() >= dollars("1"), "{learned:?}");
        assert!(learned.total() > first.total());
    }

    #[test]
    fn a_budget_warns_from_80_percent_and_asks_from_100() {
        let h = Harness::new();
        h.answer(&["Draft one.", "Draft two."]);
        let app = h.start_with_key();
        price_claude(&h, &app);
        let project = project(&app);
        generate(&app, &project);

        // $2 spent, and the next script estimated at about $1.
        app.set_budget(Provider::Claude, "10").unwrap();
        let estimate = app.script(project.id).unwrap().estimate;
        assert_eq!(estimate.level(), bardo_domain::BudgetLevel::Under);

        assert!(app.budget_alerts().unwrap().is_empty());

        // The next script would take the budget past 80%: nothing is
        // passed yet, so neither the screen nor the button says more.
        app.set_budget(Provider::Claude, "3.5").unwrap();
        let estimate = app.script(project.id).unwrap().estimate;
        assert_eq!(estimate.level(), bardo_domain::BudgetLevel::Warning);
        assert_eq!(estimate.near_budget().count(), 1);
        assert!(app.budget_alerts().unwrap().is_empty());
        let line = estimate.cost_line(Text::EstimateCost).unwrap();
        assert!(!line.asks && line.crossings.is_empty());

        // $2 of $2.40 is past 80%: the screen says so once (#462), and
        // the script, which would pass the budget, says beside its button
        // that pressing asks.
        app.set_budget(Provider::Claude, "2.4").unwrap();
        let alerts = app.budget_alerts().unwrap();
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].provider, Provider::Claude);
        assert_eq!(alerts[0].level, bardo_domain::BudgetLevel::Warning);
        assert_eq!(
            (alerts[0].spent, alerts[0].budget),
            (dollars("2"), dollars("2.4"))
        );
        assert_eq!(alerts[0].percent, 83);
        let line = app
            .script(project.id)
            .unwrap()
            .estimate
            .cost_line(Text::EstimateCost)
            .unwrap();
        assert!(line.asks);
        assert_eq!(
            line.crossings,
            [crate::Crossing {
                provider: Provider::Claude,
                paid_by: bardo_domain::KeyPayer::App,
                spent: dollars("2"),
                budget: dollars("2.4"),
            }]
        );
        assert!(app.crossing_text(&line.crossings[0]).contains("asks first"));

        // Reached: the screen says it, and the button's one line still
        // says that pressing asks.
        app.set_budget(Provider::Claude, "2").unwrap();
        let alerts = app.budget_alerts().unwrap();
        assert_eq!(alerts[0].level, bardo_domain::BudgetLevel::Reached);
        let line = app
            .script(project.id)
            .unwrap()
            .estimate
            .cost_line(Text::EstimateCost)
            .unwrap();
        assert!(line.says_it_asks());
        assert!(app.cost_line_text(&line).ends_with("asks first"));
        let claude = app.costs(app.current_month()).unwrap().providers[0].clone();
        assert_eq!(claude.level, Some(bardo_domain::BudgetLevel::Reached));
        assert_eq!(claude.percent, Some(100));
        let asked = h.text.requests().len();
        match app.generate_script(project.id, BudgetConsent::Ask) {
            Err(ScriptError::OverBudget(estimate)) => {
                let over: Vec<_> = estimate.over_budget().collect();
                assert_eq!(over.len(), 1);
                assert_eq!(over[0].provider, Provider::Claude);
                assert_eq!(over[0].spent, dollars("2"));
                assert_eq!(over[0].budget, Some(dollars("2")));
            }
            other => panic!("expected the budget question, got {other:?}"),
        }
        assert_eq!(h.text.requests().len(), asked, "nothing ran");

        let id = app
            .generate_script(project.id, BudgetConsent::Confirmed)
            .unwrap();
        assert_eq!(wait_done(&app, id).state(), JobState::Done);
        assert_eq!(app.costs(app.current_month()).unwrap().total, dollars("4"));

        app.remove_budget(Provider::Claude).unwrap();
        let estimate = app.script(project.id).unwrap().estimate;
        assert_eq!(estimate.level(), bardo_domain::BudgetLevel::Under);
    }

    #[test]
    fn a_projects_own_key_pays_its_scripts_and_only_its_budget_stops_them() {
        use bardo_domain::{BudgetLevel, CostRepository as _, KeyPayer};

        const OWN_KEY: &str = "sk-ant-api03-own-project-key-0002";
        let h = Harness::new();
        h.answer(&["Draft one.", "Draft two.", "Draft three."]);
        let mut app = h.start_with_key();
        price_claude(&h, &app);
        let video = project(&app);
        let owner = app
            .project_of_channel(video.channel.expect("a channel's video"))
            .expect("the channel's project");

        // With the app's key: the app pays, as before.
        generate(&app, &video);
        // The project's own key pays from now on, the app's budget aside.
        app.save_project_key(owner, Provider::Claude, OWN_KEY)
            .unwrap();
        app.set_budget(Provider::Claude, "2").unwrap();
        let estimate = app.script(video.id).unwrap().estimate;
        assert_eq!(estimate.level(), BudgetLevel::Under, "{estimate:?}");
        assert_eq!(estimate.providers[0].paid_by, KeyPayer::Project(owner));
        generate(&app, &video);
        assert_eq!(
            *h.text.keys.lock().unwrap(),
            [CLAUDE_KEY, OWN_KEY],
            "the second script was sent with the project's key"
        );
        let paid_by: Vec<_> = app
            .cost_book
            .costs
            .project_costs(video.id)
            .unwrap()
            .into_iter()
            .map(|record| record.paid_by)
            .collect();
        assert!(paid_by.contains(&KeyPayer::App), "{paid_by:?}");
        assert!(paid_by.contains(&KeyPayer::Project(owner)), "{paid_by:?}");

        // The app's $2 budget saw only the app's $2; the project's spend
        // shows apart, against the project's own budget.
        let view = app.costs(app.current_month()).unwrap();
        let claude = &view.providers[0];
        assert_eq!(claude.spent, dollars("4"));
        assert_eq!(claude.project_keys, dollars("2"));
        assert_eq!(claude.level, Some(BudgetLevel::Reached));
        assert_eq!(view.project_keys.len(), 1);
        assert_eq!(view.project_keys[0].spent, dollars("2"));
        assert_eq!(view.project_keys[0].budget, None);
        let month = app.current_month();
        let elsewhere = app
            .costs_for(month, crate::ProjectFilter::NoProject)
            .unwrap();
        assert_eq!(
            elsewhere.project_keys, view.project_keys,
            "the budgets are the profile's under any filter"
        );
        assert_eq!(view.summary().alerts.len(), 1);
        let closest = app.overview().unwrap().closest_budget.unwrap();
        assert_eq!(closest.paid_by, KeyPayer::App);

        // A project budget reached stops the next script as the app's does.
        app.set_project_budget(owner, Provider::Claude, "2")
            .unwrap();
        let asked = h.text.requests().len();
        match app.generate_script(video.id, BudgetConsent::Ask) {
            Err(ScriptError::OverBudget(estimate)) => {
                let over: Vec<_> = estimate.over_budget().collect();
                assert_eq!(over.len(), 1);
                assert_eq!(over[0].paid_by, KeyPayer::Project(owner));
                assert_eq!(over[0].spent, dollars("2"));
                assert_eq!(over[0].budget, Some(dollars("2")));
            }
            other => panic!("expected the budget question, got {other:?}"),
        }
        assert_eq!(h.text.requests().len(), asked, "nothing ran");
        let view = app.costs(app.current_month()).unwrap();
        assert_eq!(view.project_keys[0].level, Some(BudgetLevel::Reached));
        // The page and the navigation count what the notices name.
        assert_eq!(view.summary().alerts.len(), 2);
        assert_eq!(app.budget_alerts().unwrap().len(), 2);

        // Overview names the budget closest to its limit, also before 80%.
        app.set_budget(Provider::Claude, "10").unwrap();
        app.set_project_budget(owner, Provider::Claude, "5")
            .unwrap();
        assert!(app.budget_alerts().unwrap().is_empty());
        let closest = app.overview().unwrap().closest_budget.unwrap();
        assert_eq!(closest.paid_by, KeyPayer::Project(owner));
        assert_eq!((closest.spent, closest.percent), (dollars("2"), 40));
        app.set_budget(Provider::Claude, "2").unwrap();

        // Removing the key removes its budget: the app's key and budget
        // are back, and the app's reached budget asks.
        app.remove_project_key(owner, Provider::Claude).unwrap();
        let estimate = app.script(video.id).unwrap().estimate;
        assert_eq!(estimate.providers[0].paid_by, KeyPayer::App);
        assert_eq!(estimate.level(), BudgetLevel::Reached);
        assert!(app.project_keys(owner)[0].budget.is_none());
    }

    #[test]
    fn a_project_with_its_own_key_writes_scripts_without_the_apps() {
        const OWN_KEY: &str = "sk-ant-api03-own-project-key-0002";
        let h = Harness::new();
        h.answer(&["Draft one."]);
        let mut app = h.start();
        let video = project(&app);
        assert!(matches!(
            app.generate_script(video.id, BudgetConsent::Ask),
            Err(ScriptError::MissingKey(_))
        ));
        let owner = app
            .project_of_channel(video.channel.expect("a channel's video"))
            .expect("the channel's project");
        app.save_project_key(owner, Provider::Claude, OWN_KEY)
            .unwrap();
        generate(&app, &video);
        assert_eq!(*h.text.keys.lock().unwrap(), [OWN_KEY]);
    }

    #[test]
    fn budgets_and_rates_check_what_is_typed() {
        use crate::CostError;
        use bardo_domain::{Meter, MoneyError, RateFieldError};

        let app = Harness::new().start();
        assert!(matches!(
            app.set_budget(Provider::Claude, "ten"),
            Err(CostError::InvalidBudget(MoneyError::Invalid))
        ));
        assert!(matches!(
            app.set_budget(Provider::YouTubeData, "1"),
            Err(CostError::NotPaid(Provider::YouTubeData))
        ));
        app.set_budget(Provider::Gemini, "5").unwrap();
        app.set_budget(Provider::Gemini, "7,50").unwrap();
        let costs = app.costs(app.current_month()).unwrap();
        let gemini = costs
            .providers
            .iter()
            .find(|p| p.provider == Provider::Gemini)
            .unwrap();
        assert_eq!(gemini.budget, Some(dollars("7.50")));
        assert!(costs.providers.iter().all(|p| p.provider.is_paid()));

        assert!(matches!(
            app.save_rate(Provider::Claude, "my model", Meter::InputTokens, "1"),
            Err(CostError::InvalidRate(RateFieldError::ModelHasSpaces))
        ));
        assert!(matches!(
            app.save_rate(Provider::YouTubeData, "", Meter::InputTokens, "1"),
            Err(CostError::InvalidRate(RateFieldError::NotPaid))
        ));

        let opus = bardo_ai::claude::MODEL;
        let row = |app: &Bardo| {
            app.costs(app.current_month())
                .unwrap()
                .rates
                .into_iter()
                .find(|row| row.rate.model == opus && row.rate.meter == Meter::InputTokens)
                .unwrap()
        };
        assert_eq!(row(&app).rate.price, dollars("4"));
        assert!(!row(&app).changed);
        app.save_rate(Provider::Claude, opus, Meter::InputTokens, "5")
            .unwrap();
        let changed = row(&app);
        assert_eq!(
            (changed.rate.price, changed.default),
            (dollars("5"), Some(dollars("4")))
        );
        assert!(changed.changed);
        app.reset_rate(Provider::Claude, opus, Meter::InputTokens)
            .unwrap();
        assert_eq!(row(&app).rate.price, dollars("4"));
        assert!(!row(&app).changed);
    }

    #[test]
    fn a_cancelled_script_job_that_still_stops_keeps_the_script_busy_and_its_answer_is_saved() {
        use crate::testing::arriving;

        let h = Harness::new();
        h.answer(&["Era uma vez uma sonda."]);
        let app = h.start_with_key();
        let project = project(&app);
        let id = arriving::cancelled(&app, &h.text, || {
            app.generate_script(project.id, BudgetConsent::Ask).unwrap()
        });

        // No second request beside the one still out, from the stage or
        // from Jobs.
        assert!(matches!(
            app.generate_script(project.id, BudgetConsent::Ask),
            Err(ScriptError::Busy)
        ));
        arriving::retry_refused(&app, id);

        // The answer arrives whole: it is paid for, replaces nothing, and
        // is the project's script.
        arriving::lands(&app, &h.text, id);
        assert_eq!(
            script(&app, &project).text().as_str(),
            "Era uma vez uma sonda."
        );

        // Run again, the job finds its script: Claude is not asked twice.
        assert_eq!(arriving::retried(&app, id).state(), JobState::Done);
        assert_eq!(h.text.requests().len(), 1);
    }

    #[test]
    fn an_older_script_job_is_not_run_again_beside_a_newer_one_at_work() {
        use crate::testing::arriving;

        let h = Harness::new();
        let app = h.start_with_key();
        let project = project(&app);
        *h.text.failure.lock().unwrap() = Some(ProviderFailure::new(
            ProviderFailureKind::Rejected,
            "not this time",
        ));
        let older = arriving::ended(
            &app,
            app.generate_script(project.id, BudgetConsent::Ask).unwrap(),
        );
        assert_eq!(older.state(), JobState::Failed);
        *h.text.failure.lock().unwrap() = None;

        // A newer job is out, with its request.
        h.answer(&["Era uma vez uma sonda."]);
        h.text.hold();
        let asked = h.text.requests().len();
        let newer = app.generate_script(project.id, BudgetConsent::Ask).unwrap();
        arriving::wait_until("the request left", || h.text.requests().len() > asked);

        arriving::retry_refused(&app, older.id());

        // Once it ended, the older one runs again as before.
        h.text.let_go();
        assert_eq!(arriving::ended(&app, newer).state(), JobState::Done);
        h.answer(&["Outra sonda."]);
        assert_eq!(arriving::retried(&app, older.id()).state(), JobState::Done);
    }
}
