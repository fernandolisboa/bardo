//! What time it is. Everything Bardo keeps or compares a time with reads it
//! here, so the QA build can move the clock of the whole app (due times, a
//! sign-in about to expire, a draft a day old) without waiting for it.

use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

/// How far ahead of the computer's clock Bardo is. Only the QA build sets it.
static AHEAD: OnceLock<fn() -> Duration> = OnceLock::new();

/// The time now.
pub fn now() -> SystemTime {
    SystemTime::now() + clock_ahead()
}

/// How far the QA build moved the clock: nothing in any other.
pub fn clock_ahead() -> Duration {
    AHEAD.get().map_or(Duration::ZERO, |ahead| ahead())
}

/// Whether this is a Bardo whose clock can be moved.
pub fn clock_moves() -> bool {
    AHEAD.get().is_some()
}

/// Reads from `ahead` how far the clock was moved. The first call stands.
pub fn move_clock_by(ahead: fn() -> Duration) {
    let _ = AHEAD.set(ahead);
}
