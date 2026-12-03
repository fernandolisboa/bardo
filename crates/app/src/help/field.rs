//! The Guide's field (#422, docs/spec/ask-bardo.md, "How a question
//! works"): what it lists for what is typed, which row the keyboard is on
//! and what Enter does there.
//!
//! Typing ranks the guide on the computer and sends nothing. The rows are
//! a saved answer to the same question, when there is one, then the *Ask
//! Bardo* row with its model and the most the question can cost, then the
//! guide's matching sections. Enter alone never asks: until the arrows
//! move, the keyboard rests on the saved answer or the first section, and
//! the *Ask Bardo* row is reached only with the arrows, a click or
//! Ctrl+Enter. Whatever is typed afterwards puts the keyboard back to
//! rest.

use std::time::SystemTime;

use bardo_domain::{HelpConversationId, HelpModel, Money, Provider, VideoProjectId};

use crate::jobs::Work;
use crate::{Bardo, GuideHit, GuidePlace, KeyState, Step};

/// Whether the *Ask Bardo* row can send now, or why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskState {
    Ready,
    /// The app has no Claude key; a project's own key is not used for
    /// help. The row links to Settings › API keys.
    MissingKey,
    /// A question is being answered: one help job runs at a time.
    Busy,
}

/// The *Ask Bardo* row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AskRow {
    pub model: HelpModel,
    /// The most the question can cost; `None` when the model has no rate
    /// or the estimate could not be made.
    pub bound: Option<Money>,
    pub state: AskState,
}

/// A saved answer to the question typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedRow {
    pub conversation: HelpConversationId,
    /// As it was asked.
    pub question: String,
    pub asked_at: SystemTime,
}

/// One row under the field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldRow {
    Saved(SavedRow),
    Ask(AskRow),
    Hit(GuideHit),
}

/// A row by what it is, so the keyboard stays on it when the rows around
/// it change (a saved answer appears, the sections are ranked again).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKey {
    Saved,
    Ask,
    /// A matching section, by its place among them.
    Hit(usize),
}

/// Where the keyboard is among the rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FieldHighlight {
    /// The arrows have not moved since the text last changed: Enter takes
    /// the row at rest, which is never *Ask Bardo*.
    #[default]
    Resting,
    On(RowKey),
}

/// What a row does when it is picked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldPick {
    /// Opens the guide at a section, or at a page's top.
    Open {
        page: String,
        section: Option<String>,
    },
    /// Shows a saved answer again, with no call.
    Saved(HelpConversationId),
    /// Sends the question: the only paid pick.
    Ask,
    /// Settings › API keys, where the app's Claude key is added.
    AddKey,
}

/// What the Guide's field lists for what is typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HelpField {
    pub rows: Vec<FieldRow>,
}

impl HelpField {
    /// The rows of `saved`, `ask` and `hits`, in the order they list.
    pub fn new(saved: Option<SavedRow>, ask: Option<AskRow>, hits: Vec<GuideHit>) -> Self {
        let rows = saved
            .map(FieldRow::Saved)
            .into_iter()
            .chain(ask.map(FieldRow::Ask))
            .chain(hits.into_iter().map(FieldRow::Hit))
            .collect();
        Self { rows }
    }

    /// Each row's key, in order.
    pub fn keys(&self) -> Vec<RowKey> {
        let mut hit = 0;
        self.rows
            .iter()
            .map(|row| match row {
                FieldRow::Saved(_) => RowKey::Saved,
                FieldRow::Ask(_) => RowKey::Ask,
                FieldRow::Hit(_) => {
                    hit += 1;
                    RowKey::Hit(hit - 1)
                }
            })
            .collect()
    }

    /// The row Enter takes while the arrows have not moved: the saved
    /// answer, else the first matching section. Never *Ask Bardo*, so with
    /// nothing else listed Enter does nothing.
    pub fn resting(&self) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| !matches!(row, FieldRow::Ask(_)))
    }

    /// The row the keyboard is on. A highlight on a row that is gone
    /// (a saved answer deleted, fewer sections) goes back to rest.
    pub fn row(&self, highlight: FieldHighlight) -> Option<usize> {
        match highlight {
            FieldHighlight::Resting => self.resting(),
            FieldHighlight::On(key) => self
                .keys()
                .iter()
                .position(|row| *row == key)
                .or_else(|| self.resting()),
        }
    }

    /// ↑ or ↓ from `highlight`: the row above or below, staying at either
    /// end. With no row at rest (only *Ask Bardo* is listed), either arrow
    /// moves onto it.
    pub fn step(&self, highlight: FieldHighlight, step: Step) -> FieldHighlight {
        let keys = self.keys();
        if keys.is_empty() {
            return FieldHighlight::Resting;
        }
        let to = match self.row(highlight) {
            Some(at) => match step {
                Step::Previous => at.saturating_sub(1),
                Step::Next => (at + 1).min(keys.len() - 1),
            },
            None => 0,
        };
        FieldHighlight::On(keys[to])
    }

    /// What picking row `at` does: a click on it, or Enter with the
    /// keyboard on it. A row that cannot be used now does nothing.
    pub fn pick(&self, at: usize) -> Option<FieldPick> {
        match self.rows.get(at)? {
            FieldRow::Saved(saved) => Some(FieldPick::Saved(saved.conversation)),
            FieldRow::Ask(ask) => match ask.state {
                AskState::Ready => Some(FieldPick::Ask),
                AskState::MissingKey => Some(FieldPick::AddKey),
                AskState::Busy => None,
            },
            FieldRow::Hit(hit) => Some(FieldPick::Open {
                page: hit.page.clone(),
                section: hit.section.clone(),
            }),
        }
    }

    /// Enter: the row the keyboard is on. At rest that is never *Ask
    /// Bardo*.
    pub fn enter(&self, highlight: FieldHighlight) -> Option<FieldPick> {
        self.pick(self.row(highlight)?)
    }

    /// Ctrl+Enter: asks, wherever the keyboard is, when the row can send.
    pub fn ctrl_enter(&self) -> Option<FieldPick> {
        self.rows.iter().find_map(|row| match row {
            FieldRow::Ask(ask) if ask.state == AskState::Ready => Some(FieldPick::Ask),
            _ => None,
        })
    }

    /// The *Ask Bardo* row, when it is listed.
    pub fn ask(&self) -> Option<AskRow> {
        self.rows.iter().find_map(|row| match row {
            FieldRow::Ask(ask) => Some(*ask),
            _ => None,
        })
    }
}

impl Bardo {
    /// Whether a question can be sent now: the app's Claude key and no
    /// help job at work.
    pub fn help_ask_state(&self) -> AskState {
        if self.key_state_for(None, Provider::Claude) == KeyState::NotSet {
            AskState::MissingKey
        } else if self.work_busy(&Work::Help) {
            AskState::Busy
        } else {
            AskState::Ready
        }
    }

    /// The *Ask Bardo* row for `typed`, as a new question or as a
    /// follow-up in `conversation`: the model and the bound of the request
    /// that asking now would send. Nothing is sent to make it.
    pub fn help_ask_row(
        &self,
        typed: &str,
        asked_from: Option<GuidePlace>,
        video: Option<VideoProjectId>,
        conversation: Option<HelpConversationId>,
    ) -> AskRow {
        let bound = self
            .help_draft(typed, asked_from, video, conversation)
            .and_then(|sent| self.help_bound(&sent))
            .unwrap_or_else(|error| {
                tracing::warn!("could not estimate a help question: {error}");
                None
            });
        AskRow {
            model: self.help_model(),
            bound,
            state: self.help_ask_state(),
        }
    }

    /// The most a question can cost, as the *Ask Bardo* row says it.
    pub fn help_bound_text(&self, bound: Option<Money>) -> String {
        self.catalog.help_bound(bound)
    }

    /// What the Guide's field lists for `typed`, asked from `asked_from`
    /// with `video` open: nothing for an empty field. Runs on the
    /// computer; nothing is sent.
    pub fn help_field(
        &self,
        typed: &str,
        asked_from: Option<GuidePlace>,
        video: Option<VideoProjectId>,
    ) -> HelpField {
        if typed.trim().is_empty() {
            return HelpField::default();
        }
        let saved = self
            .saved_help_answer(typed)
            .unwrap_or_else(|error| {
                tracing::warn!("could not look for a saved help answer: {error}");
                None
            })
            .map(|turn| SavedRow {
                conversation: turn.conversation,
                question: turn.question,
                asked_at: turn.asked_at,
            });
        let ask = self.help_ask_row(typed, asked_from, video, None);
        HelpField::new(saved, Some(ask), self.guide().ranked(typed, asked_from))
    }
}
