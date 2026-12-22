//! The one-shot loopback callback (ADR-0008): a listener on `127.0.0.1` at
//! a random port (or the one port a network registers, X) and the
//! network's callback path, which takes exactly one browser request
//! carrying the expected `state` and then closes.
//!
//! Plain `std::net`, no unsafe code: the listener is polled so a timeout or
//! a cancel from the app ends the wait.

use std::io::{ErrorKind, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use bardo_domain::{
    ConsentAnswer, ConsentCallback, ConsentError, ConsentPages, ConsentReceiver, SecretText,
};

use crate::oauth::same_secret;

/// How often a waiting callback checks for a request, a timeout or a
/// cancel.
const POLL: Duration = Duration::from_millis(50);
/// A browser sends its request at once; anything slower is not one.
const READ_TIMEOUT: Duration = Duration::from_secs(5);
/// Request lines and headers a browser sends fit far below this.
const MAX_HEAD_BYTES: usize = 16 * 1024;

/// Opens callbacks on the loopback interface.
#[derive(Debug, Default, Clone, Copy)]
pub struct LoopbackReceiver;

impl ConsentReceiver for LoopbackReceiver {
    fn listen(
        &self,
        path: &str,
        port: Option<u16>,
    ) -> Result<Box<dyn ConsentCallback>, ConsentError> {
        Ok(Box::new(LoopbackCallback::bind(path, port)?))
    }
}

/// A listener waiting for one consent callback.
#[derive(Debug)]
pub struct LoopbackCallback {
    listener: TcpListener,
    redirect_uri: String,
    path: String,
}

impl LoopbackCallback {
    /// Listens on `127.0.0.1` at `port`, or at a port the system picks,
    /// for a callback on `path`. The literal IP, not `localhost`, as Google
    /// and X ask: `localhost` could resolve to another interface. The root
    /// path keeps the bare address (`http://127.0.0.1:port`), as Google's
    /// examples write it; any other is appended as given (TikTok registers
    /// `http://127.0.0.1:*/callback/`, X the whole address with its port).
    /// A fixed port another program holds is `ConsentError::PortInUse`.
    pub fn bind(path: &str, port: Option<u16>) -> Result<Self, ConsentError> {
        if !is_path(path) {
            return Err(ConsentError::Listen(format!(
                "not a callback path: {path:?}"
            )));
        }
        let listen = |error: std::io::Error| ConsentError::Listen(error.to_string());
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port.unwrap_or(0))).map_err(
            |error| match (port, error.kind()) {
                // Windows answers a port held by another program's
                // exclusive socket with access denied.
                (Some(port), ErrorKind::AddrInUse | ErrorKind::PermissionDenied) => {
                    ConsentError::PortInUse(port)
                }
                _ => listen(error),
            },
        )?;
        listener.set_nonblocking(true).map_err(listen)?;
        let port = listener.local_addr().map_err(listen)?.port();
        let suffix = if path == "/" { "" } else { path };
        Ok(Self {
            listener,
            redirect_uri: format!("http://127.0.0.1:{port}{suffix}"),
            path: path.to_owned(),
        })
    }
}

/// An absolute path with no query or fragment, as redirect addresses are
/// registered.
fn is_path(path: &str) -> bool {
    path.starts_with('/')
        && path.len() <= 256
        && path
            .chars()
            .all(|c| c.is_ascii_graphic() && !matches!(c, '?' | '#' | '%'))
}

/// What one browser request said.
enum Callback {
    /// The consent came back with a code (and the client id a provider
    /// issued with it, if any).
    Code(ConsentAnswer),
    /// The network answered with an error code, e.g. `access_denied`.
    Denied(String),
    /// Not the callback (a favicon, a wrong `state`, a malformed request):
    /// answered and ignored.
    Ignored,
}

impl ConsentCallback for LoopbackCallback {
    fn redirect_uri(&self) -> &str {
        &self.redirect_uri
    }

    fn wait(
        self: Box<Self>,
        state: &SecretText,
        timeout: Duration,
        cancel: &AtomicBool,
        pages: &ConsentPages,
    ) -> Result<ConsentAnswer, ConsentError> {
        let deadline = Instant::now() + timeout;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(ConsentError::Cancelled);
            }
            if Instant::now() >= deadline {
                return Err(ConsentError::TimedOut);
            }
            match self.listener.accept() {
                Ok((stream, _)) => match answer(stream, &self.path, state, pages) {
                    Callback::Code(code) => return Ok(code),
                    Callback::Denied(error) => return Err(ConsentError::Denied(error)),
                    Callback::Ignored => {}
                },
                Err(error) if error.kind() == ErrorKind::WouldBlock => std::thread::sleep(POLL),
                Err(error) if error.kind() == ErrorKind::Interrupted => {}
                Err(error) => return Err(ConsentError::Listen(error.to_string())),
            }
        }
    }
}

/// Reads one request and answers it with a page.
fn answer(
    mut stream: TcpStream,
    expected_path: &str,
    state: &SecretText,
    pages: &ConsentPages,
) -> Callback {
    // An accepted socket may inherit the listener's non-blocking mode.
    if stream.set_nonblocking(false).is_err()
        || stream.set_read_timeout(Some(READ_TIMEOUT)).is_err()
        || stream.set_write_timeout(Some(READ_TIMEOUT)).is_err()
    {
        return Callback::Ignored;
    }
    let Some(target) = read_target(&mut stream) else {
        respond(&mut stream, 400, "Bad Request", &pages.failed);
        return Callback::Ignored;
    };
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    if path != expected_path {
        respond(&mut stream, 404, "Not Found", &pages.failed);
        return Callback::Ignored;
    }
    let mut code = None;
    let mut client_id = None;
    let mut error = None;
    let mut returned_state = None;
    for (name, value) in form_urlencoded::parse(query.as_bytes()) {
        match name.as_ref() {
            "code" => code = Some(SecretText::new(value.into_owned())),
            "client_id" => client_id = Some(value.into_owned()),
            "error" => error = Some(value.into_owned()),
            "state" => returned_state = Some(SecretText::new(value.into_owned())),
            _ => {}
        }
    }
    let state_matches = returned_state
        .as_ref()
        .is_some_and(|returned| same_secret(returned.expose(), state.expose()));
    if !state_matches {
        // Not this sign-in's answer: another page, or a forged request.
        respond(&mut stream, 400, "Bad Request", &pages.failed);
        return Callback::Ignored;
    }
    if let Some(error) = error {
        respond(&mut stream, 200, "OK", &pages.failed);
        return Callback::Denied(error);
    }
    match code {
        Some(code) if is_code(code.expose()) && client_id.as_deref().is_none_or(is_client_id) => {
            respond(&mut stream, 200, "OK", &pages.done);
            Callback::Code(ConsentAnswer { code, client_id })
        }
        _ => {
            respond(&mut stream, 400, "Bad Request", &pages.failed);
            Callback::Ignored
        }
    }
}

/// A client id a provider issued with the code (*Sign in with ChatGPT*):
/// an identifier, never anything else.
fn is_client_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-._~:".contains(c))
}

fn is_code(code: &str) -> bool {
    !code.is_empty() && code.len() <= 2048 && code.chars().all(|c| c.is_ascii_graphic())
}

/// The target of a `GET` request (`/?code=…&state=…`), from its request
/// line. Headers are read and dropped.
fn read_target(stream: &mut TcpStream) -> Option<String> {
    let mut head = Vec::with_capacity(1024);
    let mut chunk = [0; 1024];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") {
        if head.len() > MAX_HEAD_BYTES {
            return None;
        }
        let read = stream.read(&mut chunk).ok()?;
        if read == 0 {
            break;
        }
        head.extend_from_slice(&chunk[..read]);
    }
    let head = String::from_utf8(head).ok()?;
    let line = head.lines().next()?;
    let mut parts = line.split(' ');
    let (method, target, version) = (parts.next()?, parts.next()?, parts.next()?);
    (method == "GET" && version.starts_with("HTTP/") && parts.next().is_none())
        .then(|| target.to_owned())
}

/// A small page; the browser tab is all the user sees of the callback.
fn respond(stream: &mut TcpStream, status: u16, reason: &str, message: &str) {
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Bardo</title></head>\
         <body style=\"font-family:system-ui,sans-serif;margin:3em\"><p>{}</p></body></html>",
        escape_html(message)
    );
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Cache-Control: no-store\r\n\
         Referrer-Policy: no-referrer\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
    // The browser may already be gone; the outcome does not depend on it.
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn escape_html(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            '"' => "&quot;".to_owned(),
            c => c.to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;

    use super::*;

    fn pages() -> ConsentPages {
        ConsentPages {
            done: "Connected. You can close this tab.".into(),
            failed: "Not connected <try again>.".into(),
        }
    }

    /// What a browser does: one GET to `url`, returning the status and body.
    fn browse(url: &str) -> (u16, String) {
        let rest = url.strip_prefix("http://").unwrap();
        let (host, target) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
        let target = if target.is_empty() { "/" } else { target };
        let mut stream = TcpStream::connect(host).unwrap();
        write!(
            stream,
            "GET {target} HTTP/1.1\r\nHost: {host}\r\nUser-Agent: test\r\n\r\n"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        let status = response.split(' ').nth(1).unwrap().parse().unwrap();
        let body = response.split_once("\r\n\r\n").unwrap().1.to_owned();
        (status, body)
    }

    /// A callback on the first free of `ports`, for a test that needs the
    /// port to stay its own once the listener is gone. The system hands out
    /// no port in the 20 000s, so no other test's server is given it; each
    /// test asks for a range of its own.
    fn bind_in(path: &str, mut ports: std::ops::Range<u16>) -> (u16, LoopbackCallback) {
        ports
            .find_map(|port| Some((port, LoopbackCallback::bind(path, Some(port)).ok()?)))
            .expect("a free port")
    }

    fn start(
        timeout: Duration,
    ) -> (
        String,
        thread::JoinHandle<Result<bardo_domain::ConsentAnswer, ConsentError>>,
        Arc<AtomicBool>,
    ) {
        start_on("/", timeout)
    }

    fn start_on(
        path: &str,
        timeout: Duration,
    ) -> (
        String,
        thread::JoinHandle<Result<bardo_domain::ConsentAnswer, ConsentError>>,
        Arc<AtomicBool>,
    ) {
        wait_on(LoopbackCallback::bind(path, None).unwrap(), timeout)
    }

    fn wait_on(
        callback: LoopbackCallback,
        timeout: Duration,
    ) -> (
        String,
        thread::JoinHandle<Result<bardo_domain::ConsentAnswer, ConsentError>>,
        Arc<AtomicBool>,
    ) {
        let callback = Box::new(callback);
        let uri = callback.redirect_uri().to_owned();
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancel);
        let waiting = thread::spawn(move || {
            callback.wait(&SecretText::new("state-123"), timeout, &flag, &pages())
        });
        (uri, waiting, cancel)
    }

    #[test]
    fn the_redirect_is_the_loopback_ip_with_a_random_port() {
        let a = LoopbackCallback::bind("/", None).unwrap();
        let b = LoopbackCallback::bind("/", None).unwrap();
        assert!(a.redirect_uri().starts_with("http://127.0.0.1:"));
        assert_ne!(a.redirect_uri(), b.redirect_uri());
        assert!(!a.redirect_uri().ends_with(":0"));
        let port = a.redirect_uri().rsplit(':').next().unwrap();
        assert!(
            port.parse::<u16>().is_ok(),
            "the root path adds nothing: {port}"
        );
    }

    #[test]
    fn a_callback_path_is_part_of_the_redirect_and_the_only_one_answered() {
        let (uri, waiting, _) = start_on("/callback/", Duration::from_secs(10));
        assert!(uri.starts_with("http://127.0.0.1:"), "{uri}");
        assert!(uri.ends_with("/callback/"), "{uri}");
        let root = uri.trim_end_matches("/callback/");
        let (status, _) = browse(&format!("{root}/?state=state-123&code=at-the-root"));
        assert_eq!(status, 404);
        let (status, _) = browse(&format!("{root}/callback?state=state-123&code=no-slash"));
        assert_eq!(status, 404);
        let (status, _) = browse(&format!(
            "{uri}?code=tiktok-code%2A1&scopes=user.info.basic%2Cvideo.upload&state=state-123"
        ));
        assert_eq!(status, 200);
        assert_eq!(
            waiting.join().unwrap().unwrap().code.expose(),
            "tiktok-code*1"
        );
    }

    #[test]
    fn a_fixed_port_is_the_one_in_the_redirect_and_a_taken_one_says_so() {
        let (port, callback) = bind_in("/callback", 20_000..20_100);
        assert_eq!(
            callback.redirect_uri(),
            format!("http://127.0.0.1:{port}/callback")
        );
        // While it listens, another sign-in cannot take the port.
        assert_eq!(
            LoopbackCallback::bind("/callback", Some(port)).unwrap_err(),
            ConsentError::PortInUse(port)
        );
        drop(callback);
        assert!(LoopbackCallback::bind("/callback", Some(port)).is_ok());
    }

    #[test]
    fn a_path_that_is_not_one_is_refused() {
        for bad in ["", "callback", "/call back", "/cb?x=1", "/cb#top", "/%2F"] {
            assert!(
                matches!(
                    LoopbackCallback::bind(bad, None),
                    Err(ConsentError::Listen(_))
                ),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn the_matching_callback_brings_the_code_and_closes_the_listener() {
        let (_, callback) = bind_in("/", 20_100..20_200);
        let (uri, waiting, _) = wait_on(callback, Duration::from_secs(10));
        let (status, body) = browse(&format!("{uri}/?state=state-123&code=4%2F0Abc-def&scope=x"));
        assert_eq!(status, 200);
        assert!(
            body.contains("Connected. You can close this tab."),
            "{body}"
        );
        assert_eq!(waiting.join().unwrap().unwrap().code.expose(), "4/0Abc-def");
        // Exactly one: nothing listens any more.
        assert!(TcpStream::connect(uri.trim_start_matches("http://")).is_err());
    }

    #[test]
    fn an_issued_client_id_comes_back_with_the_code() {
        let (uri, waiting, _) = start(Duration::from_secs(10));
        let (status, _) = browse(&format!(
            "{uri}/?state=state-123&code=c0de&client_id=bad%20id"
        ));
        assert_eq!(status, 400, "a client id that is not one is refused");
        browse(&format!(
            "{uri}/?state=state-123&code=c0de&client_id=oaiapp_123"
        ));
        let answer = waiting.join().unwrap().unwrap();
        assert_eq!(answer.code.expose(), "c0de");
        assert_eq!(answer.client_id.as_deref(), Some("oaiapp_123"));
    }

    #[test]
    fn a_wrong_state_is_refused_and_the_wait_goes_on() {
        let (uri, waiting, _) = start(Duration::from_secs(10));
        let (status, body) = browse(&format!("{uri}/?state=forged&code=attacker-code"));
        assert_eq!(status, 400);
        assert!(body.contains("Not connected &lt;try again&gt;."), "{body}");
        let (status, _) = browse(&format!("{uri}/?code=no-state"));
        assert_eq!(status, 400);
        let (status, _) = browse(&format!("{uri}/favicon.ico"));
        assert_eq!(status, 404);
        browse(&format!("{uri}/?state=state-123&code=real-code"));
        assert_eq!(waiting.join().unwrap().unwrap().code.expose(), "real-code");
    }

    #[test]
    fn a_declined_consent_ends_the_wait() {
        let (uri, waiting, _) = start(Duration::from_secs(10));
        let (status, body) = browse(&format!("{uri}/?error=access_denied&state=state-123"));
        assert_eq!(status, 200);
        assert!(body.contains("Not connected"), "{body}");
        assert_eq!(
            waiting.join().unwrap().unwrap_err(),
            ConsentError::Denied("access_denied".into())
        );
    }

    #[test]
    fn a_declined_consent_with_a_wrong_state_is_ignored() {
        let (uri, waiting, cancel) = start(Duration::from_secs(10));
        browse(&format!("{uri}/?error=access_denied&state=forged"));
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(
            waiting.join().unwrap().unwrap_err(),
            ConsentError::Cancelled
        );
    }

    #[test]
    fn the_wait_times_out_when_consent_never_comes() {
        let (_, waiting, _) = start(Duration::from_millis(200));
        assert_eq!(waiting.join().unwrap().unwrap_err(), ConsentError::TimedOut);
    }

    #[test]
    fn a_cancel_ends_the_wait() {
        let (_, waiting, cancel) = start(Duration::from_secs(30));
        thread::sleep(Duration::from_millis(100));
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(
            waiting.join().unwrap().unwrap_err(),
            ConsentError::Cancelled
        );
    }

    #[test]
    fn only_get_requests_count() {
        let (uri, waiting, cancel) = start(Duration::from_secs(10));
        let host = uri.trim_start_matches("http://");
        let mut stream = TcpStream::connect(host).unwrap();
        write!(
            stream,
            "POST /?state=state-123&code=posted HTTP/1.1\r\nHost: {host}\r\nContent-Length: 0\r\n\r\n"
        )
        .unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).unwrap();
        assert!(response.starts_with("HTTP/1.1 400"), "{response}");
        cancel.store(true, Ordering::Relaxed);
        assert_eq!(
            waiting.join().unwrap().unwrap_err(),
            ConsentError::Cancelled
        );
    }
}
