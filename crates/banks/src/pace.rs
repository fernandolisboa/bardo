//! Keeps a bank's requests apart, so a search stays within the rate its
//! terms allow, and remembers a limit the bank answered with.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use bardo_domain::BankError;

pub(crate) struct Pace {
    gap: Duration,
    state: Mutex<PaceState>,
}

struct PaceState {
    last: Option<Instant>,
    /// Until when the bank said it is limited.
    limited_until: Option<Instant>,
}

impl Pace {
    /// At most `per_minute` requests a minute.
    pub(crate) fn per_minute(per_minute: u32) -> Self {
        Self {
            gap: Duration::from_millis(60_000 / u64::from(per_minute.max(1))),
            state: Mutex::new(PaceState {
                last: None,
                limited_until: None,
            }),
        }
    }

    /// Waits for the next request's turn, or fails at once while the bank
    /// said its limit is reached.
    pub(crate) fn wait(&self) -> Result<(), BankError> {
        let mut state = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let now = Instant::now();
        if let Some(until) = state.limited_until {
            if until > now {
                return Err(BankError::Limit {
                    wait: Some(until - now),
                });
            }
            state.limited_until = None;
        }
        if let Some(last) = state.last {
            let next = last + self.gap;
            if next > now {
                std::thread::sleep(next - now);
            }
        }
        state.last = Some(Instant::now());
        Ok(())
    }

    /// Notes what an answer says about the limit.
    pub(crate) fn note<T>(&self, result: &Result<T, BankError>) {
        if let Err(BankError::Limit { wait }) = result {
            let mut state = self
                .state
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let wait = wait.unwrap_or(Duration::from_secs(60));
            state.limited_until = Instant::now()
                .checked_add(wait)
                .or_else(|| Instant::now().checked_add(Duration::from_secs(60 * 60)));
        }
    }
}
