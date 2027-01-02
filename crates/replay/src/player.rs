//! Plays the cassettes of a folder.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use anyhow::{Context as _, bail, ensure};
use base64::Engine as _;
use serde_json::Value;

use crate::cassette::{Cassette, Cassettes, Echo, Failure, PlayedBy, Step, inside};
use crate::log::{Entry, Held, Outcome, Played};
use crate::matching::{Parts, Request};

/// A recorded answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    /// Names in lowercase.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// Why a request got no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoAnswer {
    /// Nothing was recorded for it (or the folder cannot be played): it
    /// did not leave, and the journey fails.
    Unmatched(String),
    /// Recorded as a request that never left.
    NotSent(String),
    /// Recorded as a request whose answer never came.
    Unanswered(String),
}

/// Answers requests from the cassettes of one folder.
pub struct Player {
    /// None in a process that was told of no folder: it has no log either.
    folder: Option<PathBuf>,
    /// Or why the folder cannot be played: every request then fails, none
    /// falls through to the network.
    cassettes: Result<Vec<Cassette>, String>,
}

/// The player of the folder `BARDO_QA_CASSETTES` names, decided once for
/// the process. None, so the network, only when the variable says
/// [`crate::NETWORK`] and a capture guards what leaves
/// ([`crate::install`]). Without the variable the player refuses everything:
/// the background agent is started by Task Scheduler, not by Bardo, and
/// must not post for real because nobody told it of the recordings.
pub fn active() -> Option<&'static Player> {
    static ACTIVE: OnceLock<Option<Player>> = OnceLock::new();
    ACTIVE
        .get_or_init(|| match std::env::var_os(crate::FOLDER_VARIABLE) {
            Some(value) if value == crate::NETWORK => {
                crate::capture().is_none().then(Player::unguarded)
            }
            Some(folder) => Some(Player::open(folder)),
            None => Some(Player::untold()),
        })
        .as_ref()
}

impl Player {
    pub fn open(folder: impl Into<PathBuf>) -> Self {
        let folder = folder.into();
        let cassettes = load(&folder).map_err(|error| format!("{error:#}"));
        Self {
            folder: Some(folder),
            cassettes,
        }
    }

    /// One that refuses every request.
    pub fn untold() -> Self {
        Self {
            folder: None,
            cassettes: Err(format!("{} is not set", crate::FOLDER_VARIABLE)),
        }
    }

    /// One in a process told to reach the network with nothing to keep what
    /// it pays for within bounds: only the capture run has that.
    fn unguarded() -> Self {
        Self {
            folder: None,
            cassettes: Err("only a capture run reaches the network".into()),
        }
    }

    /// The answer recorded for `request`, after the wait its step asks
    /// for. Blocking.
    pub fn answer(&self, request: &Request<'_>) -> Result<Answer, NoAnswer> {
        let parts = Parts::of(request);
        let holds = self
            .folder
            .as_deref()
            .map(|folder| crate::private::held(folder, request.body))
            .unwrap_or_default();
        let (answer, wait) = self.find(&parts, holds)?;
        std::thread::sleep(wait);
        answer
    }

    /// Picks the step and writes it down, with the log held; the wait
    /// comes after, so a slow answer keeps no other request waiting.
    #[allow(clippy::type_complexity)]
    fn find(
        &self,
        parts: &Parts,
        holds: Vec<String>,
    ) -> Result<(Result<Answer, NoAnswer>, Duration), NoAnswer> {
        let unmatched =
            |why: String| NoAnswer::Unmatched(format!("qa-replay: {}: {why}", parts.address()));
        let unwritten = |error: std::io::Error| unmatched(format!("the log: {error}"));
        let Some(folder) = &self.folder else {
            return Err(unmatched(
                self.cassettes.as_ref().err().cloned().unwrap_or_default(),
            ));
        };
        let mut log = Held::open(folder).map_err(unwritten)?;
        let mut entry = Entry::of(parts);
        entry.holds = holds;
        let found = match &self.cassettes {
            Ok(cassettes) => choose(cassettes, &log.entries, parts),
            Err(why) => Err(why.clone()),
        };
        let found = found.and_then(|(cassette, played)| {
            let step = &cassette.step[played.step];
            let answer = match step.fails {
                Some(Failure::NotSent) => Err(NoAnswer::NotSent(
                    "qa-replay: recorded as never sent".into(),
                )),
                Some(Failure::Unanswered) => Err(NoAnswer::Unanswered(
                    "qa-replay: recorded as never answered".into(),
                )),
                None => Recording::load(folder, step)
                    .and_then(|recording| match &step.echo {
                        Some(echo) => echoed(recording.answer, echo, &log.entries, &played),
                        None => Ok(recording.answer),
                    })
                    .map(Ok)
                    .map_err(|error| format!("{}: {error:#}", cassette.id))?,
            };
            Ok((answer, step.wait_ms.unwrap_or(0), played))
        });
        match found {
            Ok((answer, wait, played)) => {
                entry.outcome = if answer.is_ok() {
                    Outcome::Answered
                } else {
                    Outcome::Failed
                };
                entry.played = Some(played);
                log.write(&entry).map_err(unwritten)?;
                Ok((answer, Duration::from_millis(wait)))
            }
            Err(why) => {
                entry.reason = Some(why.clone());
                log.write(&entry).map_err(unwritten)?;
                Err(unmatched(why))
            }
        }
    }
}

/// `answer` with what `echo` names in it, as this play was sent it.
fn echoed(
    mut answer: Answer,
    echo: &Echo,
    entries: &[Entry],
    play: &Played,
) -> anyhow::Result<Answer> {
    let sent = (entries.iter().rev())
        .find(|entry| {
            entry.played.as_ref().is_some_and(|played| {
                played.cassette == play.cassette
                    && played.play == play.play
                    && played.step + 1 == echo.step
            })
        })
        .and_then(|entry| entry.body.pointer(&echo.field))
        .and_then(Value::as_str)
        .with_context(|| format!("step {} was sent no {}", echo.step, echo.field))?;
    let mut body: Value = serde_json::from_slice(&answer.body).context("an echo needs JSON")?;
    match body.pointer_mut(&echo.at) {
        Some(Value::String(held)) => sent.clone_into(held),
        _ => bail!("the answer has no text at {}", echo.at),
    }
    answer.body = serde_json::to_vec(&body)?;
    Ok(answer)
}

fn load(folder: &Path) -> anyhow::Result<Vec<Cassette>> {
    let cassettes = Cassettes::read(&folder.join(crate::library::PACKED))?;
    let problems = cassettes.problems(folder);
    ensure!(problems.is_empty(), "{}", problems.join("; "));
    Ok(cassettes.cassette)
}

/// The step that answers `parts`:
///
/// 1. the step a cassette already playing waits for (a `many` step may be
///    passed over), or its `many` step again, the one started last first;
/// 2. the start of the first cassette that may still be played.
fn choose<'a>(
    cassettes: &'a [Cassette],
    entries: &[Entry],
    parts: &Parts,
) -> Result<(&'a Cassette, Played), String> {
    // Every play so far in the order they started, at its last step.
    let mut plays: Vec<Played> = Vec::new();
    for played in entries.iter().filter_map(|entry| entry.played.as_ref()) {
        match plays
            .iter_mut()
            .find(|known| known.cassette == played.cassette && known.play == played.play)
        {
            Some(known) => known.step = played.step,
            None => plays.push(played.clone()),
        }
    }
    let mut near = Vec::new();
    let mut try_step = |cassette: &Cassette, step: usize| {
        let recorded = &cassette.step[step];
        if parts.is(recorded) {
            return true;
        }
        if parts.goes_to(recorded)
            && let Some(what) = parts.differs(recorded)
        {
            near.push(format!("{} step {}: {what}", cassette.id, step + 1));
        }
        false
    };
    for played in plays.iter().rev() {
        let Some(cassette) = cassettes.iter().find(|one| one.id == played.cassette) else {
            continue;
        };
        // A `many` step may not come at all: a file sent in one piece.
        let mut next = played.step + 1;
        while cassette.step.get(next).is_some_and(|step| step.many) && !try_step(cassette, next) {
            next += 1;
        }
        let step = if next < cassette.step.len() && try_step(cassette, next) {
            next
        } else if cassette.step.get(played.step).is_some_and(|step| step.many)
            && try_step(cassette, played.step)
        {
            played.step
        } else {
            continue;
        };
        return Ok((
            cassette,
            Played {
                step,
                ..played.clone()
            },
        ));
    }
    let mut spent = Vec::new();
    for cassette in cassettes
        .iter()
        .filter(|one| one.player == PlayedBy::Transport)
    {
        let play = plays
            .iter()
            .filter(|played| played.cassette == cassette.id)
            .count() as u32;
        if !try_step(cassette, 0) {
            continue;
        }
        if cassette.plays.is_some_and(|most| play >= most) {
            spent.push(cassette.id.as_str());
            continue;
        }
        return Ok((
            cassette,
            Played {
                cassette: cassette.id.clone(),
                play,
                step: 0,
                origin: cassette.origin,
            },
        ));
    }
    near.dedup();
    let mut why = "no recording answers it".to_owned();
    if !spent.is_empty() {
        why.push_str(&format!("; played out: {}", spent.join(", ")));
    }
    if !near.is_empty() {
        why.push_str(&format!("; nearest: {}", near.join(", ")));
    }
    Err(why)
}

/// A step's answer read from its files.
pub(crate) struct Recording {
    pub answer: Answer,
}

impl Recording {
    pub(crate) fn load(root: &Path, step: &Step) -> anyhow::Result<Self> {
        let path = step.answer.as_deref().context("the step has no answer")?;
        ensure!(inside(path), "{path} leaves the folder");
        let raw = std::fs::read(root.join(path)).with_context(|| format!("{path} is missing"))?;
        let mut answer = if path.ends_with(".json") {
            Answer {
                status: 200,
                headers: vec![("content-type".to_owned(), "application/json".to_owned())],
                body: raw,
            }
        } else {
            parse(&raw).with_context(|| format!("{path} is not a recorded response"))?
        };
        if let Some(media) = &step.media {
            ensure!(inside(&media.file), "{} leaves the folder", media.file);
            let bytes = std::fs::read(root.join(&media.file))
                .with_context(|| format!("{} is missing", media.file))?;
            match &media.at {
                None => answer.body = bytes,
                Some(at) => {
                    let mut body: Value = serde_json::from_slice(&answer.body)
                        .with_context(|| format!("{path} is not JSON, and media goes in it"))?;
                    match body.pointer_mut(at) {
                        Some(Value::String(held)) => {
                            *held = if is_text(&media.file) {
                                String::from_utf8(bytes)
                                    .with_context(|| format!("{} is not text", media.file))?
                            } else {
                                base64::engine::general_purpose::STANDARD.encode(bytes)
                            };
                        }
                        _ => bail!("{path} has no text at {at}"),
                    }
                    answer.body = serde_json::to_vec(&body)?;
                }
            }
        }
        let length = answer.body.len().to_string();
        for (name, value) in &mut answer.headers {
            if name == "content-length" {
                value.clone_from(&length);
            }
        }
        Ok(Self { answer })
    }
}

/// Whether a model said what `file` holds (a plan, a page), rather than
/// sent it: it goes in an answer as it is.
fn is_text(file: &str) -> bool {
    let kind = Path::new(file).extension().and_then(|kind| kind.to_str());
    matches!(kind, Some("json" | "txt"))
}

/// A recorded response: the status line, headers, a blank line and the
/// body. A text's line endings may be CRLF (Windows checkouts).
fn parse(raw: &[u8]) -> Option<Answer> {
    let text = std::str::from_utf8(raw)
        .ok()
        .map(|text| text.replace("\r\n", "\n").into_bytes());
    let raw = text.as_deref().unwrap_or(raw);
    let at = raw.windows(2).position(|pair| pair == b"\n\n")?;
    let head = std::str::from_utf8(&raw[..at]).ok()?;
    let mut lines = head.lines();
    let status = lines.next()?.split_whitespace().nth(1)?.parse().ok()?;
    let headers = lines
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_ascii_lowercase(), value.trim().to_owned()))
        .collect();
    Some(Answer {
        status,
        headers,
        body: raw[at + 2..].to_vec(),
    })
}
