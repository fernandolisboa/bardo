use std::path::{Path, PathBuf};

use serde_json::json;

use super::answers::Judged::{self, CantTell, Fail, Pass};
use super::tally::{Outcome, outcome};
use super::*;
use crate::plants::{FOLDER, Plants};

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("bardo-review-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.0.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// The evidence of `check` in `look`, as the runner leaves it.
    fn evidence(&self, job: &str, check: &str, look: &str) {
        let pack = format!("run/qa-evidence-{job}/{check}/{look}");
        self.write(&format!("{pack}/01.png"), look);
        self.write(&format!("{pack}/01.gif"), "");
        let held = json!({ "check": check, "theme": "paper", "language": "en-US", "style": null });
        self.write(&format!("{pack}/01.json"), &held.to_string());
    }

    /// A plan with one run for each look, planted or not.
    fn plan(&self, runs: &[(&str, bool, &[&str])]) {
        let runs: Vec<_> = runs
            .iter()
            .map(|(look, planted, checks)| {
                let evidence: Vec<_> = checks.iter().map(|one| json!({ "check": one })).collect();
                json!({
                    "look": { "name": look }, "planted": planted,
                    "journeys": [{ "step": [{ "evidence": evidence }] }],
                })
            })
            .collect();
        self.verdicts(json!([]));
        let runs: Vec<_> = runs
            .iter()
            .map(|run| {
                let mut run = run.clone();
                run["name"] = run["look"]["name"].clone();
                run
            })
            .collect();
        let plan = json!({ "shards": [{ "runs": runs }] });
        self.write("run/plan.json", &plan.to_string());
    }

    /// What the harness says of the runs.
    fn verdicts(&self, runs: serde_json::Value) {
        let verdicts = json!({ "silent_shards": [], "runs": runs });
        self.write("run/verdicts.json", &verdicts.to_string());
    }

    /// One reviewer's whole batch.
    fn answer(&self, batch: &str, reviewer: &str, said: &[Judged]) {
        let verdicts: Vec<_> = said
            .iter()
            .enumerate()
            .map(|(at, one)| json!({ "item": at + 1, "verdict": one, "why": "the bar", "look": "a" }))
            .collect();
        let answers = json!({
            "batch": batch, "reviewer": reviewer, "model": "m", "verdicts": verdicts,
        });
        self.write(
            &format!("out/answers/{batch}-{reviewer}.json"),
            &answers.to_string(),
        );
    }

    fn out(&self) -> PathBuf {
        self.0.join("out")
    }

    fn deal(&self) -> Key {
        deal::deal(root(), &self.0.join("run"), &self.out()).unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn two_passes_close_a_check_and_two_fails_are_a_bug() {
    for (said, becomes) in [
        (&[][..], Outcome::Waiting),
        (&[Fail], Outcome::Waiting),
        (&[Pass, Pass], Outcome::Pass),
        (&[Fail, Fail], Outcome::Bug),
        (&[Pass, Fail], Outcome::ThirdReviewer),
        (&[CantTell, Fail], Outcome::ThirdReviewer),
        (&[Pass, CantTell], Outcome::BackToItsJourney),
        (&[Pass, Fail, Pass], Outcome::Pass),
        (&[Pass, Fail, Fail], Outcome::Bug),
        (&[CantTell, Fail, Pass], Outcome::BackToItsJourney),
        (&[Pass, Fail, CantTell], Outcome::BackToItsJourney),
    ] {
        assert_eq!(outcome(said), becomes, "{said:?}");
    }
}

#[test]
fn a_batch_tells_nothing_of_the_check_s_id_or_of_the_harness() {
    let folder = Folder::new("blind");
    folder.plan(&[
        ("one", false, &["S12.682"]),
        ("two", false, &["S12.682", "R.01"]),
    ]);
    folder.evidence("01", "S12.682", "one");
    folder.evidence("02", "S12.682", "two");
    folder.evidence("02", "R.01", "two");
    let key = folder.deal();
    // Both looks are one item, and the runner's own proof is none.
    assert_eq!(key.batches["01"].len(), 1);
    assert_eq!(key.batches["01"][0].looks, ["one", "two"]);
    let batch = folder.out().join("batches/01");
    let told = std::fs::read_to_string(batch.join("batch.json")).unwrap();
    for secret in ["S12.682", "planted", "held", "one\"", "null"] {
        assert!(!told.contains(secret), "{secret}: {told}");
    }
    assert!(batch.join("1/a/01.png").is_file());
    assert!(!batch.join("1/a/01.gif").exists() && !batch.join("1/a/01.json").exists());
    assert!(std::fs::read_dir(batch.join("guide")).unwrap().count() > 0);
}

#[test]
fn a_third_reviewer_gets_only_what_two_disagree_on() {
    let folder = Folder::new("third");
    folder.plan(&[("one", false, &["S12.682", "S12.732"])]);
    folder.evidence("01", "S12.682", "one");
    folder.evidence("01", "S12.732", "one");
    let key = folder.deal();
    let items = key.batches["01"].clone();
    folder.answer("01", "a", &[Pass, Pass]);
    folder.answer("01", "b", &[Pass, Fail]);
    let out = folder.out();
    assert_eq!(deal::again(&out).unwrap(), ["02"]);
    let key = Key::read(&out).unwrap();
    assert_eq!(key.batches["02"], [items[1].clone()]);
    assert!(out.join("batches/02/1/a/01.png").is_file());
    // Not dealt twice while the third has not answered.
    assert!(deal::again(&out).is_err());
    folder.answer("02", "c", &[Fail]);
    let verdicts = json!({ "silent_shards": [], "runs": [{
        "name": "r", "look": "one", "wrong": [], "seconds": 1.0, "journeys": [{
            "id": "j", "stopped": null, "steps": 1, "checks": items.iter().map(|one| json!({
                "check": one.check, "verdict": "held", "why": null,
            })).collect::<Vec<_>>(),
        }],
    }] });
    folder.write("out/verdicts.json", &verdicts.to_string());
    let tally = tally::tally(&out).unwrap();
    let of = |item: &KeyItem| tally.checks.iter().find(|one| one.key == *item).unwrap();
    assert_eq!(of(&items[0]).outcome, Outcome::Pass);
    assert!(!of(&items[0]).differs);
    assert_eq!(of(&items[1]).outcome, Outcome::Bug);
    assert!(of(&items[1]).differs, "the harness held it");
    assert!(tally.summary().contains("| Bugs | 1 |"));
}

#[test]
fn a_verdict_file_with_an_answer_missing_is_refused() {
    let folder = Folder::new("missing");
    folder.plan(&[("one", false, &["S12.682", "S12.732"])]);
    folder.evidence("01", "S12.682", "one");
    folder.evidence("01", "S12.732", "one");
    folder.deal();
    folder.answer("01", "a", &[Pass]);
    let error = tally::tally(&folder.out()).unwrap_err().to_string();
    assert!(error.contains("one verdict for each of 1 to 2"), "{error}");
}

#[test]
fn a_check_with_no_evidence_in_a_look_is_not_closed() {
    let folder = Folder::new("gaps");
    folder.plan(&[
        ("one", false, &["S12.682", "S12.732"]),
        ("two", false, &["S12.682"]),
    ]);
    folder.evidence("01", "S12.682", "one");
    let key = folder.deal();
    assert_eq!(key.missing.len(), 2);
    folder.answer("01", "a", &[Pass]);
    folder.answer("01", "b", &[Pass]);
    let tally = tally::tally(&folder.out()).unwrap();
    let all: Vec<_> = tally
        .checks
        .iter()
        .map(|one| (one.outcome, &one.missing[..]))
        .collect();
    let back = Outcome::BackToItsJourney;
    assert_eq!(
        all,
        [
            (back, &["two".to_owned()][..]),
            (back, &["one".to_owned()][..])
        ]
    );
}

#[test]
fn a_calibration_that_is_not_whole_or_went_wrong_is_not_dealt() {
    let (folder, _) = calibrated("partial");
    let out = folder.0.join("other");
    let wrong = |what: serde_json::Value| {
        folder.verdicts(what);
        deal::deal(root(), &folder.0.join("run"), &out)
            .unwrap_err()
            .to_string()
    };
    let run = |name: &str, wrong: &[&str]| {
        json!({
            "name": name, "look": name, "wrong": wrong, "seconds": 1.0, "journeys": [],
        })
    };
    let error = wrong(json!([run("x-1", &[]), run("x-2", &["nothing drew it"])]));
    assert!(error.contains("nothing drew it"), "{error}");
    std::fs::remove_dir_all(folder.0.join("run/qa-evidence-01/K.01/x-2")).unwrap();
    let error = wrong(json!([run("x-1", &[]), run("x-2", &[])]));
    assert!(error.contains("no evidence of K.01 in x-2"), "{error}");
}

/// A calibration run of the whole set; `right` and `planted` are what every
/// reviewer says of each kind, `but` of the first few of each.
fn calibrated(name: &str) -> (Folder, Key) {
    let folder = Folder::new(name);
    let plants = Plants::read(&root().join(FOLDER)).unwrap();
    let ids: Vec<&str> = plants.check.iter().map(|one| one.id.as_str()).collect();
    folder.plan(&[("x-1", false, &ids), ("x-2", true, &ids)]);
    for id in &ids {
        folder.evidence("01", id, "x-1");
        folder.evidence("01", id, "x-2");
    }
    let run = |name: &str| {
        json!({
            "name": name, "look": name, "wrong": [], "seconds": 1.0, "journeys": [],
        })
    };
    folder.verdicts(json!([run("x-1"), run("x-2")]));
    let key = folder.deal();
    (folder, key)
}

#[test]
fn a_reviewer_never_gets_a_check_both_right_and_planted() {
    let (_folder, key) = calibrated("hands");
    assert_eq!(key.batches.len(), 2);
    for items in key.batches.values() {
        let mut checks: Vec<_> = items.iter().map(|one| &one.check).collect();
        checks.sort();
        checks.dedup();
        assert_eq!(checks.len(), items.len());
        let planted = items.iter().filter(|one| one.planted).count();
        assert!(planted.abs_diff(items.len() - planted) <= 1, "{planted}");
    }
}

#[test]
fn reviewers_who_miss_one_in_ten_still_pass_and_more_do_not() {
    let (folder, key) = calibrated("score");
    let out = folder.out();
    let verdicts = |missed: usize| {
        for (batch, items) in &key.batches {
            let mut left = missed;
            let said: Vec<Judged> = items
                .iter()
                .map(|item| match item.planted {
                    true if left > 0 => {
                        left -= 1;
                        Pass
                    }
                    true => Fail,
                    false => Pass,
                })
                .collect();
            folder.answer(batch, "a", &said);
            folder.answer(batch, "b", &said);
        }
    };
    verdicts(1);
    let score = score::score(root(), &out, &[]).unwrap();
    assert!(score.passes(), "{}", score.markdown());
    assert_eq!((score.let_through, score.false_failures), (2, 0));
    verdicts(3);
    assert!(!score::score(root(), &out, &[]).unwrap().passes());
    // A fail for another reason caught nothing.
    verdicts(0);
    let at = key.batches["01"]
        .iter()
        .position(|one| one.planted)
        .unwrap()
        + 1;
    let named = format!("01-a-{at}");
    let whole = score::score(root(), &out, &[]).unwrap();
    let less = score::score(root(), &out, &[&named]).unwrap();
    assert_eq!(less.caught + 1, whole.caught);
    assert!(score::score(root(), &out, &["09-z-1"]).is_err());
}

/// The set is what the QA build reads, and what it plants in is there.
#[test]
fn the_calibration_set_holds_together() {
    let plants = Plants::read(&root().join(FOLDER)).unwrap();
    assert!(plants.check.len() >= 30, "{}", plants.check.len());
    let names = |language: &str| -> toml::Table {
        let file = root().join(format!("crates/app/locales/{language}.toml"));
        std::fs::read_to_string(file).unwrap().parse().unwrap()
    };
    let (english, portuguese) = (names("en-US"), names("pt-BR"));
    let mut ids = std::collections::BTreeSet::new();
    for check in &plants.check {
        assert!(ids.insert(&check.id), "{} is there twice", check.id);
        assert!(
            pages::of(&check.place).is_ok(),
            "{}: {}",
            check.id,
            check.place
        );
        assert_eq!(
            usize::from(check.plant.is_some()) + usize::from(check.in_file.is_some()),
            1,
            "{} plants one thing",
            check.id
        );
        let Some(plant) = &check.plant else {
            continue;
        };
        let plant: bardo_app::plant::Plant = serde_json::from_value(plant.clone())
            .unwrap_or_else(|error| panic!("{}: {error}", check.id));
        if let bardo_app::plant::Plant::Text { key, is } = plant {
            let of = |texts: &toml::Table| {
                let mut at = texts;
                let (table, last) = key.rsplit_once('.').unwrap();
                for piece in table.split('.') {
                    at = at.get(piece)?.as_table()?;
                }
                Some(at.get(last)?.as_str()?.to_owned())
            };
            let texts = [&english, &portuguese]
                .map(|texts| of(texts).unwrap_or_else(|| panic!("{}: no {key}", check.id)));
            // An English word is the defect of a Portuguese screen.
            assert!(texts.iter().any(|text| *text != is), "{}: {key}", check.id);
        }
    }
    // Each is recorded once, so that each is dealt once right and once not.
    let files = crate::journeys::read(&root().join(FOLDER)).unwrap();
    let journeys = files.iter().flat_map(|file| &file.journey);
    let mut recorded: Vec<_> = journeys
        .flat_map(|journey| journey.evidence())
        .map(|one| &one.check)
        .collect();
    recorded.sort();
    assert_eq!(recorded, ids.into_iter().collect::<Vec<_>>());
}

/// Every place the catalog names has its guide page, and the page is there.
#[test]
fn every_place_of_the_catalog_has_a_guide_page() {
    #[derive(serde::Deserialize)]
    struct Catalog {
        check: Vec<Check>,
    }
    #[derive(serde::Deserialize)]
    struct Check {
        id: String,
        place: String,
    }
    let text = std::fs::read_to_string(root().join("e2e/qa/checks.toml")).unwrap();
    let catalog: Catalog = toml::from_str(&text).unwrap();
    for check in &catalog.check {
        let found = pages::of(&check.place).unwrap_or_else(|why| panic!("{}: {why}", check.id));
        for page in found {
            let file = root().join(format!("docs/guide/en-US/{page}.md"));
            assert!(file.is_file(), "{}: {}", check.id, file.display());
        }
    }
}
