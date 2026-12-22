//! The browser's DevTools protocol over two pipes: JSON messages ended by a
//! zero byte, several tabs on the one connection. No port is opened for
//! another program to find. Every call has a deadline and ends
//! at once on a cancel or when the browser is gone.

use std::collections::HashMap;
use std::io::{BufRead as _, BufReader, Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine as _;
use serde_json::{Value, json};

/// The address a page is served at. It exists nowhere but here.
pub const PAGE: &str = "https://scene.invalid/";

/// How often a call that waits looks at whether to stop.
const POLL: Duration = Duration::from_millis(20);

/// How long after a refusal the end of the page's process, or of the whole
/// browser, may still be heard of. A refusal ends the filming, so the wait
/// costs only an attempt that already failed.
const LAST_WORDS: Duration = Duration::from_secs(2);

/// Set to end every call: the user cancelled.
pub type Stop = AtomicBool;

/// Why a call brought nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CallError {
    #[error("cancelled")]
    Stopped,
    #[error("{0}: no answer in time")]
    NoAnswer(&'static str),
    #[error("the browser ended")]
    Gone,
    #[error("the page's process ended")]
    PageGone,
    #[error("{method}: {message}")]
    Refused {
        method: &'static str,
        message: String,
    },
}

/// What a tab hears of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    Loaded,
    Crashed,
}

/// The page a tab gets when it asks for [`PAGE`].
struct Served {
    body: String,
    headers: Value,
}

struct Listening {
    events: Sender<Event>,
    page: Option<Served>,
}

struct Shared {
    next: AtomicU64,
    gone: AtomicBool,
    out: Mutex<Option<Sender<String>>>,
    waiting: Mutex<HashMap<u64, Sender<Value>>>,
    tabs: Mutex<HashMap<String, Listening>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    fn send(&self, session: Option<&str>, method: &str, params: Value) -> u64 {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        self.post(id, session, method, params);
        id
    }

    fn post(&self, id: u64, session: Option<&str>, method: &str, params: Value) {
        let mut message = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            message["sessionId"] = session.into();
        }
        if let Some(out) = &*lock(&self.out) {
            let _ = out.send(message.to_string());
        }
    }

    fn hang_up(&self) {
        self.gone.store(true, Ordering::Release);
        lock(&self.out).take();
        lock(&self.waiting).clear();
    }

    /// A message from the browser: an answer, or something that happened
    /// in a tab. A request is answered here, on the reading thread, so a
    /// page is held whatever Bardo is waiting for.
    fn heard(&self, mut message: Value) {
        if let Some(id) = message["id"].as_u64() {
            if let Some(waiting) = lock(&self.waiting).remove(&id) {
                let _ = waiting.send(message);
            }
            return;
        }
        let Some(session) = message["sessionId"].as_str().map(str::to_owned) else {
            return;
        };
        let event = match message["method"].as_str() {
            Some("Page.loadEventFired") => Event::Loaded,
            Some("Inspector.targetCrashed") => Event::Crashed,
            Some("Fetch.requestPaused") => {
                self.asked(&session, message["params"].take());
                return;
            }
            _ => return,
        };
        if let Some(tab) = lock(&self.tabs).get(&session) {
            let _ = tab.events.send(event);
        }
    }

    /// A request of a page: its own address is answered with the page,
    /// Bardo's fonts are data of the page itself, and every other is
    /// refused.
    fn asked(&self, session: &str, mut params: Value) {
        let request = params["requestId"].take();
        let address = params["request"]["url"].as_str().unwrap_or_default();
        if address.starts_with("data:") {
            let answer = json!({ "requestId": request });
            self.send(Some(session), "Fetch.continueRequest", answer);
            return;
        }
        if address == PAGE
            && let Some(page) = lock(&self.tabs).get(session).and_then(|t| t.page.as_ref())
        {
            let answer = json!({
                "requestId": request,
                "responseCode": 200,
                "responseHeaders": page.headers,
                "body": page.body,
            });
            self.send(Some(session), "Fetch.fulfillRequest", answer);
            return;
        }
        let answer = json!({ "requestId": request, "errorReason": "BlockedByClient" });
        self.send(Some(session), "Fetch.failRequest", answer);
    }
}

/// Hangs up a [`Wire`] from elsewhere.
pub struct Line(Arc<Shared>);

impl Line {
    pub fn hang_up(&self) {
        self.0.hang_up();
    }
}

/// The connection to one browser.
pub struct Wire {
    shared: Arc<Shared>,
}

impl Wire {
    /// Speaks to the browser that reads `to_browser` and writes
    /// `from_browser`.
    pub fn open(
        mut to_browser: impl Write + Send + 'static,
        from_browser: impl Read + Send + 'static,
    ) -> Wire {
        let (out, messages) = channel::<String>();
        let shared = Arc::new(Shared {
            next: AtomicU64::new(1),
            gone: AtomicBool::new(false),
            out: Mutex::new(Some(out)),
            waiting: Mutex::default(),
            tabs: Mutex::default(),
        });
        // On threads of their own: a browser that stopped reading or
        // writing holds them, never a call.
        thread::spawn(move || {
            for message in messages {
                let mut bytes = message.into_bytes();
                bytes.push(0);
                if to_browser.write_all(&bytes).is_err() || to_browser.flush().is_err() {
                    break;
                }
            }
        });
        let hearing = Arc::clone(&shared);
        thread::spawn(move || {
            let mut from_browser = BufReader::with_capacity(1 << 20, from_browser);
            let mut message = Vec::new();
            loop {
                message.clear();
                match from_browser.read_until(0, &mut message) {
                    Ok(0) | Err(_) => break,
                    Ok(_) => {}
                }
                if message.last() == Some(&0) {
                    message.pop();
                }
                if let Ok(message) = serde_json::from_slice(&message) {
                    hearing.heard(message);
                }
            }
            hearing.hang_up();
        });
        Wire { shared }
    }

    /// Ends every call under way and every later one.
    pub fn hang_up(&self) {
        self.shared.hang_up();
    }

    /// What ends the calls from another thread.
    pub fn line(&self) -> Line {
        Line(Arc::clone(&self.shared))
    }

    pub fn call(
        &self,
        session: Option<&str>,
        method: &'static str,
        params: Value,
        patience: Duration,
        stop: &Stop,
    ) -> Result<Value, CallError> {
        let (answered, answer) = channel();
        let id = self.shared.next.fetch_add(1, Ordering::Relaxed);
        lock(&self.shared.waiting).insert(id, answered);
        self.shared.post(id, session, method, params);
        // Looked at after the call is among those a hang-up ends.
        if self.shared.gone.load(Ordering::Acquire) {
            return Err(CallError::Gone);
        }
        let mut answer = match self.wait(&answer, patience, stop) {
            Ok(answer) => answer,
            Err(why) => {
                lock(&self.shared.waiting).remove(&id);
                return Err(why.unwrap_or(CallError::NoAnswer(method)));
            }
        };
        if let Some(error) = answer.get("error") {
            let message = error["message"].as_str().unwrap_or("refused").to_owned();
            return Err(CallError::Refused { method, message });
        }
        Ok(answer["result"].take())
    }

    /// The next thing on `from`, or why not: `None` once `patience` ran
    /// out.
    fn wait<T>(
        &self,
        from: &Receiver<T>,
        patience: Duration,
        stop: &Stop,
    ) -> Result<T, Option<CallError>> {
        let until = Instant::now() + patience;
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(Some(CallError::Stopped));
            }
            let left = until.saturating_duration_since(Instant::now());
            match from.recv_timeout(left.min(POLL)) {
                Ok(thing) => return Ok(thing),
                Err(RecvTimeoutError::Disconnected) => return Err(Some(CallError::Gone)),
                Err(RecvTimeoutError::Timeout) if left.is_zero() => return Err(None),
                Err(RecvTimeoutError::Timeout) if self.shared.gone.load(Ordering::Acquire) => {
                    return Err(Some(CallError::Gone));
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// A new tab in a window of its own, so that none is behind another.
    pub fn tab(&self, patience: Duration, stop: &Stop) -> Result<Tab<'_>, CallError> {
        let made = self.call(
            None,
            "Target.createTarget",
            json!({ "url": "about:blank", "newWindow": true }),
            patience,
            stop,
        )?;
        let attached = self.call(
            None,
            "Target.attachToTarget",
            json!({ "targetId": made["targetId"], "flatten": true }),
            patience,
            stop,
        )?;
        let session = attached["sessionId"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let (events, happened) = channel();
        lock(&self.shared.tabs).insert(session.clone(), Listening { events, page: None });
        let tab = Tab {
            wire: self,
            session,
            happened,
        };
        tab.call("Inspector.enable", json!({}), patience, stop)?;
        Ok(tab)
    }
}

/// One tab, driven from one thread at a time.
pub struct Tab<'a> {
    wire: &'a Wire,
    session: String,
    happened: Receiver<Event>,
}

impl Tab<'_> {
    pub fn call(
        &self,
        method: &'static str,
        params: Value,
        patience: Duration,
        stop: &Stop,
    ) -> Result<Value, CallError> {
        self.wire
            .call(Some(&self.session), method, params, patience, stop)
            .map_err(|error| self.cause(error, stop))
    }

    /// What is behind a call that failed. A browser whose processes end one
    /// after the other refuses the picture under way first, and says only
    /// then that the page's process ended, or ends itself.
    fn cause(&self, error: CallError, stop: &Stop) -> CallError {
        let patience = match error {
            CallError::Refused { .. } => LAST_WORDS,
            CallError::NoAnswer(_) => Duration::ZERO,
            _ => return error,
        };
        let until = Instant::now() + patience;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.wire.wait(&self.happened, left, stop) {
                Ok(Event::Loaded) => {}
                Ok(Event::Crashed) => return CallError::PageGone,
                Err(why) => return why.unwrap_or(error),
            }
        }
    }

    /// What `script` gives, run by Bardo beside the page. The page's own
    /// scripts stay off.
    pub fn eval(&self, script: &str, patience: Duration, stop: &Stop) -> Result<Value, CallError> {
        const METHOD: &str = "Runtime.evaluate";
        let mut answer = self.call(
            METHOD,
            json!({ "expression": script, "awaitPromise": true, "returnByValue": true }),
            patience,
            stop,
        )?;
        if let Some(problem) = answer.get("exceptionDetails") {
            return Err(CallError::Refused {
                method: METHOD,
                message: problem["exception"]["description"]
                    .as_str()
                    .or(problem["text"].as_str())
                    .unwrap_or("an exception")
                    .to_owned(),
            });
        }
        Ok(answer["result"]["value"].take())
    }

    /// Answers [`PAGE`] with `html` from now on.
    pub fn serve(&self, html: &str, headers: &[(&str, &str)]) {
        let headers = headers
            .iter()
            .map(|(name, value)| json!({ "name": name, "value": value }))
            .collect();
        if let Some(tab) = lock(&self.wire.shared.tabs).get_mut(&self.session) {
            tab.page = Some(Served {
                body: base64::engine::general_purpose::STANDARD.encode(html),
                headers,
            });
        }
    }

    /// Forgets what happened so far, so the next wait is for a new page.
    pub fn forget(&self) {
        while self.happened.try_recv().is_ok() {}
    }

    /// Waits until the page has loaded.
    pub fn loaded(&self, patience: Duration, stop: &Stop) -> Result<(), CallError> {
        match self.wire.wait(&self.happened, patience, stop) {
            Ok(Event::Loaded) => Ok(()),
            Ok(Event::Crashed) => Err(CallError::PageGone),
            Err(why) => Err(why.unwrap_or(CallError::NoAnswer("Page.loadEventFired"))),
        }
    }

    /// Whether the page's process ended.
    #[cfg(test)]
    pub fn crashed(&self) -> bool {
        std::iter::from_fn(|| self.happened.try_recv().ok()).any(|event| event == Event::Crashed)
    }

    /// Closes the tab; nothing waits for it.
    pub fn close(self) {
        self.wire
            .shared
            .send(Some(&self.session), "Page.close", json!({}));
    }
}

impl Drop for Tab<'_> {
    fn drop(&mut self) {
        // Kept while requests may still come: with no page to give, each
        // is refused.
        if let Some(tab) = lock(&self.wire.shared.tabs).get_mut(&self.session) {
            tab.page = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How a call fails in a tab of a browser that refuses it, says `then`
    /// and, when it `ends`, is gone.
    fn refused(then: &'static str, ends: bool) -> CallError {
        let (from_bardo, to_browser) = std::io::pipe().unwrap();
        let (from_browser, mut to_bardo) = std::io::pipe().unwrap();
        let wire = Wire::open(to_browser, from_browser);
        thread::scope(|threads| {
            // Lets go of its end when the wire does.
            threads.spawn(move || {
                for asked in BufReader::new(from_bardo).split(0) {
                    let asked: Value = serde_json::from_slice(&asked.unwrap()).unwrap();
                    let id = &asked["id"];
                    if asked["method"] != "Page.captureScreenshot" {
                        let result = json!({ "targetId": "t", "sessionId": "s" });
                        write!(to_bardo, "{}\0", json!({ "id": id, "result": result })).unwrap();
                        continue;
                    }
                    let error = json!({ "message": "Unable to capture screenshot" });
                    write!(to_bardo, "{}\0", json!({ "id": id, "error": error })).unwrap();
                    thread::sleep(Duration::from_millis(100));
                    write!(to_bardo, "{then}").unwrap();
                    if ends {
                        return;
                    }
                }
            });
            let (patience, stop) = (Duration::from_secs(20), Stop::new(false));
            let answer = wire
                .tab(patience, &stop)
                .and_then(|tab| tab.call("Page.captureScreenshot", json!({}), patience, &stop));
            // Before anything can fail here, or the other thread never ends.
            wire.hang_up();
            answer.unwrap_err()
        })
    }

    #[test]
    fn a_picture_refused_by_a_browser_that_is_ending_tells_of_the_end() {
        assert_eq!(refused("", true), CallError::Gone);
        assert_eq!(
            refused(
                "{\"method\":\"Inspector.targetCrashed\",\"sessionId\":\"s\"}\0",
                false
            ),
            CallError::PageGone
        );
        assert!(matches!(refused("", false), CallError::Refused { .. }));
    }
}
