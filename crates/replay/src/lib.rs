//! The QA build's recordings (ADR-0059 point 3, `docs/spec/ai-qa.md`
//! *Providers answered from recordings*).
//!
//! A [`Cassette`] is one recorded exchange with a provider: requests in
//! playing order, each with the fields that decide its answer. A [`Player`]
//! answers Bardo's requests from the cassettes of one folder. A request no
//! cassette expects gets no answer and is written down as unmatched; it
//! never reaches the network.
//!
//! `bardo-ai` and `bardo-banks` use this crate only under their
//! `qa-replay` feature, which no release build turns on:
//! `cargo xtask lint-deps` and `cargo xtask package` check that.

mod capture;
mod cassette;
mod clock;
mod library;
mod log;
mod matching;
mod player;
mod private;
pub mod testing;

pub use capture::{
    Address, Allowance, Came, Capture, Exchange, Overheard, Sent, Stand, Ticket, capture, install,
};
pub use cassette::{Cassette, Cassettes, Expected, Media, Origin, PlayedBy, Step};
pub use clock::{clock_ahead, move_clock};
pub use library::{Library, pack};
pub use log::{Entry, LOG, Outcome, Report, entries, report};
pub use matching::{Request, fits};
pub use player::{Answer, NoAnswer, Player, active};
pub use private::NEVER_SENT;

/// Names the folder a QA build answers from. Without it, a QA build
/// refuses every request.
pub const FOLDER_VARIABLE: &str = "BARDO_QA_CASSETTES";

/// The variable's value that lets a QA build reach the network. It is the
/// capture run's: without a [`Capture`] in front of every request
/// ([`install`]) it reaches nothing.
pub const NETWORK: &str = "network";
