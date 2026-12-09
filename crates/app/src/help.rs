//! Ask Bardo's answer layer (issue #420, ADR-0054): the situation, the
//! request a help question sends, what Bardo checks of the answer, and the
//! computed estimate (#420); the help job that sends the request and keeps
//! the replies, and the saved questions (#421); what the Guide shows of
//! them (#422): its field's rows, the answer page and *Your questions*.
//! Nothing drawn here.
//!
//! A question goes like this:
//!
//! 1. the window passes the place asked from and the open video, and
//!    [`Bardo::help_situation`] builds the [`Situation`];
//! 2. [`Bardo::help_question`] masks saved keys in what was typed, and
//!    [`HelpSent::new`] chooses what is sent: the excerpts, the places, the
//!    earlier turns;
//! 3. [`HelpEstimate::of`] counts the most the question can cost, before
//!    anything is sent;
//! 4. [`HelpSent::request`] builds the first call; [`check_answer`] reads
//!    its reply: an answer to show, or a second look, whose sections
//!    [`HelpSent::with_look`] adds for the second and last call.

mod answer;
mod ask;
mod estimate;
mod field;
mod job;
mod page;
mod request;
mod situation;

pub use answer::{
    AnswerKind, HelpAnswer, HelpAnswerError, HelpPointer, HelpReply, HelpStep, check_answer,
};
pub use ask::{HelpAskError, HelpAsked, HelpRemoveError, HelpTurn};
pub use estimate::{
    HelpEstimate, QUICK_MODEL_RATE_RISES_AT, output_limit, request_tokens, tokens_of,
};
pub use field::{
    AskRow, AskState, FieldHighlight, FieldPick, FieldRow, HelpField, RowKey, SavedRow,
};
pub(crate) use job::HelpQuestionHandler;
pub use page::{
    FollowUp, HelpListEntry, HelpPage, HelpPageTurn, HelpPending, HelpPendingState, HelpSource,
};
pub use request::{
    ANSWER_TOKENS, EarlierTurn, HelpCall, HelpSent, MAX_ANSWER_TEXT_CHARS, MAX_CONVERSATION,
    MAX_LOOK_SECTIONS, MAX_LOOK_WORDS, MAX_QUESTION_CHARS, MAX_REPLY_CHARS, MAX_STEP_CHARS,
    MAX_STEPS, SentPlace, guide_map, help_schema,
};
pub use situation::{
    LibraryFacts, MAX_FAILED_JOBS, MAX_NAME_CHARS, NetworkFact, ProjectFacts, Situation,
    SwitcherState, VideoFacts,
};

#[cfg(test)]
mod guide_tests;
#[cfg(test)]
mod job_tests;
#[cfg(test)]
mod tests;
