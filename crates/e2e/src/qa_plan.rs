//! Guards the QA plan's data (`docs/spec/ai-qa.md`): the checks that come
//! with slices (`e2e/qa/slices/*.toml`), the manual regression
//! (`e2e/qa/manual.toml`) and the two audits, so that no check a person was
//! to do leaves the list unseen. The check catalog (#531) takes the slices'
//! files in and this guard with them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::manual::{Kind, Manual};

const AUDITS: [&str; 2] = [
    "docs/qa/regression-audit-2026-12.csv",
    "docs/qa/regression-audit-2026-12-22.csv",
];

/// Routes a person takes, and those the AI pass takes, as
/// `docs/qa/regression-audit-2026-12.md` defines them.
const PERSON: [&str; 3] = ["real-account", "console", "person-hardware"];
const AI: [&str; 4] = ["journey", "capture", "live-judgment", "ci"];

/// The QA tickets that may own a check: accessible names, the journeys, the
/// capture run and the manual regression.
const TICKETS: [u32; 10] = [529, 533, 534, 535, 536, 537, 538, 539, 540, 543];

const EVIDENCE: [&str; 4] = ["screen", "video", "state", "file"];

/// Whose credit a capture row spends.
const ACCOUNTS: [&str; 7] = [
    "anthropic",
    "openai",
    "google",
    "elevenlabs",
    "higgsfield",
    "kling",
    "typesafe",
];

/// Highlights' slices (#704), each with checks before it is built.
const HIGHLIGHTS: std::ops::RangeInclusive<u32> = 705..=718;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Slices {
    line: Vec<Line>,
    check: Vec<Check>,
    #[serde(default)]
    capture: Vec<Capture>,
}

/// A slice, or a group of checks with no slice of their own (which says
/// `why` it exists).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    id: String,
    title: String,
    built: bool,
    #[serde(default)]
    issues: Vec<u32>,
    #[serde(default)]
    calls: Vec<String>,
    why: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    id: String,
    text: String,
    place: String,
    route: String,
    ticket: u32,
    evidence: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Capture {
    account: String,
    what: String,
    estimate_usd: [f64; 2],
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn slices() -> BTreeMap<String, Slices> {
    let folder = root().join("e2e/qa/slices");
    let mut files = BTreeMap::new();
    for entry in std::fs::read_dir(folder).expect("the slices' folder") {
        let path = entry.expect("an entry").path();
        if path.extension().is_none_or(|e| e != "toml") {
            continue;
        }
        let name = path.file_stem().expect("a name").to_string_lossy();
        let text = std::fs::read_to_string(&path).expect("a readable file");
        let file = toml::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        files.insert(name.into_owned(), file);
    }
    files
}

fn manual() -> Manual {
    Manual::read(&root()).expect("the manual regression parses")
}

/// The rows of a CSV file with quoted fields, by the names of its header.
fn csv(text: &str) -> Vec<BTreeMap<String, String>> {
    let mut rows: Vec<Vec<String>> = vec![vec![String::new()]];
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let row = rows.last_mut().expect("a row");
        let field = row.last_mut().expect("a field");
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => row.push(String::new()),
            '\r' if !quoted => {}
            '\n' if !quoted => rows.push(vec![String::new()]),
            c => field.push(c),
        }
    }
    let mut rows = rows.into_iter().filter(|r| r.len() > 1);
    let header = rows.next().expect("a header");
    rows.map(|row| {
        assert_eq!(row.len(), header.len(), "a row of another width: {row:?}");
        header.iter().cloned().zip(row).collect()
    })
    .collect()
}

/// `S7.263-S7.266` as its four ids; any other text as itself. Ids write
/// steps under ten with two digits.
fn expand(range: &str) -> Vec<String> {
    let Some((from, to)) = range.split_once('-') else {
        return vec![range.to_owned()];
    };
    let split = |id: &str| -> (String, u32) {
        let (session, step) = id.split_once('.').unwrap_or_else(|| panic!("{range}"));
        (
            session.to_owned(),
            step.parse().unwrap_or_else(|_| panic!("{range}")),
        )
    };
    let ((session, first), (last_session, last)) = (split(from), split(to));
    assert!(session == last_session && first < last, "{range}");
    (first..=last)
        .map(|n| format!("{session}.{n:02}"))
        .collect()
}

/// The routes of every check known anywhere, by id: from the audits
/// (obsolete ones apart, with none), the providers' file and the slices'.
/// An id two checks share has both routes.
fn known() -> BTreeMap<String, BTreeSet<String>> {
    let mut known: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for audit in AUDITS {
        let text = std::fs::read_to_string(root().join(audit)).expect("the audit");
        for row in csv(&text) {
            assert!(
                PERSON.contains(&row["route"].as_str()) || AI.contains(&row["route"].as_str()),
                "{audit}: {}: route",
                row["check"]
            );
            assert!(
                ["valid", "rewrite", "obsolete"].contains(&row["class"].as_str()),
                "{audit}: {}: class",
                row["check"]
            );
            if row["class"] == "obsolete" {
                assert!(!row["reason"].is_empty(), "{audit}: {}", row["check"]);
            }
            if row["check"].is_empty() {
                assert!(
                    !PERSON.contains(&row["route"].as_str()),
                    "{audit}: a person's check has no id: {}",
                    row["text"]
                );
                continue;
            }
            let routes = known.entry(row["check"].clone()).or_default();
            if row["class"] != "obsolete" {
                routes.insert(row["route"].clone());
            }
        }
    }
    let after = std::fs::read_to_string(root().join("e2e/qa/providers-after-audit.toml"))
        .expect("the providers' file");
    let after: toml::Table = toml::from_str(&after).expect("the providers' file parses");
    for check in after["check"].as_array().expect("checks") {
        let text = |key: &str| check[key].as_str().expect("a text").to_owned();
        known.entry(text("id")).or_default().insert(text("route"));
    }
    for file in slices().values() {
        for check in &file.check {
            known
                .entry(check.id.clone())
                .or_default()
                .insert(check.route.clone());
        }
    }
    known
}

/// `known`, with the routes `moved` says hold now.
fn routes_now(manual: &Manual) -> BTreeMap<String, BTreeSet<String>> {
    let mut routes = known();
    for moved in &manual.moved {
        for id in moved.checks.iter().flat_map(|c| expand(c)) {
            let now = routes
                .get_mut(&id)
                .unwrap_or_else(|| panic!("{id} is moved but unknown"));
            assert!(
                !now.is_empty() && !now.contains(&moved.route),
                "{id} is moved to where it is, or is obsolete"
            );
            *now = BTreeSet::from([moved.route.clone()]);
        }
    }
    routes
}

#[test]
fn the_checks_of_slices_are_whole() {
    let mut lines = BTreeSet::new();
    let mut checks = BTreeSet::new();
    for (name, file) in slices() {
        let own: BTreeSet<&str> = file.line.iter().map(|l| l.id.as_str()).collect();
        let mut used = BTreeSet::new();
        for check in &file.check {
            let id = &check.id;
            let (line, step) = id.split_once('.').unwrap_or_else(|| panic!("{name}: {id}"));
            assert!(own.contains(line), "{name}: {id} belongs to no line");
            assert!(
                step.len() == 2 && step.parse::<u32>().is_ok(),
                "{name}: {id}: step"
            );
            assert!(checks.insert(id.clone()), "{name}: {id} is used twice");
            assert!(!check.text.is_empty() && !check.place.is_empty(), "{id}");
            assert!(
                PERSON.contains(&check.route.as_str()) || AI.contains(&check.route.as_str()),
                "{id}: route"
            );
            assert!(TICKETS.contains(&check.ticket), "{id}: ticket");
            assert!(
                !check.evidence.is_empty()
                    && check
                        .evidence
                        .iter()
                        .all(|e| EVIDENCE.contains(&e.as_str())),
                "{id}: evidence"
            );
            // Real calls are the capture run's, and only they are its.
            assert_eq!(
                ["capture", "live-judgment"].contains(&check.route.as_str()),
                check.ticket == 540,
                "{id}: the capture run's ticket"
            );
            used.insert(line);
        }
        for line in &file.line {
            let id = &line.id;
            assert!(lines.insert(id.clone()), "{name}: {id} is used twice");
            assert!(used.contains(id.as_str()), "{name}: {id} has no check");
            assert!(!line.title.is_empty(), "{id}");
            assert!(
                !line.issues.is_empty() || line.why.is_some(),
                "{id}: name its issue, or say why it exists"
            );
            // A slice's line is named after its issue, so two slices that
            // run side by side never take the same id.
            if let Some(issue) = id.strip_prefix('Q') {
                assert_eq!(
                    line.issues,
                    [issue.parse::<u32>().expect("an issue's number")],
                    "{id}"
                );
            }
            // A new kind of call is answered for real at least once.
            if !line.calls.is_empty() {
                assert!(!file.capture.is_empty(), "{id}: no capture row pays for it");
            }
        }
        for row in &file.capture {
            assert!(ACCOUNTS.contains(&row.account.as_str()), "{}", row.what);
            let [low, high] = row.estimate_usd;
            assert!(low > 0.0 && low <= high, "{}: estimate", row.what);
        }
    }
}

#[test]
fn every_highlights_slice_has_its_checks() {
    let files = slices();
    let file = &files["highlights"];
    let listed: Vec<u32> = file.line.iter().flat_map(|l| l.issues.clone()).collect();
    assert_eq!(listed, HIGHLIGHTS.collect::<Vec<_>>());
}

#[test]
fn the_manual_regression_is_whole() {
    let manual = manual();
    let sessions: BTreeSet<&str> = manual.session.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(sessions.len(), manual.session.len(), "a session is twice");
    let built: BTreeMap<u32, bool> = slices()
        .values()
        .flat_map(|f| &f.line)
        .flat_map(|l| l.issues.iter().map(|i| (*i, l.built)))
        .collect();
    for session in &manual.session {
        assert!(
            session.minutes > 0
                && !session.title.is_empty()
                && !session.when.is_empty()
                && !session.needs.is_empty()
                && manual.item.iter().any(|i| i.session == session.id),
            "session {}",
            session.id
        );
    }
    for (n, item) in manual.item.iter().enumerate() {
        let id = &item.id;
        assert_eq!(*id, format!("M{:02}", n + 1), "ids run in order");
        assert!(sessions.contains(item.session.as_str()), "{id}: session");
        assert!(
            !item.title.is_empty()
                && !item.why.is_empty()
                && !item.steps.is_empty()
                && !item.expect.is_empty(),
            "{id} says less than a person needs"
        );
        assert_eq!(
            item.ai.is_some(),
            item.kind == Kind::Double,
            "{id}: say what the AI pass covers, on a double check and only there"
        );
        if let Some(issue) = item.waits_on {
            assert_eq!(
                built.get(&issue),
                Some(&false),
                "{id} waits on #{issue}, which is built or in no slices' file"
            );
        }
    }
    for moved in &manual.moved {
        assert!(!moved.why.is_empty(), "{:?}", moved.checks);
        assert!(TICKETS.contains(&moved.ticket), "{:?}", moved.checks);
        assert!(
            PERSON.contains(&moved.route.as_str()) || AI.contains(&moved.route.as_str()),
            "{:?}: route",
            moved.checks
        );
    }
}

#[test]
fn no_check_of_a_person_is_lost() {
    let manual = manual();
    let routes = routes_now(&manual);
    let mut covered = BTreeMap::new();
    for item in &manual.item {
        for id in item.covers.iter().flat_map(|c| expand(c)) {
            let routes = routes
                .get(&id)
                .unwrap_or_else(|| panic!("{} covers {id}, which is unknown", item.id));
            assert!(
                item.kind == Kind::Only || routes.iter().all(|r| AI.contains(&r.as_str())),
                "{}: {id} is a double check the AI pass does not have",
                item.id
            );
            assert_eq!(
                covered.insert(id.clone(), &item.id),
                None,
                "{id} is covered twice"
            );
        }
    }
    let lost: Vec<&String> = routes
        .iter()
        .filter(|(id, routes)| {
            routes.iter().any(|r| PERSON.contains(&r.as_str())) && !covered.contains_key(*id)
        })
        .map(|(id, _)| id)
        .collect();
    assert!(lost.is_empty(), "left to a person and on no list: {lost:?}");
}

/// The spec's capture table shows what the slices' rows add.
#[test]
fn the_spec_shows_what_the_slices_add_to_the_capture_run() {
    let spec = std::fs::read_to_string(root().join("docs/spec/ai-qa.md")).expect("the QA spec");
    for (name, file) in slices() {
        if file.capture.is_empty() {
            continue;
        }
        let sum = |k: usize| file.capture.iter().map(|c| c.estimate_usd[k]).sum::<f64>();
        let line = format!("| US$ {:.2}–{:.2} |", sum(0), sum(1));
        assert!(
            spec.lines()
                .any(|l| l.contains(&format!("`{name}.toml`")) && l.trim_end().ends_with(&line)),
            "the spec's capture table lacks {name}'s {line}"
        );
    }
}

#[test]
fn a_range_of_ids_is_every_one_between() {
    assert_eq!(expand("S5.09-S5.11"), ["S5.09", "S5.10", "S5.11"]);
    assert_eq!(expand("S12.951"), ["S12.951"]);
    let rows = csv("a,b\n1,\"x, \"\"y\"\"\"\n");
    assert_eq!(rows[0]["b"], "x, \"y\"");
}
