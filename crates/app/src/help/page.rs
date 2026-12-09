//! The answer page and *Your questions* (#422, docs/spec/ask-bardo.md,
//! "How a question works", "What is kept"): a conversation as the Guide
//! shows it, the question being answered, and the saved conversations.
//!
//! A saved answer shows again with no call. Its sources are looked up in
//! the guide this version ships: one whose page or section is gone is
//! shown as text. The question being answered, or the one that failed, is
//! the latest help job's; it shows on its conversation's page with *Stop*
//! or with its reason and *Try again*, which goes on from the replies the
//! job keeps.

use bardo_domain::{
    HelpConversationId, JobFailureKind, JobId, JobKind, JobState, RepositoryError, VideoProjectId,
};

use crate::costs::BudgetConsent;
use crate::help::answer::HelpStep;
use crate::help::ask::{HelpAskError, HelpAsked, HelpTurn};
use crate::help::field::AskState;
use crate::help::job::HelpPayload;
use crate::help::request::{HelpSent, MAX_CONVERSATION};
use crate::{AnswerStep, Bardo, GuidePlace};

/// A source of an answer, looked up in the guide of the interface
/// language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpSource {
    /// As saved: `page#section`, or `page` for an introduction.
    pub source: String,
    pub page: String,
    pub section: Option<String>,
    /// *Page › Section* as the guide names them now; `None` when this
    /// version's guide no longer has it, and the source shows as text.
    pub title: Option<String>,
}

/// A saved question with its answer and its sources, as the page shows
/// them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpPageTurn {
    pub turn: HelpTurn,
    pub sources: Vec<HelpSource>,
}

/// How the question being answered stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelpPendingState {
    /// Queued or running: the page offers *Stop*.
    Waiting,
    /// Ended with its reason: the page offers *Try again*. The detail
    /// never holds the question.
    Failed {
        kind: JobFailureKind,
        detail: String,
    },
}

/// The latest question asked, while it has no saved answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpPending {
    pub job: JobId,
    pub conversation: HelpConversationId,
    /// As it was sent: saved keys masked.
    pub question: String,
    pub state: HelpPendingState,
}

/// What the field under the last answer does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowUp {
    /// A follow-up can be typed; whether it can be sent now.
    Open(AskState),
    /// The conversation holds its most questions: *New question*.
    Full,
}

/// A conversation as the Guide's content shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpPage {
    pub conversation: HelpConversationId,
    /// Oldest first.
    pub turns: Vec<HelpPageTurn>,
    /// This conversation's question being answered, or that failed.
    pub pending: Option<HelpPending>,
    pub follow_up: FollowUp,
}

/// A row of *Your questions*.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpListEntry {
    pub conversation: HelpConversationId,
    /// Its first question.
    pub question: String,
    /// How many questions it holds, saved ones only.
    pub questions: usize,
    /// A question of it is being answered.
    pub waiting: bool,
    /// Its latest question failed and can be tried again on its page.
    pub failed: bool,
}

impl Bardo {
    /// What asking `typed` now would send, as a new question or as a
    /// follow-up in `conversation`: the situation as it is, the guide's
    /// excerpts for it, and the conversation's earlier turns.
    pub fn help_draft(
        &self,
        typed: &str,
        asked_from: Option<GuidePlace>,
        video: Option<VideoProjectId>,
        conversation: Option<HelpConversationId>,
    ) -> Result<HelpSent, RepositoryError> {
        let situation = self.help_situation(asked_from, video);
        let earlier = match conversation {
            Some(conversation) => self.help_earlier(conversation)?,
            None => Vec::new(),
        };
        Ok(self.help_sent(self.guide(), typed, &situation, earlier))
    }

    /// *Ask*: sends `typed` as [`Bardo::help_draft`] builds it. The only
    /// call of the Guide that reaches the network.
    pub fn ask_help_typed(
        &self,
        typed: &str,
        asked_from: Option<GuidePlace>,
        video: Option<VideoProjectId>,
        conversation: Option<HelpConversationId>,
        consent: BudgetConsent,
    ) -> Result<HelpAsked, HelpAskError> {
        let sent = self.help_draft(typed, asked_from, video, conversation)?;
        self.ask_help(&sent, conversation, consent)
    }

    /// The question being answered, else the latest one asked if it
    /// failed. A question that was stopped is given up (ADR-0034): the
    /// Jobs panel still lists it. One whose conversation was deleted since
    /// is gone with it.
    pub fn help_pending(&self) -> Option<HelpPending> {
        let job = self.help_job()?;
        debug_assert_eq!(job.kind(), JobKind::HelpQuestion);
        let state = match (job.state(), job.failure()) {
            (JobState::Queued | JobState::Running, _) => HelpPendingState::Waiting,
            (JobState::Failed, failure) => HelpPendingState::Failed {
                kind: failure.map_or(JobFailureKind::Unexpected, |failure| failure.kind),
                detail: failure.map_or_else(String::new, |failure| failure.detail.clone()),
            },
            (JobState::Done | JobState::Cancelled, _) => return None,
        };
        let conversation = Self::help_job_conversation(&job)?;
        let payload: HelpPayload = serde_json::from_str(job.payload()).ok()?;
        Some(HelpPending {
            job: job.id(),
            conversation,
            question: payload.sent.question,
            state,
        })
    }

    /// The conversation as the Guide shows it; `None` when it holds
    /// nothing: it was deleted, or its only question was stopped.
    pub fn help_page(
        &self,
        conversation: HelpConversationId,
    ) -> Result<Option<HelpPage>, RepositoryError> {
        let guide = self.guide();
        let turns: Vec<HelpPageTurn> = self
            .help_conversation(conversation)?
            .into_iter()
            .map(|turn| {
                let sources = turn
                    .answer
                    .iter()
                    .flat_map(|answer| &answer.sources)
                    .map(|source| {
                        let (page, section) = match source.split_once('#') {
                            Some((page, section)) => (page, Some(section)),
                            None => (source.as_str(), None),
                        };
                        let title = guide.page(page).and_then(|found| match section {
                            Some(section) => found
                                .section(section)
                                .map(|section| format!("{} › {}", found.title, section.title)),
                            None => Some(found.title.clone()),
                        });
                        HelpSource {
                            source: source.clone(),
                            page: page.to_owned(),
                            section: section.map(str::to_owned),
                            title,
                        }
                    })
                    .collect();
                HelpPageTurn { turn, sources }
            })
            .collect();
        let pending = self
            .help_pending()
            .filter(|pending| pending.conversation == conversation);
        if turns.is_empty() && pending.is_none() {
            return Ok(None);
        }
        let follow_up = if turns.len() >= MAX_CONVERSATION {
            FollowUp::Full
        } else {
            FollowUp::Open(self.help_ask_state())
        };
        Ok(Some(HelpPage {
            conversation,
            turns,
            pending,
            follow_up,
        }))
    }

    /// The step of a saved answer that `from` names, for its *Show me*.
    pub fn help_step(&self, from: AnswerStep) -> Result<Option<HelpStep>, RepositoryError> {
        Ok(self
            .help_conversation(from.conversation)?
            .into_iter()
            .find(|turn| turn.id == from.question)
            .and_then(|turn| turn.answer)
            .and_then(|answer| answer.steps.into_iter().nth(from.step)))
    }

    /// *Your questions*: the saved conversations, the most recently asked
    /// first, led by a new conversation whose first question is being
    /// answered or failed: its page is where it is stopped or tried again.
    pub fn help_list(&self) -> Result<Vec<HelpListEntry>, RepositoryError> {
        let pending = self.help_pending();
        let (waiting, failed) = match &pending {
            Some(pending) => {
                let waiting = pending.state == HelpPendingState::Waiting;
                (waiting, !waiting)
            }
            None => (false, false),
        };
        let of_pending = |conversation| {
            pending
                .as_ref()
                .is_some_and(|pending| pending.conversation == conversation)
        };
        let mut list: Vec<HelpListEntry> = self
            .help_conversations()?
            .into_iter()
            .map(|summary| HelpListEntry {
                conversation: summary.id,
                question: summary.question,
                questions: summary.questions,
                waiting: waiting && of_pending(summary.id),
                failed: failed && of_pending(summary.id),
            })
            .collect();
        if let Some(pending) = pending
            && !list.iter().any(|entry| entry.conversation == pending.conversation)
        {
            list.insert(
                0,
                HelpListEntry {
                    conversation: pending.conversation,
                    question: pending.question,
                    questions: 0,
                    waiting,
                    failed,
                },
            );
        }
        Ok(list)
    }
}
