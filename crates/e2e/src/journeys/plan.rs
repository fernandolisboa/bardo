//! Which looks each file of journeys runs in, and which job runs it.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Context as _, ensure};
use bardo_domain::{InterfaceSize, ThemeFamily, ThemeMode, UiLanguage, UiStyle, UiTheme};
use serde::Serialize;
use sha2::{Digest as _, Sha256};

use super::format::{Evidence, File, Journey, OneLook, Seed, Step, Window};
use super::names::Names;
use super::rounds::Shown;
use crate::plants::Plants;

/// A job's share, in seconds of journeys. Short enough that the last job does
/// not hold a round long after the others, and long enough that its own start
/// (the install and the downloads, about a minute) is a small part of it.
const SHARD_SECONDS: u32 = 12 * 60;
/// What a job's share may grow to, when the journeys are too many for
/// [`SHARDS_AT_MOST`] jobs of the usual one: it still ends within its hour.
const SHARD_SECONDS_AT_MOST: u32 = 40 * 60;
/// The most one run may say it takes. Over the share above it has a job to
/// itself: the render of a long video.
pub const RUN_MINUTES: u32 = 60;
/// GitHub's limit on a matrix.
const SHARDS_AT_MOST: usize = 256;

#[derive(Debug, Serialize)]
pub struct Plan {
    pub pass: usize,
    pub shards: Vec<Shard>,
    /// What earlier rounds of the pull request showed already
    /// ([`super::rounds`]).
    pub shown: Vec<Shown>,
}

#[derive(Debug, Serialize)]
pub struct Shard {
    pub name: String,
    pub runs: Vec<Run>,
}

/// A file of journeys in one look, from its seed to its last step.
#[derive(Debug, Clone, Serialize)]
pub struct Run {
    pub name: String,
    pub about: String,
    pub look: Look,
    pub window: Window,
    pub seed: Seed,
    pub prepare: Vec<Vec<String>>,
    pub cassettes: Vec<String>,
    /// Those of `cassettes` nobody has to ask for.
    pub upkeep: Vec<String>,
    pub leave_offers: bool,
    pub environment: BTreeMap<String, String>,
    /// The button that puts the tour's offer away, in the run's language.
    pub not_now: String,
    pub must_go_wrong: Option<String>,
    /// With the calibration set's defects in it.
    pub planted: bool,
    /// The most it may take.
    pub minutes: u32,
    pub journeys: Vec<Journey>,
    /// Tells all it is played on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inputs: Option<String>,
    /// Played in every round, whatever the ones before showed.
    #[serde(skip)]
    pub always: bool,
    /// The seconds it took in an earlier round, or a look like it did
    /// ([`super::rounds::times`]).
    #[serde(skip)]
    pub took: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Look {
    /// A neutral name for folders: `paper-bancada`, `slate-palco-pt-BR`.
    pub name: String,
    pub theme: &'static str,
    pub style: &'static str,
    pub language: &'static str,
    pub interface: &'static str,
    #[serde(skip)]
    facets: Vec<&'static str>,
}

/// What a look is about, beside its colors.
#[derive(Clone, Copy, PartialEq, Eq)]
enum About {
    Colors,
    Portuguese,
    Interface(InterfaceSize),
    Narrow,
}

/// One theme of each kind; which one moves on at each pass.
fn themes(pass: usize) -> [(UiTheme, &'static str); 4] {
    let of = |family: ThemeFamily, mode: Option<ThemeMode>| {
        let all: Vec<UiTheme> = UiTheme::ALL
            .into_iter()
            .filter(|theme| theme.family() == family && mode.is_none_or(|m| theme.mode() == m))
            .collect();
        all[pass % all.len()]
    };
    [
        (of(ThemeFamily::Base, Some(ThemeMode::Light)), "light"),
        (of(ThemeFamily::Base, Some(ThemeMode::Dark)), "dark"),
        (of(ThemeFamily::Terminal, None), "terminal"),
        (of(ThemeFamily::HighContrast, None), "contrast"),
    ]
}

/// The `n`th look of a pass: the four kinds of theme in turn, the interface
/// styles turned over them, so that the pairs move on with the pass.
fn look(pass: usize, n: usize, about: About) -> Look {
    let (theme, kind) = themes(pass)[n % 4];
    let style = UiStyle::ALL[(n + pass) % UiStyle::ALL.len()];
    let language = match about {
        About::Portuguese => UiLanguage::PtBr,
        _ => UiLanguage::EnUs,
    };
    let interface = match about {
        About::Interface(size) => size,
        _ => InterfaceSize::default(),
    };
    let mut name = format!("{}-{}", theme.code(), style.code());
    match about {
        About::Colors => {}
        About::Portuguese => name.push_str("-pt-BR"),
        About::Interface(size) => name.push_str(&format!("-{}", size.code())),
        About::Narrow => name.push_str("-narrow"),
    }
    let mut facets = vec![kind, style.code(), language.tag()];
    if about == About::Narrow {
        facets.push("narrow");
    }
    if let About::Interface(size) = about {
        facets.push(size.code());
    }
    Look {
        name,
        theme: theme.code(),
        style: style.code(),
        language: language.tag(),
        interface: interface.code(),
        facets,
    }
}

/// Where a file begins among the looks, by its name alone: the files beside
/// it, which are others in each pull request and when branches are joined,
/// do not change what it is played in.
fn turn(name: &str) -> usize {
    usize::from(Sha256::digest(name)[0]) % (4 * UiStyle::ALL.len())
}

impl Look {
    /// Whether what is for some looks (`only_in`, `not_in`) is for this one.
    fn takes(&self, only_in: &[String], not_in: &[String]) -> bool {
        let has = |facet: &String| self.facets.contains(&facet.as_str());
        (only_in.is_empty() || only_in.iter().any(has)) && !not_in.iter().any(has)
    }
}

pub fn plan(files: &[File], pass: usize, names: &Names) -> anyhow::Result<Plan> {
    let mut runs = Vec::new();
    for file in files {
        let at = turn(&file.name);
        let first = runs.len();
        if let Some(plants) = &file.plants {
            let (n, about) = match file.look {
                None | Some(OneLook::Light) => (0, About::Colors),
                Some(OneLook::Dark) => (1, About::Colors),
                Some(OneLook::Terminal) => (2, About::Colors),
                Some(OneLook::Contrast) => (3, About::Colors),
                Some(OneLook::Portuguese) => (4, About::Portuguese),
                Some(OneLook::Narrow) => (5, About::Narrow),
            };
            // The same whatever the pass.
            let right = run(file, look(0, n, about), names, Kept::All)?;
            runs.extend(twice(right, plants));
        } else if file.every_look {
            for n in 0..4 {
                let run = run(file, look(pass, n, About::Colors), names, Kept::All)?;
                if !run.journeys.is_empty() {
                    runs.push(run);
                }
            }
        } else if file.first_look {
            runs.push(run(file, look(0, 0, About::Colors), names, Kept::All)?);
        } else {
            runs.push(run(file, look(pass, at, About::Colors), names, Kept::All)?);
        }
        let looks = |journey: &Journey| {
            let mut evidence = journey.step.iter().flat_map(|step| &step.evidence);
            evidence.any(|one| one.look)
        };
        if file.journey.iter().any(looks) {
            for (n, about) in [
                About::Portuguese,
                About::Interface(InterfaceSize::Smaller),
                About::Interface(InterfaceSize::Largest),
                About::Narrow,
            ]
            .into_iter()
            .enumerate()
            {
                // Their own pairs of theme and style, not the first four's.
                let look = look(pass + 1, at + n, about);
                let run = run(file, look, names, Kept::AboutTheLook)?;
                if !run.journeys.is_empty() {
                    runs.push(run);
                }
            }
        }
        for journey in &file.journey {
            nothing_is_lost(file, journey, &runs[first..])
                .with_context(|| format!("{}, {}, pass {pass}", file.name, journey.id))?;
        }
    }
    let mut plan = Plan {
        pass,
        shards: Vec::new(),
        shown: Vec::new(),
    };
    plan.share(runs)?;
    Ok(plan)
}

/// A calibration run and the same with its defects planted, under names of
/// their own.
fn twice(mut right: Run, plants: &Plants) -> [Run; 2] {
    let mut planted = Run {
        planted: true,
        ..right.clone()
    };
    for journey in &mut planted.journeys {
        let of = |one: &Evidence| plants.of(&one.check);
        let checks: Vec<_> = journey.evidence().filter_map(of).collect();
        journey.plants = checks.iter().filter_map(|one| one.plant.clone()).collect();
        journey.in_files = checks
            .iter()
            .filter_map(|one| one.in_file.clone())
            .collect();
    }
    for (run, ends) in [(&mut right, "-1"), (&mut planted, "-2")] {
        run.name.push_str(ends);
        run.look.name.push_str(ends);
    }
    [right, planted]
}

/// Evidence kept to looks this pass does not have would go missing with no
/// word, and a misspelt name would be hidden for ever.
fn nothing_is_lost(file: &File, journey: &Journey, runs: &[Run]) -> anyhow::Result<()> {
    let expected = |step: &Step| step.evidence.clone();
    for evidence in journey.step.iter().flat_map(expected) {
        let taken = |run: &Run| {
            let mut journeys = run.journeys.iter().filter(|one| one.id == journey.id);
            journeys.any(|one| {
                let mut all = one.step.iter().flat_map(|step| &step.evidence);
                all.any(|one| one.check == evidence.check)
            })
        };
        ensure!(
            runs.iter().any(taken),
            "no run takes the evidence of {}",
            evidence.check
        );
        for hidden in evidence.expect.iter().filter_map(|one| one.hides.as_ref()) {
            ensure!(
                journey.shows(hidden),
                "{}: a check expects {hidden:?} hidden, and no step acts on it or waits for it: \
                 one that was never there says nothing",
                evidence.check
            );
        }
    }
    for run in runs {
        let mut journeys = run.journeys.iter().filter(|one| one.id == journey.id);
        ensure!(
            journeys.all(|one| !one.step.is_empty()),
            "no step is taken in {}{}",
            run.look.name,
            if file.every_look {
                ""
            } else {
                ", its only look"
            }
        );
    }
    Ok(())
}

/// The evidence a run takes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kept {
    All,
    AboutTheLook,
}

/// `file` in one look: its steps for that look, its names in that look's
/// language, and the evidence `kept`.
fn run(file: &File, mut look: Look, names: &Names, kept: Kept) -> anyhow::Result<Run> {
    let kept_for_all = kept == Kept::All;
    let mut journeys = file.journey.clone();
    journeys.retain(|journey| look.takes(&journey.only_in, &journey.not_in));
    for journey in &mut journeys {
        journey
            .step
            .retain(|step| look.takes(&step.only_in, &step.not_in));
        for step in &mut journey.step {
            step.evidence.retain(|one| kept_for_all || one.look);
            if look.language == UiLanguage::PtBr.tag() {
                let at = format!("{}, {}, {}", file.name, journey.id, step.what);
                for target in step.targets_mut() {
                    names.in_portuguese(target).with_context(|| at.clone())?;
                }
            }
        }
    }
    // A look of its own is for the journeys with evidence about the look.
    if !kept_for_all {
        let has_evidence = |step: &Step| !step.evidence.is_empty();
        journeys.retain(|journey| journey.step.iter().any(has_evidence));
    }
    // It chooses its look itself.
    if file.seed == Seed::FirstStart {
        look.name = "first-start".to_owned();
    }
    let mut window = file.window.clone();
    if look.facets.contains(&"narrow") {
        (window.width, window.height) = (640, 600);
    }
    let steps: usize = journeys.iter().map(|journey| journey.step.len()).sum();
    let mut cassettes = file.cassettes.clone();
    // Of two recordings of one answer, `x` and `x-pt`, the run's language's.
    let id = |one: &str| one.split(':').next().unwrap_or(one).to_owned();
    let ids: BTreeSet<String> = cassettes.iter().map(|one| id(one)).collect();
    let in_portuguese = look.language == UiLanguage::PtBr.tag();
    cassettes.retain(|one| match id(one).strip_suffix("-pt") {
        Some(english) => in_portuguese || !ids.contains(english),
        None => !in_portuguese || !ids.contains(&format!("{}-pt", id(one))),
    });
    cassettes.extend(file.upkeep.clone());
    // An installed Bardo asks for a newer one when it opens.
    if !cassettes.iter().any(|id| id.starts_with("bardo-release")) {
        cassettes.push("bardo-release-none".to_owned());
    }
    let not_now = "Not now";
    let not_now = match look.language == UiLanguage::PtBr.tag() {
        true => names.of_text(not_now)?,
        false => not_now.to_owned(),
    };
    Ok(Run {
        name: format!("{}-{}", file.name, look.name),
        about: file.about.clone(),
        look,
        window,
        seed: file.seed,
        prepare: file.prepare.clone(),
        cassettes,
        upkeep: file.upkeep.clone(),
        leave_offers: file.leave_offers,
        environment: file.environment.clone(),
        not_now,
        must_go_wrong: file.must_go_wrong.clone(),
        planted: false,
        // About 1 s a step (`docs/spikes/ui-automation.md`), 5 s to open
        // Bardo for each journey and a minute to seed.
        minutes: file
            .minutes
            .unwrap_or_else(|| (60 + steps + 5 * journeys.len()).div_ceil(60) as u32),
        journeys,
        inputs: None,
        always: file.always || file.plants.is_some(),
        took: None,
    })
}

/// How long a run is likely to take: what it took before, when a round was
/// there to tell. A few take twenty times what their steps say, and four of
/// those in one job do not end within its hour. Otherwise as the first rounds of 900 runs on
/// Windows had it: 1.4 s a step, 5 s a journey and 25 s to set it up. A file
/// that asks for more `minutes` names the most; most took a tenth of that.
fn seconds(run: &Run) -> u32 {
    if run.minutes * 60 > SHARD_SECONDS_AT_MOST {
        return SHARD_SECONDS_AT_MOST;
    }
    if let Some(took) = run.took {
        return took;
    }
    let steps: usize = run.journeys.iter().map(|journey| journey.step.len()).sum();
    let likely = 25 + 5 * run.journeys.len() + steps * 7 / 5;
    (likely as u32).max(run.minutes * 60 / 8)
}

/// How many of `runs`, in order, each job takes at `share` seconds a job.
fn packed(runs: &[Run], share: u32) -> Vec<usize> {
    let (mut jobs, mut full) = (Vec::new(), u32::MAX);
    for run in runs {
        full = full.saturating_add(seconds(run));
        if full > share {
            full = seconds(run);
            jobs.push(0);
        }
        if let Some(size) = jobs.last_mut() {
            *size += 1;
        }
    }
    jobs
}

impl Plan {
    /// Shares `runs` among jobs, in order, so a file's looks stay together.
    /// Each job takes more when they would be too many for one workflow.
    pub fn share(&mut self, runs: Vec<Run>) -> anyhow::Result<()> {
        let mut share = SHARD_SECONDS;
        let mut jobs = packed(&runs, share);
        while jobs.len() > SHARDS_AT_MOST && share < SHARD_SECONDS_AT_MOST {
            share += 60;
            jobs = packed(&runs, share);
        }
        ensure!(
            jobs.len() <= SHARDS_AT_MOST,
            "{} jobs, and a workflow takes {SHARDS_AT_MOST}",
            jobs.len()
        );
        let mut runs = runs.into_iter();
        self.shards = (1..)
            .zip(jobs)
            .map(|(n, size)| Shard {
                name: format!("{n:02}"),
                runs: runs.by_ref().take(size).collect(),
            })
            .collect();
        Ok(())
    }

    /// The jobs in the order they should start: the longest first, so that
    /// none of them is left for the end.
    pub fn shard_names(&self) -> Vec<&str> {
        let mut shards: Vec<&Shard> = self.shards.iter().collect();
        shards.sort_by_key(|shard| std::cmp::Reverse(shard.runs.iter().map(seconds).sum::<u32>()));
        shards.iter().map(|shard| shard.name.as_str()).collect()
    }
}
