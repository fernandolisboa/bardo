//! Makes batches of a run's evidence.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, bail, ensure};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::tally::{self, Outcome};
use super::{Key, KeyItem, Missing, VERDICTS, pages, read_json, write_json};
use crate::journeys::report::{Report, Verdict};
use crate::plants::{FOLDER, Plants};

/// What a reviewer looks at in one sitting: past this many pictures the
/// first ones are far behind.
const PICTURES_AT_MOST: usize = 60;

/// `batch.json`, all a reviewer is told.
#[derive(Debug, Serialize, Deserialize)]
struct Batch {
    batch: String,
    items: Vec<Item>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Item {
    /// Its folder in the batch, too.
    item: usize,
    place: String,
    check: String,
    /// The guide's pages on the place, in `guide/`.
    guide: Vec<String>,
    looks: Vec<Look>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Look {
    look: String,
    /// The theme, the interface's style and language, the window's size, as
    /// the runner set them; by picture where they differ.
    shown: serde_json::Map<String, serde_json::Value>,
    files: Vec<String>,
}

/// What the run's plan says of its evidence.
#[derive(Deserialize)]
struct Plan {
    shards: Vec<Shard>,
}
#[derive(Deserialize)]
struct Shard {
    runs: Vec<Run>,
}
#[derive(Deserialize)]
struct Run {
    name: String,
    look: RunLook,
    planted: bool,
    journeys: Vec<Journey>,
}
#[derive(Deserialize)]
struct RunLook {
    name: String,
}
#[derive(Deserialize)]
struct Journey {
    step: Vec<Step>,
}
#[derive(Deserialize)]
struct Step {
    evidence: Vec<Evidence>,
}
#[derive(Deserialize)]
struct Evidence {
    check: String,
}

#[derive(Deserialize)]
struct Catalog {
    check: Vec<Check>,
}
#[derive(Deserialize)]
struct Check {
    id: String,
    place: String,
    text: String,
}

/// A check's evidence, before it has a number.
struct Dealt {
    key: KeyItem,
    place: String,
    text: String,
    /// A folder for each look.
    from: Vec<PathBuf>,
}

/// Deals the evidence under `run` (the jobs' `qa-evidence-NN`, `plan.json`
/// and `verdicts.json` beside them) into `out`.
pub fn deal(root: &Path, run: &Path, out: &Path) -> anyhow::Result<Key> {
    ensure!(
        !out.exists() || std::fs::read_dir(out)?.next().is_none(),
        "{} is not empty",
        out.display()
    );
    let plan: Plan = read_json(&run.join("plan.json"))?;
    let calibration = Plants::read(&root.join(FOLDER))?;
    let text = std::fs::read_to_string(root.join("e2e/qa/checks.toml"))?;
    let catalog: Catalog = toml::from_str(&text).context("reading the catalog")?;
    let mut texts: BTreeMap<&str, (&str, &str)> = BTreeMap::new();
    for one in &catalog.check {
        texts.insert(&one.id, (&one.place, &one.text));
    }
    for one in &calibration.check {
        texts.insert(&one.id, (&one.place, &one.text));
    }

    let report: Report = read_json(&run.join(VERDICTS))?;
    let runs: Vec<&Run> = plan.shards.iter().flat_map(|shard| &shard.runs).collect();
    let mut planted = BTreeSet::new();
    for run in runs.iter().filter(|run| run.planted) {
        for evidence in run.evidence() {
            planted.insert((evidence.check.as_str(), run.look.name.as_str()));
        }
    }
    // By check, its looks in a fixed order; a planted one is an item apart.
    let mut found: BTreeMap<(String, bool), BTreeMap<String, PathBuf>> = BTreeMap::new();
    for job in folders(run)? {
        if !name_of(&job).starts_with("qa-evidence-") {
            continue;
        }
        for check in folders(&job)? {
            for look in folders(&check)? {
                let (check, name) = (name_of(&check), name_of(&look));
                let wrong = planted.contains(&(check.as_str(), name.as_str()));
                let looks = found.entry((check.clone(), wrong)).or_default();
                ensure!(
                    looks.insert(name.clone(), look).is_none(),
                    "two jobs have evidence of {check} in {name}"
                );
            }
        }
    }
    let mut missing = BTreeSet::new();
    for run in &runs {
        for evidence in run.evidence() {
            let (check, look) = (&evidence.check, &run.look.name);
            let looks = found.get(&(check.clone(), run.planted));
            let there = looks.is_some_and(|looks| looks.contains_key(look));
            if !there && texts.contains_key(check.as_str()) {
                missing.insert(Missing {
                    check: check.clone(),
                    look: look.clone(),
                });
            }
        }
        if run
            .evidence()
            .any(|one| calibration.of(&one.check).is_some())
        {
            went_well(&report, &run.name)?;
        }
    }
    // A pass goes on without them, and leaves their checks open.
    if let Some(one) = missing
        .iter()
        .find(|one| calibration.of(&one.check).is_some())
    {
        bail!(
            "no evidence of {} in {}: a calibration is the whole set",
            one.check,
            one.look
        );
    }
    let mut dealt = Vec::new();
    for ((check, planted), looks) in found {
        // The runner's own proof is no check.
        let Some((place, text)) = texts.get(check.as_str()) else {
            ensure!(check.starts_with("R."), "{check} is in no list of checks");
            continue;
        };
        dealt.push(Dealt {
            place: (*place).to_owned(),
            text: (*text).to_owned(),
            from: looks.values().cloned().collect(),
            key: KeyItem {
                check,
                looks: looks.into_keys().collect(),
                planted,
            },
        });
    }
    ensure!(!dealt.is_empty(), "no evidence under {}", run.display());

    let (calibrated, judged): (Vec<_>, Vec<_>) = dealt
        .into_iter()
        .partition(|one| calibration.of(&one.key.check).is_some());
    let mut batches = by_place(judged)?;
    batches.extend(hands(calibrated));
    let mut key = Key {
        missing: missing.into_iter().collect(),
        ..Key::default()
    };
    for batch in batches {
        write(root, out, &mut key, &batch)?;
    }
    key.write(out)?;
    copy_file(&run.join(VERDICTS), &out.join(VERDICTS))?;
    Ok(key)
}

/// A calibration run that went wrong, or drew no defect, says nothing of the
/// reviewers.
fn went_well(report: &Report, name: &str) -> anyhow::Result<()> {
    let run = report.runs.iter().find(|run| run.name == name);
    let run = run.with_context(|| format!("{name} has no verdicts"))?;
    ensure!(run.wrong.is_empty(), "{name}: {}", run.wrong.join("; "));
    for journey in &run.journeys {
        let stopped = journey.stopped.as_deref().unwrap_or_default();
        ensure!(stopped.is_empty(), "{name}, {}: {stopped}", journey.id);
        for check in &journey.checks {
            let broke = check.verdict == Verdict::Broke;
            ensure!(!broke, "{name}, {} broke: {:?}", check.check, check.why);
        }
    }
    Ok(())
}

impl Run {
    fn evidence(&self) -> impl Iterator<Item = &Evidence> {
        let steps = self.journeys.iter().flat_map(|journey| &journey.step);
        steps.flat_map(|step| &step.evidence)
    }
}

/// A place's checks together, so a reviewer learns the place once.
fn by_place(mut dealt: Vec<Dealt>) -> anyhow::Result<Vec<Vec<Dealt>>> {
    dealt.sort_by(|one, other| (&one.place, &one.key).cmp(&(&other.place, &other.key)));
    let mut batches: Vec<Vec<Dealt>> = Vec::new();
    let mut pictures = usize::MAX;
    for one in dealt {
        let mut more = 0;
        for look in &one.from {
            for file in std::fs::read_dir(look)? {
                more += usize::from(is_picture(&name_of(&file?.path())));
            }
        }
        pictures = pictures.saturating_add(more);
        if pictures > PICTURES_AT_MOST {
            pictures = more;
            batches.push(Vec::new());
        }
        if let Some(batch) = batches.last_mut() {
            batch.push(one);
        }
    }
    Ok(batches)
}

fn is_picture(name: &str) -> bool {
    name.ends_with(".png")
}

/// The calibration set as two hands: each has every check once, about half
/// of them planted, and the other hand has the other half. The order and
/// the halves follow no pattern a reviewer could learn.
fn hands(dealt: Vec<Dealt>) -> Vec<Vec<Dealt>> {
    let drawn = |salt: &str, check: &str| {
        let hash = Sha256::digest(format!("{salt} {check}"));
        u64::from_be_bytes(hash[..8].try_into().expect("a hash has eight bytes"))
    };
    let mut checks: Vec<String> = dealt.iter().map(|one| one.key.check.clone()).collect();
    checks.sort_by_key(|check| drawn("half", check));
    checks.dedup();
    let first: BTreeSet<String> = checks.iter().step_by(2).cloned().collect();
    let (mut one, mut other) = (Vec::new(), Vec::new());
    for item in dealt {
        match first.contains(&item.key.check) == item.key.planted {
            true => one.push(item),
            false => other.push(item),
        }
    }
    one.sort_by_key(|item: &Dealt| drawn("one", &item.key.check));
    other.sort_by_key(|item: &Dealt| drawn("other", &item.key.check));
    [one, other]
        .into_iter()
        .filter(|hand| !hand.is_empty())
        .collect()
}

fn write(root: &Path, out: &Path, key: &mut Key, dealt: &[Dealt]) -> anyhow::Result<()> {
    let name = format!("{:02}", key.batches.len() + 1);
    let folder = out.join("batches").join(&name);
    let mut items = Vec::new();
    for (at, one) in dealt.iter().enumerate() {
        let item = at + 1;
        let mut looks = Vec::new();
        for (from, letter) in one.from.iter().zip(letters()) {
            let to = folder.join(item.to_string()).join(&letter);
            let (shown, files) = copy(from, &to)?;
            let in_batch = |file: String| format!("{item}/{letter}/{file}");
            looks.push(Look {
                files: files.into_iter().map(in_batch).collect(),
                shown,
                look: letter,
            });
        }
        let guide = pages::of(&one.place).map_err(anyhow::Error::msg)?;
        for page in &guide {
            let to = folder.join("guide");
            std::fs::create_dir_all(&to)?;
            let file = format!("{page}.md");
            let from = root.join("docs/guide/en-US").join(&file);
            std::fs::copy(&from, to.join(&file))
                .with_context(|| format!("copying {}", from.display()))?;
        }
        items.push(Item {
            item,
            place: one.place.clone(),
            check: one.text.clone(),
            guide: guide
                .iter()
                .map(|page| format!("guide/{page}.md"))
                .collect(),
            looks,
        });
    }
    let batch = Batch { batch: name, items };
    write_json(&folder.join("batch.json"), &batch)?;
    let keys = dealt.iter().map(|one| one.key.clone()).collect();
    key.batches.insert(batch.batch, keys);
    Ok(())
}

/// `a`, `b`… `z`, `aa`…
fn letters() -> impl Iterator<Item = String> {
    let one = || (b'a'..=b'z').map(|letter| char::from(letter).to_string());
    one().chain(one().flat_map(move |first| one().map(move |second| format!("{first}{second}"))))
}

/// A look's folder without what names the check; what was on screen and the
/// files.
fn copy(
    from: &Path,
    to: &Path,
) -> anyhow::Result<(serde_json::Map<String, serde_json::Value>, Vec<String>)> {
    std::fs::create_dir_all(to)?;
    let mut each = serde_json::Map::new();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(from)? {
        let path = entry?.path();
        let name = name_of(&path);
        // `01.json` says how the window stood; a kept file's has more in its
        // name. The GIF is the MP4 again.
        if name.len() == "01.json".len() && name.ends_with(".json") {
            let mut shown: serde_json::Map<String, serde_json::Value> = read_json(&path)?;
            shown.remove("check");
            shown.retain(|_, value| !value.is_null());
            each.insert(name[..2].to_owned(), shown.into());
        } else if !name.ends_with(".gif") {
            std::fs::copy(&path, to.join(&name))?;
            files.push(name);
        }
    }
    files.sort();
    ensure!(!files.is_empty(), "{} is empty", from.display());
    let mut values = each.values();
    let first = values.next().and_then(|one| one.as_object()).cloned();
    let alike = values.all(|one| one.as_object() == first.as_ref());
    let shown = match first {
        Some(first) if alike => first,
        _ => each,
    };
    Ok((shown, files))
}

/// Deals the checks whose two reviewers disagree, or of which only one says
/// fail, to a third; the new batches' names.
pub fn again(out: &Path) -> anyhow::Result<Vec<String>> {
    let mut key = Key::read(out)?;
    let tally = tally::tally(out)?;
    let mut third = Vec::new();
    let mut batches: BTreeMap<String, Batch> = BTreeMap::new();
    for name in key.batches.keys() {
        let file = out.join("batches").join(name).join("batch.json");
        batches.insert(name.clone(), read_json(&file)?);
    }
    for check in &tally.checks {
        if check.outcome != Outcome::ThirdReviewer {
            continue;
        }
        let mut dealt = key
            .batches
            .iter()
            .filter(|(_, items)| items.contains(&check.key));
        let (batch, items) = dealt.next_back().context("a check of no batch")?;
        let at = items.iter().position(|one| *one == check.key);
        let first = check.batches == 1;
        ensure!(
            first,
            "{} was dealt again, and batch {batch} is not answered",
            check.key.check
        );
        let number = at.context("a check of no batch")? + 1;
        let old = batches.get(batch).context("a batch that is gone")?;
        let item = old.items.iter().find(|one| one.item == number);
        let item = item.with_context(|| format!("batch {batch} has no item {number}"))?;
        third.push((batch.clone(), item.clone(), check.key.clone()));
    }
    let mut made = Vec::new();
    let mut rest = third.as_slice();
    while !rest.is_empty() {
        let mut pictures = 0;
        let fits = rest.iter().take_while(|(_, item, _)| {
            let files = item.looks.iter().flat_map(|look| &look.files);
            pictures += files.filter(|file| is_picture(file)).count();
            pictures <= PICTURES_AT_MOST
        });
        let (now, later) = rest.split_at(fits.count().max(1));
        rest = later;
        let name = format!("{:02}", key.batches.len() + 1);
        let folder = out.join("batches").join(&name);
        let mut items = Vec::new();
        for (at, (batch, item, _)) in now.iter().enumerate() {
            let source = out.join("batches").join(batch);
            let mut item = item.clone();
            item.item = at + 1;
            for look in &mut item.looks {
                for file in &mut look.files {
                    let (_, rest) = file.split_once('/').context("a file of no item")?;
                    let to = format!("{}/{rest}", item.item);
                    copy_file(&source.join(&file), &folder.join(&to))?;
                    *file = to;
                }
            }
            for page in &item.guide {
                copy_file(&source.join(page), &folder.join(page))?;
            }
            items.push(item);
        }
        let batch = Batch { batch: name, items };
        write_json(&folder.join("batch.json"), &batch)?;
        let keys = now.iter().map(|(_, _, one)| one.clone()).collect();
        key.batches.insert(batch.batch.clone(), keys);
        made.push(batch.batch);
    }
    key.write(out)?;
    Ok(made)
}

fn copy_file(from: &Path, to: &Path) -> anyhow::Result<()> {
    if let Some(folder) = to.parent() {
        std::fs::create_dir_all(folder)?;
    }
    std::fs::copy(from, to).with_context(|| format!("copying {}", from.display()))?;
    Ok(())
}

fn folders(of: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(of).with_context(|| format!("reading {}", of.display()))? {
        let path = entry?.path();
        if path.is_dir() {
            found.push(path);
        }
    }
    found.sort();
    Ok(found)
}

fn name_of(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}
