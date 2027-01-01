//! The help job (#421, docs/spec/ask-bardo.md, "The job"): sends a
//! question to the help model, takes a second look when the first reply
//! asks for one, checks the answer and saves it with the question.
//!
//! Each paid reply is kept in the job's checkpoint from the moment it is
//! paid for and recorded, until the answer is saved: a run picked up after
//! a close, a cancel, or *Try again* after a failed second call goes on
//! from what is kept and never pays for it again (ADR-0036). A run cut
//! short while a request was out does not send it again (ADR-0030). The
//! question is paid with the app's Claude key and recorded under *Help*
//! with no project and no channel: its payload names neither, so the
//! queue runs it for no project. The question's text is never logged.

use std::sync::Arc;
use std::time::SystemTime;

use bardo_domain::{
    ApiKey, Cost, CostPurpose, CostRecordId, GeneratedText, HelpConversationId, HelpModel,
    HelpQuestionId, HelpRepository, JobFailure, JobFailureKind, Money, ProfileId, Progress,
    Provider, SavedHelpQuestion, SecretStore, TextGenerator, TextRequest,
};
use serde::{Deserialize, Serialize};

use crate::costs::{CostBook, PaidCall, PlannedCall};
use crate::help::answer::{HelpAnswer, HelpReply, check_answer};
use crate::help::request::{HelpCall, HelpSent};
use crate::jobs::{JobContext, JobHandler};
use crate::scenes::{id, parse, unexpected};
use crate::{Catalog, Guide};

/// What a help job is given. It names no project and no channel: the
/// question is about Bardo, so the queue runs it for no project and its
/// cost counts under none.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct HelpPayload {
    pub(crate) conversation: String,
    /// The id the question is saved under.
    pub(crate) question: String,
    /// The help model, by its code.
    pub(crate) model: String,
    /// Everything the first call sends, as it was estimated.
    pub(crate) sent: HelpSent,
}

/// A paid reply kept on the job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct KeptReply {
    text: String,
    model: String,
    input_tokens: u64,
    output_tokens: u64,
    /// Its record in Costs.
    cost: String,
}

impl KeptReply {
    fn cost(&self) -> Option<CostRecordId> {
        self.cost.parse::<uuid::Uuid>().ok().map(CostRecordId::from)
    }
}

/// What a help job keeps in its checkpoint: the replies paid for so far,
/// in the order they came (the first call's, then the second's), until
/// the answer is saved.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct HelpKept {
    replies: Vec<KeptReply>,
}

impl HelpKept {
    fn read(cx: &JobContext) -> Self {
        let Some(json) = cx.checkpoint() else {
            return Self::default();
        };
        serde_json::from_str(json).unwrap_or_else(|_| {
            // Its calls would be asked again: say so, with nothing of it.
            tracing::warn!(job = %cx.id(), "a help job's kept replies would not read");
            Self::default()
        })
    }

    /// Saves what is kept, for a run that was told to stop, too. A save
    /// that fails costs at worst the reply it would have kept.
    fn save(&self, cx: &mut JobContext) {
        let json = serde_json::to_string(self).expect("kept replies serialize");
        if let Err(error) = cx.save_checkpoint(json, Progress::ZERO) {
            tracing::warn!(job = %cx.id(), "could not save the replies a help job keeps: {error}");
        }
    }

    /// Keeps only the first `count` replies: those after are of no use.
    fn keep_first(&mut self, count: usize, cx: &mut JobContext) {
        self.replies.truncate(count);
        self.save(cx);
    }
}

/// Runs help jobs.
pub(crate) struct HelpQuestionHandler {
    pub(crate) owner: ProfileId,
    pub(crate) help: Arc<dyn HelpRepository>,
    pub(crate) text: Arc<dyn TextGenerator>,
    pub(crate) secrets: Arc<dyn SecretStore>,
    pub(crate) costs: CostBook,
}

/// The most records of Help a job's own are looked for among: a job makes
/// two calls, and each retry at most two more.
const JOB_RECORDS: usize = 200;

/// The reply did not read as the answer asked for. A kept reply may have
/// been read back, so nobody is named.
fn unusable(why: impl std::fmt::Display) -> JobFailure {
    crate::text_choice::unusable(None, format!("the answer is not usable ({why})"))
}

impl JobHandler for HelpQuestionHandler {
    fn run(&self, payload: &str, cx: &mut JobContext) -> Result<(), JobFailure> {
        let payload: HelpPayload = parse(payload)?;
        // An earlier run may have saved the answer and stopped before the
        // queue recorded the job as done.
        if self
            .help
            .help_question_of_job(cx.id())
            .map_err(unexpected)?
            .is_some()
        {
            HelpKept::default().save(cx);
            return Ok(());
        }
        let language = payload.sent.language;
        let guide = Guide::load(language);
        let mut texts = Catalog::load(language);
        texts.set_who_works(self.costs.text_provider(), self.costs.research_provider());
        let model = HelpModel::from_code_or_default(&payload.model).text_model();
        let mut kept = HelpKept::read(cx);

        let first_sent = &payload.sent;
        let first = match kept.replies.first().cloned() {
            Some(reply) => reply,
            None => {
                let request = first_sent.request(&guide, HelpCall::First);
                match self.ask(TextRequest { model, ..request }, &mut kept, cx)? {
                    Some(reply) => reply,
                    // Stopped before anything was sent.
                    None => return Ok(()),
                }
            }
        };
        let (answer, replies) = match check_answer(&guide, first_sent, HelpCall::First, &first.text)
        {
            Ok(HelpReply::Answer(answer)) => (answer, vec![first]),
            Ok(HelpReply::Look(looked)) => {
                let second_sent = first_sent.with_look(&guide, &texts, looked);
                let second = match kept.replies.get(1).cloned() {
                    Some(reply) => reply,
                    None => {
                        let request = second_sent.request(&guide, HelpCall::Second);
                        match self.ask(TextRequest { model, ..request }, &mut kept, cx)? {
                            Some(reply) => reply,
                            // Stopped before the second call was sent: the
                            // first reply stays kept for *Try again*.
                            None => return Ok(()),
                        }
                    }
                };
                match check_answer(&guide, &second_sent, HelpCall::Second, &second.text) {
                    Ok(HelpReply::Answer(answer)) => (answer, vec![first, second]),
                    // The second call's schema has no look; a reply that
                    // has one anyway is not an answer.
                    Ok(HelpReply::Look(_)) => {
                        kept.keep_first(1, cx);
                        return Err(unusable("a second look after the second look"));
                    }
                    Err(error) => {
                        // *Try again* asks the second call again, and
                        // only it: the first reply stays kept.
                        kept.keep_first(1, cx);
                        return Err(unusable(error.0));
                    }
                }
            }
            Err(error) => {
                kept.keep_first(0, cx);
                return Err(unusable(error.0));
            }
        };
        self.save(&payload, &answer, &replies, cx)?;
        kept.keep_first(0, cx);
        Ok(())
    }
}

impl HelpQuestionHandler {
    /// The app's Claude key: help is never paid with a project's.
    fn key(&self) -> Result<ApiKey, JobFailure> {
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

    /// Sends `request` and waits for its reply, given up as soon as the
    /// job is stopped. The reply is recorded in Costs and kept on the job
    /// before anything is made of it. `None` when the job was told to stop
    /// before anything was sent.
    fn ask(
        &self,
        request: TextRequest,
        kept: &mut HelpKept,
        cx: &mut JobContext,
    ) -> Result<Option<KeptReply>, JobFailure> {
        let key = self.key()?;
        if cx.should_stop() {
            return Ok(None);
        }
        let model = bardo_ai::claude::model_id(request.model);
        let call = PlannedCall::text(CostPurpose::Help, &request).with_model(model);
        let generated = {
            let _paying = self.costs.paying(cx.id(), &call, None, None)?;
            self.text
                .generate_until(&key, &request, &cx.stop())
                .map_err(|failure| {
                    // A refusal, a cut answer or a lost one may be billed.
                    self.costs
                        .record_failed(&failure, &call, Some(cx.id()), None, None);
                    JobFailure::new(
                        failure.kind.into(),
                        crate::text_choice::failed_detail(&failure),
                    )
                })
        }?;
        let reply = self.record(&generated, cx);
        kept.replies.push(reply.clone());
        kept.save(cx);
        Ok(Some(reply))
    }

    /// Records `generated` under *Help*, with no project and no channel.
    fn record(&self, generated: &GeneratedText, cx: &JobContext) -> KeptReply {
        let id = CostRecordId::new();
        let usage = generated.usage.into();
        self.costs.record_as(
            id,
            PaidCall {
                provider: generated.provider,
                model: &generated.model,
                purpose: CostPurpose::Help,
                usage,
                job: Some(cx.id()),
                reported: None,
            },
            None,
            None,
        );
        KeptReply {
            text: generated.text.clone(),
            model: generated.model.clone(),
            input_tokens: generated.usage.input_tokens,
            output_tokens: generated.usage.output_tokens,
            cost: id.to_string(),
        }
    }

    /// Saves the question with its checked answer.
    fn save(
        &self,
        payload: &HelpPayload,
        answer: &HelpAnswer,
        replies: &[KeptReply],
        cx: &JobContext,
    ) -> Result<(), JobFailure> {
        // Every call the job paid for, those that failed included (a
        // refusal, a cut answer, one cut short by a close, an unusable
        // reply asked again): what the answer shows it was billed.
        let records: Vec<_> = self
            .costs
            .costs
            .recent_costs(self.owner, CostPurpose::Help, JOB_RECORDS)
            .map_err(unexpected)?
            .into_iter()
            .filter(|record| record.job == Some(cx.id()))
            .collect();
        // Each priced when it was made.
        let billed = records
            .iter()
            .map(|record| match record.cost {
                Cost::Unpriced => None,
                cost => Some(cost.amount()),
            })
            .try_fold(Money::ZERO, |sum, billed| Some(sum.saturating_add(billed?)));
        let mut costs: Vec<CostRecordId> = records.iter().rev().map(|record| record.id).collect();
        for kept in replies.iter().filter_map(KeptReply::cost) {
            if !costs.contains(&kept) {
                costs.push(kept);
            }
        }
        let model = replies
            .last()
            .map(|reply| reply.model.clone())
            .unwrap_or_default();
        let saved = SavedHelpQuestion {
            id: id::<HelpQuestionId>(&payload.question)?,
            owner: self.owner,
            conversation: id::<HelpConversationId>(&payload.conversation)?,
            question: payload.sent.question.clone(),
            asked_from: payload.sent.asked_from.map(|place| place.code()),
            language: payload.sent.language,
            answer: answer.to_saved(),
            model,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            costs,
            billed,
            job: Some(cx.id()),
            asked_at: SystemTime::now(),
        };
        self.help.save_help_question(&saved).map_err(unexpected)
    }
}

/// How many paid replies `job` keeps: the calls a retry will not pay for
/// again.
pub(crate) fn kept_replies(job: &bardo_domain::Job) -> usize {
    job.checkpoint()
        .and_then(|json| serde_json::from_str::<HelpKept>(json).ok())
        .map_or(0, |kept| kept.replies.len())
}
