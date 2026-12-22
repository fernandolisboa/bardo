//! The paid part: draws the plan's characters with Google's image models,
//! inside a budget it never passes.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::google::{self, Model, Size};

/// The spike's whole allowance, in US dollars, over every run.
pub const TOTAL_USD: f64 = 10.0;

#[derive(Debug, Deserialize)]
pub struct Plan {
    pub framing: String,
    pub plain_background: String,
    pub styles: Vec<Named>,
    pub characters: Vec<Character>,
    pub poses: Vec<Named>,
    pub mouths: Vec<Named>,
}

#[derive(Debug, Deserialize)]
pub struct Named {
    pub id: String,
    pub prompt: String,
}

#[derive(Debug, Deserialize)]
pub struct Character {
    pub id: String,
    pub style: String,
    pub description: String,
}

#[derive(Debug, Deserialize)]
pub struct PaidRun {
    pub run: u32,
    pub stages: Vec<String>,
    pub budget_usd: f64,
    pub spent_before_usd: f64,
}

/// One request and what came of it.
#[derive(Debug, Serialize)]
struct Entry {
    stage: String,
    model: &'static str,
    character: String,
    file: String,
    size: &'static str,
    references: usize,
    prompt: String,
    seconds: f64,
    cost_usd: f64,
    cost_basis: &'static str,
    usage: Value,
    error: Option<String>,
}

#[derive(Default)]
struct Ledger {
    spent: f64,
    held: f64,
    entries: Vec<Entry>,
}

struct Shop<'a> {
    key: &'a str,
    plan: &'a Plan,
    out: &'a Path,
    budget: f64,
    ledger: Mutex<Ledger>,
}

/// A stage of a paid run: `kind:model` or `kind:model:character,character`.
struct Stage {
    text: String,
    kind: String,
    model: Model,
    characters: Option<Vec<String>>,
}

impl Stage {
    fn parse(text: &str) -> Result<Stage> {
        let mut parts = text.split(':');
        let kind = parts.next().unwrap_or_default().to_owned();
        ensure!(
            [
                "smoke", "probe", "poses", "sheet", "mouths", "mouths2", "strip", "redo"
            ]
            .contains(&kind.as_str()),
            "no stage called {kind}"
        );
        let model = google::model(parts.next().unwrap_or("nb3"))?;
        let characters = parts
            .next()
            .map(|list| list.split(',').map(str::to_owned).collect());
        Ok(Stage {
            text: text.to_owned(),
            kind,
            model,
            characters,
        })
    }

    fn covers(&self, character: &str) -> bool {
        match &self.characters {
            Some(list) => list.iter().any(|id| id == character),
            None => !["smoke", "probe"].contains(&self.kind.as_str()) || character == "teacher",
        }
    }
}

impl Shop<'_> {
    fn path(&self, model: Model, character: &str, file: &str) -> PathBuf {
        self.out.join(model.short).join(character).join(file)
    }

    fn read(&self, model: Model, character: &str, file: &str) -> Result<Vec<u8>> {
        let path = self.path(model, character, file);
        fs::read(&path).with_context(|| format!("{} was not drawn", path.display()))
    }

    /// Draws one picture into `file`, unless the budget has no room for it.
    fn buy(
        &self,
        stage: &Stage,
        character: &str,
        file: &str,
        prompt: String,
        references: &[Vec<u8>],
        aspect: &str,
        size: Size,
    ) -> Result<()> {
        let model = stage.model;
        let reserve = model.reserve_usd(size, references.len());
        {
            let mut ledger = self.ledger.lock().unwrap();
            if ledger.spent + ledger.held + reserve > self.budget {
                bail!(
                    "budget: US$ {:.2} spent of {:.2}, no room for US$ {reserve:.3}",
                    ledger.spent,
                    self.budget
                );
            }
            ledger.held += reserve;
        }
        let request = google::Request {
            model,
            prompt: &prompt,
            references,
            aspect,
            size,
        };
        let drawn = google::draw(self.key, &request);
        let mut entry = Entry {
            stage: stage.text.clone(),
            model: model.id,
            character: character.to_owned(),
            file: file.to_owned(),
            size: size.code(),
            references: references.len(),
            prompt,
            seconds: 0.0,
            cost_usd: 0.0,
            cost_basis: "none",
            usage: Value::Null,
            error: None,
        };
        let saved = match drawn {
            Ok(answer) => {
                entry.seconds = answer.seconds;
                entry.cost_usd = answer.cost_usd;
                entry.cost_basis = answer.cost_basis;
                entry.usage = answer.usage.clone();
                save(&self.path(model, character, file), &answer.picture)
            }
            Err(error) => {
                // A request that got as far as an answer with no picture may
                // have been billed: count the list price. One refused
                // outright is not billed.
                let text = format!("{error:#}");
                if text.contains("no picture in the answer") {
                    entry.cost_usd = model.picture_usd(size) + 0.01;
                    entry.cost_basis = "list";
                }
                Err(error)
            }
        };
        if let Err(error) = &saved {
            entry.error = Some(format!("{error:#}"));
        }
        let mut ledger = self.ledger.lock().unwrap();
        ledger.held -= reserve;
        ledger.spent += entry.cost_usd;
        println!(
            "{:>9} {:<4} {:<10} {:<22} {:>5.1} s  US$ {:.4} ({})  total {:.3}{}",
            stage.kind,
            model.short,
            character,
            file,
            entry.seconds,
            entry.cost_usd,
            entry.cost_basis,
            ledger.spent,
            entry
                .error
                .as_ref()
                .map(|e| format!("  FAILED: {e}"))
                .unwrap_or_default(),
        );
        if ledger.entries.is_empty() {
            println!("  usage as reported: {}", entry.usage);
        }
        ledger.entries.push(entry);
        saved
    }

    fn character(&self, character: &Character, stages: &[Stage]) {
        for stage in stages.iter().filter(|stage| stage.covers(&character.id)) {
            if let Err(error) = self.stage(character, stage) {
                println!("{} {}: stopped: {error:#}", stage.text, character.id);
            }
        }
    }

    fn stage(&self, who: &Character, stage: &Stage) -> Result<()> {
        let plan = self.plan;
        let style = &plan
            .styles
            .iter()
            .find(|style| style.id == who.style)
            .with_context(|| format!("no style called {}", who.style))?
            .prompt;
        let model = stage.model;
        let ground = if model.transparent {
            ""
        } else {
            plan.plain_background.as_str()
        };
        let again = |pose: &str| {
            format!(
                "The attached picture shows the character. Draw the same character again, with \
                 the same face, proportions, clothes, colors and drawing style, at the same size \
                 and from the same distance, in a new pose: {pose}\n{style}\n{}\n{} {ground}",
                who.description, plan.framing
            )
        };
        let mouth = |shape: &str| {
            format!(
                "This exact picture again, unchanged in every detail, with the same pose, size \
                 and position, except for the mouth: {shape}. Change nothing else. {ground}"
            )
        };
        match stage.kind.as_str() {
            "smoke" => {
                let rest = &plan.poses[0];
                let prompt = format!(
                    "{style}\n{}\n{}\n{} {ground}",
                    who.description, rest.prompt, plan.framing
                );
                self.buy(stage, &who.id, "smoke.png", prompt, &[], "3:4", Size::K1)
            }
            // Which part of a prompt the provider refuses: the same request
            // built up a part at a time. A refused request costs nothing.
            "probe" => {
                let rest = &plan.poses[0].prompt;
                let who = &who.description;
                let parts = [
                    (
                        "plain",
                        "A friendly orange cartoon fox, isolated.".to_owned(),
                    ),
                    ("style", format!("{style}\nA history teacher.")),
                    ("who", format!("{style}\n{who}")),
                    ("pose", format!("{style}\n{who}\n{rest}")),
                    (
                        "framing",
                        format!("{style}\nA history teacher.\n{}", plan.framing),
                    ),
                ];
                for (name, prompt) in parts {
                    let file = format!("probe-{name}.png");
                    let _ = self.buy(stage, "teacher", &file, prompt, &[], "3:4", Size::K1);
                }
                Ok(())
            }
            "poses" => {
                let rest = &plan.poses[0];
                let prompt = format!(
                    "{style}\n{}\n{}\n{} {ground}",
                    who.description, rest.prompt, plan.framing
                );
                self.buy(
                    stage,
                    &who.id,
                    "pose-rest.png",
                    prompt,
                    &[],
                    "3:4",
                    Size::K1,
                )?;
                let base = [self.read(model, &who.id, "pose-rest.png")?];
                let mut first = Ok(());
                for pose in &plan.poses[1..] {
                    let file = format!("pose-{}.png", pose.id);
                    let drawn = self.buy(
                        stage,
                        &who.id,
                        &file,
                        again(&pose.prompt),
                        &base,
                        "3:4",
                        Size::K1,
                    );
                    first = first.and(drawn);
                }
                first
            }
            "redo" => {
                let base = [self.read(model, &who.id, "pose-rest.png")?];
                let pose = plan
                    .poses
                    .iter()
                    .find(|pose| pose.id == "point")
                    .context("no point pose")?;
                self.buy(
                    stage,
                    &who.id,
                    "pose-point-redo.png",
                    again(&pose.prompt),
                    &base,
                    "3:4",
                    Size::K1,
                )
            }
            "sheet" => {
                let poses: Vec<String> = plan
                    .poses
                    .iter()
                    .enumerate()
                    .map(|(at, pose)| format!("{}. {}", at + 1, pose.prompt))
                    .collect();
                let prompt = format!(
                    "A pose sheet of one character: the same character drawn six times in a grid \
                     of three columns and two rows, at the same size in every cell, well apart \
                     from each other and never overlapping.\n{style}\n{}\nEach figure is shown \
                     from the knees up, facing the viewer. The six poses, left to right, top row \
                     first:\n{}\nThe face, proportions, clothes and colors are identical in all \
                     six. No text, no numbers, no labels, no borders and no lines between the \
                     figures. {ground}",
                    who.description,
                    poses.join("\n")
                );
                self.buy(stage, &who.id, "sheet.png", prompt, &[], "16:9", Size::K4)
            }
            "mouths" | "mouths2" => {
                let poses: &[&str] = if stage.kind == "mouths" {
                    &["rest"]
                } else {
                    &["explain", "point"]
                };
                let shapes = if stage.kind == "mouths" {
                    &plan.mouths[..]
                } else {
                    &plan.mouths[..2]
                };
                let mut first = Ok(());
                for pose in poses {
                    let Ok(base) = self.read(model, &who.id, &format!("pose-{pose}.png")) else {
                        continue;
                    };
                    let base = [base];
                    for shape in shapes {
                        let file = format!("mouth-{pose}-{}.png", shape.id);
                        let drawn = self.buy(
                            stage,
                            &who.id,
                            &file,
                            mouth(&shape.prompt),
                            &base,
                            "3:4",
                            Size::K1,
                        );
                        first = first.and(drawn);
                    }
                }
                first
            }
            "strip" => {
                let base = [self.read(model, &who.id, "pose-rest.png")?];
                let prompt = format!(
                    "The attached picture shows a character. Draw the character's head and \
                     shoulders four times side by side in one row, each copy identical to the \
                     attached picture in every detail and at the same size, except for the \
                     mouth. From left to right: 1. mouth closed. 2. {}. 3. {}. 4. {}. No text, \
                     no numbers, no borders. {ground}",
                    plan.mouths[0].prompt, plan.mouths[1].prompt, plan.mouths[2].prompt
                );
                self.buy(
                    stage,
                    &who.id,
                    "mouth-strip.png",
                    prompt,
                    &base,
                    "16:9",
                    Size::K2,
                )
            }
            other => bail!("no stage called {other}"),
        }
    }
}

/// Saves a picture as PNG, whatever format it came in.
fn save(path: &Path, picture: &[u8]) -> Result<()> {
    fs::create_dir_all(path.parent().context("a file with no folder")?)?;
    if picture.starts_with(b"\x89PNG") {
        fs::write(path, picture)?;
    } else {
        image::load_from_memory(picture)
            .context("the picture does not decode")?
            .save_with_format(path, image::ImageFormat::Png)?;
    }
    Ok(())
}

pub fn run(plan: &Path, paid: &Path, out: &Path) -> Result<()> {
    let plan: Plan = toml::from_str(&fs::read_to_string(plan)?).context("the plan")?;
    let paid: PaidRun = toml::from_str(&fs::read_to_string(paid)?).context("the paid run")?;
    ensure!(
        paid.spent_before_usd >= 0.0 && paid.budget_usd > 0.0,
        "the paid run's amounts must be positive"
    );
    ensure!(
        paid.spent_before_usd + paid.budget_usd <= TOTAL_USD + 1e-9,
        "this run's budget would take the spike past US$ {TOTAL_USD}"
    );
    ensure!(
        !plan.poses.is_empty() && plan.mouths.len() >= 3,
        "the plan needs a pose and three mouths"
    );
    let stages = paid
        .stages
        .iter()
        .map(|text| Stage::parse(text))
        .collect::<Result<Vec<_>>>()?;
    let key = std::env::var("SPIKE_GEMINI_API_KEY").unwrap_or_default();
    ensure!(!key.trim().is_empty(), "SPIKE_GEMINI_API_KEY is not set");
    fs::create_dir_all(out)?;
    let shop = Shop {
        key: key.trim(),
        plan: &plan,
        out,
        budget: paid.budget_usd,
        ledger: Mutex::new(Ledger::default()),
    };
    println!(
        "run {}: {:?}, budget US$ {:.2}",
        paid.run, paid.stages, paid.budget_usd
    );
    std::thread::scope(|scope| {
        for character in &plan.characters {
            let (shop, stages) = (&shop, &stages);
            scope.spawn(move || shop.character(character, stages));
        }
    });
    let ledger = shop.ledger.into_inner().unwrap();
    let mut by_stage: BTreeMap<&str, (usize, f64)> = BTreeMap::new();
    for entry in &ledger.entries {
        let sum = by_stage.entry(entry.stage.as_str()).or_default();
        sum.0 += 1;
        sum.1 += entry.cost_usd;
    }
    for (stage, (requests, usd)) in &by_stage {
        println!("{stage}: {requests} requests, US$ {usd:.3}");
    }
    let failed = ledger
        .entries
        .iter()
        .filter(|entry| entry.error.is_some())
        .count();
    println!(
        "run {}: US$ {:.3} spent, {} requests, {failed} failed; with earlier runs US$ {:.3} of {TOTAL_USD}",
        paid.run,
        ledger.spent,
        ledger.entries.len(),
        paid.spent_before_usd + ledger.spent
    );
    let report = serde_json::json!({
        "run": paid.run,
        "stages": paid.stages,
        "budget_usd": paid.budget_usd,
        "spent_before_usd": paid.spent_before_usd,
        "spent_usd": ledger.spent,
        "requests": ledger.entries,
    });
    fs::write(
        out.join(format!("ledger-run-{}.json", paid.run)),
        serde_json::to_string_pretty(&report)?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plan_and_the_paid_run_in_the_repository_parse() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let plan: Plan =
            toml::from_str(&fs::read_to_string(root.join("plan.toml")).unwrap()).unwrap();
        assert_eq!(plan.characters.len(), 5);
        assert_eq!(plan.poses.len(), 6);
        assert_eq!(plan.poses[0].id, "rest");
        for character in &plan.characters {
            assert!(plan.styles.iter().any(|style| style.id == character.style));
        }
        let paid: PaidRun =
            toml::from_str(&fs::read_to_string(root.join("paid-run.toml")).unwrap()).unwrap();
        assert!(paid.spent_before_usd + paid.budget_usd <= TOTAL_USD);
        for stage in &paid.stages {
            Stage::parse(stage).unwrap();
        }
    }

    #[test]
    fn a_stage_names_its_model_and_its_characters() {
        let stage = Stage::parse("poses:nb2:teacher,scientist").unwrap();
        assert_eq!(stage.model.short, "nb2");
        assert!(stage.covers("teacher") && !stage.covers("fox"));
        assert!(Stage::parse("sheet:nb3").unwrap().covers("fox"));
        assert!(!Stage::parse("smoke:pro").unwrap().covers("fox"));
        assert!(Stage::parse("paint:nb3").is_err());
    }
}
