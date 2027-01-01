//! The one fetcher every request to a media bank goes through
//! (docs/spec/dossier.md *The fetcher*, ADR-0056 point 3).
//!
//! - `https` only; an IP literal is refused, and so is a name that
//!   resolves to a loopback, private, link-local or otherwise non-public
//!   address, checked by the resolver on each connection.
//! - Redirects are followed here, one at a time, each checked again
//!   against the bank's hosts; a key goes only to the host it is for.
//! - Sizes are enforced while streaming; the format is read from the first
//!   bytes, never from the name or the header.
//! - Pictures shown or sent anywhere (thumbnails, previews) are decoded
//!   and encoded again on the computer, which drops their metadata.
//! - Errors and logs never show a key: addresses are told without their
//!   query.

use std::io::{Read, Write};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    BankCode, BankError, CustomBankId, Downloaded, FetchRefusal, FileFormat, FoundKind, Stop,
    host_of, is_https, is_ip_literal,
};
use sha2::{Digest, Sha256};

/// The most redirects one fetch follows.
const MAX_REDIRECTS: usize = 5;

/// What a bank's adapter sends with every request: Bardo's name, version
/// and the guide site as contact (Wikimedia's User-Agent policy).
pub fn user_agent() -> String {
    format!(
        "Bardo/{} (https://fernandolisboa.github.io/bardo/; media bank search for a desktop video app)",
        env!("CARGO_PKG_VERSION")
    )
}

/// One answer as it arrives, the body not read yet.
pub struct WireAnswer {
    pub status: u16,
    /// Names in lowercase.
    pub headers: Vec<(String, String)>,
    pub body: Box<dyn Read + Send>,
}

impl WireAnswer {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(held, _)| held.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// Why the wire gave no answer.
#[derive(Debug)]
pub enum WireError {
    /// The name resolved to an address that is not public.
    NotPublic,
    Failed(String),
}

/// One GET without following a redirect: the seam between the fetcher's
/// rules and the network, so they can be tested without it.
pub trait Wire: Send + Sync {
    fn get(&self, url: &str, headers: &[(&str, String)]) -> Result<WireAnswer, WireError>;
}

/// Whether `ip` is a public address: not unspecified, loopback, private,
/// shared, link-local, documentation, benchmarking, multicast, broadcast or
/// reserved, and for IPv6 not unique-local, site-local, a v4 address in
/// disguise or a translation prefix.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            !(v4.is_unspecified()
                || v4.is_loopback()
                || v4.is_private()
                || v4.is_link_local()
                || v4.is_broadcast()
                || v4.is_documentation()
                || v4.is_multicast()
                || a == 0
                || (a == 100 && (64..128).contains(&b))
                || (a == 192 && b == 0 && c == 0)
                || (a == 198 && (b == 18 || b == 19))
                || a >= 240)
        }
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let segments = v6.segments();
            !(v6.is_unspecified()
                || v6.is_loopback()
                || v6.is_multicast()
                // Unique local fc00::/7, link-local fe80::/10, site-local
                // fec0::/10.
                || (segments[0] & 0xfe00) == 0xfc00
                || (segments[0] & 0xffc0) == 0xfe80
                || (segments[0] & 0xffc0) == 0xfec0
                // Documentation 2001:db8::/32 and Teredo 2001::/32.
                || (segments[0] == 0x2001 && (segments[1] == 0x0db8 || segments[1] == 0))
                // IPv4-compatible ::/96 and NAT64 64:ff9b::/96.
                || segments[..6].iter().all(|segment| *segment == 0)
                || (segments[0] == 0x64 && segments[1] == 0xff9b))
        }
    }
}

/// Reads a whole body, failing past `limit` bytes.
pub(crate) fn read_limited(mut body: impl Read, limit: u64) -> Result<Vec<u8>, BankError> {
    let mut bytes = Vec::new();
    (&mut body)
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| BankError::Unreachable(error.to_string()))?;
    if bytes.len() as u64 > limit {
        return Err(BankError::Refused(FetchRefusal::TooLarge));
    }
    Ok(bytes)
}

/// A key and the one host it may be sent to.
#[derive(Clone)]
pub struct KeyHeader {
    pub host: String,
    pub name: String,
    pub value: String,
}

/// The address without its query or fragment, for errors and logs.
pub fn redacted(url: &str) -> String {
    url.split(['?', '#']).next().unwrap_or_default().to_owned()
}

/// What an error status means for a bank. A key that was sent and
/// refused reads as such; a key-less refusal is the bank's answer.
fn status_error(status: u16, retry_after: Option<&str>, keyed: bool) -> BankError {
    // A wait the bank asks for, held to an hour: an absurd one would lock
    // the bank out for the session, or overflow a clock.
    let wait = || {
        retry_after
            .and_then(|value| value.trim().parse::<u64>().ok())
            .map(|seconds| Duration::from_secs(seconds.min(MAX_WAIT_SECONDS)))
    };
    match status {
        401 | 403 if keyed => BankError::KeyRefused,
        404 | 410 => BankError::Gone,
        429 => BankError::Limit { wait: wait() },
        503 if retry_after.is_some() => BankError::Limit { wait: wait() },
        _ => BankError::Answer(format!("status {status}")),
    }
}

/// The longest wait a bank's answer may ask for.
const MAX_WAIT_SECONDS: u64 = 60 * 60;

/// The fetcher. Cheap to clone.
#[derive(Clone)]
pub struct Fetcher {
    wire: Arc<dyn Wire>,
    user_agent: String,
    /// The one custom bank this fetcher may fetch for, and its
    /// description's hosts (#443): a built-in bank's hosts are fixed, a
    /// custom bank's come only from its own description.
    custom: Option<(CustomBankId, Arc<[String]>)>,
}

impl Fetcher {
    pub fn new(wire: Arc<dyn Wire>) -> Self {
        Self {
            wire,
            user_agent: user_agent(),
            custom: None,
        }
    }

    /// This fetcher, allowed to fetch for custom bank `id` from `hosts`
    /// (its description's) and for no other custom bank.
    pub fn for_custom(&self, id: CustomBankId, hosts: &[String]) -> Self {
        Self {
            custom: Some((id, hosts.to_vec().into())),
            ..self.clone()
        }
    }

    /// Whether `url`'s host is one `bank` uses.
    fn allows(&self, bank: BankCode, url: &str) -> bool {
        match bank {
            BankCode::Custom(id) => self.custom.as_ref().is_some_and(|(held, hosts)| {
                *held == id && host_of(url).is_some_and(|host| hosts.contains(&host))
            }),
            _ => bank.allows(url),
        }
    }

    /// The real fetcher, over HTTPS straight to the bank (no proxy, so the
    /// address the name resolves to is the one checked).
    pub fn https() -> Self {
        // A large file on a slow line: the body may take long.
        Self::new(outgoing(Duration::from_secs(60 * 60)))
    }

    /// Checks `url` before it is fetched for `bank`.
    fn check(&self, bank: BankCode, url: &str) -> Result<(), BankError> {
        check(url, self.allows(bank, url))
    }

    fn open(
        &self,
        bank: BankCode,
        url: &str,
        key: Option<&KeyHeader>,
    ) -> Result<WireAnswer, BankError> {
        self.open_where(&|url| self.check(bank, url), url, key)
    }

    /// An elevation tile (#735), from the one host that has them, with what
    /// it says of the surveys it was made from. No redirect leads anywhere
    /// else, and no key is ever sent.
    pub(crate) fn elevation_tile(
        &self,
        host: &str,
        url: &str,
        limit: u64,
        says: &str,
    ) -> Result<(Vec<u8>, Option<String>), BankError> {
        let there = |url: &str| check(url, host_of(url).as_deref() == Some(host));
        let answer = self.open_where(&there, url, None)?;
        if content_length(&answer).is_some_and(|length| length > limit) {
            return Err(BankError::Refused(FetchRefusal::TooLarge));
        }
        let said = answer.header(says).map(str::to_owned);
        Ok((read_limited(answer.body, limit)?, said))
    }

    /// GETs `url`, following redirects while `check` takes each address,
    /// with `key` only while the host is the key's. Returns the final
    /// answer with a success status, or why not.
    fn open_where(
        &self,
        check: &dyn Fn(&str) -> Result<(), BankError>,
        url: &str,
        key: Option<&KeyHeader>,
    ) -> Result<WireAnswer, BankError> {
        check(url)?;
        let mut url = url.to_owned();
        for _ in 0..=MAX_REDIRECTS {
            let host = host_of(&url).unwrap_or_default();
            let mut headers: Vec<(&str, String)> = vec![("user-agent", self.user_agent.clone())];
            let keyed = key.is_some_and(|key| key.host == host);
            if let Some(key) = key.filter(|_| keyed) {
                headers.push((key.name.as_str(), key.value.clone()));
            }
            let answer = self.wire.get(&url, &headers).map_err(|error| match error {
                WireError::NotPublic => BankError::Refused(FetchRefusal::NotPublic),
                WireError::Failed(detail) => {
                    tracing::debug!("fetch of {} failed: {detail}", redacted(&url));
                    BankError::Unreachable(format!("{}: {detail}", redacted(&url)))
                }
            })?;
            match answer.status {
                200..=299 => return Ok(answer),
                301 | 302 | 303 | 307 | 308 => {
                    let location = answer
                        .header("location")
                        .ok_or(BankError::Refused(FetchRefusal::Redirect))?;
                    let next = absolute(&url, location)
                        .ok_or(BankError::Refused(FetchRefusal::Redirect))?;
                    check(&next)
                        .map_err(|_| BankError::Refused(FetchRefusal::Redirect))?;
                    url = next;
                }
                status => {
                    return Err(status_error(status, answer.header("retry-after"), keyed));
                }
            }
        }
        Err(BankError::Refused(FetchRefusal::Redirect))
    }

    /// A JSON answer of at most a search response's size.
    pub fn json(
        &self,
        bank: BankCode,
        url: &str,
        key: Option<&KeyHeader>,
    ) -> Result<serde_json::Value, BankError> {
        let bytes = self.bytes(bank, url, key, bardo_domain::fetch_limits::SEARCH)?;
        serde_json::from_slice(&bytes).map_err(|error| BankError::Answer(error.to_string()))
    }

    /// The whole body, at most `limit` bytes.
    pub fn bytes(
        &self,
        bank: BankCode,
        url: &str,
        key: Option<&KeyHeader>,
        limit: u64,
    ) -> Result<Vec<u8>, BankError> {
        let answer = self.open(bank, url, key)?;
        if content_length(&answer).is_some_and(|length| length > limit) {
            return Err(BankError::Refused(FetchRefusal::TooLarge));
        }
        read_limited(answer.body, limit)
    }

    /// A picture (JPEG, PNG or WebP, read from its bytes) of at most
    /// `limit` bytes, decoded and encoded again as a JPEG of at most `side`
    /// pixels on its long side.
    pub fn picture(
        &self,
        bank: BankCode,
        url: &str,
        limit: u64,
        side: u32,
    ) -> Result<Vec<u8>, BankError> {
        let bytes = self.bytes(bank, url, None, limit)?;
        reencode(&bytes, side)
    }

    /// Streams a file of `kind` into `to`: its format read from its first
    /// bytes before anything is written, its size held to the kind's limit,
    /// its SHA-256 taken as it goes. `stop` is asked between chunks.
    #[allow(clippy::too_many_arguments)]
    pub fn download(
        &self,
        bank: BankCode,
        url: &str,
        key: Option<&KeyHeader>,
        kind: FoundKind,
        to: &mut dyn Write,
        stop: &Stop,
        progress: &mut dyn FnMut(u64),
    ) -> Result<Downloaded, BankError> {
        let limit = kind.size_limit();
        let answer = self.open(bank, url, key)?;
        if content_length(&answer).is_some_and(|length| length > limit) {
            return Err(BankError::Refused(FetchRefusal::TooLarge));
        }
        let mut body = answer.body;
        let mut head = Vec::with_capacity(64);
        let mut chunk = vec![0u8; 64 * 1024];
        // The first bytes decide the format.
        while head.len() < 16 {
            let read = body
                .read(&mut chunk[..16 - head.len()])
                .map_err(|error| BankError::Unreachable(error.to_string()))?;
            if read == 0 {
                break;
            }
            head.extend_from_slice(&chunk[..read]);
        }
        let format = FileFormat::sniff(&head)
            .filter(|format| format.kind() == kind)
            .ok_or(BankError::Refused(FetchRefusal::Format))?;
        let mut hasher = Sha256::new();
        let mut written = 0u64;
        let mut put = |bytes: &[u8], written: &mut u64| -> Result<(), BankError> {
            *written += bytes.len() as u64;
            if *written > limit {
                return Err(BankError::Refused(FetchRefusal::TooLarge));
            }
            hasher.update(bytes);
            to.write_all(bytes)
                .map_err(|error| BankError::Write(error.to_string()))
        };
        put(&head, &mut written)?;
        progress(written);
        loop {
            if stop.asked() {
                return Err(BankError::Stopped);
            }
            let read = body
                .read(&mut chunk)
                .map_err(|error| BankError::Unreachable(error.to_string()))?;
            if read == 0 {
                break;
            }
            put(&chunk[..read], &mut written)?;
            progress(written);
        }
        to.flush()
            .map_err(|error| BankError::Write(error.to_string()))?;
        let checksum = hasher
            .finalize()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        Ok(Downloaded {
            size: written,
            checksum,
            format,
        })
    }
}

/// Checks `url` before it is fetched, whose host is `allowed` or not.
fn check(url: &str, allowed: bool) -> Result<(), BankError> {
    if !is_https(url) {
        return Err(BankError::Refused(FetchRefusal::NotHttps));
    }
    if is_ip_literal(&host_of(url).unwrap_or_default()) {
        return Err(BankError::Refused(FetchRefusal::IpLiteral));
    }
    if !allowed {
        return Err(BankError::Refused(FetchRefusal::Host));
    }
    Ok(())
}

fn content_length(answer: &WireAnswer) -> Option<u64> {
    answer
        .header("content-length")
        .and_then(|length| length.trim().parse().ok())
}

/// `location` read against `base`: an absolute address as it is, or a
/// path on the same host. Anything else (another scheme, a protocol-
/// relative address) is none.
fn absolute(base: &str, location: &str) -> Option<String> {
    let location = location.trim();
    if location
        .get(..8)
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"))
    {
        return Some(location.to_owned());
    }
    if location.starts_with('/') && !location.starts_with("//") {
        let host_end = base[8..].find('/').map(|at| at + 8).unwrap_or(base.len());
        return Some(format!("{}{location}", &base[..host_end]));
    }
    None
}

/// Decodes a JPEG, PNG or WebP picture (format read from its bytes, sides
/// at most 8,192 pixels, at most 256 MiB decoded: thumbnails and previews
/// come at the bank's display sizes) and encodes it again as a JPEG of at most `side`
/// pixels on its long side, without its metadata.
pub fn reencode(bytes: &[u8], side: u32) -> Result<Vec<u8>, BankError> {
    let format = match FileFormat::sniff(bytes) {
        Some(FileFormat::Jpeg) => image::ImageFormat::Jpeg,
        Some(FileFormat::Png) => image::ImageFormat::Png,
        Some(FileFormat::Webp) => image::ImageFormat::WebP,
        _ => return Err(BankError::Refused(FetchRefusal::Format)),
    };
    let mut reader = image::ImageReader::with_format(std::io::Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8_192);
    limits.max_image_height = Some(8_192);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let picture = reader
        .decode()
        .map_err(|_| BankError::Refused(FetchRefusal::Format))?;
    let picture = if picture.width().max(picture.height()) > side {
        picture.resize(side, side, image::imageops::FilterType::Triangle)
    } else {
        picture
    };
    let rgb = picture.to_rgb8();
    let mut out = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&rgb)
        .map_err(|error| BankError::Write(error.to_string()))?;
    Ok(out)
}

/// The wire every request of this crate leaves through: the network,
/// waiting at most `body` for an answer's body, or in a QA build that was
/// given a folder of recordings, those (ADR-0059). `bardo_ai::http` makes
/// the same choice for its own seam.
pub(crate) fn outgoing(body: Duration) -> Arc<dyn Wire> {
    #[cfg(feature = "qa-replay")]
    if let Some(capture) = bardo_replay::capture() {
        return Arc::new(CapturedWire(capture, UreqWire::waiting(body)));
    }
    #[cfg(feature = "qa-replay")]
    if let Some(player) = bardo_replay::active() {
        return Arc::new(ReplayWire(player));
    }
    Arc::new(UreqWire::waiting(body))
}

/// Answers from recordings and never reaches the network.
#[cfg(feature = "qa-replay")]
struct ReplayWire(&'static bardo_replay::Player);

#[cfg(feature = "qa-replay")]
impl Wire for ReplayWire {
    fn get(&self, url: &str, headers: &[(&str, String)]) -> Result<WireAnswer, WireError> {
        recorded(asked(url, headers, |request| self.0.answer(request)))
    }
}

/// The capture run's way out: its guard lets each request leave or refuses
/// it, and keeps what came back.
#[cfg(feature = "qa-replay")]
struct CapturedWire(&'static bardo_replay::Capture, UreqWire);

#[cfg(feature = "qa-replay")]
impl Wire for CapturedWire {
    fn get(&self, url: &str, headers: &[(&str, String)]) -> Result<WireAnswer, WireError> {
        let ticket =
            asked(url, headers, |request| self.0.admit(request)).map_err(WireError::Failed)?;
        let came = match self.0.stand() {
            Some(stand) => recorded(asked(url, headers, |request| stand.answer(request))),
            None => self.1.get(url, headers),
        };
        match came {
            Ok(answer) => Ok(WireAnswer {
                status: answer.status,
                headers: answer.headers.clone(),
                body: Box::new(bardo_replay::Overheard::new(
                    answer.body,
                    self.0,
                    ticket,
                    answer.status,
                    answer.headers,
                )),
            }),
            Err(error) => {
                self.0.unanswered(&ticket, &format!("{error:?}"), false);
                Err(error)
            }
        }
    }
}

/// A `GET` as the recordings read it, handed to `then`.
#[cfg(feature = "qa-replay")]
fn asked<T>(
    url: &str,
    headers: &[(&str, String)],
    then: impl FnOnce(&bardo_replay::Request<'_>) -> T,
) -> T {
    let headers: Vec<(&str, &str)> = headers
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    then(&bardo_replay::Request {
        method: "GET",
        url,
        headers: &headers,
        body: &[],
    })
}

#[cfg(feature = "qa-replay")]
fn recorded(
    answer: Result<bardo_replay::Answer, bardo_replay::NoAnswer>,
) -> Result<WireAnswer, WireError> {
    use bardo_replay::NoAnswer;

    let answer = answer.map_err(|error| match error {
        NoAnswer::Unmatched(why) | NoAnswer::NotSent(why) | NoAnswer::Unanswered(why) => {
            WireError::Failed(why)
        }
    })?;
    Ok(WireAnswer {
        status: answer.status,
        headers: answer.headers,
        body: Box::new(std::io::Cursor::new(answer.body)),
    })
}

// ---------------------------------------------------------------------
// The real wire

/// The resolver: the system's, then every address checked public. One
/// that is not fails the connection.
#[derive(Debug, Default)]
struct PublicResolver(ureq::unversioned::resolver::DefaultResolver);

/// What the resolver's refusal says, so the wire can tell it apart.
const NOT_PUBLIC: &str = "bardo: the name resolves to an address that is not public";

impl ureq::unversioned::resolver::Resolver for PublicResolver {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let addresses = self.0.resolve(uri, config, timeout)?;
        if addresses.iter().any(|address| !is_public(address.ip())) {
            return Err(ureq::Error::Io(std::io::Error::other(NOT_PUBLIC)));
        }
        Ok(addresses)
    }
}

/// HTTPS through `ureq`: no proxy, no redirect followed (the fetcher
/// follows them), the operating system's certificates.
struct UreqWire {
    agent: ureq::Agent,
}

impl UreqWire {
    /// One that waits at most `body` for an answer's body.
    fn waiting(body: Duration) -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .https_only(true)
            .proxy(None)
            .max_redirects(0)
            .timeout_resolve(Some(Duration::from_secs(15)))
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_send_request(Some(Duration::from_secs(30)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_recv_body(Some(body))
            .tls_config(tls)
            .build();
        let agent = ureq::Agent::with_parts(
            config,
            ureq::unversioned::transport::DefaultConnector::default(),
            PublicResolver::default(),
        );
        Self { agent }
    }
}

impl Wire for UreqWire {
    fn get(&self, url: &str, headers: &[(&str, String)]) -> Result<WireAnswer, WireError> {
        let mut request = self.agent.get(url);
        for (name, value) in headers {
            request = request.header(*name, value);
        }
        match request.call() {
            Ok(response) => {
                let status = response.status().as_u16();
                let headers = response
                    .headers()
                    .iter()
                    .filter_map(|(name, value)| {
                        Some((
                            name.as_str().to_ascii_lowercase(),
                            value.to_str().ok()?.to_owned(),
                        ))
                    })
                    .collect();
                let body = response.into_body().into_reader();
                Ok(WireAnswer {
                    status,
                    headers,
                    body: Box::new(body),
                })
            }
            Err(ureq::Error::Io(error)) if error.to_string().contains(NOT_PUBLIC) => {
                Err(WireError::NotPublic)
            }
            Err(error) => Err(WireError::Failed(error.to_string())),
        }
    }
}

#[cfg(test)]
pub(crate) mod testing {
    //! A wire that answers from a table, for tests.

    use std::collections::HashMap;
    use std::sync::Mutex;

    use super::*;

    pub(crate) struct Canned {
        pub status: u16,
        pub headers: Vec<(String, String)>,
        pub body: Vec<u8>,
    }

    impl Canned {
        pub(crate) fn ok(body: impl Into<Vec<u8>>) -> Self {
            Self {
                status: 200,
                headers: Vec::new(),
                body: body.into(),
            }
        }

        pub(crate) fn status(status: u16) -> Self {
            Self {
                status,
                headers: Vec::new(),
                body: Vec::new(),
            }
        }

        pub(crate) fn with(mut self, name: &str, value: &str) -> Self {
            self.headers.push((name.to_owned(), value.to_owned()));
            self
        }
    }

    #[derive(Default)]
    pub(crate) struct TableWire {
        pub answers: Mutex<HashMap<String, Canned>>,
        /// Every request: its address and headers.
        #[allow(clippy::type_complexity)]
        pub sent: Mutex<Vec<(String, Vec<(String, String)>)>>,
        /// Hosts that resolve to a private address.
        pub private: Vec<String>,
    }

    impl TableWire {
        pub(crate) fn answer(&self, url: &str, canned: Canned) {
            self.answers.lock().unwrap().insert(url.to_owned(), canned);
        }

        pub(crate) fn sent(&self) -> Vec<(String, Vec<(String, String)>)> {
            self.sent.lock().unwrap().clone()
        }
    }

    impl Wire for TableWire {
        fn get(&self, url: &str, headers: &[(&str, String)]) -> Result<WireAnswer, WireError> {
            self.sent.lock().unwrap().push((
                url.to_owned(),
                headers
                    .iter()
                    .map(|(name, value)| ((*name).to_owned(), value.clone()))
                    .collect(),
            ));
            if self
                .private
                .iter()
                .any(|host| host_of(url).as_deref() == Some(host))
            {
                return Err(WireError::NotPublic);
            }
            let answers = self.answers.lock().unwrap();
            let Some(canned) = answers.get(url) else {
                return Ok(WireAnswer {
                    status: 404,
                    headers: Vec::new(),
                    body: Box::new(std::io::empty()),
                });
            };
            Ok(WireAnswer {
                status: canned.status,
                headers: canned.headers.clone(),
                body: Box::new(std::io::Cursor::new(canned.body.clone())),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, Ipv6Addr};

    use super::testing::{Canned, TableWire};
    use super::*;

    fn fetcher() -> (Arc<TableWire>, Fetcher) {
        let wire = Arc::new(TableWire {
            private: vec!["upload.wikimedia.org".into()],
            ..TableWire::default()
        });
        (Arc::clone(&wire), Fetcher::new(wire))
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let picture = image::RgbImage::from_pixel(width, height, image::Rgb([200, 30, 30]));
        let mut out = std::io::Cursor::new(Vec::new());
        picture.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    #[test]
    fn a_wait_a_bank_asks_for_is_held_to_an_hour() {
        let wait = |value: &str| match status_error(429, Some(value), false) {
            BankError::Limit { wait } => wait,
            other => panic!("{other:?}"),
        };
        assert_eq!(wait("30"), Some(Duration::from_secs(30)));
        assert_eq!(
            wait("18446744073709551615"),
            Some(Duration::from_secs(3600))
        );
        assert_eq!(wait("soon"), None);
        let pace = crate::pace::Pace::per_minute(60);
        pace.note::<()>(&Err(BankError::Limit {
            wait: Some(Duration::MAX),
        }));
        assert!(matches!(pace.wait(), Err(BankError::Limit { .. })));
    }

    #[test]
    fn a_picture_too_large_to_decode_is_refused() {
        assert!(matches!(
            reencode(&png(8_193, 1), 512),
            Err(BankError::Refused(FetchRefusal::Format))
        ));
        assert!(reencode(&png(8_192, 1), 512).is_ok());
    }

    #[test]
    fn private_loopback_and_link_local_addresses_are_not_public() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "0.0.0.0",
            "100.64.0.1",
            "192.0.0.8",
            "198.18.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "240.0.0.1",
            "::1",
            "::",
            "fc00::1",
            "fd12::1",
            "fe80::1",
            "fec0::1",
            "2001:db8::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::127.0.0.1",
            "64:ff9b::7f00:1",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "8.8.8.8",
            "208.80.154.224",
            "2620:0:861:ed1a::1",
            "::ffff:8.8.8.8",
        ] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
        assert!(is_public(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1))));
        assert!(!is_public(IpAddr::V6(Ipv6Addr::LOCALHOST)));
    }

    #[test]
    fn only_https_on_the_banks_hosts_is_fetched() {
        let (wire, fetcher) = fetcher();
        let bank = BankCode::Nasa;
        for (url, refusal) in [
            (
                "http://images-assets.nasa.gov/a.jpg",
                FetchRefusal::NotHttps,
            ),
            ("https://127.0.0.1/a.jpg", FetchRefusal::IpLiteral),
            ("https://[::1]/a.jpg", FetchRefusal::IpLiteral),
            ("https://2130706433/a.jpg", FetchRefusal::IpLiteral),
            ("https://evil.example/a.jpg", FetchRefusal::Host),
            ("ftp://images-assets.nasa.gov/a.jpg", FetchRefusal::NotHttps),
        ] {
            assert_eq!(
                fetcher.bytes(bank, url, None, 100).unwrap_err(),
                BankError::Refused(refusal),
                "{url}"
            );
        }
        assert!(wire.sent().is_empty(), "nothing refused reached the wire");
        assert_eq!(
            fetcher
                .bytes(
                    BankCode::Commons,
                    "https://upload.wikimedia.org/a.jpg",
                    None,
                    100
                )
                .unwrap_err(),
            BankError::Refused(FetchRefusal::NotPublic)
        );
    }

    #[test]
    fn redirects_are_checked_against_the_banks_hosts_and_drop_the_key() {
        let (wire, fetcher) = fetcher();
        let key = KeyHeader {
            host: "api.pexels.com".into(),
            name: "authorization".into(),
            value: "secret-key".into(),
        };
        wire.answer(
            "https://api.pexels.com/v1/a",
            Canned::status(302).with("location", "https://images.pexels.com/b"),
        );
        wire.answer("https://images.pexels.com/b", Canned::ok("{}"));
        assert_eq!(
            fetcher
                .json(BankCode::Pexels, "https://api.pexels.com/v1/a", Some(&key))
                .unwrap(),
            serde_json::json!({})
        );
        let sent = wire.sent();
        assert_eq!(sent.len(), 2);
        assert!(
            sent[0]
                .1
                .iter()
                .any(|(name, value)| name == "authorization" && value == "secret-key")
        );
        assert!(sent[1].1.iter().all(|(name, _)| name != "authorization"));
        assert!(sent.iter().all(|(_, headers)| {
            headers
                .iter()
                .any(|(name, value)| name == "user-agent" && value.starts_with("Bardo/"))
        }));

        for location in [
            "https://evil.example/x",
            "http://images.pexels.com/x",
            "https://10.0.0.1/x",
            "//images.pexels.com/x",
            "file:///etc/passwd",
        ] {
            wire.answer(
                "https://api.pexels.com/v1/c",
                Canned::status(301).with("location", location),
            );
            assert_eq!(
                fetcher
                    .json(BankCode::Pexels, "https://api.pexels.com/v1/c", Some(&key))
                    .unwrap_err(),
                BankError::Refused(FetchRefusal::Redirect),
                "{location}"
            );
        }
        // A relative redirect stays on the host; a loop gives up.
        wire.answer(
            "https://images.pexels.com/loop",
            Canned::status(307).with("location", "/loop"),
        );
        assert_eq!(
            fetcher
                .bytes(BankCode::Pexels, "https://images.pexels.com/loop", None, 10)
                .unwrap_err(),
            BankError::Refused(FetchRefusal::Redirect)
        );
    }

    #[test]
    fn statuses_read_as_the_banks_answers() {
        let (wire, fetcher) = fetcher();
        let key = KeyHeader {
            host: "api.pexels.com".into(),
            name: "authorization".into(),
            value: "k".into(),
        };
        wire.answer("https://api.pexels.com/401", Canned::status(401));
        wire.answer(
            "https://api.pexels.com/429",
            Canned::status(429).with("retry-after", "30"),
        );
        wire.answer("https://api.pexels.com/500", Canned::status(500));
        assert_eq!(
            fetcher
                .json(BankCode::Pexels, "https://api.pexels.com/401", Some(&key))
                .unwrap_err(),
            BankError::KeyRefused
        );
        assert_eq!(
            fetcher
                .json(BankCode::Pexels, "https://api.pexels.com/429", Some(&key))
                .unwrap_err(),
            BankError::Limit {
                wait: Some(Duration::from_secs(30))
            }
        );
        assert_eq!(
            fetcher
                .json(BankCode::Pexels, "https://api.pexels.com/404", None)
                .unwrap_err(),
            BankError::Gone
        );
        assert!(matches!(
            fetcher
                .json(BankCode::Pexels, "https://api.pexels.com/500", None)
                .unwrap_err(),
            BankError::Answer(_)
        ));
    }

    #[test]
    fn sizes_are_cut_while_streaming() {
        let (wire, fetcher) = fetcher();
        wire.answer("https://api.pexels.com/big", Canned::ok(vec![b' '; 101]));
        assert_eq!(
            fetcher
                .bytes(BankCode::Pexels, "https://api.pexels.com/big", None, 100)
                .unwrap_err(),
            BankError::Refused(FetchRefusal::TooLarge)
        );
        wire.answer(
            "https://api.pexels.com/said",
            Canned::ok("{}").with("content-length", "999999999"),
        );
        assert_eq!(
            fetcher
                .bytes(BankCode::Pexels, "https://api.pexels.com/said", None, 100)
                .unwrap_err(),
            BankError::Refused(FetchRefusal::TooLarge)
        );
    }

    #[test]
    fn a_download_is_read_from_its_bytes_hashed_and_stoppable() {
        let (wire, fetcher) = fetcher();
        let file = png(10, 10);
        wire.answer("https://images.pexels.com/a.png", Canned::ok(file.clone()));
        let mut out = Vec::new();
        let mut seen = 0;
        let downloaded = fetcher
            .download(
                BankCode::Pexels,
                "https://images.pexels.com/a.png",
                None,
                FoundKind::Picture,
                &mut out,
                &Stop::never(),
                &mut |done| seen = done,
            )
            .unwrap();
        assert_eq!(out, file);
        assert_eq!(seen, file.len() as u64);
        assert_eq!(downloaded.format, FileFormat::Png);
        assert_eq!(downloaded.size, file.len() as u64);
        let expected: String = Sha256::digest(&file)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(downloaded.checksum, expected);

        // Footage asked for, a picture came: refused before writing.
        let mut nothing = Vec::new();
        assert_eq!(
            fetcher
                .download(
                    BankCode::Pexels,
                    "https://images.pexels.com/a.png",
                    None,
                    FoundKind::Footage,
                    &mut nothing,
                    &Stop::never(),
                    &mut |_| {},
                )
                .unwrap_err(),
            BankError::Refused(FetchRefusal::Format)
        );
        assert!(nothing.is_empty());
        for refused in [
            &b"<svg xmlns='http://www.w3.org/2000/svg'/>"[..],
            b"%PDF-1.4 hello world",
        ] {
            wire.answer("https://images.pexels.com/x", Canned::ok(refused.to_vec()));
            assert_eq!(
                fetcher
                    .download(
                        BankCode::Pexels,
                        "https://images.pexels.com/x",
                        None,
                        FoundKind::Picture,
                        &mut nothing,
                        &Stop::never(),
                        &mut |_| {},
                    )
                    .unwrap_err(),
                BankError::Refused(FetchRefusal::Format)
            );
        }
        let stop = Stop::when(|| true);
        let mut big = vec![0x89u8];
        big.extend_from_slice(b"PNG\r\n\x1a\n");
        big.resize(300_000, 0);
        wire.answer("https://images.pexels.com/big.png", Canned::ok(big));
        assert_eq!(
            fetcher
                .download(
                    BankCode::Pexels,
                    "https://images.pexels.com/big.png",
                    None,
                    FoundKind::Picture,
                    &mut Vec::new(),
                    &stop,
                    &mut |_| {},
                )
                .unwrap_err(),
            BankError::Stopped
        );
    }

    #[test]
    fn pictures_are_encoded_again_small_and_without_metadata() {
        let (wire, fetcher) = fetcher();
        // A PNG with a text chunk (metadata) after its header.
        let mut file = png(1600, 800);
        let text = b"tEXtComment\0secret";
        let mut chunk = (text.len() as u32 - 4).to_be_bytes().to_vec();
        chunk.extend_from_slice(text);
        chunk.extend_from_slice(&[0, 0, 0, 0]);
        file.splice(33..33, chunk);
        wire.answer("https://images.pexels.com/p.png", Canned::ok(file));
        let thumb = fetcher
            .picture(
                BankCode::Pexels,
                "https://images.pexels.com/p.png",
                2 << 20,
                512,
            )
            .unwrap();
        assert_eq!(FileFormat::sniff(&thumb), Some(FileFormat::Jpeg));
        let decoded = image::load_from_memory(&thumb).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (512, 256));
        assert!(!thumb.windows(6).any(|window| window == b"secret"));
        wire.answer(
            "https://images.pexels.com/s.svg",
            Canned::ok(&b"<svg/>"[..]),
        );
        assert_eq!(
            fetcher
                .picture(
                    BankCode::Pexels,
                    "https://images.pexels.com/s.svg",
                    2 << 20,
                    512
                )
                .unwrap_err(),
            BankError::Refused(FetchRefusal::Format)
        );
    }

    #[test]
    fn errors_never_show_a_query() {
        assert_eq!(
            redacted("https://pixabay.com/api/?key=SECRET&q=x"),
            "https://pixabay.com/api/"
        );
    }
}
