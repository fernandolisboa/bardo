//! Ask Bardo's saved questions (#421, docs/spec/ask-bardo.md, "What is
//! kept"): each question with its checked answer, kept per profile in
//! conversations of at most ten questions, the last fifty conversations.
//! Not in the settings file nor in project packages; backups carry them
//! with the database.

use std::fmt;
use std::str::FromStr;
use std::sync::Arc;
use std::time::SystemTime;

use crate::{CostRecordId, JobId, Money, ProfileId, RepositoryError, TextModel, UiLanguage};

uuid_id!(
    /// Identifies a conversation of help questions.
    HelpConversationId
);

uuid_id!(
    /// Identifies one saved help question.
    HelpQuestionId
);

/// How many conversations a profile keeps: saving a question of a new one
/// past this removes the conversations whose last question is oldest.
pub const KEPT_HELP_CONVERSATIONS: usize = 50;

/// Which model answers Ask Bardo (CONTEXT.md, "Help model"): a profile
/// setting, carried by the settings file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum HelpModel {
    /// The quick, cheap model.
    #[default]
    Quick,
    /// The model every other text job uses.
    Main,
}

impl HelpModel {
    pub const ALL: [HelpModel; 2] = [HelpModel::Quick, HelpModel::Main];

    /// Stable code, used in storage and the settings file.
    pub fn code(self) -> &'static str {
        match self {
            HelpModel::Quick => "quick",
            HelpModel::Main => "main",
        }
    }

    /// Reads the stored form; a value this version does not know gives
    /// the default.
    pub fn from_code_or_default(code: &str) -> Self {
        code.parse().unwrap_or_default()
    }

    /// The text port's model it asks.
    pub fn text_model(self) -> TextModel {
        match self {
            HelpModel::Quick => TextModel::Quick,
            HelpModel::Main => TextModel::Main,
        }
    }
}

impl fmt::Display for HelpModel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown help model: {0}")]
pub struct UnknownHelpModel(pub String);

impl FromStr for HelpModel {
    type Err = UnknownHelpModel;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        HelpModel::ALL
            .into_iter()
            .find(|model| model.code() == s)
            .ok_or_else(|| UnknownHelpModel(s.to_owned()))
    }
}

/// A question asked and its checked answer, as saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedHelpQuestion {
    pub id: HelpQuestionId,
    pub owner: ProfileId,
    pub conversation: HelpConversationId,
    /// What was sent: as typed, with saved keys masked.
    pub question: String,
    /// The place it was asked from, by its code.
    pub asked_from: Option<String>,
    pub language: UiLanguage,
    /// The checked answer, in the form `app` writes and reads back.
    pub answer: String,
    /// The model that answered, as the provider named it.
    pub model: String,
    /// Bardo's version when it was answered.
    pub version: String,
    /// Its calls' records in Costs.
    pub costs: Vec<CostRecordId>,
    /// What its calls were billed, priced when they were made; `None`
    /// when a call had no rate.
    pub billed: Option<Money>,
    /// The job that answered it.
    pub job: Option<JobId>,
    pub asked_at: SystemTime,
}

/// A conversation as a list of them shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpConversationSummary {
    pub id: HelpConversationId,
    /// Its first question.
    pub question: String,
    pub language: UiLanguage,
    pub questions: usize,
    /// When its last question was asked.
    pub last_asked: SystemTime,
}

/// Persistence port for saved help questions.
pub trait HelpRepository: Send + Sync {
    /// Saves `question` in its conversation (which it starts, if new),
    /// then keeps only the owner's [`KEPT_HELP_CONVERSATIONS`] most recent
    /// conversations; one that goes takes what its jobs sent and kept with
    /// it. Saving a question of the same id again changes nothing.
    fn save_help_question(&self, question: &SavedHelpQuestion) -> Result<(), RepositoryError>;

    /// The owner's conversations, the most recently asked first.
    fn help_conversations(
        &self,
        owner: ProfileId,
    ) -> Result<Vec<HelpConversationSummary>, RepositoryError>;

    /// A conversation's questions, oldest first; empty when it is gone.
    fn help_conversation(
        &self,
        conversation: HelpConversationId,
    ) -> Result<Vec<SavedHelpQuestion>, RepositoryError>;

    /// The question `job` answered, once saved.
    fn help_question_of_job(
        &self,
        job: JobId,
    ) -> Result<Option<SavedHelpQuestion>, RepositoryError>;

    /// Removes a conversation and its questions, and empties what its
    /// help jobs that ended sent and kept.
    fn delete_help_conversation(
        &self,
        conversation: HelpConversationId,
    ) -> Result<(), RepositoryError>;

    /// Removes every saved question of the owner, and empties what every
    /// help job of theirs that ended sent and kept.
    fn clear_help_questions(&self, owner: ProfileId) -> Result<(), RepositoryError>;
}

impl<T: HelpRepository + ?Sized> HelpRepository for Arc<T> {
    fn save_help_question(&self, question: &SavedHelpQuestion) -> Result<(), RepositoryError> {
        (**self).save_help_question(question)
    }

    fn help_conversations(
        &self,
        owner: ProfileId,
    ) -> Result<Vec<HelpConversationSummary>, RepositoryError> {
        (**self).help_conversations(owner)
    }

    fn help_conversation(
        &self,
        conversation: HelpConversationId,
    ) -> Result<Vec<SavedHelpQuestion>, RepositoryError> {
        (**self).help_conversation(conversation)
    }

    fn help_question_of_job(
        &self,
        job: JobId,
    ) -> Result<Option<SavedHelpQuestion>, RepositoryError> {
        (**self).help_question_of_job(job)
    }

    fn delete_help_conversation(
        &self,
        conversation: HelpConversationId,
    ) -> Result<(), RepositoryError> {
        (**self).delete_help_conversation(conversation)
    }

    fn clear_help_questions(&self, owner: ProfileId) -> Result<(), RepositoryError> {
        (**self).clear_help_questions(owner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_help_model_is_quick_by_default_and_reads_back() {
        assert_eq!(HelpModel::default(), HelpModel::Quick);
        for model in HelpModel::ALL {
            assert_eq!(model.code().parse::<HelpModel>(), Ok(model));
        }
        assert_eq!(HelpModel::from_code_or_default("opus"), HelpModel::Quick);
        assert_eq!(HelpModel::Quick.text_model(), TextModel::Quick);
        assert_eq!(HelpModel::Main.text_model(), TextModel::Main);
    }
}
