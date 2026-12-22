//! `manual`: prints `e2e/qa/manual.toml`, the manual regression, as the
//! Markdown of its issue (#226), so the issue is made from the file and
//! never the other way round.

use std::fmt::Write as _;
use std::path::Path;

use anyhow::Context as _;
use serde::Deserialize;

/// Where the file is, from the repository's root.
pub const PATH: &str = "e2e/qa/manual.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manual {
    pub session: Vec<Session>,
    pub item: Vec<Item>,
    #[cfg_attr(not(test), expect(dead_code, reason = "only the guard reads it"))]
    pub moved: Vec<Moved>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub when: String,
    pub minutes: u32,
    pub needs: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// The AI pass cannot do it.
    Only,
    /// The AI pass does it too, and a second look is worth it.
    Double,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub id: String,
    pub session: String,
    pub title: String,
    pub kind: Kind,
    pub why: String,
    pub ai: Option<String>,
    pub steps: Vec<String>,
    pub expect: String,
    pub covers: Vec<String>,
    #[serde(default)]
    pub optional: bool,
    pub waits_on: Option<u32>,
}

/// Checks whose route changed since the audit that gave it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(not(test), expect(dead_code, reason = "only the guard reads it"))]
pub struct Moved {
    pub checks: Vec<String>,
    pub route: String,
    pub ticket: u32,
    pub why: String,
}

impl Manual {
    pub fn read(root: &Path) -> anyhow::Result<Self> {
        let path = root.join(PATH);
        let text = std::fs::read_to_string(&path)
            .with_context(|| format!("reading {}", path.display()))?;
        toml::from_str(&text).with_context(|| format!("parsing {}", path.display()))
    }

    /// The list a person ticks, session by session.
    pub fn markdown(&self) -> String {
        let mut out = String::new();
        for session in &self.session {
            let _ = write!(
                out,
                "## {}. {}\n\n{}. About {} minutes. Needs: {}.\n\n",
                session.id,
                session.title,
                session.when,
                session.minutes,
                session.needs.join("; ")
            );
            for item in self.item.iter().filter(|i| i.session == session.id) {
                item.markdown(&mut out);
            }
        }
        out
    }
}

impl Item {
    fn markdown(&self, out: &mut String) {
        let mut marks = Vec::new();
        if self.kind == Kind::Double {
            marks.push("double check".to_owned());
        }
        if self.optional {
            marks.push("optional".to_owned());
        }
        if let Some(issue) = self.waits_on {
            marks.push(format!("once #{issue} is built"));
        }
        let marks = if marks.is_empty() {
            String::new()
        } else {
            format!(" _({})_", marks.join(", "))
        };
        let _ = writeln!(out, "- [ ] **{} {}**{marks}", self.id, self.title);
        for (n, step) in self.steps.iter().enumerate() {
            let _ = writeln!(out, "  {}. {step}", n + 1);
        }
        let _ = writeln!(out, "\n  **Right when:** {}", self.expect);
        let _ = writeln!(out, "\n  **Why you:** {}", self.why);
        if let Some(ai) = &self.ai {
            let _ = writeln!(out, "\n  **The AI pass already checks:** {ai}");
        }
        if !self.covers.is_empty() {
            let _ = writeln!(out, "\n  <sub>Covers {}</sub>", self.covers.join(", "));
        }
        out.push('\n');
    }
}
