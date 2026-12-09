//! Ask Bardo's use cases (#421) for the Guide (#422): the estimate, asking
//! and following up, the saved conversations, and a saved answer to the
//! same question, which costs nothing.

use std::time::SystemTime;

use bardo_domain::{
    CostPurpose, HelpConversationId, HelpConversationSummary, HelpQuestionId, Job, JobId, JobKind,
    Money, Provider, RepositoryError, SavedHelpQuestion, UiLanguage,
};

use crate::costs::{BudgetConsent, PlannedCall, SpendEstimate};
use crate::guide::fold;
use crate::help::answer::HelpAnswer;
use crate::help::estimate::HelpEstimate;
use crate::help::job::{HelpPayload, kept_replies};
use crate::help::request::{EarlierTurn, HelpSent, MAX_CONVERSATION};
use crate::jobs::Work;
use crate::scenes::to_json;
use crate::{Bardo, Catalog, Guide, KeyState};

/// Why a question was not sent.
#[derive(Debug, thiserror::Error)]
pub enum HelpAskError {
    /// Nothing was typed.
    #[error("the question is empty")]
    Empty,
    /// The app has no Claude key: a project's own key is not used for
    /// help.
    #[error("no Claude key is saved for the app")]
    MissingKey,
    /// Another question is being answered.
    #[error("a question is being answered")]
    Busy,
    /// The conversation holds its most questions: a new one starts.
    #[error("the conversation is full")]
    ConversationFull,
    /// The question would pass Claude's budget: the screen asks first.
    #[error("over budget")]
    OverBudget(SpendEstimate),
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// Why saved questions were not removed.
#[derive(Debug, thiserror::Error)]
pub enum HelpRemoveError {
    /// A question of what would be removed is being answered: its answer
    /// would be saved into what was just removed.
    #[error("a question is being answered")]
    Answering,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// A question sent: its job, and the conversation it is saved in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpAsked {
    pub job: JobId,
    pub conversation: HelpConversationId,
}

/// A saved question with its answer, as the Guide shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpTurn {
    pub id: HelpQuestionId,
    pub conversation: HelpConversationId,
    pub question: String,
    /// The place it was asked from, by its code.
    pub asked_from: Option<String>,
    pub language: UiLanguage,
    /// `None` when this version cannot read it.
    pub answer: Option<HelpAnswer>,
    /// The model that answered, as the provider named it.
    pub model: String,
    /// What it was billed; `None` when a call had no rate.
    pub billed: Option<Money>,
    pub asked_at: SystemTime,
    /// Answered by another version of Bardo: the Guide says so and offers
    /// *Ask again*.
    pub older_version: bool,
}

impl HelpTurn {
    fn of(saved: SavedHelpQuestion) -> Self {
        Self {
            id: saved.id,
            conversation: saved.conversation,
            answer: HelpAnswer::from_saved(&saved.answer).ok(),
            older_version: saved.version != env!("CARGO_PKG_VERSION"),
            question: saved.question,
            asked_from: saved.asked_from,
            language: saved.language,
            model: saved.model,
            billed: saved.billed,
            asked_at: saved.asked_at,
        }
    }

    /// The turn as a follow-up sends it.
    fn earlier(&self) -> EarlierTurn {
        let (answer, sources) = match &self.answer {
            Some(answer) => (answer.as_text(), answer.sources.clone()),
            None => (String::new(), Vec::new()),
        };
        EarlierTurn {
            question: self.question.clone(),
            answer,
            sources,
        }
    }
}

/// Folded for comparing questions: lower case, no accents, one space
/// between words.
fn folded(text: &str) -> String {
    let folded: String = fold(text).into_iter().collect();
    folded.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Bardo {
    /// The guide in `language`: the loaded one when it is that language.
    fn guide_in(&self, language: UiLanguage) -> std::borrow::Cow<'_, Guide> {
        if self.guide.language() == language {
            std::borrow::Cow::Borrowed(&self.guide)
        } else {
            std::borrow::Cow::Owned(Guide::load(language))
        }
    }

    /// What `sent` can use, counted from the requests it sends.
    pub fn help_estimate(&self, sent: &HelpSent) -> HelpEstimate {
        let guide = self.guide_in(sent.language);
        if self.catalog.language() == sent.language {
            HelpEstimate::of(&guide, &self.catalog, sent)
        } else {
            HelpEstimate::of(&guide, &Catalog::load(sent.language), sent)
        }
    }

    /// The model id the help model asks.
    fn help_model_id(&self) -> &'static str {
        bardo_ai::claude::model_id(self.profile.help_model.text_model())
    }

    /// The most `sent` can cost with the help model: what the *Ask Bardo*
    /// row shows and the budget is checked against. `None` when the model
    /// has no rate.
    pub fn help_bound(&self, sent: &HelpSent) -> Result<Option<Money>, RepositoryError> {
        let rates = self.cost_book.rates()?;
        Ok(self.help_estimate(sent).bound(&rates, self.help_model_id()))
    }

    /// The calls of a question at their largest, the first `skip` left
    /// out (those a retry does not pay again).
    fn help_calls(&self, estimate: HelpEstimate, model: &str, skip: usize) -> Vec<PlannedCall> {
        [estimate.first, estimate.second]
            .into_iter()
            .skip(skip)
            .map(|most| {
                PlannedCall::new(Provider::Claude, CostPurpose::Help, 1)
                    .with_model(model)
                    .with_ceiling(most)
            })
            .collect()
    }

    /// Sends `sent` (built by [`Bardo::help_sent`], with the earlier
    /// turns of `conversation` for a follow-up): a help job answers it
    /// and saves it in `conversation`, or a new one. It is paid with the
    /// app's Claude key, whatever project is open; past the app's Claude
    /// budget it needs `consent`.
    pub fn ask_help(
        &self,
        sent: &HelpSent,
        conversation: Option<HelpConversationId>,
        consent: BudgetConsent,
    ) -> Result<HelpAsked, HelpAskError> {
        if sent.question.trim().is_empty() {
            return Err(HelpAskError::Empty);
        }
        if self.key_state_for(None, Provider::Claude) == KeyState::NotSet {
            return Err(HelpAskError::MissingKey);
        }
        if self.work_busy(&Work::Help) {
            return Err(HelpAskError::Busy);
        }
        let conversation = match conversation {
            Some(conversation) => {
                if self.help.help_conversation(conversation)?.len() >= MAX_CONVERSATION {
                    return Err(HelpAskError::ConversationFull);
                }
                conversation
            }
            None => HelpConversationId::new(),
        };
        let model = self.help_model_id();
        let calls = self.help_calls(self.help_estimate(sent), model, 0);
        if let Err(estimate) = self.check_budget_for(None, &calls, consent)? {
            return Err(HelpAskError::OverBudget(estimate));
        }
        let payload = HelpPayload {
            conversation: conversation.to_string(),
            question: HelpQuestionId::new().to_string(),
            model: self.profile.help_model.code().to_owned(),
            sent: sent.clone(),
        };
        let job = Job::new(self.profile.id, JobKind::HelpQuestion, to_json(&payload));
        let job = self.jobs.enqueue(job)?;
        Ok(HelpAsked { job, conversation })
    }

    /// What a help job still has to pay for when it is tried again: both
    /// calls, or only the second when the first reply is kept.
    pub(crate) fn help_calls_left(&self, job: &Job) -> Option<Vec<PlannedCall>> {
        if job.kind() != JobKind::HelpQuestion {
            return None;
        }
        let payload: HelpPayload = serde_json::from_str(job.payload()).ok()?;
        let model = bardo_ai::claude::model_id(
            bardo_domain::HelpModel::from_code_or_default(&payload.model).text_model(),
        );
        let estimate = self.help_estimate(&payload.sent);
        Some(self.help_calls(estimate, model, kept_replies(job)))
    }

    /// The help job the Guide shows: the one at work (the latest, or an
    /// older one queued again from Jobs), else the latest that ended.
    pub fn help_job(&self) -> Option<Job> {
        let mut jobs = self.jobs();
        jobs.retain(|job| job.kind() == JobKind::HelpQuestion);
        let at_work = jobs.iter().rposition(|job| self.at_work(job));
        match at_work {
            Some(at) => Some(jobs.swap_remove(at)),
            None => jobs.pop(),
        }
    }

    /// The conversation a help job's answer is saved in; `None` once the
    /// job forgot what it sent.
    pub(crate) fn help_job_conversation(job: &Job) -> Option<HelpConversationId> {
        let payload: HelpPayload = serde_json::from_str(job.payload()).ok()?;
        payload
            .conversation
            .parse::<uuid::Uuid>()
            .ok()
            .map(HelpConversationId::from)
    }

    /// The question `job` answered, once saved.
    pub fn help_answer_of_job(&self, job: JobId) -> Result<Option<HelpTurn>, RepositoryError> {
        Ok(self.help.help_question_of_job(job)?.map(HelpTurn::of))
    }

    /// The saved conversations, the most recently asked first.
    pub fn help_conversations(&self) -> Result<Vec<HelpConversationSummary>, RepositoryError> {
        self.help.help_conversations(self.profile.id)
    }

    /// A conversation's questions and answers, oldest first.
    pub fn help_conversation(
        &self,
        conversation: HelpConversationId,
    ) -> Result<Vec<HelpTurn>, RepositoryError> {
        Ok(self
            .help
            .help_conversation(conversation)?
            .into_iter()
            .map(HelpTurn::of)
            .collect())
    }

    /// The turns a follow-up in `conversation` sends, oldest first.
    pub fn help_earlier(
        &self,
        conversation: HelpConversationId,
    ) -> Result<Vec<EarlierTurn>, RepositoryError> {
        Ok(self
            .help_conversation(conversation)?
            .iter()
            .map(HelpTurn::earlier)
            .collect())
    }

    /// The latest saved answer to the question `typed`, in the interface
    /// language: shown again without a call.
    pub fn saved_help_answer(&self, typed: &str) -> Result<Option<HelpTurn>, RepositoryError> {
        let question = folded(&self.help_question(typed));
        if question.is_empty() {
            return Ok(None);
        }
        let language = self.profile.ui_language;
        let mut found: Option<SavedHelpQuestion> = None;
        for summary in self.help.help_conversations(self.profile.id)? {
            for saved in self.help.help_conversation(summary.id)? {
                if saved.language == language
                    && folded(&saved.question) == question
                    && found
                        .as_ref()
                        .is_none_or(|found| found.asked_at < saved.asked_at)
                {
                    found = Some(saved);
                }
            }
        }
        Ok(found.map(HelpTurn::of))
    }

    /// *Delete*: removes a conversation, its questions and what the jobs
    /// that answered them sent and kept. Not while one of its questions
    /// is being answered.
    pub fn delete_help_conversation(
        &self,
        conversation: HelpConversationId,
    ) -> Result<(), HelpRemoveError> {
        let answering = self.jobs().iter().any(|job| {
            job.kind() == JobKind::HelpQuestion
                && self.at_work(job)
                && Self::help_job_conversation(job) == Some(conversation)
        });
        if answering {
            return Err(HelpRemoveError::Answering);
        }
        self.help.delete_help_conversation(conversation)?;
        self.jobs.reread();
        Ok(())
    }

    /// *Clear my questions*: removes every saved question, and what the
    /// jobs that answered them, failed or were stopped sent and kept. Not
    /// while a question is being answered.
    pub fn clear_help_questions(&self) -> Result<(), HelpRemoveError> {
        if self.work_busy(&Work::Help) {
            return Err(HelpRemoveError::Answering);
        }
        self.help.clear_help_questions(self.profile.id)?;
        self.jobs.reread();
        Ok(())
    }
}
