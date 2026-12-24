//! ElevenLabs dubbing (#718), through the project-based API
//! (`/v1/dubbing/project`); the one before it (`/v1/dubbing`) is deprecated.
//!
//! A project holds the speech, and each language it is dubbed into is a
//! target of it. Creating the project with a language bills the source's
//! length for that language at once. A project that cannot be prepared is
//! refunded; a language that fails is not, and is asked for again on the
//! same project without paying again.
//!
//! The order carries a reference of Bardo's own, which the list of projects
//! echoes: an order whose answer was lost is looked up by it before anything
//! is sent again. Dubbing v2.5 keeps the timing of the source and gives the
//! whole sound back, voices and all, as FLAC behind a signed link.

use std::time::Duration;

use bardo_domain::{
    ApiKey, ContentLanguage, DubHandle, DubRequest, DubStanding, DubbedLine, Dubber, MadeDub,
    Provider, ProviderFailure, ProviderFailureKind,
};
use serde_json::Value;

use crate::elevenlabs::{form_failure, is_https, own_words, unexpected};
use crate::http::{FormPart, HttpRequest, HttpResponse, Transport, UreqTransport};
use crate::key_check::failure;
use crate::retry::{Backoff, Sleeper, thread_sleeper};

pub const DUBBING_URL: &str = "https://api.elevenlabs.io/v1/dubbing/project";
pub const DUBBING_MODEL: &str = "dubbing_v2.5";
/// The sound of the longest highlight as FLAC, with headroom.
pub const MAX_DUB_BYTES: u64 = 512 * 1024 * 1024;
/// How many pages of projects a lost order is looked for in, the newest
/// first: it was made moments ago.
const PAGES: usize = 5;

/// The tag ElevenLabs knows a language by. Portuguese is Brazil's, as in
/// everything else Bardo writes.
fn tag(language: ContentLanguage) -> &'static str {
    match language {
        ContentLanguage::Portuguese => "pt-BR",
        other => other.code(),
    }
}

/// The request that orders a dub.
pub fn order_request(key: &ApiKey, request: &DubRequest<'_>) -> HttpRequest {
    let text = |name: &'static str, value| FormPart::Text { name, value };
    HttpRequest::post_multipart(
        DUBBING_URL,
        &[
            FormPart::File {
                name: "file",
                file_name: request.file_name,
                content_type: "audio/wav",
                bytes: request.audio,
            },
            text("model_id", DUBBING_MODEL),
            text("target_language", tag(request.language)),
            text("reference", request.reference),
        ],
    )
    .header("xi-api-key", key.expose())
}

/// An id as it goes into an address: one the provider made, and nothing
/// that would lead anywhere else.
fn id(value: &Value) -> Option<String> {
    let id = value.as_str()?;
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-');
    (!id.is_empty() && id.len() <= 200 && id.chars().all(plain)).then(|| id.to_owned())
}

fn handle(project: &Value) -> Result<DubHandle, ProviderFailure> {
    Ok(DubHandle {
        project: id(&project["project_id"]).ok_or_else(|| unexpected("the dub has no project"))?,
        language: id(&project["language_ids"][0]),
    })
}

fn body(response: &HttpResponse) -> Result<Value, ProviderFailure> {
    serde_json::from_str(&response.body)
        .map_err(|error| unexpected(format!("unreadable dub: {error}")))
}

fn told(error: &Value) -> String {
    let code = error["code"].as_str().unwrap_or("no reason given");
    match error["message"].as_str() {
        Some(message) => format!("{message} ({code})"),
        None => code.to_owned(),
    }
}

fn accepted(response: HttpResponse) -> Result<HttpResponse, ProviderFailure> {
    if (200..=299).contains(&response.status) {
        Ok(response)
    } else {
        Err(failure(Provider::ElevenLabs, &response))
    }
}

fn lines(transcript: &Value) -> Result<Vec<DubbedLine>, ProviderFailure> {
    let time = |value: &Value| {
        value
            .as_f64()
            .filter(|s| s.is_finite() && *s >= 0.0)
            .and_then(|s| Duration::try_from_secs_f64(s).ok())
            .ok_or_else(|| unexpected("a timing of the dub is not a time"))
    };
    transcript["segments"]
        .as_array()
        .ok_or_else(|| unexpected("the dub has no words"))?
        .iter()
        // One the pipeline held back keeps the speech it had.
        .filter(|segment| segment["disabled"].as_bool() != Some(true))
        .filter_map(|segment| {
            let text = segment["translation"].as_str()?.trim();
            (!text.is_empty()).then_some((segment, text))
        })
        .map(|(segment, text)| {
            let start = time(&segment["start_s"])?;
            Ok(DubbedLine {
                text: text.to_owned(),
                start,
                end: time(&segment["end_s"])?.max(start),
            })
        })
        .collect()
}

/// Dubs speech with ElevenLabs over HTTPS.
pub struct ElevenLabsDubbing<T = UreqTransport> {
    /// For the order, whose upload may take a while and is never resent.
    paid: T,
    /// For everything else.
    free: T,
    backoff: Backoff,
    sleep: Sleeper,
}

impl ElevenLabsDubbing {
    /// Sending a few minutes of WAV over a slow connection.
    pub const TIMEOUT: Duration = Duration::from_secs(30 * 60);
    /// Fetching the same back.
    pub const FETCH_TIMEOUT: Duration = Duration::from_secs(15 * 60);

    pub fn new() -> Self {
        Self::with_transports(
            UreqTransport::for_paid_calls(Self::TIMEOUT),
            UreqTransport::https_only(Self::FETCH_TIMEOUT).with_max_body(MAX_DUB_BYTES),
        )
    }
}

impl Default for ElevenLabsDubbing {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Transport> ElevenLabsDubbing<T> {
    pub fn with_transports(paid: T, free: T) -> Self {
        Self {
            paid,
            free,
            backoff: Backoff::default(),
            sleep: thread_sleeper(),
        }
    }

    /// Replaces how the adapter waits between retries (tests record the
    /// waits instead).
    pub fn with_sleeper(mut self, sleep: Sleeper) -> Self {
        self.sleep = sleep;
        self
    }

    /// The transports of the order and of the rest.
    pub fn transports(&self) -> (&T, &T) {
        (&self.paid, &self.free)
    }

    fn answer(&self, key: &ApiKey, request: HttpRequest) -> Result<HttpResponse, ProviderFailure> {
        let request = request.header("xi-api-key", key.expose());
        self.backoff
            .send(&self.free, &request, &self.sleep)
            .map_err(|error| ProviderFailure::new(ProviderFailureKind::Unreachable, error.0))
    }

    fn free(&self, key: &ApiKey, request: HttpRequest) -> Result<HttpResponse, ProviderFailure> {
        accepted(self.answer(key, request)?)
    }

    fn read(&self, key: &ApiKey, url: String) -> Result<Value, ProviderFailure> {
        body(&self.free(key, HttpRequest::get(url))?)
    }

    /// `dub` with its language, which a project made a moment ago may not
    /// name yet.
    fn language(&self, key: &ApiKey, dub: &DubHandle) -> Result<Option<String>, ProviderFailure> {
        if dub.language.is_some() {
            return Ok(dub.language.clone());
        }
        let project = self.read(key, format!("{DUBBING_URL}/{}", dub.project))?;
        Ok(id(&project["language_ids"][0]))
    }
}

impl<T: Transport> Dubber for ElevenLabsDubbing<T> {
    fn order(&self, key: &ApiKey, request: &DubRequest<'_>) -> Result<DubHandle, ProviderFailure> {
        // Billed by the length of the speech as soon as it is taken
        // (ADR-0030).
        let response = self.backoff.send_paid(
            &self.paid,
            &order_request(key, request),
            own_words,
            &self.sleep,
        )?;
        if !(200..=299).contains(&response.status) {
            return Err(form_failure(&response));
        }
        handle(&body(&response)?)
    }

    fn find(&self, key: &ApiKey, reference: &str) -> Result<Option<DubHandle>, ProviderFailure> {
        let mut cursor: Option<String> = None;
        for _ in 0..PAGES {
            let mut query = form_urlencoded::Serializer::new(String::new());
            query.append_pair("page_size", "100");
            if let Some(cursor) = &cursor {
                query.append_pair("cursor", cursor);
            }
            let page = self.read(key, format!("{DUBBING_URL}?{}", query.finish()))?;
            let projects = page["projects"]
                .as_array()
                .ok_or_else(|| unexpected("the list of dubs is not one"))?;
            if let Some(found) = projects
                .iter()
                .find(|project| project["reference"].as_str() == Some(reference))
            {
                // A list never names the languages.
                let mut found = handle(found)?;
                found.language = self.language(key, &found)?;
                return Ok(Some(found));
            }
            match page["next_cursor"].as_str().filter(|next| !next.is_empty()) {
                Some(next) => cursor = Some(next.to_owned()),
                None => break,
            }
        }
        Ok(None)
    }

    fn look(&self, key: &ApiKey, dub: &DubHandle) -> Result<DubStanding, ProviderFailure> {
        let url = format!("{DUBBING_URL}/{}", dub.project);
        let response = self.answer(key, HttpRequest::get(&url))?;
        // Removed there by hand, there is nothing to wait for.
        if response.status == 404 {
            return Ok(DubStanding::Failed {
                detail: "the dub is no longer at ElevenLabs".to_owned(),
                again: false,
            });
        }
        let project = body(&accepted(response)?)?;
        match project["status"].as_str() {
            Some("failed") => return Ok(DubStanding::Refused(told(&project["error"]))),
            Some("rejected") => {
                let why = "ElevenLabs rejected the speech".to_owned();
                return Ok(DubStanding::Refused(why));
            }
            _ => {}
        }
        let Some(language) = dub
            .language
            .clone()
            .or_else(|| id(&project["language_ids"][0]))
        else {
            return Ok(DubStanding::Working);
        };
        let target = self.read(key, format!("{url}/language/{language}"))?;
        Ok(match target["status"].as_str() {
            Some("completed" | "stale") => DubStanding::Done,
            Some("failed") => DubStanding::Failed {
                detail: told(&target["error"]),
                // Not told, it is worth trying: it costs nothing.
                again: target["error"]["retryable"].as_bool() != Some(false),
            },
            _ => DubStanding::Working,
        })
    }

    fn again(
        &self,
        key: &ApiKey,
        dub: &DubHandle,
        language: ContentLanguage,
    ) -> Result<DubHandle, ProviderFailure> {
        let request = HttpRequest::post_json(
            format!("{DUBBING_URL}/{}/language", dub.project),
            serde_json::json!({ "target_language": tag(language) }).to_string(),
        )
        .header("xi-api-key", key.expose());
        let response = self
            .backoff
            .send_paid(&self.paid, &request, own_words, &self.sleep)?;
        let target = body(&accepted(response)?)?;
        Ok(DubHandle {
            project: dub.project.clone(),
            language: Some(
                id(&target["language_id"])
                    .ok_or_else(|| unexpected("the dub asked again has no language"))?,
            ),
        })
    }

    fn fetch(&self, key: &ApiKey, dub: &DubHandle) -> Result<MadeDub, ProviderFailure> {
        let language = self
            .language(key, dub)?
            .ok_or_else(|| unexpected("the dub has no language"))?;
        let target = format!("{DUBBING_URL}/{}/language/{language}", dub.project);
        let made = self.read(key, target.clone())?;
        let link = made["outputs"]["lossless_audio"]
            .as_str()
            .filter(|link| is_https(link))
            .ok_or_else(|| unexpected("the dub has no sound"))?;
        let lines = lines(&self.read(key, format!("{target}/transcript"))?)?;
        // The link is signed: no key goes with it.
        let sound = self
            .free
            .send_for_bytes(&HttpRequest::get(link), MAX_DUB_BYTES)
            .map_err(|error| ProviderFailure::new(ProviderFailureKind::Unreachable, error.0))?;
        match sound.status {
            200..=299 if !sound.bytes.is_empty() => Ok(MadeDub {
                audio: sound.bytes,
                lines,
                model: made["model_id"]
                    .as_str()
                    .unwrap_or(DUBBING_MODEL)
                    .to_owned(),
            }),
            200..=299 => Err(unexpected("the sound of the dub is empty")),
            status => Err(ProviderFailure::new(
                ProviderFailureKind::ProviderDown,
                format!("the sound of the dub did not come (HTTP {status})"),
            )),
        }
    }

    fn forget(&self, key: &ApiKey, dub: &DubHandle) -> Result<(), ProviderFailure> {
        self.free(
            key,
            HttpRequest::delete(format!("{DUBBING_URL}/{}", dub.project)),
        )
        .map(drop)
    }

    fn wait(&self, looks: u32) -> Duration {
        // A dub takes about as long as the speech: a short one is there
        // soon, and nobody waits by a long one.
        Duration::from_secs(match looks {
            0..=5 => 5,
            6..=20 => 10,
            _ => 20,
        })
    }
}
