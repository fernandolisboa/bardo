//! A pull request's later rounds. Each push plays again only what the rounds
//! before it did not show: a run that was green counts for as long as all it
//! was played on is the same, which its [`Shown::inputs`] tell.
//!
//! What the runner itself is made of (`crates/e2e/qa-runner`) is not among
//! them: a green run says something of Bardo, and a runner that learned to
//! wait longer does not unsay it. What is of the runner, its own proof, is
//! played in every round ([`super::format::File::always`]), and a pass
//! (`qa/pass-N`) plays everything. Whoever makes the runner stricter about
//! what holds raises [`RULES`].

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, ensure};
use bardo_replay::Library;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use super::plan::{Plan, Run};
use super::report::{Report, RunResult};
use crate::states;

/// What the runner takes for a proof, by number: greens of another count no
/// more.
const RULES: u32 = 1;

/// What seeds and changes a run's Bardo, beside the states it names: these
/// sources, but for those that only plan, report or capture.
const SETUP: &str = "crates/e2e/src";
const NOT_SETUP: [&str; 9] = [
    "capture",
    "catalog.rs",
    "journeys",
    "journeys.rs",
    "manual.rs",
    "plants.rs",
    "review",
    "review.rs",
    "sheets.rs",
];
/// Read by those sources as a run goes.
const READ_BY_SETUP: [&str; 3] = [
    "crates/ai/tests/fixtures/claude-plan/write-prose",
    "e2e/qa/profiles",
    "e2e/windows/qa.ps1",
];

/// A run an earlier round had green on the same inputs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    pub name: String,
    pub inputs: String,
    /// The workflow run it was played in.
    pub round: String,
    /// What stopped it at first, when it held only the second time.
    #[serde(default)]
    pub first_try: Vec<String>,
}

/// Gives every run of `plan` the mark of what it is played on: `bardo`, which
/// tells the build, the run itself, and the files it uses under `root`.
pub fn mark(plan: &mut Plan, root: &Path, bardo: &str) -> anyhow::Result<()> {
    let library = Library::read(root)?;
    let shared = format!("{RULES} {bardo} {}", setup(root)?);
    for run in plan.shards.iter_mut().flat_map(|shard| &mut shard.runs) {
        run.inputs = Some(inputs(run, root, &library, &shared)?);
    }
    Ok(())
}

fn inputs(run: &Run, root: &Path, library: &Library, shared: &str) -> anyhow::Result<String> {
    let mut texts = vec![shared.to_owned()];
    let mut itself = serde_json::to_value(run)?;
    if let Some(run) = itself.as_object_mut() {
        // How long it is thought to take changes nothing in it.
        run.remove("minutes");
        run.remove("inputs");
    }
    texts.push(itself.to_string());
    for wanted in &run.cassettes {
        let id = wanted.split(':').next().unwrap_or(wanted);
        let cassette = library
            .get(id)
            .with_context(|| format!("{id} is no cassette"))?;
        texts.push(serde_json::to_string(cassette)?);
    }
    let steps = run.journeys.iter().flat_map(|journey| &journey.step);
    let commands = steps.filter_map(|step| step.harness.as_ref());
    for command in run.prepare.iter().chain(commands) {
        if let [put, names @ ..] = command.as_slice()
            && put == "put"
        {
            for name in names {
                let file = root.join(states::FOLDER).join(format!("{name}.sql"));
                let sql = std::fs::read_to_string(&file)
                    .with_context(|| format!("reading {}", file.display()))?;
                texts.push(sql);
            }
        }
    }
    let mut files = BTreeSet::new();
    for text in &texts {
        files.extend(named(text, root)?);
    }
    print(&texts, files, root)
}

/// The mark of what sets up every run.
fn setup(root: &Path) -> anyhow::Result<String> {
    let mut sources = BTreeSet::new();
    let folder = root.join(SETUP);
    for entry in std::fs::read_dir(&folder)? {
        let entry = entry?;
        if !NOT_SETUP.contains(&&*entry.file_name().to_string_lossy()) {
            sources.extend(under(&entry.path())?);
        }
    }
    let mut files = sources.clone();
    for source in &sources {
        // What they have built in. A folder is only spoken of: those that are
        // read are listed.
        let text = std::fs::read_to_string(source)?;
        files.extend(
            named_paths(&text, root)
                .into_iter()
                .filter(|path| path.is_file()),
        );
    }
    for read in READ_BY_SETUP {
        files.extend(under(&root.join(read))?);
    }
    print(&[], files, root)
}

/// Every file of the repository that `text` names, and all that is in a
/// folder it names.
fn named(text: &str, root: &Path) -> anyhow::Result<Vec<PathBuf>> {
    let mut files = Vec::new();
    for path in named_paths(text, root) {
        if path.exists() {
            files.extend(under(&path)?);
        }
    }
    Ok(files)
}

fn named_paths(text: &str, root: &Path) -> Vec<PathBuf> {
    let of_path = |letter: char| letter.is_ascii_alphanumeric() || "._-/*".contains(letter);
    let starts = ["e2e/", "crates/"];
    let found = starts.iter().flat_map(|start| text.match_indices(start));
    found
        .map(|(at, _)| {
            let rest = &text[at..];
            let end = rest.find(|one| !of_path(one)).unwrap_or(rest.len());
            let path = rest[..end].trim_end_matches(['.', '/']);
            // `*` stands for files of its folder.
            let path = match path.find('*') {
                Some(star) => path[..star]
                    .rsplit_once('/')
                    .map_or("", |(folder, _)| folder),
                None => path,
            };
            root.join(path)
        })
        .collect()
}

fn under(path: &Path) -> anyhow::Result<Vec<PathBuf>> {
    if !path.is_dir() {
        return Ok(vec![path.to_owned()]);
    }
    let mut files = Vec::new();
    for entry in std::fs::read_dir(path)? {
        files.extend(under(&entry?.path())?);
    }
    Ok(files)
}

fn print(texts: &[String], files: BTreeSet<PathBuf>, root: &Path) -> anyhow::Result<String> {
    let mut hash = Sha256::new();
    let mut add = |bytes: &[u8]| {
        hash.update(bytes.len().to_le_bytes());
        hash.update(bytes);
    };
    for text in texts {
        add(text.as_bytes());
    }
    for file in files {
        let name = file.strip_prefix(root).unwrap_or(&file);
        add(name.to_string_lossy().replace('\\', "/").as_bytes());
        let bytes = std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
        add(&bytes);
    }
    Ok(format!("{:x}", hash.finalize()))
}

/// What the rounds kept in `folder` showed, by its inputs: a folder for each,
/// named after its workflow run, with the `plan.json` and `verdicts.json` of
/// its `qa-verdicts`.
pub fn earlier(folder: &Path) -> anyhow::Result<BTreeMap<String, Shown>> {
    #[derive(Deserialize)]
    struct Planned {
        shards: Vec<PlannedShard>,
        #[serde(default)]
        shown: Vec<Shown>,
    }
    #[derive(Deserialize)]
    struct PlannedShard {
        runs: Vec<PlannedRun>,
    }
    #[derive(Deserialize)]
    struct PlannedRun {
        name: String,
        inputs: Option<String>,
    }
    let mut found = BTreeMap::new();
    for round in
        std::fs::read_dir(folder).with_context(|| format!("reading {}", folder.display()))?
    {
        let round = round?;
        let read = |file| std::fs::read(round.path().join(file));
        // A round that ended before its summary shows nothing.
        let (Ok(plan), Ok(verdicts)) = (read("plan.json"), read("verdicts.json")) else {
            continue;
        };
        // Nor does one that an older plan wrote in another form.
        let (Ok(plan), Ok(verdicts)) = (
            serde_json::from_slice::<Planned>(&plan),
            serde_json::from_slice::<Report>(&verdicts),
        ) else {
            continue;
        };
        let results: BTreeMap<&str, &RunResult> = (verdicts.runs.iter())
            .map(|run| (run.name.as_str(), run))
            .collect();
        for run in plan.shards.into_iter().flat_map(|shard| shard.runs) {
            let result = results.get(run.name.as_str());
            if let (Some(inputs), Some(result)) = (run.inputs, result)
                && result.green()
            {
                let shown = Shown {
                    name: run.name,
                    inputs: inputs.clone(),
                    round: round.file_name().to_string_lossy().into_owned(),
                    first_try: result.first_try.clone(),
                };
                found.insert(inputs, shown);
            }
        }
        for shown in plan.shown {
            found.entry(shown.inputs.clone()).or_insert(shown);
        }
    }
    Ok(found)
}

/// Tells every run of `plan` how long it took in the rounds kept in `folder`,
/// whatever came of it. One that left no word, as when its job ran out of
/// time, is taken to be as long as the longest of its file's other looks.
pub fn times(plan: &mut Plan, folder: &Path) -> anyhow::Result<()> {
    let (mut runs, mut files) = (BTreeMap::new(), BTreeMap::new());
    let longest = |of: &mut BTreeMap<String, u32>, name: &str, seconds: u32| {
        let most = of.entry(name.to_owned()).or_default();
        *most = seconds.max(*most);
    };
    for round in
        std::fs::read_dir(folder).with_context(|| format!("reading {}", folder.display()))?
    {
        let Ok(verdicts) = std::fs::read(round?.path().join("verdicts.json")) else {
            continue;
        };
        let Ok(verdicts) = serde_json::from_slice::<Report>(&verdicts) else {
            continue;
        };
        for run in verdicts.runs {
            let seconds = run.seconds.ceil() as u32;
            longest(&mut runs, &run.name, seconds);
            // A journey's id is in one file alone.
            if let Some(first) = run.journeys.first() {
                longest(&mut files, &first.id, seconds);
            }
        }
    }
    for run in plan.shards.iter_mut().flat_map(|shard| &mut shard.runs) {
        let file = || files.get(&run.journeys.first()?.id);
        run.took = runs.get(&run.name).or_else(file).copied();
    }
    Ok(())
}

/// Takes out of `plan` what `earlier` rounds showed.
pub fn leave_out(plan: &mut Plan, earlier: &BTreeMap<String, Shown>) -> anyhow::Result<()> {
    let runs: Vec<Run> = plan.shards.drain(..).flat_map(|shard| shard.runs).collect();
    let mut left = Vec::new();
    for run in runs {
        let shown = run.inputs.as_ref().and_then(|inputs| earlier.get(inputs));
        match shown {
            Some(shown) if !run.always => {
                ensure!(
                    shown.name == run.name,
                    "{} and {} are one",
                    shown.name,
                    run.name
                );
                plan.shown.push(shown.clone());
            }
            _ => left.push(run),
        }
    }
    plan.share(left)
}

#[cfg(test)]
mod tests {
    use super::super::format::File;
    use super::super::names::Names;
    use super::super::plan::{Shard, plan};
    use super::super::report::{CheckResult, JourneyResult, Verdict};
    use super::*;

    const LAMP: &str = r#"
about = "A lamp"
seed = "showcase"
prepare = [["put", "lamp"]]
cassettes = ["lamp-drawn:2"]

[[journey]]
id = "lamp"
about = "Chooses its picture"

[[journey.step]]
do = "Choose it"
choose_file = "{repository}/e2e/qa/files/lamp.png"
until = [{ shows = "Search or go to…" }]
evidence = [{ check = "S12.1" }]
"#;

    /// A repository with what `LAMP` uses, and nothing else.
    struct Repository(PathBuf);

    impl Repository {
        fn new(name: &str) -> Self {
            let folder = format!("bardo-e2e-rounds-{name}-{}", std::process::id());
            let one = Self(std::env::temp_dir().join(folder));
            let cassette = |id: &str| {
                format!(
                    "[[cassette]]\nid = \"{id}\"\ncall = \"c\"\norigin = \"written\"\ncapture = false\n\
                     [[cassette.step]]\nanswer = \"crates/ai/tests/fixtures/{id}.http\"\n"
                )
            };
            let all = ["lamp-drawn", "bardo-release-none"].map(cassette).concat();
            one.write("e2e/qa/cassettes/all.toml", &all);
            for file in [
                "crates/ai/tests/fixtures/claude-plan/write-prose/one.txt",
                "crates/ai/tests/fixtures/lamp-drawn.http",
                "crates/ai/tests/fixtures/bardo-release-none.http",
                "crates/e2e/qa-runner/Player.cs",
                "crates/e2e/src/journeys/plan.rs",
                "e2e/qa/files/other.png",
                "e2e/qa/files/lamp.png",
                "e2e/qa/profiles/one.sql",
                "e2e/qa/states/media/lamp.jpg",
                "e2e/qa/states/other.sql",
                "e2e/windows/qa.ps1",
            ] {
                one.write(file, "first");
            }
            one.write(
                "e2e/qa/states/lamp.sql",
                "UPDATE look SET picture = bytes_of('e2e/qa/states/media/lamp.jpg');",
            );
            one.write(
                "crates/e2e/src/seed.rs",
                "const A: &str = include_str!(\"../../../e2e/qa/cassettes/all.toml\");",
            );
            one
        }

        fn write(&self, file: &str, text: &str) {
            let path = self.0.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        fn plan(&self, text: &str, bardo: &str) -> Plan {
            let mut file: File = toml::from_str(text).unwrap();
            file.name = "lamp".into();
            let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
            let mut plan = plan(&[file], 0, &Names::read(root).unwrap()).unwrap();
            mark(&mut plan, &self.0, bardo).unwrap();
            plan
        }

        fn marks(&self, bardo: &str) -> Vec<String> {
            let plan = self.plan(LAMP, bardo);
            let runs = plan.shards.iter().flat_map(|shard| &shard.runs);
            runs.filter_map(|run| run.inputs.clone()).collect()
        }
    }

    impl Drop for Repository {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_mark_moves_with_all_a_run_is_played_on_and_nothing_else() {
        let repository = Repository::new("marks");
        let first = repository.marks("a");
        assert_eq!(first.len(), 4);
        assert_eq!(first.iter().collect::<BTreeSet<_>>().len(), 4);
        assert_eq!(repository.marks("a"), first);
        assert_ne!(repository.marks("b"), first, "another Bardo");
        for other in [
            "crates/e2e/qa-runner/Player.cs",
            "crates/e2e/src/journeys/plan.rs",
            "e2e/qa/files/other.png",
            "e2e/qa/states/other.sql",
        ] {
            repository.write(other, "changed");
            assert_eq!(repository.marks("a"), first, "{other}");
        }
        let mut last = first;
        for used in [
            "crates/ai/tests/fixtures/claude-plan/write-prose/one.txt",
            "crates/ai/tests/fixtures/lamp-drawn.http",
            "crates/e2e/src/seed.rs",
            "e2e/qa/files/lamp.png",
            "e2e/qa/profiles/one.sql",
            "e2e/qa/states/media/lamp.jpg",
            "e2e/qa/states/lamp.sql",
            "e2e/windows/qa.ps1",
        ] {
            repository.write(used, "changed");
            let now = repository.marks("a");
            assert!(
                now.iter().zip(&last).all(|(one, other)| one != other),
                "{used}"
            );
            last = now;
        }
    }

    #[test]
    fn a_later_round_plays_what_was_not_green_and_what_changed() {
        let repository = Repository::new("later");
        let plan = repository.plan(LAMP, "a");
        let result = |run: &Run, verdict, stopped: Option<&str>| RunResult {
            name: run.name.clone(),
            look: String::new(),
            wrong: Vec::new(),
            seconds: 1.0,
            recordings: BTreeMap::new(),
            journeys: vec![JourneyResult {
                id: "lamp".into(),
                stopped: stopped.map(str::to_owned),
                steps: 1,
                checks: vec![CheckResult {
                    check: "S12.1".into(),
                    verdict,
                    why: None,
                }],
            }],
            first_try: Vec::new(),
        };
        let runs = &plan.shards[0].runs;
        // The second stopped, the third broke, and the fourth left no word.
        let verdicts = Report {
            shown: Vec::new(),
            silent_shards: vec![runs[3].name.clone()],
            runs: vec![
                RunResult {
                    first_try: vec!["lost".into()],
                    ..result(&runs[0], Verdict::Held, None)
                },
                result(&runs[1], Verdict::NotReached, Some("lost")),
                result(&runs[2], Verdict::Broke, None),
            ],
        };
        let keep = |round: &str, plan: &Plan, verdicts: &Report| {
            let text = serde_json::to_string(plan).unwrap();
            repository.write(&format!("rounds/{round}/plan.json"), &text);
            let text = serde_json::to_string(verdicts).unwrap();
            repository.write(&format!("rounds/{round}/verdicts.json"), &text);
        };
        keep("71", &plan, &verdicts);
        repository.write("rounds/70/plan.json", "{}");
        repository.write("rounds/70/verdicts.json", "{}");
        repository.write("rounds/72/plan.json", "{");
        let rounds = repository.0.join("rounds");
        let names = |plan: &Plan| -> Vec<String> {
            let runs = plan.shards.iter().flat_map(|shard| &shard.runs);
            runs.map(|run| run.name.clone()).collect()
        };
        let all = names(&plan);

        let mut second = repository.plan(LAMP, "a");
        leave_out(&mut second, &earlier(&rounds).unwrap()).unwrap();
        assert_eq!(names(&second), all[1..]);
        assert_eq!(second.shown.len(), 1);
        assert_eq!(second.shown[0].round, "71");
        assert_eq!(second.shown[0].first_try, ["lost"]);

        // Each run is as long as it was, and one that left no word as the
        // longest of its file: then no two share a job of 12 minutes.
        let mut slow = repository.plan(LAMP, "b");
        assert_eq!(slow.shards.len(), 1);
        let mut told = verdicts.clone();
        told.runs[2].seconds = 700.2;
        keep("71", &plan, &told);
        times(&mut slow, &rounds).unwrap();
        leave_out(&mut slow, &BTreeMap::new()).unwrap();
        let took = |shard: &Shard| -> Vec<_> { shard.runs.iter().map(|run| run.took).collect() };
        let took: Vec<_> = slow.shards.iter().map(took).collect();
        assert_eq!(
            took,
            [vec![Some(1), Some(1), Some(701)], vec![Some(701)]],
            "the last, by its file"
        );
        keep("71", &plan, &verdicts);

        // The second round's word for the first's is enough later on.
        let held = Report {
            shown: second.shown.clone(),
            silent_shards: Vec::new(),
            runs: (second.shards[0].runs.iter())
                .map(|run| result(run, Verdict::Held, None))
                .collect(),
        };
        keep("73", &second, &held);
        std::fs::remove_dir_all(rounds.join("71")).unwrap();
        let mut third = repository.plan(LAMP, "a");
        leave_out(&mut third, &earlier(&rounds).unwrap()).unwrap();
        assert!(names(&third).is_empty());
        assert_eq!(third.shown.len(), 4);

        let mut changed = repository.plan(&LAMP.replace("Choose it", "Choose"), "a");
        leave_out(&mut changed, &earlier(&rounds).unwrap()).unwrap();
        assert_eq!(names(&changed), all);
        let mut other = repository.plan(LAMP, "b");
        leave_out(&mut other, &earlier(&rounds).unwrap()).unwrap();
        assert_eq!(names(&other), all);
        // The runner's own proof.
        let mut proof = repository.plan(LAMP, "a");
        let runs = proof.shards.iter_mut().flat_map(|shard| &mut shard.runs);
        runs.for_each(|run| run.always = true);
        leave_out(&mut proof, &earlier(&rounds).unwrap()).unwrap();
        assert_eq!(names(&proof), all);
    }
}
