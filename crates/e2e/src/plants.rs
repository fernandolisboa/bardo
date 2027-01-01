//! The calibration set (`e2e/qa/calibration/plants.toml`, issue #541):
//! checks with a defect for each, which the QA build draws on purpose, to
//! try the reviewers on before they judge a pass.

use std::path::Path;

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

pub const FILE: &str = "plants.toml";
/// Where the set is, from the repository's root.
pub const FOLDER: &str = "e2e/qa/calibration";

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Plants {
    pub check: Vec<Planted>,
}

/// A check a reviewer is given twice over: once by a Bardo that is right,
/// and once by one with the defect in it, never both to the same reviewer.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Planted {
    pub id: String,
    /// As in the catalog (`e2e/qa/checks.toml`).
    pub place: String,
    pub text: String,
    /// What is wrong once planted, in words, for the score.
    pub defect: String,
    /// `bardo_app::plant::Plant`, as the QA build reads it.
    pub plant: Option<serde_json::Value>,
    /// A defect of a file Bardo wrote, put into the reviewers' copy.
    pub in_file: Option<InFile>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InFile {
    pub holds: String,
    pub is: String,
}

impl Plants {
    /// The set in `folder`.
    pub fn read(folder: &Path) -> anyhow::Result<Self> {
        let path = folder.join(FILE);
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("reading {}", path.display()))
    }

    pub fn of(&self, check: &str) -> Option<&Planted> {
        self.check.iter().find(|one| one.id == check)
    }
}
