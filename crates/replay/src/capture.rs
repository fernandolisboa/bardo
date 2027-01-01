//! The guard in front of the capture run's requests (ADR-0059 point 4,
//! `docs/spec/ai-qa.md` *The capture run*).
//!
//! The capture run pays real providers. Every request it makes passes
//! [`Capture::admit`] first, which lets a paid one leave only when the step
//! at work was given it, once, and writes it down before it goes. Nothing
//! above it (an adapter's retry, a job started again) can send more.
//!
//! - `GET`, `PUT` and `DELETE` cost nothing at any provider Bardo calls:
//!   questions, uploads to a given address, clean-ups. They need a step at
//!   work and no more.
//! - Any other request is **paid** unless the plan names it free, so a call
//!   nobody thought of is refused, not paid for.
//! - The same paid request goes again only when nothing was started: it
//!   never left, or was too many (429), twelve times at most; or the
//!   provider itself said it was unavailable, three times at most.
//!
//! A rehearsal passes the same guard; a [`Stand`] answers in place of the
//! network.

use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::io::Write as _;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

use crate::log::Entry;
use crate::matching::{Parts, Request, fits};
use crate::player::{Answer, NoAnswer};

/// Where a request goes: `POST api.example.com/v1/things`, with the
/// patterns a cassette's path has.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Address(pub String);

impl Address {
    fn is(&self, parts: &Parts) -> bool {
        fits(&self.0, &parts.address(), true)
    }
}

/// How many requests to one address a step may pay for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Allowance {
    pub at: Address,
    pub most: u32,
}

/// Answers in place of the network: a rehearsal's.
pub trait Stand: Send + Sync {
    fn answer(&self, request: &Request<'_>) -> Result<Answer, NoAnswer>;
}

/// One request that left, and what came of it.
#[derive(Debug, Clone)]
pub struct Exchange {
    pub step: String,
    pub paid: bool,
    pub method: String,
    pub host: String,
    pub path: String,
    pub query: Vec<(String, String)>,
    /// The request with its keys cut, as a run's log shows it.
    pub asked: Entry,
    pub came: Came,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Came {
    /// Still on its way.
    Waiting,
    Answer {
        answer: Answer,
        /// Its reader left before the end.
        cut: bool,
    },
    Nothing(String),
}

/// A line of the ledger: written before a paid request leaves. It holds
/// nothing a provider or a person said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    pub step: String,
    pub at: Address,
    pub nth: u32,
}

/// The paid requests one step was given and what it used of them.
#[derive(Debug, Default)]
struct Working {
    step: String,
    allowed: Vec<(Allowance, u32)>,
    /// How often each paid request went, and how often it may in all when
    /// its last answer lets it go again.
    asked: HashMap<u64, (u32, Option<u32>)>,
}

#[derive(Default)]
struct State {
    working: Option<Working>,
    stopped: Option<String>,
    refused: Vec<String>,
    exchanges: Vec<Exchange>,
}

/// The most times one request goes when each time it was one too many or
/// never left: an adapter tries four times, and its job is tried again.
const NOTHING_SENT: u32 = 12;
/// The same when the provider said it was unavailable.
const UNAVAILABLE: u32 = 3;

pub struct Capture {
    free: Vec<Address>,
    ledger: Mutex<File>,
    stand: Option<Box<dyn Stand>>,
    state: Mutex<State>,
}

/// A request that was let through.
#[derive(Debug)]
pub struct Ticket {
    exchange: usize,
    epoch: String,
    /// The paid request it is, and which allowance it used.
    paid: Option<(u64, usize)>,
}

static CAPTURE: OnceLock<Capture> = OnceLock::new();

/// The capture this process runs, if it is a capture run at all.
pub fn capture() -> Option<&'static Capture> {
    CAPTURE.get()
}

/// Makes this process a capture run: from now on every request passes
/// `capture`. Before any adapter is made, which chooses its way out then.
pub fn install(capture: Capture) -> anyhow::Result<&'static Capture> {
    CAPTURE
        .set(capture)
        .map_err(|_| anyhow::anyhow!("a capture is installed already"))?;
    CAPTURE.get().context("the capture just installed")
}

impl Capture {
    /// `free` are the requests that are neither `GET`, `PUT` nor `DELETE`
    /// and still cost nothing; `ledger` a file of its own for what is paid.
    pub fn new(
        free: Vec<Address>,
        ledger: &Path,
        stand: Option<Box<dyn Stand>>,
    ) -> anyhow::Result<Self> {
        let file = OpenOptions::new()
            .create_new(true)
            .append(true)
            .open(ledger)
            .with_context(|| format!("starting {}", ledger.display()))?;
        Ok(Self {
            free,
            ledger: Mutex::new(file),
            stand,
            state: Mutex::default(),
        })
    }

    pub fn stand(&self) -> Option<&dyn Stand> {
        self.stand.as_deref()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts a step with what it may pay for.
    pub fn begin(&self, step: &str, paid: &[Allowance]) {
        let mut state = self.state();
        state.exchanges.clear();
        state.working = Some(Working {
            step: step.to_owned(),
            allowed: paid.iter().map(|one| (one.clone(), 0)).collect(),
            asked: HashMap::new(),
        });
    }

    /// Ends the step: nothing leaves until the next begins. What left
    /// during it, in order.
    pub fn end(&self) -> Vec<Exchange> {
        let mut state = self.state();
        state.working = None;
        std::mem::take(&mut state.exchanges)
    }

    /// No request that may be paid for leaves any more, whatever step
    /// begins.
    pub fn stop(&self, why: &str) {
        self.state().stopped.get_or_insert_with(|| why.to_owned());
    }

    pub fn stopped(&self) -> Option<String> {
        self.state().stopped.clone()
    }

    /// What was refused so far.
    pub fn refused(&self) -> Vec<String> {
        self.state().refused.clone()
    }

    /// How many exchanges the step has so far: a mark to cut them at.
    pub fn so_far(&self) -> usize {
        self.state().exchanges.len()
    }

    /// How many paid requests the step sent.
    pub fn paid_so_far(&self) -> usize {
        let state = self.state();
        state.exchanges.iter().filter(|one| one.paid).count()
    }

    /// Lets `request` leave, or says why it must not.
    pub fn admit(&self, request: &Request<'_>) -> Result<Ticket, String> {
        let parts = Parts::of(request);
        let mut state = self.state();
        let admitted = self.weigh(&mut state, &parts, request);
        match admitted {
            Ok(paid) => {
                let step = state
                    .working
                    .as_ref()
                    .map(|working| working.step.clone())
                    .unwrap_or_default();
                state.exchanges.push(Exchange {
                    step: step.clone(),
                    paid: paid.is_some(),
                    asked: Entry::of(&parts),
                    method: parts.method,
                    host: parts.host,
                    path: parts.path,
                    query: parts.query,
                    came: Came::Waiting,
                });
                Ok(Ticket {
                    exchange: state.exchanges.len() - 1,
                    epoch: step,
                    paid,
                })
            }
            Err(why) => {
                let why = format!("qa-capture: {}: {why}", parts.address());
                state.refused.push(why.clone());
                Err(why)
            }
        }
    }

    fn weigh(
        &self,
        state: &mut State,
        parts: &Parts,
        request: &Request<'_>,
    ) -> Result<Option<(u64, usize)>, String> {
        let stopped = state.stopped.clone();
        let Some(working) = &mut state.working else {
            return Err("no step is at work".into());
        };
        if ["GET", "PUT", "DELETE"].contains(&parts.method.as_str())
            || self.free.iter().any(|free| free.is(parts))
        {
            return Ok(None);
        }
        if let Some(why) = stopped {
            return Err(format!("the run has stopped: {why}"));
        }
        let mut same = DefaultHasher::new();
        (request.method, request.url, request.body).hash(&mut same);
        let same = same.finish();
        match working.asked.get(&same) {
            Some((_, None)) => return Err("this same request was paid for already".into()),
            Some((times, Some(most))) if times >= most => {
                return Err(format!("it went {times} times already"));
            }
            _ => {}
        }
        let step = &working.step;
        let given = working
            .allowed
            .iter_mut()
            .enumerate()
            .filter(|(_, (allowance, _))| allowance.at.is(parts))
            .min_by_key(|(_, (allowance, used))| *used >= allowance.most);
        let Some((index, (allowance, used))) = given else {
            return Err(format!("step {step} was given no such paid request"));
        };
        if *used >= allowance.most {
            return Err(format!(
                "step {step} already made the {} it was given",
                allowance.most
            ));
        }
        // Written down first: a run cut off here has a request too many in
        // its ledger, never one too few.
        let line = Sent {
            step: step.clone(),
            at: allowance.at.clone(),
            nth: *used + 1,
        };
        self.write(&line)
            .map_err(|error| format!("the ledger cannot be written: {error:#}"))?;
        *used += 1;
        let times = working.asked.entry(same).or_insert((0, None));
        *times = (times.0 + 1, None);
        Ok(Some((same, index)))
    }

    fn write(&self, line: &Sent) -> anyhow::Result<()> {
        let mut text = serde_json::to_string(line)?;
        text.push('\n');
        let mut file = self.ledger.lock().unwrap_or_else(PoisonError::into_inner);
        file.write_all(text.as_bytes())?;
        file.sync_data()?;
        Ok(())
    }

    /// The answer to a request that was let through.
    pub fn answered(&self, ticket: &Ticket, answer: Answer, cut: bool) {
        let again = match answer.status {
            429 => Some(NOTHING_SENT),
            // Only in the provider's own words: a gateway in front of it
            // answers the same after passing the request on (ADR-0030).
            503 | 529 if says_an_error(&answer.body) => Some(UNAVAILABLE),
            _ => None,
        };
        self.close(ticket, Came::Answer { answer, cut }, again);
    }

    /// It got none. `never_left` when it certainly did not reach the
    /// provider.
    pub fn unanswered(&self, ticket: &Ticket, why: &str, never_left: bool) {
        self.close(
            ticket,
            Came::Nothing(why.to_owned()),
            never_left.then_some(NOTHING_SENT),
        );
    }

    fn close(&self, ticket: &Ticket, came: Came, again: Option<u32>) {
        let mut state = self.state();
        // An answer read after its step ended belongs to no step.
        if state
            .working
            .as_ref()
            .is_none_or(|working| working.step != ticket.epoch)
        {
            return;
        }
        if let Some(exchange) = state.exchanges.get_mut(ticket.exchange) {
            exchange.came = came;
        }
        if let (Some(_), Some((same, index)), Some(working)) =
            (again, ticket.paid, &mut state.working)
        {
            if let Some(asked) = working.asked.get_mut(&same) {
                asked.1 = again;
            }
            if let Some((_, used)) = working.allowed.get_mut(index) {
                *used = used.saturating_sub(1);
            }
        }
    }
}

/// Whether an answer is a provider's report of an error, not a gateway's
/// page or an empty body.
fn says_an_error(body: &[u8]) -> bool {
    serde_json::from_slice::<serde_json::Value>(body).is_ok_and(|body| {
        // A gateway says `message` alone.
        let says = |field: &str| body.get(field).is_some_and(|said| !said.is_null());
        says("error") || says("detail") || (says("code") && says("message"))
    })
}

/// Reads an answer on its way to an adapter and hands what was read to the
/// capture when the reader is done with it.
pub struct Overheard<R> {
    inner: R,
    capture: &'static Capture,
    ticket: Ticket,
    status: u16,
    headers: Vec<(String, String)>,
    read: Vec<u8>,
    whole: bool,
}

impl<R: std::io::Read> Overheard<R> {
    pub fn new(
        inner: R,
        capture: &'static Capture,
        ticket: Ticket,
        status: u16,
        headers: Vec<(String, String)>,
    ) -> Self {
        Self {
            inner,
            capture,
            ticket,
            status,
            headers,
            read: Vec::new(),
            whole: false,
        }
    }
}

impl<R: std::io::Read> std::io::Read for Overheard<R> {
    fn read(&mut self, to: &mut [u8]) -> std::io::Result<usize> {
        let read = self.inner.read(to)?;
        self.read.extend_from_slice(&to[..read]);
        self.whole |= read == 0 && !to.is_empty();
        Ok(read)
    }
}

impl<R> Drop for Overheard<R> {
    fn drop(&mut self) {
        let answer = Answer {
            status: self.status,
            headers: std::mem::take(&mut self.headers),
            body: std::mem::take(&mut self.read),
        };
        self.capture.answered(&self.ticket, answer, !self.whole);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn capture_at(folder: &Path) -> Capture {
        let free = vec![Address("POST api.example.com/estimate/{any...}".into())];
        Capture::new(free, &folder.join("ledger.jsonl"), None).unwrap()
    }

    fn ask<'a>(method: &'a str, url: &'a str, body: &'a str) -> Request<'a> {
        Request {
            method,
            url,
            headers: &[],
            body: body.as_bytes(),
        }
    }

    fn answer(status: u16) -> Answer {
        Answer {
            status,
            headers: Vec::new(),
            body: Vec::new(),
        }
    }

    const TEXT: &str = "https://api.example.com/v1/messages";

    fn two_texts() -> Vec<Allowance> {
        vec![Allowance {
            at: Address("POST api.example.com/v1/messages".into()),
            most: 2,
        }]
    }

    #[test]
    fn only_what_a_step_was_given_is_paid_for() {
        let folder = tempfile::tempdir().unwrap();
        let capture = capture_at(folder.path());
        let refused = capture.admit(&ask("GET", TEXT, "")).unwrap_err();
        assert!(refused.contains("no step is at work"), "{refused}");
        capture.begin("texts", &two_texts());
        capture.admit(&ask("POST", TEXT, "a")).unwrap();
        capture.admit(&ask("POST", TEXT, "b")).unwrap();
        let refused = capture.admit(&ask("POST", TEXT, "c")).unwrap_err();
        assert!(
            refused.contains("already made the 2 it was given"),
            "{refused}"
        );
        // A call the plan does not know is refused, not paid for.
        let other = ask("POST", "https://api.example.com/v1/videos", "");
        let refused = capture.admit(&other).unwrap_err();
        assert!(refused.contains("no such paid request"), "{refused}");
        // What costs nothing still goes.
        for (method, url) in [
            ("GET", "https://cdn.example.com/clip.mp4"),
            ("PUT", "https://bucket.example.com/a"),
            ("POST", "https://api.example.com/estimate/a/b"),
        ] {
            capture.admit(&ask(method, url, "")).unwrap();
        }
        assert_eq!(capture.end().len(), 5);
        capture.admit(&ask("GET", TEXT, "")).unwrap_err();
        let ledger = std::fs::read_to_string(folder.path().join("ledger.jsonl")).unwrap();
        assert_eq!(ledger.lines().count(), 2, "{ledger}");
        assert!(ledger.starts_with(r#"{"step":"texts","at":"POST api.example.com/v1/messages""#));
    }

    #[test]
    fn a_paid_request_is_never_repeated_once_it_may_have_been_done() {
        let folder = tempfile::tempdir().unwrap();
        let capture = capture_at(folder.path());
        capture.begin("texts", &two_texts());
        let lost = capture.admit(&ask("POST", TEXT, "a")).unwrap();
        capture.unanswered(&lost, "the time ran out", false);
        let refused = capture.admit(&ask("POST", TEXT, "a")).unwrap_err();
        assert!(refused.contains("paid for already"), "{refused}");
        // A failed answer may have been billed as well.
        let failed = capture.admit(&ask("POST", TEXT, "b")).unwrap();
        capture.answered(&failed, answer(500), false);
        capture.admit(&ask("POST", TEXT, "b")).unwrap_err();
    }

    #[test]
    fn a_provider_that_is_unavailable_is_asked_again_in_its_own_words_alone() {
        let folder = tempfile::tempdir().unwrap();
        let capture = capture_at(folder.path());
        capture.begin("texts", &two_texts());
        for _ in 0..UNAVAILABLE {
            let ticket = capture.admit(&ask("POST", TEXT, "a")).unwrap();
            let body = br#"{"error":{"type":"overloaded_error"}}"#.to_vec();
            let answer = Answer {
                body,
                ..answer(529)
            };
            capture.answered(&ticket, answer, false);
        }
        capture.admit(&ask("POST", TEXT, "a")).unwrap_err();
        // A gateway's page may come after the work was passed on.
        let ticket = capture.admit(&ask("POST", TEXT, "b")).unwrap();
        let page = Answer {
            body: br#"{"message":"Service Unavailable"}"#.to_vec(),
            ..answer(503)
        };
        capture.answered(&ticket, page, false);
        let refused = capture.admit(&ask("POST", TEXT, "b")).unwrap_err();
        assert!(refused.contains("paid for already"), "{refused}");
    }

    #[test]
    fn a_busy_provider_is_asked_again_a_few_times() {
        let folder = tempfile::tempdir().unwrap();
        let capture = capture_at(folder.path());
        capture.begin("texts", &two_texts());
        for _ in 0..NOTHING_SENT {
            let ticket = capture.admit(&ask("POST", TEXT, "a")).unwrap();
            capture.answered(&ticket, answer(429), false);
        }
        let refused = capture.admit(&ask("POST", TEXT, "a")).unwrap_err();
        assert!(refused.contains("12 times"), "{refused}");
        // Nothing was billed, so both texts may still be asked for.
        capture.admit(&ask("POST", TEXT, "b")).unwrap();
        capture.admit(&ask("POST", TEXT, "c")).unwrap();
        capture.admit(&ask("POST", TEXT, "d")).unwrap_err();
    }

    #[test]
    fn a_stopped_run_pays_for_nothing_more_in_any_step() {
        let folder = tempfile::tempdir().unwrap();
        let capture = capture_at(folder.path());
        capture.begin("texts", &two_texts());
        capture.stop("US$ 67 are spent");
        capture.stop("a later reason");
        capture.begin("again", &two_texts());
        let refused = capture.admit(&ask("POST", TEXT, "a")).unwrap_err();
        assert!(refused.contains("US$ 67 are spent"), "{refused}");
        // A clip already paid for can still be fetched.
        capture.admit(&ask("GET", TEXT, "")).unwrap();
        assert_eq!(capture.refused().len(), 1);
    }

    #[test]
    fn an_answer_after_its_step_is_nobodys() {
        let folder = tempfile::tempdir().unwrap();
        let capture = capture_at(folder.path());
        capture.begin("one", &two_texts());
        let late = capture.admit(&ask("POST", TEXT, "a")).unwrap();
        capture.end();
        capture.begin("two", &two_texts());
        capture.admit(&ask("POST", TEXT, "b")).unwrap();
        capture.answered(&late, answer(200), false);
        assert_eq!(capture.end()[0].came, Came::Waiting);
    }

    #[test]
    fn a_ledger_that_exists_is_not_written_over() {
        let folder = tempfile::tempdir().unwrap();
        let _first = capture_at(folder.path());
        assert!(Capture::new(Vec::new(), &folder.path().join("ledger.jsonl"), None).is_err());
    }
}
