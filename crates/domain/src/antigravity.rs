//! The user's own Antigravity command line (`agy`), through which Google's
//! text can be written from the usage of their Google AI plan (#577,
//! ADR-0061, `docs/spec/openai-and-google.md`, *The Google AI plan*).
//!
//! Bardo never signs in to it, never reads its tokens and never writes its
//! settings: it finds the program, reads its version, sign-in state,
//! models, quota and who its settings say pays, and makes one tiny run to
//! prove a plan run works with every tool denied. Which installation is
//! used is always the user's choice: a file they chose wins over the ones
//! found, and a chosen file that is gone is reported, never replaced.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::ClaudeCodeVersion;

/// An Antigravity command line version, `major.minor.patch`, as
/// `agy --version` prints it (`1.5.30`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AntigravityVersion(pub ClaudeCodeVersion);

impl AntigravityVersion {
    /// The oldest version Bardo runs: `agy usage --json` reads the plan's
    /// quota without a run from 1.5.22 on, and every flag a run passes
    /// (`--settings`, `--input-format stream-json`,
    /// `--disable-slash-commands`, `--sandbox`) is older.
    pub const MINIMUM: AntigravityVersion = AntigravityVersion(ClaudeCodeVersion::new(1, 5, 22));

    pub const fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self(ClaudeCodeVersion::new(major, minor, patch))
    }

    /// The first word of `text` that is three numbers joined by dots.
    pub fn parse(text: &str) -> Option<Self> {
        ClaudeCodeVersion::parse(text).map(Self)
    }

    /// Whether Bardo runs this version.
    pub fn is_supported(self) -> bool {
        self >= Self::MINIMUM
    }
}

impl fmt::Display for AntigravityVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// What the program's own `settings.json` says about who pays its
/// requests, read and never written. A key missing from the file is its
/// default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AntigravitySettings {
    /// `useG1Credits`: AI credits pay once the plan's quota is used up.
    /// Bardo's runs turn it off for themselves (`--settings`), so it is a
    /// fact on the card, never a reason to stop.
    pub ai_credits_on: bool,
    /// `modelProvider`, when set: `"gemini"` sends the requests to the
    /// Gemini API with the key in `GEMINI_API_KEY`.
    pub model_provider: Option<String>,
    /// `gcp` is there: the program signed in with a Google Cloud project,
    /// which pays.
    pub cloud_project: bool,
}

/// Who the program's settings say would pay a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AntigravityPayer {
    /// The Google AI plan.
    Plan,
    /// A Gemini API key (`modelProvider: "gemini"`) or another provider
    /// this Bardo does not know: billed in dollars, not the plan.
    Key,
    /// A Google Cloud project (`gcp`).
    CloudProject,
}

impl AntigravitySettings {
    /// Who pays, as far as the settings tell. Any `modelProvider` but the
    /// empty default is taken for a key, so a provider a later program
    /// adds never reads as the plan.
    pub fn payer(&self) -> AntigravityPayer {
        if self
            .model_provider
            .as_deref()
            .is_some_and(|provider| !provider.trim().is_empty())
        {
            AntigravityPayer::Key
        } else if self.cloud_project {
            AntigravityPayer::CloudProject
        } else {
            AntigravityPayer::Plan
        }
    }
}

/// One of the plan's quota buckets, as `agy usage --json` lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotaBucket {
    /// What the bucket is about (a model or a group of models), as the
    /// program names it.
    pub name: String,
    /// How much is left, in percent, when the program says.
    pub remaining_percent: Option<u8>,
    /// When the bucket fills again, when the program says.
    pub resets_at: Option<SystemTime>,
}

/// The plan's quota, as `agy usage --json` last said.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AntigravityQuota {
    pub buckets: Vec<QuotaBucket>,
}

impl AntigravityQuota {
    /// Whether any bucket is used up.
    pub fn any_used_up(&self) -> bool {
        self.buckets
            .iter()
            .any(|bucket| bucket.remaining_percent == Some(0))
    }
}

/// The slugs `agy models` lists: a model and its effort in one name, as
/// `gemini-4-neon-high`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AntigravityModels {
    pub slugs: Vec<String>,
}

/// The efforts a slug may end with, lowest first, as the program names
/// them.
pub const SLUG_EFFORTS: [&str; 8] = [
    "extra-low",
    "minimal",
    "low",
    "medium",
    "high",
    "xhigh",
    "max",
    "none",
];

impl AntigravityModels {
    /// The slugs for `model` (`gemini-4-neon`): `model` itself, or `model`
    /// followed by one of [`SLUG_EFFORTS`]. A longer model sharing the
    /// prefix (`gemini-4-neon-lite-high`) is not one of them.
    pub fn slugs_for(&self, model: &str) -> Vec<&str> {
        self.slugs
            .iter()
            .map(String::as_str)
            .filter(|slug| {
                *slug == model
                    || slug
                        .strip_prefix(model)
                        .and_then(|rest| rest.strip_prefix('-'))
                        .is_some_and(|effort| SLUG_EFFORTS.contains(&effort))
            })
            .collect()
    }

    /// The slug for `model` at its lowest listed effort (`none` counts
    /// as no effort at all, after the others).
    pub fn lowest(&self, model: &str) -> Option<&str> {
        let rank = |slug: &str| {
            slug.strip_prefix(model)
                .and_then(|rest| rest.strip_prefix('-'))
                .and_then(|effort| SLUG_EFFORTS.iter().position(|known| *known == effort))
                .unwrap_or(SLUG_EFFORTS.len())
        };
        self.slugs_for(model)
            .into_iter()
            .min_by_key(|slug| rank(slug))
    }

    /// Whether the plan offers `model` at any effort.
    pub fn offers(&self, model: &str) -> bool {
        !self.slugs_for(model).is_empty()
    }

    /// The slug a plan run of `model` at `effort` (`medium`, as the key
    /// route sends it) is given (#578): that effort when it is listed,
    /// else the nearest listed one (the lower of two as near), else
    /// `model` alone when that is listed. `None` when the plan does not
    /// list `model` at all.
    pub fn slug_for(&self, model: &str, effort: &str) -> Option<&str> {
        let rank = |effort: &str| SLUG_EFFORTS.iter().position(|known| *known == effort);
        let wanted = rank(effort);
        let mut best: Option<(usize, usize, &str)> = None;
        let mut bare = None;
        for slug in self.slugs_for(model) {
            let Some(listed) = slug
                .strip_prefix(model)
                .and_then(|rest| rest.strip_prefix('-'))
                .and_then(rank)
                // `none` is no effort at all: only taken as the bare model.
                .filter(|listed| SLUG_EFFORTS[*listed] != "none")
            else {
                bare = Some(slug);
                continue;
            };
            let distance = wanted.map_or(listed, |wanted| wanted.abs_diff(listed));
            if best.is_none_or(|(near, lower, _)| (distance, listed) < (near, lower)) {
                best = Some((distance, listed, slug));
            }
        }
        best.map(|(_, _, slug)| slug).or(bare)
    }
}

/// Why something asked of the Antigravity command line did not work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AntigravityFailureKind {
    /// The file is not there (any more).
    Missing,
    /// The file runs, but does not answer as the Antigravity command line
    /// does.
    NotAntigravity,
    /// It could not be started, or it said nothing in time.
    Unreachable,
    /// It is not signed in (`authentication required`).
    NotSignedIn,
    /// The run's `init` event did not show every tool denied (its
    /// permission mode was not `strict`): it was ended before Bardo's
    /// request was trusted, and the route is not offered.
    ToolsNotDenied,
    /// The plan's quota is used up.
    LimitReached,
    /// The plan lacks the model asked for (an unknown `--model`).
    ModelMissing,
    /// It ended with an error Bardo does not tell apart.
    Failed,
}

/// A failure with what the program said. The detail is for the log; the
/// screens speak from the kind.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{kind:?}: {detail}")]
pub struct AntigravityFailure {
    pub kind: AntigravityFailureKind,
    pub detail: String,
}

impl AntigravityFailure {
    pub fn new(kind: AntigravityFailureKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: detail.into(),
        }
    }
}

/// What the tiny run found beyond its answer, for the slice that writes
/// text on the plan (#578).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TinyRunReport {
    /// The `init` event came before anything was written to the run, so
    /// a request can be held back until the tools are seen denied.
    pub init_before_input: bool,
    /// The tools the `init` event listed (all denied).
    pub tools: Vec<String>,
    /// The conversation the run was kept as (`conversation_id`), when it
    /// named one.
    pub conversation: Option<String>,
}

/// The user's Antigravity command line: finding it, asking it, and one
/// tiny plan run. Each call starts the program and waits for it, so none
/// runs on the UI thread.
pub trait Antigravity: Send + Sync {
    /// The installations found on `PATH` and in the installer's folder,
    /// in that order, each once.
    fn find(&self) -> Vec<PathBuf>;

    /// `agy --version`.
    fn version(&self, program: &Path) -> Result<AntigravityVersion, AntigravityFailure>;

    /// `agy login --status`: whether it is signed in. It never signs in.
    fn signed_in(&self, program: &Path) -> Result<bool, AntigravityFailure>;

    /// The program's `settings.json`, read and never written; a missing
    /// file is every default.
    fn settings(&self) -> Result<AntigravitySettings, AntigravityFailure>;

    /// `agy models`.
    fn models(&self, program: &Path) -> Result<AntigravityModels, AntigravityFailure>;

    /// `agy usage --json`.
    fn quota(&self, program: &Path) -> Result<AntigravityQuota, AntigravityFailure>;

    /// One tiny plan run of `slug` (a one-word answer), with every tool
    /// denied and isolated as every plan run is: it proves the plan
    /// answers through this program before any job relies on it.
    fn tiny_run(&self, program: &Path, slug: &str) -> Result<TinyRunReport, AntigravityFailure>;

    /// `tiny_run`, given up while it waits for its turn once `stop` is
    /// asked (a job's check before its first plan run, #578).
    fn tiny_run_until(
        &self,
        program: &Path,
        slug: &str,
        stop: &crate::Stop,
    ) -> Result<TinyRunReport, AntigravityFailure> {
        let _ = stop;
        self.tiny_run(program, slug)
    }

    /// Writes `request` on the plan (#578): one run of `slug`, isolated as
    /// the tiny run is, whose request is written only once the run shows
    /// every tool denied. `model` is the Gemini model the slug is of, which
    /// the answer and its failures are recorded under. Text only: a
    /// request with pictures is refused before anything runs. At most two
    /// runs go at once; `stop` ends a run and every process it started.
    fn write(
        &self,
        program: &Path,
        slug: &str,
        model: &str,
        request: &crate::TextRequest,
        stop: &crate::Stop,
    ) -> Result<crate::GeneratedText, crate::ProviderFailure>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_minimum_is_1_5_22() {
        assert!(AntigravityVersion::new(1, 5, 22).is_supported());
        assert!(AntigravityVersion::new(1, 5, 30).is_supported());
        assert!(AntigravityVersion::new(2, 0, 0).is_supported());
        assert!(!AntigravityVersion::new(1, 5, 21).is_supported());
        assert_eq!(AntigravityVersion::MINIMUM.to_string(), "1.5.22");
        assert_eq!(
            AntigravityVersion::parse("1.5.30\n"),
            Some(AntigravityVersion::new(1, 5, 30))
        );
        assert_eq!(AntigravityVersion::parse("Error: x"), None);
    }

    #[test]
    fn only_settings_with_no_key_and_no_project_let_the_plan_pay() {
        assert_eq!(
            AntigravitySettings::default().payer(),
            AntigravityPayer::Plan
        );
        let credits = AntigravitySettings {
            ai_credits_on: true,
            ..AntigravitySettings::default()
        };
        assert_eq!(credits.payer(), AntigravityPayer::Plan);
        let empty = AntigravitySettings {
            model_provider: Some(" ".into()),
            ..AntigravitySettings::default()
        };
        assert_eq!(empty.payer(), AntigravityPayer::Plan);
        for provider in ["gemini", "vertex", "something-later"] {
            let key = AntigravitySettings {
                model_provider: Some(provider.into()),
                cloud_project: true,
                ..AntigravitySettings::default()
            };
            assert_eq!(key.payer(), AntigravityPayer::Key, "{provider}");
        }
        let cloud = AntigravitySettings {
            cloud_project: true,
            ..AntigravitySettings::default()
        };
        assert_eq!(cloud.payer(), AntigravityPayer::CloudProject);
    }

    #[test]
    fn slugs_are_matched_by_model_and_effort() {
        let models = AntigravityModels {
            slugs: [
                "gemini-4-neon-high",
                "gemini-4-neon-low",
                "gemini-4-neon-medium",
                "gemini-4-neon-lite-high",
                "gemini-4-carbon",
                "gemini-3.5-flash-extra-low",
                "claude-opus-5-5-low",
            ]
            .map(String::from)
            .to_vec(),
        };
        assert_eq!(
            models.slugs_for("gemini-4-neon"),
            [
                "gemini-4-neon-high",
                "gemini-4-neon-low",
                "gemini-4-neon-medium"
            ]
        );
        assert_eq!(models.lowest("gemini-4-neon"), Some("gemini-4-neon-low"));
        assert_eq!(models.lowest("gemini-4-carbon"), Some("gemini-4-carbon"));
        assert_eq!(
            models.lowest("gemini-3.5-flash"),
            Some("gemini-3.5-flash-extra-low")
        );
        assert!(!models.offers("gemini-3.5-flash-lite"));
        assert!(!models.offers("gemini-4"));
    }

    #[test]
    fn a_runs_slug_is_the_effort_asked_or_the_nearest_listed() {
        let models = AntigravityModels {
            slugs: [
                "gemini-4-neon-low",
                "gemini-4-neon-high",
                "gemini-4-carbon-max",
                "gemini-4-carbon-minimal",
                "gemini-4-hydrogen",
                "gemini-4-argon-none",
            ]
            .map(String::from)
            .to_vec(),
        };
        assert_eq!(
            models.slug_for("gemini-4-neon", "high"),
            Some("gemini-4-neon-high")
        );
        // Medium sits between low and high: the lower of the two.
        assert_eq!(
            models.slug_for("gemini-4-neon", "medium"),
            Some("gemini-4-neon-low")
        );
        assert_eq!(
            models.slug_for("gemini-4-carbon", "high"),
            Some("gemini-4-carbon-max")
        );
        assert_eq!(
            models.slug_for("gemini-4-carbon", "low"),
            Some("gemini-4-carbon-minimal")
        );
        assert_eq!(
            models.slug_for("gemini-4-hydrogen", "high"),
            Some("gemini-4-hydrogen")
        );
        assert_eq!(
            models.slug_for("gemini-4-argon", "high"),
            Some("gemini-4-argon-none")
        );
        assert_eq!(models.slug_for("gemini-3.5-flash-lite", "minimal"), None);
    }

    #[test]
    fn a_used_up_bucket_is_seen() {
        let mut quota = AntigravityQuota {
            buckets: vec![QuotaBucket {
                name: "Gemini Pro".into(),
                remaining_percent: Some(40),
                resets_at: None,
            }],
        };
        assert!(!quota.any_used_up());
        quota.buckets.push(QuotaBucket {
            name: "Gemini Flash".into(),
            remaining_percent: Some(0),
            resets_at: None,
        });
        assert!(quota.any_used_up());
    }
}
