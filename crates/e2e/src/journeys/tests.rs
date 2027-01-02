use std::collections::BTreeMap;

use bardo_storage::Database;

use super::format::{File, problems, read_folder};
use super::names::Names;
use super::plan::plan;
use super::report::{CheckResult, JourneyResult, Report, RunResult, Verdict};
use super::*;

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn file(text: &str) -> File {
    let mut file: File = toml::from_str(text).unwrap();
    file.name = "made-up".into();
    file
}

const PALETTE: &str = r#"
about = "The palette"
seed = "showcase"

[[journey]]
id = "palette"
about = "Opens it"

[[journey.step]]
do = "Open the palette"
press = "ctrl+k"
until = [{ shows = "Search or go to…" }]
evidence = [{ check = "S12.1", look = true }, { check = "S12.2" }]

[[journey.step]]
do = "Close it"
press = "escape"
until = [{ hides = "Search or go to…" }]
not_in = ["narrow"]
"#;

/// Everything in the repository can be run: its form, its names in both
/// languages, its recordings and its questions to the database.
#[test]
fn the_journeys_in_the_repository_hold_together() {
    let mut files = Vec::new();
    for folder in ["e2e/qa/journeys", "e2e/qa/runner", "e2e/qa/calibration"] {
        files.extend(read_folder(&root().join(folder)).unwrap());
    }
    assert_eq!(problems(&files), Vec::<String>::new());
    // Only the runner's own proof may want something to go wrong.
    for file in read_folder(&root().join("e2e/qa/journeys")).unwrap() {
        assert!(file.must_go_wrong.is_none(), "{}", file.name);
        assert!(file.journey.iter().all(|one| one.must_stop.is_none()));
    }
    let names = Names::read(root()).unwrap();
    for pass in 0..12 {
        plan(&files, pass, &names).unwrap();
    }
    let library = bardo_replay::Library::read(root()).unwrap();
    let folder = std::env::temp_dir().join(format!("bardo-e2e-journeys-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let database = folder.join("bardo.db");
    let _open = Database::open(&database).unwrap();
    for file in &files {
        let mut packed = std::collections::BTreeSet::new();
        for cassette in file.cassettes.iter().chain(&file.upkeep) {
            let id = cassette.split(':').next().unwrap();
            assert!(packed.insert(id), "{}: {id} twice", file.name);
            assert!(library.get(id).is_some(), "{}: no {id}", file.name);
        }
        let harness = file.journey.iter().flat_map(|journey| &journey.step);
        let harness = harness.filter_map(|step| step.harness.as_ref());
        for command in file.prepare.iter().chain(harness) {
            for state in command.iter().skip(1).filter(|_| command[0] == "put") {
                let sql = root()
                    .join(crate::states::FOLDER)
                    .join(format!("{state}.sql"));
                assert!(sql.exists(), "{}: no state {state}", file.name);
            }
        }
        for step in file.journey.iter().flat_map(|journey| &journey.step) {
            for sql in step.queries() {
                crate::look_at::query(&database, sql)
                    .unwrap_or_else(|error| panic!("{}: {sql}: {error}", file.name));
            }
        }
    }
    drop(_open);
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
fn a_step_that_would_prove_nothing_is_refused() {
    let wrong = |from: &str, to: &str| {
        assert!(PALETTE.contains(from), "{from}");
        problems(&[file(&PALETTE.replace(from, to))]).join("\n")
    };
    assert_eq!(problems(&[file(PALETTE)]), Vec::<String>::new());
    for (from, to, said) in [
        (
            "until = [{ shows = \"Search or go to…\" }]\n",
            "",
            "say what it brings about",
        ),
        (
            "press = \"ctrl+k\"",
            "press = \"ctrl+k\"\nclick = \"Videos\"",
            "one action",
        ),
        (
            "{ hides = \"Search or go to…\" }",
            "{ hides = \"A\", shows = \"B\" }",
            "one thing",
        ),
        (
            "{ hides = \"Search or go to…\" }",
            "{ query = \"SELECT 1\" }",
            "`is` or `holds`",
        ),
        (
            "{ hides = \"Search or go to…\" }",
            "{ shows = { role = \"knob\" } }",
            "no role",
        ),
        ("not_in = [\"narrow\"]", "not_in = [\"wide\"]", "no look"),
        ("check = \"S12.2\"", "check = \"../S12\"", "no check's id"),
        (
            "check = \"S12.2\"",
            "check = \"S12.2\", video = true, since = 2",
            "no step 2 before",
        ),
        (
            "check = \"S12.2\"",
            "check = \"S12.2\", expect = [{ asked = \"nobody\" }]",
            "nobody is not among",
        ),
        (
            "check = \"S12.2\"",
            "check = \"S12.2\", expect = [{ no_file = \"{projects}/The probe**/guide-*\" }]",
            "`**` stands for whole folders",
        ),
        (
            "check = \"S12.2\"",
            "check = \"S12.2\", files = [\"{exports}/The probe/**\"]",
            "`**` stands for whole folders",
        ),
        ("seed = ", "minutes = 61\nseed = ", "at most 60"),
        (
            "seed = \"showcase\"",
            "seed = \"first-start\"\nprepare = [[\"save-keys\"]]",
            "open Bardo first",
        ),
        (
            "press = \"escape\"\nuntil = [{ hides = \"Search or go to…\" }]",
            "bardo = \"open\"\nonly_the_picture = \"no\"",
            "nothing was on screen",
        ),
        (
            "press = \"escape\"\n",
            "press = \"escape\"\nnothing_happens = \"no\"\n",
            "says the whole of it",
        ),
        (
            "press = \"escape\"\n",
            "press = \"escape\"\nagain = 2\n",
            "`again` goes with",
        ),
    ] {
        let found = wrong(from, to);
        assert!(found.contains(said), "{to}: {found}");
    }
    assert!(toml::from_str::<File>(&PALETTE.replace("press", "presss")).is_err());
    assert!(
        problems(&[file(PALETTE), file(PALETTE)])
            .join("")
            .contains("taken")
    );
}

#[test]
fn a_pass_shows_every_kind_of_theme_and_every_style() {
    let names = Names::read(root()).unwrap();
    let mut themes = std::collections::BTreeSet::new();
    let mut pairs = std::collections::BTreeSet::new();
    for pass in 0..12 {
        let plan = plan(&[file(PALETTE)], pass, &names).unwrap();
        let runs: Vec<_> = plan.shards.iter().flat_map(|shard| &shard.runs).collect();
        assert_eq!(runs.len(), 8);
        let folders: std::collections::BTreeSet<_> = runs.iter().map(|run| &run.name).collect();
        assert_eq!(folders.len(), 8, "each run has a folder of its own");
        let styles: std::collections::BTreeSet<_> =
            runs[..4].iter().map(|run| run.look.style).collect();
        assert_eq!(styles.len(), 3, "pass {pass}");
        for run in &runs[..4] {
            themes.insert(run.look.theme);
            pairs.insert((run.look.theme, run.look.style));
            assert_eq!(run.look.language, "en-US");
        }
    }
    assert_eq!(themes.len(), 10, "every theme comes round");
    assert!(pairs.len() > 20, "and meets other styles: {}", pairs.len());
}

#[test]
fn a_recording_of_each_language_goes_to_the_runs_in_it() {
    let names = Names::read(root()).unwrap();
    let mut file = file(PALETTE);
    file.cassettes = ["both:2", "both-pt:2", "alone-pt", "alone"]
        .map(str::to_owned)
        .into();
    let plan = plan(&[file], 0, &names).unwrap();
    let runs: Vec<_> = plan.shards.iter().flat_map(|shard| &shard.runs).collect();
    let holds = |at: usize, one: &str| runs[at].cassettes.iter().any(|id| id == one);
    for (at, run) in runs.iter().enumerate() {
        let portuguese = run.look.language == "pt-BR";
        assert_eq!(holds(at, "both-pt:2"), portuguese);
        assert_eq!(holds(at, "both:2"), !portuguese);
    }
}

#[test]
fn the_other_looks_take_only_evidence_about_the_look() {
    let names = Names::read(root()).unwrap();
    let plan = plan(&[file(PALETTE)], 0, &names).unwrap();
    let runs: Vec<_> = plan.shards.iter().flat_map(|shard| &shard.runs).collect();
    let evidence = |at: usize| -> Vec<&str> {
        let steps = runs[at].journeys[0].step.iter();
        steps
            .flat_map(|step| &step.evidence)
            .map(|one| one.check.as_str())
            .collect()
    };
    assert_eq!(evidence(0), ["S12.1", "S12.2"]);
    for at in 4..8 {
        assert_eq!(evidence(at), ["S12.1"]);
    }
    assert_eq!(runs[4].look.language, "pt-BR");
    let shown = runs[4].journeys[0].step[0].until[0].shows.as_ref().unwrap();
    assert_eq!(shown.element().name.as_deref(), Some("Buscar ou ir para…"));
    assert_eq!(
        (runs[5].look.interface, runs[6].look.interface),
        ("90", "125")
    );
    assert_eq!((runs[7].window.width, runs[7].window.height), (640, 600));
    assert_eq!(runs[7].journeys[0].step.len(), 1, "the step kept out of it");
}

#[test]
fn a_file_of_the_first_look_keeps_it_in_every_pass() {
    let names = Names::read(root()).unwrap();
    let mut one = file(PALETTE);
    for step in one.journey.iter_mut().flat_map(|journey| &mut journey.step) {
        step.evidence.iter_mut().for_each(|one| one.look = false);
    }
    (one.every_look, one.first_look) = (false, true);
    for pass in 0..5 {
        let plan = plan(&[one.clone(), one.clone()], pass, &names).unwrap();
        let runs: Vec<_> = plan.shards.iter().flat_map(|shard| &shard.runs).collect();
        assert_eq!(runs.len(), 2);
        assert!(runs.iter().all(|run| run.look.name == "paper-bancada"));
    }
}

#[test]
fn the_files_beside_it_do_not_move_a_files_looks() {
    let names = Names::read(root()).unwrap();
    let named = |name: &str| {
        let mut one = file(PALETTE);
        one.name = name.into();
        one.every_look = false;
        one
    };
    let looks = |files: &[File]| -> Vec<String> {
        let plan = plan(files, 0, &names).unwrap();
        let runs = plan.shards.iter().flat_map(|shard| &shard.runs);
        let of_it = runs.filter(|run| run.name.starts_with("lamp-"));
        of_it.map(|run| run.name.clone()).collect()
    };
    let alone = looks(&[named("lamp")]);
    assert_eq!(alone.len(), 5);
    assert_eq!(looks(&[named("a"), named("b"), named("lamp")]), alone);
}

#[test]
fn a_look_of_its_own_plays_only_what_is_about_it() {
    let names = Names::read(root()).unwrap();
    let more = r#"
[[journey]]
id = "b"
about = "Nothing about the look"

[[journey.step]]
do = "Open Videos"
click = { name = "Videos", role = "tabitem" }
until = [{ shows = "New video" }]
evidence = [{ check = "S12.4" }]

[[journey]]
id = "c"
about = "In Portuguese alone"
only_in = ["pt-BR"]

[[journey.step]]
do = "Open Videos"
click = { name = "Videos", role = "tabitem" }
until = [{ shows = "New video" }]
evidence = [{ check = "S12.5", look = true }]
"#;
    let plan = plan(&[file(&format!("{PALETTE}{more}"))], 0, &names).unwrap();
    let runs: Vec<Vec<&str>> = (plan.shards.iter().flat_map(|shard| &shard.runs))
        .map(|run| run.journeys.iter().map(|one| one.id.as_str()).collect())
        .collect();
    let first = runs[4][0];
    assert_eq!(runs[0], [first, "b"]);
    assert_eq!(runs[4], [first, "c"], "pt-BR");
    for run in &runs[5..] {
        assert_eq!(*run, [first]);
    }
}

#[test]
fn jobs_are_filled_up_to_their_share() {
    let names = Names::read(root()).unwrap();
    // Two minutes each, by what it says it may take.
    let long = PALETTE.replace("seed = ", "minutes = 16\nseed = ");
    let plan = plan(&[file(&long)], 0, &names).unwrap();
    let shares: Vec<_> = plan.shards.iter().map(|shard| shard.runs.len()).collect();
    assert_eq!(shares, [6, 2]);
    assert_eq!(plan.shard_names(), ["01", "02"]);
}

/// At twelve minutes a job these would be 267, more than a workflow takes.
#[test]
fn too_many_journeys_make_longer_jobs() {
    let names = Names::read(root()).unwrap();
    let long = PALETTE.replace("seed = ", "minutes = 16\nseed = ");
    let files: Vec<_> = (0..200).map(|_| file(&long)).collect();
    let plan = plan(&files, 0, &names).unwrap();
    assert_eq!(plan.shards[0].runs.len(), 7);
    assert_eq!(plan.shards.len(), 229);
    let runs: usize = plan.shards.iter().map(|shard| shard.runs.len()).sum();
    assert_eq!(runs, 1600);
}

#[test]
fn the_longest_job_starts_first() {
    let names = Names::read(root()).unwrap();
    let long = PALETTE.replace("seed = ", "minutes = 60\nseed = ");
    let once = |text: &str| {
        let mut one = file(text);
        (one.every_look, one.first_look) = (false, true);
        for step in one.journey.iter_mut().flat_map(|one| &mut one.step) {
            step.evidence.iter_mut().for_each(|one| one.look = false);
        }
        one
    };
    let files = [once(PALETTE), once(&long), once(&long)];
    let plan = plan(&files, 0, &names).unwrap();
    let shares: Vec<_> = plan.shards.iter().map(|shard| shard.runs.len()).collect();
    // Each of the long ones has a job to itself, before the others.
    assert_eq!(shares, [1, 1, 1]);
    assert_eq!(plan.shard_names(), ["02", "03", "01"]);
    let files = [once(&long), once(PALETTE), once(&long), once(&long)];
    let plan = self::plan(&files, 0, &names).unwrap();
    assert_eq!(plan.shard_names()[0], "01");
}

#[test]
fn a_run_is_green_only_when_everything_was_seen() {
    let run = |stopped: Option<&str>, verdict| RunResult {
        name: "a-paper".into(),
        look: "paper".into(),
        wrong: Vec::new(),
        seconds: 60.0,
        recordings: [("written".to_owned(), 2)].into(),
        journeys: vec![JourneyResult {
            id: "a".into(),
            stopped: stopped.map(str::to_owned),
            steps: 3,
            checks: vec![CheckResult {
                check: "S1.1".into(),
                verdict,
                why: Some("a | b".into()),
            }],
        }],
        first_try: Vec::new(),
    };
    let report = |run: RunResult| Report {
        shown: Vec::new(),
        silent_shards: Vec::new(),
        runs: vec![run],
    };
    assert!(report(run(None, Verdict::Held)).green());
    assert!(report(run(None, Verdict::ForTheReviewers)).green());
    assert!(!report(run(None, Verdict::Broke)).green());
    assert!(!report(run(None, Verdict::NotReached)).green());
    assert!(!report(run(Some("gone"), Verdict::NotReached)).green());
    let mut silent = report(run(None, Verdict::Held));
    silent.silent_shards.push("b".into());
    assert!(!silent.green());
    let nothing = Report {
        shown: Vec::new(),
        silent_shards: Vec::new(),
        runs: Vec::new(),
    };
    assert!(!nothing.green());
    let text = report(run(None, Verdict::Broke)).markdown();
    assert!(
        text.contains("| a-paper, a | S1.1 broke: a / b |"),
        "{text}"
    );
    assert!(
        text.contains("0 captured from a live call, 2 written"),
        "{text}"
    );
}

#[test]
fn a_run_that_held_the_second_time_is_green_and_said_to_be_unstable() {
    let run = |stopped: Option<&str>| RunResult {
        name: "a-paper".into(),
        look: "paper".into(),
        wrong: Vec::new(),
        seconds: 60.0,
        recordings: BTreeMap::new(),
        journeys: vec![JourneyResult {
            id: "a".into(),
            stopped: stopped.map(str::to_owned),
            steps: 3,
            checks: Vec::new(),
        }],
        first_try: vec!["a: the click was lost".into()],
    };
    let report = |run| Report {
        shown: Vec::new(),
        silent_shards: Vec::new(),
        runs: vec![run],
    };
    let held = report(run(None));
    assert!(held.green());
    assert!(held.markdown().contains("**Unstable:**"),);
    assert!(
        held.markdown()
            .contains("| a-paper | a: the click was lost |")
    );
    let again = report(run(Some("the click was lost")));
    assert!(!again.green());
    assert!(
        !again.markdown().contains("Unstable"),
        "it is wrong, no less"
    );
}

#[test]
fn a_job_that_left_nothing_is_missed() {
    let folder = std::env::temp_dir().join(format!("bardo-e2e-report-{}", std::process::id()));
    std::fs::create_dir_all(folder.join("harness-01/a-paper")).unwrap();
    std::fs::write(
        folder.join("plan.json"),
        r#"{"shards":[{"name":"01","runs":[{"name":"a-paper","journeys":[
            {"id":"a","step":[{"evidence":[{"check":"S1.1"},{"check":"S1.2"}]}]},
            {"id":"b","step":[]}]},{"name":"b-paper","journeys":[]}]}]}"#,
    )
    .unwrap();
    std::fs::write(
        folder.join("harness-01/a-paper/result.json"),
        r#"{"name":"a-paper","look":"paper","wrong":[],"seconds":1.5,"journeys":[
            {"id":"a","stopped":null,"steps":1,"checks":[{"check":"S1.1","verdict":"held","why":null}]}]}"#,
    )
    .unwrap();
    let report = report::read(&folder).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    assert_eq!(report.runs.len(), 1);
    assert_eq!(report.silent_shards, ["b-paper (job 01)"]);
    assert_eq!(
        report.runs[0].wrong,
        ["a: nothing says how S1.2 went", "b was not played"]
    );
}

#[test]
fn what_no_run_would_tell_is_refused() {
    let names = Names::read(root()).unwrap();
    for (from, to, said) in [
        (
            "not_in = [\"narrow\"]",
            "only_in = [\"narrow\"]\nevidence = [{ check = \"S12.3\" }]",
            "no run takes the evidence of S12.3",
        ),
        (
            "check = \"S12.2\"",
            "check = \"S12.2\", expect = [{ hides = { name = \"Search or go to…\", role = \"list\" } }]",
            "was never there",
        ),
        (
            "{ hides = \"Search or go to…\" }",
            "{ hides = { starts = \"Search or\" } }",
            "with `pt`",
        ),
    ] {
        assert!(PALETTE.contains(from), "{from}");
        let error = plan(&[file(&PALETTE.replace(from, to))], 0, &names).unwrap_err();
        let error = format!("{error:#}");
        assert!(error.contains(said), "{error}");
    }
}
