//! What a cassette says, and what makes one unusable.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

use crate::player::Recording;

/// A file of cassettes: one per provider in the repository
/// (`e2e/qa/cassettes/`), and the one a packed folder holds, where the
/// order says which cassette is tried first.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cassettes {
    #[serde(default)]
    pub cassette: Vec<Cassette>,
}

/// One recorded exchange.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cassette {
    pub id: String,
    /// The kind of call, in words.
    pub call: String,
    /// `plan` when the user's own plan answers instead of an API key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth: Option<String>,
    #[serde(default)]
    pub player: PlayedBy,
    pub origin: Origin,
    /// The day of the live call, `YYYY-MM-DD`: a captured cassette's only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captured_on: Option<String>,
    /// Whether the capture run is to record it.
    pub capture: bool,
    /// Why the capture run leaves it out, and only then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why_not_captured: Option<String>,
    /// How many times it may be played from its start; any number when
    /// absent. A refusal played once lets the next cassette answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plays: Option<u32>,
    pub step: Vec<Step>,
}

/// Who plays a cassette.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PlayedBy {
    /// The replay transport, inside Bardo.
    #[default]
    Transport,
    /// A program in place of the user's own (`crates/ai/standin`), or a
    /// stand-in server: the replay transport sees none of it.
    StandIn,
}

/// Where the answers come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Origin {
    /// Recorded from a live call.
    Captured,
    /// Written from the provider's documentation.
    Written,
}

impl Origin {
    pub fn code(self) -> &'static str {
        match self {
            Origin::Captured => "captured",
            Origin::Written => "written",
        }
    }
}

/// One request and what it gets. A stand-in's step has only `folder` or
/// `file`.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    /// `{anything}` stands for any piece of it: the bucket's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
    /// `{anything}` stands for a piece of the path without a slash,
    /// `{anything...}` for one that may hold some.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The recorded answer (`.http`: status line, headers, blank line,
    /// body), or a `.json` file for a plain 200 with that body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    /// No answer instead: `not-sent` (the request never left) or
    /// `unanswered` (it left, and nothing came back).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fails: Option<Failure>,
    /// How long the answer takes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wait_ms: Option<u64>,
    /// The request may come any number of times, or none, before the next's
    /// (the chunks of an upload, a status asked now and then).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub many: bool,
    /// What a stand-in is given: a file, or a folder of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stand_in: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub media: Option<Media>,
    /// A text of an earlier request of this play, put in the answer: a
    /// reference Bardo made up and later looks for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub echo: Option<Echo>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub query: BTreeMap<String, Expected>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, Expected>,
    /// By JSON pointer (`/generationConfig/responseMimeType`). A form's
    /// fields are read as one flat object.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub body: BTreeMap<String, Expected>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Failure {
    NotSent,
    Unanswered,
}

/// A real picture, clip or sound in place of the recording's stand-in
/// bytes, or what a model said (`.json`, `.txt`) in place of its words.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Media {
    pub file: String,
    /// Where its base64 goes in a JSON body, by JSON pointer, or its text
    /// as it is; without it the file is the whole body.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<String>,
}

/// A text a play was sent and sends back.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Echo {
    /// The step that was sent it, from 1.
    pub step: usize,
    /// Where it was in that request's body, by JSON pointer.
    pub field: String,
    /// The text of this answer it takes the place of, by JSON pointer.
    pub at: String,
}

/// What a field of a request must be.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Expected {
    Bool(bool),
    Number(i64),
    /// The whole text; `{anything}` stands for any piece of it.
    Text(String),
    Contains(Contains),
    Present(Present),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contains {
    pub contains: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Present {
    pub present: bool,
}

impl Cassettes {
    pub fn read(file: &Path) -> anyhow::Result<Self> {
        let text =
            std::fs::read_to_string(file).with_context(|| format!("reading {}", file.display()))?;
        toml::from_str(&text).with_context(|| format!("reading {}", file.display()))
    }

    /// Everything wrong with these cassettes, whose files are under
    /// `root`.
    pub fn problems(&self, root: &Path) -> Vec<String> {
        let mut problems = Vec::new();
        let mut ids = BTreeSet::new();
        for cassette in &self.cassette {
            if !ids.insert(&cassette.id) {
                problems.push(format!("{}: two cassettes share this id", cassette.id));
            }
            cassette.problems(root, &mut problems);
        }
        problems
    }
}

impl Cassette {
    fn problems(&self, root: &Path, problems: &mut Vec<String>) {
        let mut wrong = |what: String| problems.push(format!("{}: {what}", self.id));
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if self.id.is_empty() || !self.id.chars().all(plain) {
            wrong("an id is lowercase letters, digits and hyphens".into());
        }
        if self.call.is_empty() {
            wrong("say what the call is".into());
        }
        if self.auth.as_deref().is_some_and(|auth| auth != "plan") {
            wrong("auth is `plan` or absent".into());
        }
        if (self.origin == Origin::Captured) != self.captured_on.is_some() {
            wrong("a captured cassette says its day, and only that one".into());
        }
        if self.capture == self.why_not_captured.is_some() {
            wrong("say why it is not captured, and only then".into());
        }
        if self.plays == Some(0) {
            wrong("it can never be played".into());
        }
        if self.step.is_empty() {
            wrong("no step".into());
        }
        for (at, step) in self.step.iter().enumerate() {
            let found = match self.player {
                PlayedBy::Transport => step.replayed_problems(root),
                PlayedBy::StandIn => step.stand_in_problems(root),
            };
            for what in found {
                wrong(format!("step {}: {what}", at + 1));
            }
            if step
                .echo
                .as_ref()
                .is_some_and(|echo| echo.step == 0 || echo.step > at)
            {
                wrong(format!("step {}: it echoes a step before it", at + 1));
            }
        }
    }
}

impl Step {
    fn stand_in_problems(&self, root: &Path) -> Vec<String> {
        let mut problems = Vec::new();
        match &self.stand_in {
            None => problems.push("name the stand-in's file or folder".into()),
            Some(path) if !inside(path) || !root.join(path).exists() => {
                problems.push(format!("{path} is missing"));
            }
            Some(_) => {}
        }
        if self.method.is_some() || self.answer.is_some() || self.host.is_some() {
            problems.push("a stand-in plays no request of the replay transport".into());
        }
        problems
    }

    /// A media file under `.models/` is too large for the repository and is
    /// fetched where the journeys play. Until then, only playing it fails.
    pub(crate) fn waits_for_a_fetch(&self, root: &Path) -> bool {
        self.media.as_ref().is_some_and(|media| {
            media.file.starts_with(".models/")
                && inside(&media.file)
                && !root.join(&media.file).exists()
        })
    }

    fn replayed_problems(&self, root: &Path) -> Vec<String> {
        let mut problems = Vec::new();
        if !self
            .method
            .as_deref()
            .is_some_and(|method| ["GET", "POST", "PUT", "DELETE"].contains(&method))
        {
            problems.push("method is GET, POST, PUT or DELETE".into());
        }
        if !self.host.as_deref().is_some_and(|host| {
            !host.is_empty() && !host.contains('/') && host.to_ascii_lowercase() == host
        }) {
            problems.push("host is a name in lowercase, without a scheme".into());
        }
        if !self
            .path
            .as_deref()
            .is_some_and(|path| path.starts_with('/') && !path.contains('?'))
        {
            problems.push("path starts with `/` and leaves the query out".into());
        }
        for pointer in self.body.keys() {
            if !(pointer.is_empty() || pointer.starts_with('/')) {
                problems.push(format!("body field {pointer} is not a JSON pointer"));
            }
        }
        if self.stand_in.is_some() {
            problems.push("only a stand-in's step has `stand_in`".into());
        }
        if self.answer.is_some() == self.fails.is_some() {
            problems.push("a step has an `answer` or `fails`".into());
        }
        if self.answer.is_none() && self.media.is_some() {
            problems.push("media needs an answer to go in".into());
        }
        if self.answer.is_some()
            && !self.waits_for_a_fetch(root)
            && let Err(error) = Recording::load(root, self)
        {
            problems.push(format!("{error:#}"));
        }
        problems
    }
}

/// Whether `path` stays under the folder it is relative to.
pub(crate) fn inside(path: &str) -> bool {
    !path.is_empty()
        && !path.contains('\\')
        && Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_)))
}
