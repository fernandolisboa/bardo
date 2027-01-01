//! Defects put into Bardo on purpose, to try the AI QA's reviewers on
//! (issue #541, `e2e/qa/calibration/README.md`): a reviewer that misses them
//! may not judge a pass. Only in a build with `qa-plant`, and there only
//! while `BARDO_QA_PLANT` names a file of them; `cargo xtask package`
//! refuses to ship one that has it.
//!
//! What each does to what is on screen is data (`plants.toml`), so a new one
//! of a kind below builds nothing. Each says once that it was drawn, beside
//! its file: one that met nothing on screen would pass for a reviewer's
//! mistake.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::{LazyLock, Mutex};

use serde::Deserialize;

/// The file the QA runner writes for a journey: a JSON list of [`Plant`]s.
pub const VARIABLE: &str = "BARDO_QA_PLANT";

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Plant {
    /// The interface's text of `key` reads `is`.
    Text { key: String, is: String },
    /// A text made of parts, or an amount, that comes out as `shows` reads
    /// `is`.
    Value { shows: String, is: String },
    /// The button called `named` is drawn wrong.
    Button { named: String, how: Wrong },
    /// The chip that says `says` takes another state's color and icon.
    Chip { says: String, tone: String },
    /// The menu has no row called `named`.
    MenuRow { named: String },
    /// A color of the theme (`text2`, `border-strong`…) is `is`, as `0xRRGGBB`.
    Color { token: String, is: u32 },
    /// The choice called `named` is drawn as the one in force.
    Chosen { named: String },
    /// A tour's ring is this far off, in px at 100%.
    Ring { by: [f32; 2] },
    /// Every bar of progress stands here.
    Progress { percent: f32 },
    /// The jobs panel that lies over the screen starts this much higher.
    Panel { up: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub enum Wrong {
    Gone,
    Primary,
    Quiet,
    Danger,
    /// No wider than this, in px at 100%.
    Cut(f32),
    /// Off its place, in px at 100%.
    Moved([f32; 2]),
}

static PLANTED: LazyLock<Vec<Plant>> = LazyLock::new(|| {
    let Some(file) = file() else {
        return Vec::new();
    };
    let text = std::fs::read(&file).unwrap_or_else(|e| panic!("{}: {e}", file.display()));
    serde_json::from_slice(&text).unwrap_or_else(|e| panic!("{}: {e}", file.display()))
});

fn file() -> Option<PathBuf> {
    std::env::var_os(VARIABLE).map(PathBuf::from)
}

/// The first plant `wanted` takes, noted as drawn.
pub fn find<T>(wanted: impl Fn(&'static Plant) -> Option<T>) -> Option<T> {
    PLANTED.iter().enumerate().find_map(|(at, plant)| {
        let found = wanted(plant)?;
        drawn(at);
        Some(found)
    })
}

/// Adds `at` to the numbers of the plants drawn, a line each.
fn drawn(at: usize) {
    static TOLD: Mutex<BTreeSet<usize>> = Mutex::new(BTreeSet::new());
    let first = TOLD.lock().is_ok_and(|mut told| told.insert(at));
    if let Some(file) = file().filter(|_| first) {
        let beside = file.with_extension("drawn");
        let told = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(beside)
            .and_then(|mut beside| writeln!(beside, "{at}"));
        if let Err(error) = told {
            tracing::error!("a plant's word: {error}");
        }
    }
}

pub(crate) fn texts(strings: &mut BTreeMap<String, String>) {
    for plant in PLANTED.iter() {
        if let Plant::Text { key, is } = plant {
            let text = strings.get_mut(key);
            *text.unwrap_or_else(|| panic!("no text {key} to plant in")) = is.clone();
        }
    }
}

/// Notes that the text of `key` was asked for.
pub(crate) fn asked(key: &str) {
    find(|plant| matches!(plant, Plant::Text { key: planted, .. } if planted == key).then_some(()));
}

/// `value` as it is shown.
pub(crate) fn value(value: String) -> String {
    let planted = find(|plant| match plant {
        Plant::Value { shows, is } if *shows == value => Some(is.clone()),
        _ => None,
    });
    planted.unwrap_or(value)
}
