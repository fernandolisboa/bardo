//! What the plan of the capture run covers, held against the checks and the
//! cassettes of the repository.

use std::collections::BTreeSet;
use std::path::Path;

use bardo_replay::Library;

use super::plan::Plan;
use super::{Refusal, closes, no_credit};

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn plan() -> Plan {
    Plan::read(root()).unwrap()
}

/// The check catalog.
fn catalog() -> toml::Table {
    let file = root().join("e2e/qa/checks.toml");
    std::fs::read_to_string(file).unwrap().parse().unwrap()
}

fn rows<'a>(table: &'a toml::Table, name: &str) -> Vec<&'a toml::Value> {
    table
        .get(name)
        .and_then(toml::Value::as_array)
        .map(|rows| rows.iter().collect())
        .unwrap_or_default()
}

/// Every check whose verdict comes from the capture run's own evidence.
fn judged_live() -> BTreeSet<String> {
    rows(&catalog(), "check")
        .into_iter()
        .filter(|row| row["route"].as_str() == Some("live-judgment"))
        .map(|row| row["id"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn every_step_is_made_by_something_and_nothing_is_made_by_no_step() {
    let plan = plan();
    for step in &plan.step {
        super::driver(step).unwrap();
    }
    let used: BTreeSet<&str> = plan.step.iter().map(|step| step.run.as_str()).collect();
    for (name, _) in super::DRIVERS {
        assert!(used.contains(name), "no step runs {name}");
    }
}

#[test]
fn the_whole_run_fits_its_ceiling() {
    let plan = plan();
    let most: f64 = plan.step.iter().map(|step| step.most_usd).sum();
    assert!(most <= plan.ceiling_usd, "US$ {most:.2}");
    // The most the capture run may cost, as docs/spec/ai-qa.md says it.
    assert!(plan.ceiling_usd <= 67.0);
}

#[test]
fn a_step_pays_only_the_providers_bardo_asks() {
    for step in &plan().step {
        for paid in &step.paid {
            let address = paid.at.0.split_once(' ').unwrap().1;
            let host = address.split('/').next().unwrap();
            assert!(super::is_api(host), "{}: {host}", step.id);
        }
    }
}

#[test]
fn every_account_s_prices_have_a_page() {
    let plan = plan();
    let paged: BTreeSet<&str> = plan.price_page.iter().map(|p| p.account.as_str()).collect();
    for step in &plan.step {
        let account = step.account.as_str();
        assert!(
            ["free", "several"].contains(&account) || paged.contains(account),
            "{}: {account}",
            step.id
        );
    }
}

#[test]
fn every_answer_to_be_captured_is_recorded_by_a_step() {
    let library = Library::read(root()).unwrap();
    let recorded: BTreeSet<String> = plan()
        .step
        .into_iter()
        .flat_map(|step| step.records)
        .collect();
    for id in &recorded {
        assert!(library.get(id).is_some(), "{id} is no cassette");
    }
    let missing: Vec<&str> = library
        .cassettes
        .cassette
        .iter()
        .filter(|one| one.capture && !recorded.contains(&one.id))
        .map(|one| one.id.as_str())
        .collect();
    assert!(missing.is_empty(), "no step records {missing:?}");
}

#[test]
fn every_check_judged_live_has_evidence_or_a_reason() {
    let plan = plan();
    let shown: BTreeSet<&String> = plan.step.iter().flat_map(|step| &step.checks).collect();
    let left: Vec<&String> = plan.left_out.iter().flat_map(|one| &one.checks).collect();
    for id in &left {
        assert!(!shown.contains(id), "{id} is both shown and left out");
    }
    let catalog = catalog();
    let ids: BTreeSet<&str> = rows(&catalog, "check")
        .into_iter()
        .map(|row| row["id"].as_str().unwrap())
        .collect();
    for id in &shown {
        assert!(ids.contains(id.as_str()), "{id} is not in the catalog");
    }
    let known = judged_live();
    let answered: BTreeSet<&String> = shown.iter().copied().chain(left.iter().copied()).collect();
    let missing: Vec<&String> = known.iter().filter(|id| !answered.contains(id)).collect();
    assert!(missing.is_empty(), "nothing is said of {missing:?}");
    for id in &left {
        assert!(known.contains(*id), "{id} is not judged live");
    }
    for one in &plan.left_out {
        assert!(!one.why.trim().is_empty());
        assert!(!one.covers.is_empty() || !one.checks.is_empty());
    }
}

#[test]
fn every_capture_row_is_done_by_a_step_or_left_out() {
    let wanted: Vec<String> = rows(&catalog(), "capture")
        .into_iter()
        .map(|row| {
            let text = |field: &str| row[field].as_str().unwrap();
            format!("{}: {}", text("row"), text("what"))
        })
        .collect();
    let plan = plan();
    let covers: Vec<&String> = plan
        .step
        .iter()
        .flat_map(|step| &step.covers)
        .chain(plan.left_out.iter().flat_map(|one| &one.covers))
        .collect();
    let missing: Vec<&String> = wanted
        .iter()
        .filter(|row| !covers.iter().any(|start| row.starts_with(start.as_str())))
        .collect();
    assert!(missing.is_empty(), "nobody does {missing:#?}");
    for start in covers {
        assert!(
            wanted.iter().any(|row| row.starts_with(start.as_str())),
            "{start} is no capture row"
        );
    }
}

#[test]
fn what_is_off_until_approved_is_done_by_no_step() {
    let plan = plan();
    for row in rows(&catalog(), "check") {
        let id = row["id"].as_str().unwrap();
        if row["text"]
            .as_str()
            .unwrap()
            .starts_with("Off unless approved")
        {
            assert!(
                !plan.step.iter().any(|s| s.checks.iter().any(|c| c == id)),
                "{id}"
            );
        }
    }
}

/// An account at its limit closes every step that would ask it, and none
/// that asks others alone.
#[test]
fn a_closed_account_is_asked_by_no_later_step() {
    let limit = Some(bardo_domain::ProviderFailureKind::LimitReached);
    let kling = "api-singapore.klingai.com";
    let refusal = |status: u16, body: &str| Refusal {
        host: kling.into(),
        status,
        no_credit: no_credit(status, body.as_bytes()),
    };
    let empty = refusal(429, r#"{"code":1102,"message":"Account in arrears"}"#);
    assert!(closes(limit, &empty, false).is_some());
    assert!(closes(None, &refusal(402, ""), false).is_some());
    assert!(closes(None, &refusal(400, "{}"), false).is_none());
    // Too many at once passes; twice in a row does not.
    let busy = refusal(429, r#"{"error":{"message":"Rate limit reached"}}"#);
    assert!(closes(limit, &busy, false).is_none());
    assert!(closes(limit, &busy, true).is_some());
    let plan = plan();
    let asks = |id: &str| {
        let step = plan.step.iter().find(|step| step.id == id).unwrap();
        step.asks(kling)
    };
    assert!(asks("kling-take") && asks("golden-video"));
    assert!(!asks("characters") && !asks("jev"));
}
