//! The check catalog (`e2e/qa/checks.toml`, `docs/spec/ai-qa.md` *The check
//! catalog*) and what guards it: every check has an id of its own, a route
//! and a ticket; what a person checks is on the manual regression
//! (`e2e/qa/manual.toml`); what a journey records is in the catalog, and
//! once a ticket's journeys are written each of its checks is recorded; no
//! check of the two audits is lost; every provider a user can choose is
//! covered; and the spec's cost table shows what the capture rows add up to.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use bardo_domain::{ClaudeRoute, Provider, ResearchProvider, TextProvider, TranscriptionProvider};
use bardo_replay::{Library, PlayedBy};
use serde::Deserialize;

use crate::manual::{Kind, Manual};

const PATH: &str = "e2e/qa/checks.toml";
const JOURNEYS: &str = "e2e/qa/journeys";

const AUDITS: [&str; 2] = [
    "docs/qa/regression-audit-2026-12.csv",
    "docs/qa/regression-audit-2026-12-22.csv",
];

/// The ticket of the capture run: real calls are its, and only they are.
const CAPTURE_RUN: u32 = 540;

/// The ticket of the manual regression.
const PERSON: u32 = 543;

/// The ticket that wrote the checks of the providers added after the audit.
const CHOICES: u32 = 576;

/// What a check of the old pass starts with (`S7.263`). A slice's starts
/// with `Q` and its issue (`Q705.01`).
const OLD: char = 'S';

/// Ids of the old pass that a retired and a live check both have: the first
/// audit retired its checks and later slices took their numbers.
const REUSED: std::ops::RangeInclusive<u32> = 444..=451;

/// Whether `id` is one of `REUSED`, all of session 12.
fn reused(id: &str) -> bool {
    split(id).is_some_and(|(session, step)| session == "S12" && REUSED.contains(&step))
}

/// Highlights' slices (#704).
const HIGHLIGHTS: std::ops::RangeInclusive<u32> = 705..=718;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Route {
    Journey,
    Capture,
    LiveJudgment,
    RealAccount,
    Console,
    PersonHardware,
    Ci,
}

impl Route {
    /// Taken by a person, so on the manual regression.
    fn is_a_persons(self) -> bool {
        matches!(
            self,
            Self::RealAccount | Self::Console | Self::PersonHardware
        )
    }

    /// Makes real calls.
    fn is_paid(self) -> bool {
        matches!(self, Self::Capture | Self::LiveJudgment)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Evidence {
    Screen,
    Video,
    State,
    File,
}

/// Whose credit a capture row spends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Account {
    Anthropic,
    OpenAi,
    Google,
    ElevenLabs,
    Higgsfield,
    Kling,
    TypeSafe,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    ticket: Vec<Ticket>,
    group: Vec<Group>,
    line: Vec<Line>,
    check: Vec<Check>,
    capture: Vec<Capture>,
    choice: Vec<Choice>,
    secret_shape: Vec<Shape>,
    placeholder: Vec<Placeholder>,
    retired: Vec<Retired>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ticket {
    number: u32,
    what: String,
    /// Its journeys are in the repository, so each of its checks must be
    /// recorded by one.
    written: bool,
}

/// Checks written together before the catalog, on one issue.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Group {
    id: String,
    issue: u32,
    title: String,
    setup: Option<String>,
}

/// A slice, or a group of checks with no slice of their own (which says
/// `why` it exists).
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Line {
    id: String,
    work: String,
    title: String,
    built: bool,
    #[serde(default)]
    issues: Vec<u32>,
    #[serde(default)]
    calls: Vec<String>,
    why: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    id: String,
    group: Option<String>,
    text: String,
    place: String,
    route: Route,
    ticket: u32,
    evidence: Vec<Evidence>,
    #[serde(default)]
    network_only: bool,
    waits_on: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Capture {
    row: String,
    #[expect(dead_code, reason = "parsing it is the check")]
    account: Account,
    #[serde(default)]
    cassettes: Vec<String>,
    what: String,
    estimate_usd: [f64; 2],
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    id: String,
    what: String,
    slices: Vec<u32>,
    checks: Vec<String>,
    covered_by: Vec<String>,
    cassettes: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Shape {
    name: String,
    pattern: String,
    sample: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Placeholder {
    name: String,
    pattern: String,
    sample: String,
    placeholder: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Retired {
    id: String,
    issue: u32,
    text: String,
    why: String,
}

/// What the guard reads of a journeys' file. The runner's own reader holds
/// the rest of the format.
#[derive(Debug, Default, Deserialize)]
struct Journeys {
    #[serde(default)]
    journey: Vec<Journey>,
}

#[derive(Debug, Deserialize)]
struct Journey {
    id: String,
    #[serde(default)]
    step: Vec<Step>,
}

#[derive(Debug, Deserialize)]
struct Step {
    #[serde(default)]
    evidence: Vec<Recorded>,
}

/// A check a step records. Its picture is always taken, and its state is
/// the harness's to read.
#[derive(Debug, Deserialize)]
struct Recorded {
    check: String,
    #[serde(default)]
    video: bool,
    #[serde(default)]
    files: Vec<String>,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(root().join(path)).unwrap_or_else(|e| panic!("{path}: {e}"))
}

fn catalog() -> Catalog {
    toml::from_str(&read(PATH)).unwrap_or_else(|e| panic!("{PATH}: {e}"))
}

fn manual() -> Manual {
    Manual::read(&root()).expect("the manual regression parses")
}

/// The journeys in the repository: none until the first is written.
fn journeys() -> Vec<Journey> {
    let Ok(folder) = std::fs::read_dir(root().join(JOURNEYS)) else {
        return Vec::new();
    };
    let mut journeys = Vec::new();
    for entry in folder {
        let path = entry.expect("an entry").path();
        if path.extension().is_some_and(|e| e == "toml") {
            let text = std::fs::read_to_string(&path).expect("a readable file");
            let file: Journeys =
                toml::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            journeys.extend(file.journey);
        }
    }
    journeys
}

/// `S7.263` as `S7` and 263.
fn split(id: &str) -> Option<(&str, u32)> {
    let (line, step) = id.split_once('.')?;
    let number: u32 = step.parse().ok()?;
    (step == format!("{number:02}")).then_some((line, number))
}

/// `S7.263-S7.266` as its four ids; any other text as itself.
fn expand(range: &str) -> Vec<String> {
    let Some((from, to)) = range.split_once('-') else {
        return vec![range.to_owned()];
    };
    match (split(from), split(to)) {
        (Some((line, first)), Some((last_line, last))) if line == last_line && first < last => {
            (first..=last).map(|n| format!("{line}.{n:02}")).collect()
        }
        _ => panic!("{range} is no range"),
    }
}

/// Every id once, in its group or line, with a ticket its route allows.
fn faults_of_checks(catalog: &Catalog) -> Vec<String> {
    let mut faults = Vec::new();
    let mut fault = |id: &str, what: &str| faults.push(format!("{id}: {what}"));
    let mut taken = BTreeSet::new();
    let tickets: BTreeSet<u32> = catalog.ticket.iter().map(|t| t.number).collect();
    let mut used = BTreeSet::new();

    for ticket in &catalog.ticket {
        if !taken.insert(ticket.number.to_string()) || ticket.what.is_empty() {
            fault(&ticket.number.to_string(), "a ticket twice, or unnamed");
        }
    }
    for retired in &catalog.retired {
        if !taken.insert(retired.id.clone()) || (reused(&retired.id) && !taken.remove(&retired.id))
        {
            fault(&retired.id, "the id is used twice");
        }
        if retired.why.is_empty() || retired.text.is_empty() || retired.issue == 0 {
            fault(&retired.id, "say what it was and why it holds no more");
        }
    }
    for id in (catalog.group.iter().map(|g| &g.id)).chain(catalog.line.iter().map(|l| &l.id)) {
        if !taken.insert(id.clone()) {
            fault(id, "the id is used twice");
        }
    }
    let groups: BTreeSet<&str> = catalog.group.iter().map(|g| g.id.as_str()).collect();
    let lines: BTreeSet<&str> = catalog.line.iter().map(|l| l.id.as_str()).collect();

    for check in &catalog.check {
        let id = check.id.as_str();
        if !taken.insert(check.id.clone()) {
            fault(id, "the id is used twice");
        }
        let Some((line, _)) = split(id) else {
            fault(id, "an id is a line and a step of two digits, as Q705.01");
            continue;
        };
        if line.starts_with(OLD) {
            match &check.group {
                Some(group)
                    if groups.contains(group.as_str())
                        && group.split_once('-').is_some_and(|(s, _)| s == line) =>
                {
                    used.insert(group.as_str());
                }
                _ => fault(id, "belongs to no group of its session"),
            }
        } else {
            if check.group.is_some() {
                fault(id, "belongs to its line, so it takes no group");
            }
            if lines.contains(line) {
                used.insert(line);
            } else {
                fault(id, "belongs to no line");
            }
        }
        if check.text.trim().is_empty() || check.place.trim().is_empty() {
            fault(id, "has no text or no place");
        }
        let kinds: BTreeSet<Evidence> = check.evidence.iter().copied().collect();
        if kinds.is_empty() || kinds.len() != check.evidence.len() {
            fault(id, "names no evidence, or one twice");
        }
        if !tickets.contains(&check.ticket) {
            fault(id, "its ticket is not one of the catalog's");
        }
        // Real calls are the capture run's, and only they are its.
        if check.route.is_paid() != (check.ticket == CAPTURE_RUN) {
            fault(id, "real calls, and only they, are the capture run's");
        }
        if check.network_only && check.route != Route::RealAccount {
            fault(id, "only a real-account check is network_only");
        }
        // The manual regression has no journeys, so a real-account check
        // of its is one with nothing to see in Bardo on recordings.
        if check.route == Route::RealAccount && check.network_only != (check.ticket == PERSON) {
            fault(
                id,
                "a real-account check has a journey's ticket, or is network_only and the person's",
            );
        }
        if matches!(check.route, Route::Console | Route::PersonHardware) && check.ticket != PERSON {
            fault(id, "a person's check is the manual regression's");
        }
        if matches!(check.route, Route::Journey | Route::Ci) && check.ticket == PERSON {
            fault(id, "an automated check is not the manual regression's");
        }
        if let Some(issue) = check.waits_on {
            if !check.text.contains(&format!("#{issue}")) {
                fault(id, "waits on an issue its text does not name");
            }
            if !(catalog.line.iter()).any(|l| !l.built && l.issues.contains(&issue)) {
                fault(id, "waits on an issue that is built or has no line");
            }
        }
    }

    for group in &catalog.group {
        if !used.contains(group.id.as_str()) {
            fault(&group.id, "has no check");
        }
        if group.title.is_empty()
            || group.issue == 0
            || group.setup.as_deref().is_some_and(str::is_empty)
        {
            fault(&group.id, "has no title or issue, or an empty setup");
        }
    }
    let paid: BTreeSet<&str> = catalog.capture.iter().map(|c| c.row.as_str()).collect();
    for line in &catalog.line {
        let id = line.id.as_str();
        if !used.contains(id) {
            fault(id, "has no check");
        }
        if line.title.is_empty() || line.work.is_empty() {
            fault(id, "has no title or no line of work");
        }
        // A slice's line is named after its issue, so two slices that run
        // side by side never take the same id.
        let named = |issue: &u32| *id == format!("Q{issue}");
        if (line.why.is_none() || id.starts_with('Q'))
            && !matches!(line.issues.as_slice(), [issue] if named(issue))
        {
            fault(id, "a slice's line is Q and its one issue");
        }
        // A new kind of call is answered for real at least once.
        if !line.calls.is_empty() && !paid.contains(line.work.as_str()) {
            fault(id, "no capture row pays for its calls");
        }
    }
    for row in &catalog.capture {
        let [low, high] = row.estimate_usd;
        if row.what.is_empty() || !(low > 0.0 && low <= high) {
            fault(&row.row, "a capture row without words or an estimate");
        }
    }
    faults
}

/// What the journeys record is in the catalog, and a ticket whose journeys
/// are written has none of its checks without one.
fn faults_of_journeys(catalog: &Catalog, journeys: &[Journey]) -> Vec<String> {
    let mut faults = Vec::new();
    let checks: BTreeSet<&str> = catalog.check.iter().map(|c| c.id.as_str()).collect();
    let mut recorded: BTreeMap<&str, BTreeSet<Evidence>> = BTreeMap::new();
    for journey in journeys {
        for step in journey.step.iter().flat_map(|s| &s.evidence) {
            if !checks.contains(step.check.as_str()) {
                faults.push(format!(
                    "{}: records {}, which is no check of the catalog",
                    journey.id, step.check
                ));
            }
            let kinds = recorded.entry(step.check.as_str()).or_default();
            kinds.extend([Evidence::Screen, Evidence::State]);
            if step.video {
                kinds.insert(Evidence::Video);
            }
            if !step.files.is_empty() {
                kinds.insert(Evidence::File);
            }
        }
    }
    let written: BTreeSet<u32> = (catalog.ticket.iter())
        .filter(|t| t.written)
        .map(|t| t.number)
        .collect();
    for check in &catalog.check {
        // The rest are a person's, or a job of CI holds them already.
        let needs_one = check.route == Route::Journey
            || check.route.is_paid()
            || (check.route == Route::RealAccount && !check.network_only);
        // A line still to be built, or a check that waits on one, has no
        // screen to walk.
        let built = split(&check.id)
            .and_then(|(line, _)| catalog.line.iter().find(|l| l.id == line))
            .is_none_or(|line| line.built);
        if !needs_one || !built || check.waits_on.is_some() || !written.contains(&check.ticket) {
            continue;
        }
        let Some(kinds) = recorded.get(check.id.as_str()) else {
            faults.push(format!(
                "{}: no journey records it, and #{}'s are written",
                check.id, check.ticket
            ));
            continue;
        };
        for kind in &check.evidence {
            if !kinds.contains(kind) {
                faults.push(format!(
                    "{}: its {kind:?} is recorded by no journey",
                    check.id
                ));
            }
        }
    }
    faults
}

/// Every check a person takes is on one item of the manual regression.
fn faults_of_the_manual_regression(catalog: &Catalog, manual: &Manual) -> Vec<String> {
    let mut faults = Vec::new();
    let routes: BTreeMap<&str, Route> = (catalog.check.iter())
        .map(|c| (c.id.as_str(), c.route))
        .collect();
    let retired: BTreeSet<&str> = catalog.retired.iter().map(|r| r.id.as_str()).collect();
    let mut covered = BTreeSet::new();
    for item in &manual.item {
        for id in item.covers.iter().flat_map(|c| expand(c)) {
            match routes.get(id.as_str()) {
                Some(route) if item.kind == Kind::Double && route.is_a_persons() => {
                    faults.push(format!(
                        "{}: {id} is a double check the AI pass does not have",
                        item.id
                    ));
                }
                // A range may span ids that hold no more.
                None if !retired.contains(id.as_str()) => {
                    faults.push(format!("{} covers {id}, which is unknown", item.id));
                }
                _ => {}
            }
            if !covered.insert(id.clone()) {
                faults.push(format!("{id} is covered twice"));
            }
        }
    }
    for (id, route) in routes {
        if route.is_a_persons() && !covered.contains(id) {
            faults.push(format!("{id} is left to a person and on no item"));
        }
    }
    faults
}

#[track_caller]
fn none(faults: &[String]) {
    assert!(faults.is_empty(), "\n{}", faults.join("\n"));
}

#[test]
fn every_check_has_its_own_id_a_route_and_a_ticket() {
    none(&faults_of_checks(&catalog()));
}

#[test]
fn the_journeys_record_the_checks_of_the_catalog() {
    none(&faults_of_journeys(&catalog(), &journeys()));
}

#[test]
fn no_check_of_a_person_is_lost() {
    none(&faults_of_the_manual_regression(&catalog(), &manual()));
}

/// The guards say so when something is wrong: each fault below is planted
/// in the real catalog.
#[test]
fn a_planted_fault_is_found() {
    let clean = catalog();
    let position = |id: &str| {
        (clean.check.iter().position(|c| c.id == id)).unwrap_or_else(|| panic!("{id} is gone"))
    };
    let planted = |change: &dyn Fn(&mut Catalog)| {
        let mut catalog = clean.clone();
        change(&mut catalog);
        faults_of_checks(&catalog).join("\n")
    };
    let (old, slice) = (position("S12.682"), position("Q705.01"));

    let twice = planted(&|c| c.check[slice].id = "Q705.02".to_owned());
    assert_eq!(twice, "Q705.02: the id is used twice");
    let retired = clean.retired[0].id.clone();
    let again = planted(&|c| c.check[old].id.clone_from(&retired));
    assert!(again.contains(&format!("{retired}: the id is used twice")));
    let wide = planted(&|c| c.check[slice].id = "Q705.001".to_owned());
    assert!(wide.contains("Q705.001: an id is a line and a step"));
    let waits = planted(&|c| {
        c.check[slice].text.push_str(" After #706.");
        c.check[slice].waits_on = Some(706);
    });
    assert_eq!(
        waits,
        "Q705.01: waits on an issue that is built or has no line"
    );
    let named = planted(&|c| {
        let line = c.line.iter_mut().find(|l| l.id == "Q705").expect("a line");
        line.issues = vec![706];
    });
    assert_eq!(named, "Q705: a slice's line is Q and its one issue");
    let lost = planted(&|c| c.check[slice].id = "Q99999.01".to_owned());
    assert_eq!(lost, "Q99999.01: belongs to no line");
    let paid = planted(&|c| c.check[slice].route = Route::Capture);
    assert!(paid.contains("Q705.01: real calls, and only they"));
    let empty = planted(&|c| c.check[slice].evidence.clear());
    assert!(empty.contains("Q705.01: names no evidence"));

    let journey = |toml: &str| toml::from_str::<Journeys>(toml).expect("parses").journey;
    let unknown = journey(
        "[[journey]]\nid = \"a\"\n[[journey.step]]\nevidence = [{ check = \"S99.01\", look = true }]",
    );
    // With no ticket written, as the one journey records none of theirs.
    let mut open = clean.clone();
    open.ticket.iter_mut().for_each(|t| t.written = false);
    assert_eq!(
        faults_of_journeys(&open, &unknown),
        ["a: records S99.01, which is no check of the catalog"]
    );

    // A ticket whose journeys are written, down to one check of its.
    let mut written = clean.clone();
    written.check = vec![clean.check[old].clone()];
    written.check[0].evidence = vec![Evidence::Screen, Evidence::Video, Evidence::File];
    let ticket = written.check[0].ticket;
    for t in &mut written.ticket {
        t.written = t.number == ticket;
    }
    assert_eq!(
        faults_of_journeys(&written, &[]),
        [format!(
            "S12.682: no journey records it, and #{ticket}'s are written"
        )]
    );
    let picture = "[[journey]]\nid = \"a\"\n[[journey.step]]\nevidence = [{ check = \"S12.682\"";
    assert_eq!(
        faults_of_journeys(&written, &journey(&format!("{picture} }}]"))),
        [
            "S12.682: its Video is recorded by no journey",
            "S12.682: its File is recorded by no journey"
        ]
    );
    let all = format!("{picture}, video = true, files = [\"a.mp4\"] }}]");
    none(&faults_of_journeys(&written, &journey(&all)));

    let mut manual = manual();
    let item = (manual.item.iter().position(|i| !i.covers.is_empty())).expect("an item");
    let covers = std::mem::take(&mut manual.item[item].covers);
    let lost = faults_of_the_manual_regression(&clean, &manual).join("\n");
    assert!(lost.contains("is left to a person and on no item"));
    manual.item[item].covers = [covers, vec!["S99.01".to_owned()]].concat();
    assert_eq!(
        faults_of_the_manual_regression(&clean, &manual),
        [format!(
            "{} covers S99.01, which is unknown",
            manual.item[item].id
        )]
    );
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

/// The audits are the record of what each check was; the catalog holds it
/// from then on, live or retired.
#[test]
fn every_check_of_the_audits_is_in_the_catalog() {
    let catalog = catalog();
    let live: BTreeSet<&str> = catalog.check.iter().map(|c| c.id.as_str()).collect();
    let retired: BTreeSet<&str> = catalog.retired.iter().map(|r| r.id.as_str()).collect();
    let mut rows = BTreeSet::new();
    for audit in AUDITS {
        for row in csv(&read(audit)) {
            let id = row["check"].as_str();
            assert!(
                ["valid", "rewrite", "obsolete"].contains(&row["class"].as_str()),
                "{audit}: {id}: class"
            );
            let known = live.contains(id) || retired.contains(id);
            assert!(known, "{audit}: {id} is not in the catalog");
            // A check may be retired after its audit, never come back.
            if row["class"] == "obsolete" {
                assert!(!row["reason"].is_empty(), "{audit}: {id}: why");
                assert!(
                    retired.contains(id) && (!live.contains(id) || reused(id)),
                    "{audit}: {id} was obsolete"
                );
            }
            assert!(
                rows.insert((id.to_owned(), reused(id) && row["class"] == "obsolete")),
                "{audit}: {id} has two rows"
            );
        }
    }
    // Nothing else is of the old pass: a new check takes a line of its own,
    // not a number the audits left free.
    let choices: BTreeSet<&str> = (catalog.group.iter())
        .filter(|g| g.issue == CHOICES)
        .map(|g| g.id.as_str())
        .collect();
    for check in catalog.check.iter().filter(|c| c.id.starts_with(OLD)) {
        assert!(
            rows.contains(&(check.id.clone(), false))
                || (check.group.as_deref()).is_some_and(|g| choices.contains(g)),
            "{}: a new check takes a line named after its issue",
            check.id
        );
    }
}

#[test]
fn every_highlights_slice_has_its_checks() {
    let catalog = catalog();
    let listed: Vec<u32> = (catalog.line.iter())
        .filter(|l| l.work == "highlights")
        .flat_map(|l| l.issues.clone())
        .collect();
    assert_eq!(listed, HIGHLIGHTS.collect::<Vec<_>>());
}

#[test]
fn the_manual_regression_is_whole() {
    let manual = manual();
    let sessions: BTreeSet<&str> = manual.session.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(sessions.len(), manual.session.len(), "a session is twice");
    let built: BTreeMap<u32, bool> = (catalog().line.iter())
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
                "{id} waits on #{issue}, which is built or has no line"
            );
        }
    }
}

/// Every choice the code offers that came after the audit, by the ids the
/// file uses. A new text, research or transcription provider, or a new
/// route, fails the test until the file covers it. Pictures, music and
/// narration are listed by hand: their providers are not enums of the
/// domain, so a new one there needs a line here.
fn offered_choices() -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for provider in TextProvider::ALL {
        if provider != TextProvider::Claude {
            ids.insert(format!("text:{}", provider.code()));
        }
    }
    for provider in ResearchProvider::ALL {
        if provider.offered() && provider != ResearchProvider::Claude {
            ids.insert(format!("research:{}", provider.code()));
        }
    }
    for provider in TranscriptionProvider::ALL {
        if provider != TranscriptionProvider::ElevenLabs {
            ids.insert(format!("transcription:{}", provider.code()));
        }
    }
    for route in ClaudeRoute::ALL {
        if route != ClaudeRoute::ApiKey {
            ids.insert(format!("route:{}", route.code()));
            ids.insert(format!("route:{}", route.openai_code()));
            ids.insert(format!("route:{}", route.google_code()));
        }
    }
    // Plans have no key: each is a route above.
    for provider in Provider::ALL {
        match provider {
            Provider::OpenAi => {
                ids.insert("picture:openai".to_owned());
            }
            Provider::Firecrawl => {
                // The index leads of a dossier's research (ADR-0063).
                ids.insert("leads:firecrawl".to_owned());
            }
            Provider::Gemini => {
                // The picture models added to the catalog, Lyria and the
                // Google voices; Gemini's text and transcription are above.
                ids.insert("picture:gemini".to_owned());
                ids.insert("music:google".to_owned());
                ids.insert("narration:google".to_owned());
            }
            _ => {}
        }
    }
    ids
}

#[test]
fn every_choice_after_the_audit_is_covered() {
    let catalog = catalog();
    let listed: BTreeSet<String> = catalog.choice.iter().map(|c| c.id.clone()).collect();
    assert_eq!(
        listed.len(),
        catalog.choice.len(),
        "a choice is listed twice"
    );
    assert_eq!(listed, offered_choices(), "choices in the file vs the code");
    for choice in &catalog.choice {
        assert!(
            !choice.what.is_empty() && !choice.slices.is_empty(),
            "{}",
            choice.id
        );
        assert!(
            !choice.checks.is_empty(),
            "{} has no check of its own",
            choice.id
        );
        assert!(
            !choice.cassettes.is_empty(),
            "{} has no cassette",
            choice.id
        );
    }
}

/// The checks written for the choices are each some choice's, and what a
/// choice names is in the catalog.
#[test]
fn the_checks_a_choice_names_are_in_the_catalog() {
    let catalog = catalog();
    let checks: BTreeSet<&str> = catalog.check.iter().map(|c| c.id.as_str()).collect();
    let mut own = BTreeSet::new();
    for choice in &catalog.choice {
        for id in choice.checks.iter().chain(&choice.covered_by) {
            assert!(checks.contains(id.as_str()), "{}: {id}", choice.id);
        }
        own.extend(choice.checks.iter().map(String::as_str));
    }
    let written_for_them: BTreeSet<&str> = (catalog.group.iter())
        .filter(|g| g.issue == CHOICES)
        .map(|g| g.id.as_str())
        .collect();
    for check in &catalog.check {
        if (check.group.as_deref()).is_some_and(|g| written_for_them.contains(g)) {
            assert!(
                own.contains(check.id.as_str()),
                "{} belongs to no choice",
                check.id
            );
        }
    }
}

#[test]
fn each_text_provider_is_judged_live_on_what_a_video_is_built_on() {
    let catalog = catalog();
    for provider in ["openai", "google"] {
        let choice = catalog
            .choice
            .iter()
            .find(|c| c.id == format!("text:{provider}"))
            .expect("listed");
        let places: BTreeSet<&str> = catalog
            .check
            .iter()
            .filter(|c| c.route == Route::LiveJudgment && choice.checks.contains(&c.id))
            .map(|c| c.place.as_str())
            .collect();
        assert_eq!(
            places,
            BTreeSet::from(["Script", "Scenes", "Dossier"]),
            "text:{provider}"
        );
    }
    // A plan sign-in and one real request each stay with a person.
    for route in [
        "route:claude-plan",
        "route:chatgpt-plan",
        "route:google-plan",
    ] {
        let choice = catalog
            .choice
            .iter()
            .find(|c| c.id == route)
            .expect("listed");
        assert!(
            catalog
                .check
                .iter()
                .any(|c| c.ticket == PERSON && choice.checks.contains(&c.id)),
            "{route} has no manual item"
        );
    }
}

fn library() -> Library {
    Library::read(&root()).expect("the cassettes are in the repository")
}

/// The cassettes these choices play.
fn played(catalog: &Catalog) -> BTreeSet<&str> {
    catalog
        .choice
        .iter()
        .flat_map(|c| c.cassettes.iter().map(String::as_str))
        .collect()
}

#[test]
fn every_cassette_a_choice_plays_is_in_the_library() {
    let library = library();
    for id in played(&catalog()) {
        let cassette = library
            .get(id)
            .unwrap_or_else(|| panic!("{id} is named by a choice but not defined"));
        // Plans are never captured: a runner signs in to nobody's plan.
        if cassette.player == PlayedBy::StandIn || cassette.auth.is_some() {
            assert!(!cassette.capture, "{id}: a plan is never captured");
        }
    }
}

#[test]
fn the_capture_run_records_every_cassette_it_captures_once() {
    let catalog = catalog();
    let library = library();
    let mut recorded: BTreeMap<&str, usize> = BTreeMap::new();
    for row in &catalog.capture {
        assert!(!row.what.is_empty(), "{}", row.row);
        let [low, high] = row.estimate_usd;
        assert!(low > 0.0 && low <= high, "{}: estimate", row.what);
        for id in &row.cassettes {
            assert!(
                library.get(id).is_some(),
                "{}: {id} is not a cassette",
                row.what
            );
            *recorded.entry(id.as_str()).or_default() += 1;
        }
    }
    for id in played(&catalog) {
        let captured = library.get(id).is_some_and(|cassette| cassette.capture);
        let times = recorded.get(id).copied().unwrap_or(0);
        assert_eq!(times, usize::from(captured), "{id} in the capture run");
    }
}

/// The spec's cost tables show what the capture rows add up to: a row for
/// each provider added after the audit, and one for each line of work.
#[test]
fn the_spec_shows_what_the_capture_rows_add_up_to() {
    let catalog = catalog();
    let spec = read("docs/spec/ai-qa.md");
    let mut rows: BTreeMap<&str, [f64; 2]> = BTreeMap::new();
    for row in &catalog.capture {
        let sum = rows.entry(row.row.as_str()).or_default();
        sum[0] += row.estimate_usd[0];
        sum[1] += row.estimate_usd[1];
    }
    let mut providers = [0.0, 0.0];
    for (row, [low, high]) in rows {
        let label = match row {
            "openai" => Some("| OpenAI ("),
            "google" => Some("| Google Gemini, new calls |"),
            "live-judgment" => Some("| Live-judgment extras | A full script"),
            work => {
                assert!(
                    catalog.line.iter().any(|l| l.work == work),
                    "capture row {work} is no line of work"
                );
                None
            }
        };
        let shown = if let Some(label) = label {
            providers[0] += low;
            providers[1] += high;
            let end = format!("| US$ {}–{} |", dollars(low), dollars(high));
            (spec.lines().map(str::trim)).any(|l| l.starts_with(label) && l.ends_with(&end))
        } else {
            let end = format!("| `{row}` | US$ {low:.2}–{high:.2} |");
            spec.lines().any(|l| l.trim_end().ends_with(&end))
        };
        assert!(
            shown,
            "the spec's cost tables lack {row}'s {low:.2}–{high:.2}"
        );
    }
    let total = format!(
        "**About US$ {}–{}**",
        dollars(providers[0]),
        dollars(providers[1])
    );
    assert!(spec.contains(&total), "the spec's total is not {total}");
}

fn dollars(amount: f64) -> String {
    let text = format!("{amount:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[test]
fn secret_shapes_and_placeholders_match_their_samples() {
    let catalog = catalog();
    assert!(!catalog.secret_shape.is_empty());
    for shape in &catalog.secret_shape {
        let pattern = regex::Regex::new(&shape.pattern).expect("the shape compiles");
        assert!(pattern.is_match(&shape.sample), "{}", shape.name);
        // Prose, and the short made-up keys of the tests, are not secrets.
        for prose in [
            "a risk-management-framework-for-teams is not a key",
            "sk-proj-test",
            "The eyJ prefix starts a JWT.",
        ] {
            assert!(!pattern.is_match(prose), "{}: {prose}", shape.name);
        }
    }
    for placeholder in &catalog.placeholder {
        let pattern = regex::Regex::new(&placeholder.pattern).expect("the pattern compiles");
        assert!(
            pattern.is_match(&placeholder.sample),
            "{}",
            placeholder.name
        );
        for prose in ["profiles/abcdef123", "news_0123456789abcdef0123"] {
            assert!(!pattern.is_match(prose), "{}: {prose}", placeholder.name);
        }
        assert!(
            !pattern.is_match(&placeholder.placeholder),
            "{}: the placeholder would be replaced again",
            placeholder.name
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
