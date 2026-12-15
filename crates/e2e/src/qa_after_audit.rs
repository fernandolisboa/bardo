//! Guards `e2e/qa/providers-after-audit.toml` (#576): the QA coverage of
//! the providers added after the audit, held as data until the check
//! catalog (#531) and the cassette format (#530) take it in.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use bardo_domain::{ClaudeRoute, Provider, ResearchProvider, TextProvider, TranscriptionProvider};
use serde::Deserialize;

/// Routes as `docs/qa/regression-audit-2026-12.md` defines them.
const ROUTES: [&str; 7] = [
    "journey",
    "capture",
    "real-account",
    "live-judgment",
    "console",
    "person-hardware",
    "ci",
];

/// The QA tickets a check can name: journeys (creation, setup), the
/// capture run and the manual remainder.
const TICKETS: [u32; 4] = [535, 538, 540, 543];

const EVIDENCE: [&str; 4] = ["screen", "video", "state", "file"];

/// What the slices of #544 and #560 filed on the session issues, which a
/// choice may name as already covering it: real-key and real-plan checks
/// on #233, Windows checks on #239.
const FILED: [(u32, u32, u32); 2] = [(7, 263, 346), (12, 884, 940)];

/// The first free numbers when this file was written: its own checks
/// start there, so they never take a number a slice filed.
const FIRST_NEW: [(u32, u32); 2] = [(7, 347), (12, 941)];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Coverage {
    choice: Vec<Choice>,
    check: Vec<Check>,
    cassette: Vec<Cassette>,
    capture: Vec<Capture>,
    secret_shape: Vec<Shape>,
    placeholder: Vec<Placeholder>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    id: String,
    what: String,
    slices: Vec<u32>,
    checks: Vec<String>,
    covered_by: Vec<String>,
    cassettes: Vec<String>,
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
    #[serde(default)]
    network_only: bool,
    waits_on: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Cassette {
    id: String,
    call: String,
    method: Option<String>,
    host: Option<String>,
    path: Option<String>,
    #[serde(rename = "match", default)]
    matching: Vec<String>,
    auth: Option<String>,
    seeds: Vec<String>,
    player: String,
    origin: String,
    capture: bool,
    why_not_captured: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Capture {
    group: String,
    cassettes: Vec<String>,
    what: String,
    estimate_usd: [f64; 2],
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Shape {
    name: String,
    pattern: String,
    sample: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Placeholder {
    name: String,
    pattern: String,
    sample: String,
    placeholder: String,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn coverage() -> Coverage {
    let path = root().join("e2e/qa/providers-after-audit.toml");
    let text = std::fs::read_to_string(&path).expect("the coverage file is in the repository");
    toml::from_str(&text).expect("the coverage file parses")
}

/// `S7.347` as (7, 347).
fn number(id: &str) -> (u32, u32) {
    let (session, step) = id
        .strip_prefix('S')
        .and_then(|rest| rest.split_once('.'))
        .unwrap_or_else(|| panic!("{id} is not a check id"));
    (
        session.parse().unwrap_or_else(|_| panic!("{id}: session")),
        step.parse().unwrap_or_else(|_| panic!("{id}: step")),
    )
}

/// Every choice the code offers that came after the audit, by the ids the
/// file uses. A new variant in one of these enums fails the test until
/// the file covers it.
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
    let coverage = coverage();
    let listed: BTreeSet<String> = coverage.choice.iter().map(|c| c.id.clone()).collect();
    assert_eq!(
        listed.len(),
        coverage.choice.len(),
        "a choice is listed twice"
    );
    assert_eq!(listed, offered_choices(), "choices in the file vs the code");
    for choice in &coverage.choice {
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

#[test]
fn check_ids_are_new_unique_and_named() {
    let coverage = coverage();
    let checks: BTreeMap<&str, &Check> =
        coverage.check.iter().map(|c| (c.id.as_str(), c)).collect();
    assert_eq!(checks.len(), coverage.check.len(), "two checks share an id");
    for check in &coverage.check {
        let (session, step) = number(&check.id);
        let first = FIRST_NEW
            .iter()
            .find(|(s, _)| *s == session)
            .unwrap_or_else(|| panic!("{}: session {session} takes no new check", check.id));
        assert!(step >= first.1, "{} takes a number a slice filed", check.id);
        assert!(
            ROUTES.contains(&check.route.as_str()),
            "{}: route",
            check.id
        );
        assert!(TICKETS.contains(&check.ticket), "{}: ticket", check.id);
        assert!(
            !check.text.is_empty() && !check.place.is_empty(),
            "{}",
            check.id
        );
        assert!(!check.evidence.is_empty(), "{}: evidence", check.id);
        for kind in &check.evidence {
            assert!(
                EVIDENCE.contains(&kind.as_str()),
                "{}: evidence {kind}",
                check.id
            );
        }
        // As the catalog's guard will hold it: a real-account check has a
        // journey for the app's side unless it is marked network-only.
        if check.route == "real-account" {
            assert!(check.network_only || check.ticket != 543, "{}", check.id);
        }
        if let Some(issue) = check.waits_on {
            assert!(issue > 0, "{}", check.id);
        }
    }
    // Every check is some choice's, and every id a choice names exists.
    let named: BTreeSet<&str> = coverage
        .choice
        .iter()
        .flat_map(|c| c.checks.iter().map(String::as_str))
        .collect();
    for id in checks.keys() {
        assert!(named.contains(id), "{id} belongs to no choice");
    }
    for choice in &coverage.choice {
        for id in &choice.checks {
            assert!(
                checks.contains_key(id.as_str()),
                "{}: {id} is not defined",
                choice.id
            );
        }
        for id in &choice.covered_by {
            let (session, step) = number(id);
            assert!(
                FILED
                    .iter()
                    .any(|(s, from, to)| *s == session && (*from..=*to).contains(&step)),
                "{}: {id} is not among the checks the slices filed",
                choice.id
            );
        }
    }
}

#[test]
fn each_text_provider_is_judged_live_on_what_a_video_is_built_on() {
    let coverage = coverage();
    for provider in ["openai", "google"] {
        let choice = coverage
            .choice
            .iter()
            .find(|c| c.id == format!("text:{provider}"))
            .expect("listed");
        let places: BTreeSet<&str> = coverage
            .check
            .iter()
            .filter(|c| c.route == "live-judgment" && choice.checks.contains(&c.id))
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
        let choice = coverage
            .choice
            .iter()
            .find(|c| c.id == route)
            .expect("listed");
        assert!(
            coverage
                .check
                .iter()
                .any(|c| c.ticket == 543 && choice.checks.contains(&c.id)),
            "{route} has no manual item"
        );
    }
}

#[test]
fn cassettes_are_seeded_from_fixtures_that_exist() {
    let coverage = coverage();
    let fixtures = root().join("crates/ai/tests/fixtures");
    let ids: BTreeSet<&str> = coverage.cassette.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        ids.len(),
        coverage.cassette.len(),
        "two cassettes share an id"
    );
    for cassette in &coverage.cassette {
        assert!(!cassette.call.is_empty(), "{}", cassette.id);
        assert!(!cassette.seeds.is_empty(), "{}: no seed", cassette.id);
        for seed in &cassette.seeds {
            assert!(
                fixtures.join(seed).exists(),
                "{}: {seed} is missing",
                cassette.id
            );
        }
        assert!(
            ["written", "captured"].contains(&cassette.origin.as_str()),
            "{}: origin",
            cassette.id
        );
        match cassette.player.as_str() {
            "transport" => {
                assert!(
                    cassette.method.is_some() && cassette.host.is_some() && cassette.path.is_some(),
                    "{}: a replayed request needs its method, host and path",
                    cassette.id
                );
                assert!(cassette.path.as_deref().is_some_and(|p| p.starts_with('/')));
            }
            "stand-in" => assert!(cassette.host.is_none(), "{}", cassette.id),
            other => panic!("{}: player {other}", cassette.id),
        }
        if let Some(auth) = &cassette.auth {
            assert_eq!(auth, "plan", "{}", cassette.id);
        }
        assert!(
            cassette.matching.iter().all(|m| !m.is_empty()),
            "{}",
            cassette.id
        );
        // Plans are never captured: a runner signs in to nobody's plan.
        if cassette.player == "stand-in" || cassette.auth.is_some() {
            assert!(
                !cassette.capture,
                "{}: a plan is never captured",
                cassette.id
            );
        }
        assert_eq!(
            cassette.why_not_captured.is_some(),
            !cassette.capture,
            "{}: say why it is not captured, and only then",
            cassette.id
        );
    }
    for choice in &coverage.choice {
        for id in &choice.cassettes {
            assert!(
                ids.contains(id.as_str()),
                "{}: {id} is not defined",
                choice.id
            );
        }
    }
}

#[test]
fn the_capture_run_records_every_cassette_it_captures_once() {
    let coverage = coverage();
    let mut recorded: BTreeMap<&str, usize> = BTreeMap::new();
    for row in &coverage.capture {
        assert!(!row.what.is_empty(), "{}", row.group);
        let [low, high] = row.estimate_usd;
        assert!(low > 0.0 && low <= high, "{}: estimate", row.what);
        for id in &row.cassettes {
            *recorded.entry(id.as_str()).or_default() += 1;
        }
    }
    for cassette in &coverage.cassette {
        let times = recorded.get(cassette.id.as_str()).copied().unwrap_or(0);
        let expected = usize::from(cassette.capture);
        assert_eq!(times, expected, "{} in the capture run", cassette.id);
    }
    assert_eq!(
        recorded.len(),
        recorded.values().filter(|n| **n == 1).count()
    );
}

#[test]
fn the_spec_shows_the_capture_rows_totals() {
    let coverage = coverage();
    let spec = std::fs::read_to_string(root().join("docs/spec/ai-qa.md")).expect("the QA spec");
    let mut groups: BTreeMap<&str, [f64; 2]> = BTreeMap::new();
    for row in &coverage.capture {
        let sum = groups.entry(row.group.as_str()).or_default();
        sum[0] += row.estimate_usd[0];
        sum[1] += row.estimate_usd[1];
    }
    let mut total = [0.0, 0.0];
    for (group, [low, high]) in &groups {
        let label = match *group {
            "openai" => "| OpenAI (",
            "google" => "| Google Gemini, new calls |",
            "live-judgment" => "| Live-judgment extras | A full script",
            other => panic!("capture group {other} has no row in the spec"),
        };
        let line = format!("| US$ {}–{} |", dollars(*low), dollars(*high));
        assert!(
            spec.lines()
                .map(str::trim)
                .any(|row| row.starts_with(label) && row.ends_with(&line)),
            "the spec's capture table lacks {group}'s {line}"
        );
        total[0] += low;
        total[1] += high;
    }
    let line = format!("**About US$ {}–{}**", dollars(total[0]), dollars(total[1]));
    assert!(
        spec.contains(&line),
        "the spec's capture total is not {line}"
    );
}

fn dollars(amount: f64) -> String {
    let text = format!("{amount:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[test]
fn secret_shapes_and_placeholders_match_their_samples() {
    let coverage = coverage();
    assert!(!coverage.secret_shape.is_empty());
    for shape in &coverage.secret_shape {
        let pattern = regex::Regex::new(&shape.pattern).expect("the shape compiles");
        assert!(pattern.is_match(&shape.sample), "{}", shape.name);
        // A word of prose or a fixture's placeholder is not a secret.
        assert!(!pattern.is_match("sk-proj-test"), "{}", shape.name);
    }
    for placeholder in &coverage.placeholder {
        let pattern = regex::Regex::new(&placeholder.pattern).expect("the pattern compiles");
        assert!(
            pattern.is_match(&placeholder.sample),
            "{}",
            placeholder.name
        );
        assert!(
            !pattern.is_match(&placeholder.placeholder),
            "{}: the placeholder would be replaced again",
            placeholder.name
        );
    }
}
