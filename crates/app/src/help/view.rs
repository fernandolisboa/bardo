//! What the Guide shows of Ask Bardo (#422, docs/spec/ask-bardo.md,
//! "Where it shows"): the rows under the field and what the keyboard does
//! over them, the *Ask Bardo* row's offer, and the answer page.
//!
//! Enter never pays. The *Ask Bardo* row is never the row Enter picks
//! before the arrows move: the user asks with Ctrl+Enter, a click on the
//! row, or the arrows onto it and Enter ([`AskCursor`]). Typing builds
//! nothing that reaches the network: the help job, which only *Ask*
//! starts, is the one code that does.

use std::time::SystemTime;

use bardo_domain::{
    HelpConversationId, HelpModel, HelpQuestionId, JobFailureKind, JobId, JobKind, JobState, Money,
    Provider, RepositoryError, UiLanguage,
};

use crate::help::answer::{AnswerKind, HelpPointer};
use crate::help::ask::HelpTurn;
use crate::help::job::HelpPayload;
use crate::help::request::{HelpSent, MAX_CONVERSATION};
use crate::jobs::Work;
use crate::{Bardo, Guide, KeyState, Step};

/// A row under the Guide's field while something is typed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskRow {
    /// A saved answer to the same question: shown again, with no call.
    Saved,
    /// *Ask Bardo*: the paid row.
    Ask,
    /// A ranked section of the guide, by its place in the results.
    Hit(usize),
}

/// The rows under the field, in order: the saved answer, the *Ask Bardo*
/// row, the guide's sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AskRows {
    pub saved: bool,
    /// Something is typed: the *Ask Bardo* row shows, whatever its state.
    pub ask: bool,
    pub hits: usize,
}

impl AskRows {
    pub fn rows(self) -> Vec<AskRow> {
        let mut rows = Vec::with_capacity(self.len());
        if self.saved {
            rows.push(AskRow::Saved);
        }
        if self.ask {
            rows.push(AskRow::Ask);
        }
        rows.extend((0..self.hits).map(AskRow::Hit));
        rows
    }

    pub fn len(self) -> usize {
        usize::from(self.saved) + usize::from(self.ask) + self.hits
    }

    pub fn is_empty(self) -> bool {
        self.len() == 0
    }

    pub fn get(self, at: usize) -> Option<AskRow> {
        self.rows().get(at).copied()
    }

    /// Where `row` is listed.
    pub fn position(self, row: AskRow) -> Option<usize> {
        self.rows().iter().position(|known| *known == row)
    }

    /// The row Enter picks before the arrows move: the best section, else
    /// the saved answer. Never the *Ask Bardo* row.
    pub fn first(self) -> Option<usize> {
        if self.hits > 0 {
            self.position(AskRow::Hit(0))
        } else if self.saved {
            self.position(AskRow::Saved)
        } else {
            None
        }
    }
}

/// What the keyboard or a click asks of the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskPick {
    /// Open a section of the guide.
    Hit(usize),
    /// Show the saved answer again.
    Saved,
    /// Send the question: paid.
    Ask,
    Nothing,
}

impl From<AskRow> for AskPick {
    fn from(row: AskRow) -> Self {
        match row {
            AskRow::Saved => AskPick::Saved,
            AskRow::Ask => AskPick::Ask,
            AskRow::Hit(hit) => AskPick::Hit(hit),
        }
    }
}

/// The highlighted row under the field. Until the arrows (or a click)
/// move it, it is [`AskRows::first`]; typing puts it back there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AskCursor {
    moved_to: Option<AskRow>,
}

impl AskCursor {
    /// Something was typed or cleared: the highlight goes back to the
    /// first section.
    pub fn typed(&mut self) {
        self.moved_to = None;
    }

    /// The highlighted row's position, if any.
    pub fn highlight(self, rows: AskRows) -> Option<usize> {
        self.moved_to
            .and_then(|row| rows.position(row))
            .or_else(|| rows.first())
    }

    /// ↑ or ↓: moves through every row, the *Ask Bardo* row among them.
    pub fn step(&mut self, rows: AskRows, step: Step) {
        let shown: Vec<usize> = (0..rows.len()).collect();
        let to = crate::step_selection(&shown, self.highlight(rows), step);
        self.moved_to = to.and_then(|to| rows.get(to));
    }

    /// Puts the highlight on `row`, as a click does.
    pub fn put(&mut self, row: AskRow) {
        self.moved_to = Some(row);
    }

    /// Enter: what the highlighted row does. The *Ask Bardo* row only once
    /// the arrows or a click put the highlight on it.
    pub fn enter(self, rows: AskRows) -> AskPick {
        self.highlight(rows)
            .and_then(|at| rows.get(at))
            .map_or(AskPick::Nothing, AskPick::from)
    }

    /// Ctrl+Enter: asks, wherever the highlight is.
    pub fn ctrl_enter(self, rows: AskRows) -> AskPick {
        if rows.ask {
            AskPick::Ask
        } else {
            AskPick::Nothing
        }
    }
}

/// Whether the *Ask Bardo* row can send now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskState {
    Ready,
    /// The app has no Claude key; a project's own key is not used for
    /// help. The row links to Settings › Keys and plans.
    NoKey,
    /// Another question is being answered.
    Busy,
}

/// What the *Ask Bardo* row shows: the model, the most the question can
/// cost, and whether it can be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AskOffer {
    pub model: HelpModel,
    /// `None` when the model has no rate.
    pub bound: Option<Money>,
    pub state: AskState,
}

/// One step of an answer, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepView {
    /// Plain text with `**bold**` names.
    pub text: String,
    /// *Show me*; `None` shows the step as text (it had no pointer, or
    /// its place or anchor is gone after an update).
    pub pointer: Option<HelpPointer>,
}

/// A source under an answer: a link into the guide while the section
/// exists, else its code as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceView {
    /// `page#section`, as the answer named it.
    pub source: String,
    /// "Page › Section", in the answer's language; the code when gone.
    pub title: String,
    /// The page and the section to open; `None` when the guide no longer
    /// has it.
    pub link: Option<(String, Option<String>)>,
}

/// A saved question and its answer, as the page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnView {
    pub id: HelpQuestionId,
    pub question: String,
    pub language: UiLanguage,
    /// `None` when this version cannot read the saved answer.
    pub kind: Option<AnswerKind>,
    /// The lead.
    pub reply: String,
    pub steps: Vec<StepView>,
    pub sources: Vec<SourceView>,
    /// No source confirms the answer.
    pub unconfirmed: bool,
    /// It named something the guide does not.
    pub unknown_names: bool,
    pub model: String,
    pub billed: Option<Money>,
    pub asked_at: SystemTime,
    /// Answered by another version of Bardo: *Ask again*.
    pub older_version: bool,
    /// The answer as text, for *Copy*.
    pub text: String,
}

/// A question sent and not saved yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTurn {
    pub job: JobId,
    pub question: String,
    pub state: PendingState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingState {
    /// Queued or being answered: *Stop*.
    Waiting,
    /// Stopped by the user: *Try again*.
    Stopped,
    /// Ended with its reason: *Try again*.
    Failed(JobFailureKind),
}

/// What the field under an answer offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowUp {
    /// A follow-up can be asked, with its own price.
    Open,
    /// The conversation's question is still being answered.
    Waiting,
    /// The conversation holds its most questions: *New question*.
    Full,
}

/// A conversation as the Guide's answer page shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HelpPage {
    pub conversation: HelpConversationId,
    /// Oldest first.
    pub turns: Vec<TurnView>,
    pub pending: Option<PendingTurn>,
    pub follow_up: FollowUp,
}

/// What can be done on the answer page, in the order the keyboard goes
/// through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnswerAction {
    /// A step's *Show me*, by turn and step.
    ShowMe { turn: usize, step: usize },
    /// A source's link into the guide, by turn and source.
    Source { turn: usize, source: usize },
    /// *Ask again*: an answer from another version of Bardo.
    AskAgain { turn: usize },
    /// *Copy* a turn's answer as text.
    Copy { turn: usize },
    /// *Stop* the question being answered.
    Stop,
    /// *Try again* a failed or stopped question.
    TryAgain,
    /// The follow-up field.
    FollowUp,
    /// *New question*, once the conversation is full.
    NewQuestion,
    /// *Delete* the conversation.
    Delete,
    /// *Clear my questions*, beside the page.
    Clear,
}

impl HelpPage {
    /// Nothing saved and nothing pending: deleted, or never asked.
    pub fn is_empty(&self) -> bool {
        self.turns.is_empty() && self.pending.is_none()
    }

    /// Everything the page offers, each reachable from the keyboard, in
    /// reading order: a turn's *Show me*, sources, *Ask again* and *Copy*;
    /// the pending question's *Stop* or *Try again*; the follow-up field
    /// or *New question*; *Delete*; *Clear my questions*. A step or a source that is gone is
    /// text, and is not among them.
    pub fn actions(&self) -> Vec<AnswerAction> {
        let mut actions = Vec::new();
        for (turn, view) in self.turns.iter().enumerate() {
            for (step, shown) in view.steps.iter().enumerate() {
                if shown.pointer.is_some() {
                    actions.push(AnswerAction::ShowMe { turn, step });
                }
            }
            for (source, shown) in view.sources.iter().enumerate() {
                if shown.link.is_some() {
                    actions.push(AnswerAction::Source { turn, source });
                }
            }
            if view.older_version {
                actions.push(AnswerAction::AskAgain { turn });
            }
            if view.kind.is_some() {
                actions.push(AnswerAction::Copy { turn });
            }
        }
        match self.pending.as_ref().map(|pending| pending.state) {
            Some(PendingState::Waiting) => actions.push(AnswerAction::Stop),
            Some(PendingState::Stopped | PendingState::Failed(_)) => {
                actions.push(AnswerAction::TryAgain);
            }
            None => {}
        }
        match self.follow_up {
            FollowUp::Open => actions.push(AnswerAction::FollowUp),
            FollowUp::Full => actions.push(AnswerAction::NewQuestion),
            FollowUp::Waiting => {}
        }
        if !self.turns.is_empty() {
            actions.push(AnswerAction::Delete);
        }
        actions.push(AnswerAction::Clear);
        actions
    }
}

/// Why a conversation could not be deleted.
#[derive(Debug, thiserror::Error)]
pub enum HelpDeleteError {
    /// One of its questions is being answered: it would be saved again.
    #[error("a question is being answered")]
    Busy,
    #[error(transparent)]
    Repository(#[from] RepositoryError),
}

/// The step's pointer when its place and anchor are known, else none.
fn step_view(step: &crate::help::HelpStep) -> StepView {
    StepView {
        text: step.text.clone(),
        pointer: step.pointer,
    }
}

pub(super) fn source_view(guide: &Guide, source: &str) -> SourceView {
    match guide.excerpt(source) {
        Some(unit) => SourceView {
            source: source.to_owned(),
            title: match &unit.section_title {
                Some(section) => format!("{} › {section}", unit.page_title),
                None => unit.page_title.clone(),
            },
            link: Some((unit.page.clone(), unit.section.clone())),
        },
        None => SourceView {
            source: source.to_owned(),
            title: source.to_owned(),
            link: None,
        },
    }
}

impl TurnView {
    fn of(turn: HelpTurn, guide: &Guide) -> Self {
        let (kind, reply, steps, sources, unconfirmed, unknown_names, text) = match &turn.answer {
            Some(answer) => (
                Some(answer.kind),
                answer.reply.clone(),
                answer.steps.iter().map(step_view).collect(),
                answer
                    .sources
                    .iter()
                    .map(|source| source_view(guide, source))
                    .collect(),
                answer.unconfirmed,
                answer.unknown_names,
                answer.as_text().replace("**", ""),
            ),
            None => (
                None,
                String::new(),
                Vec::new(),
                Vec::new(),
                false,
                false,
                String::new(),
            ),
        };
        Self {
            id: turn.id,
            question: turn.question,
            language: turn.language,
            kind,
            reply,
            steps,
            sources,
            unconfirmed,
            unknown_names,
            model: turn.model,
            billed: turn.billed,
            asked_at: turn.asked_at,
            older_version: turn.older_version || turn.answer.is_none(),
            text,
        }
    }
}

impl Bardo {
    /// Whether a help question is being answered: *Ask* waits.
    pub fn help_busy(&self) -> bool {
        self.work_busy(&Work::Help)
    }

    /// What the *Ask Bardo* row shows for `sent`. Builds nothing that is
    /// sent: the bound is counted from the request on the computer.
    pub fn ask_offer(&self, sent: &HelpSent) -> AskOffer {
        let state = if self.key_state_for(None, Provider::Claude) == KeyState::NotSet {
            AskState::NoKey
        } else if self.help_busy() {
            AskState::Busy
        } else {
            AskState::Ready
        };
        AskOffer {
            model: self.profile.help_model,
            bound: self.help_bound(sent).ok().flatten(),
            state,
        }
    }

    /// The help jobs, newest first, with the conversation each answers.
    fn help_jobs(&self) -> Vec<(bardo_domain::Job, HelpPayload)> {
        self.jobs()
            .into_iter()
            .rev()
            .filter(|job| job.kind() == JobKind::HelpQuestion)
            .filter_map(|job| {
                let payload = serde_json::from_str::<HelpPayload>(job.payload()).ok()?;
                Some((job, payload))
            })
            .collect()
    }

    /// The conversation's question that is sent and not saved: the latest
    /// help job of the conversation, unless its answer is saved.
    fn help_pending(
        &self,
        conversation: HelpConversationId,
    ) -> Result<Option<PendingTurn>, RepositoryError> {
        let code = conversation.to_string();
        let Some((job, payload)) = self
            .help_jobs()
            .into_iter()
            .find(|(_, payload)| payload.conversation == code)
        else {
            return Ok(None);
        };
        if job.state() == JobState::Done || self.help.help_question_of_job(job.id())?.is_some() {
            return Ok(None);
        }
        let state = match job.state() {
            JobState::Queued | JobState::Running => PendingState::Waiting,
            JobState::Cancelled => PendingState::Stopped,
            JobState::Failed => PendingState::Failed(
                job.failure()
                    .map_or(JobFailureKind::Unexpected, |failure| failure.kind),
            ),
            JobState::Done => return Ok(None),
        };
        Ok(Some(PendingTurn {
            job: job.id(),
            question: payload.sent.question,
            state,
        }))
    }

    /// The conversation as the answer page shows it. A saved answer shows
    /// in the language it was written in: its sources are that guide's.
    pub fn help_page(&self, conversation: HelpConversationId) -> Result<HelpPage, RepositoryError> {
        let turns = self.help_conversation(conversation)?;
        let language = turns
            .last()
            .map_or(self.profile.ui_language, |turn| turn.language);
        let guide = if self.guide.language() == language {
            std::borrow::Cow::Borrowed(&self.guide)
        } else {
            std::borrow::Cow::Owned(Guide::load(language))
        };
        let turns: Vec<TurnView> = turns
            .into_iter()
            .map(|turn| TurnView::of(turn, &guide))
            .collect();
        let pending = self.help_pending(conversation)?;
        let asked = turns.len() + usize::from(pending.is_some());
        let follow_up = if pending
            .as_ref()
            .is_some_and(|pending| pending.state == PendingState::Waiting)
        {
            FollowUp::Waiting
        } else if asked >= MAX_CONVERSATION {
            FollowUp::Full
        } else {
            FollowUp::Open
        };
        Ok(HelpPage {
            conversation,
            turns,
            pending,
            follow_up,
        })
    }

    /// Whether a question of `conversation` (any, with `None`) is being
    /// answered.
    pub(crate) fn help_answering(&self, conversation: Option<HelpConversationId>) -> bool {
        let code = conversation.map(|conversation| conversation.to_string());
        self.help_jobs().iter().any(|(job, payload)| {
            self.at_work(job)
                && code
                    .as_ref()
                    .is_none_or(|code| *code == payload.conversation)
        })
    }
}
