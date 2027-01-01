//! Runs ahead through the script (#506), over in-memory fakes.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use bardo_domain::{
    ChannelDraft, EntryDraft, EntryKind, Mark, Meter, Network, ProviderFailure,
    ProviderFailureKind, ResearchDepth,
};

use super::*;
use crate::product_sheets::testing::FakeResearcher;
use crate::scenes::tests::{Harness, done, project, wait_done};
use crate::{BudgetConsent, Repositories, WayOut};

const WIKI: &str = "https://en.wikipedia.org/wiki/Probe";
const SCRIPT: &str = "Where did the probe go? It launched in 1977. It carried a golden record.";

pub(super) fn priced(app: &Bardo) {
    for meter in [
        Meter::InputTokens,
        Meter::OutputTokens,
        Meter::Searches,
        Meter::CacheWriteTokens,
        Meter::CacheReadTokens,
    ] {
        app.save_rate(Provider::Claude, "claude-fake", meter, "1.00")
            .unwrap();
    }
}

/// A Bardo whose text model has prices, and a video whose next step is to
/// write its script.
pub(super) fn ready() -> (Harness, Bardo, VideoProject) {
    let h = Harness::new();
    let app = h.start();
    priced(&app);
    let video = project(&app);
    (h, app, video)
}

pub(super) fn order(choices: RunAheadChoices) -> RunOrder {
    RunOrder {
        choices,
        cap: None,
        accepted: Some(RISK_STATEMENT),
        post_to: Vec::new(),
        posting_accepted: None,
    }
}

/// The choices of a first run ahead that makes no music and no thumbnail.
pub(super) fn neither() -> RunAheadChoices {
    RunAheadChoices {
        music: false,
        thumbnail: false,
        ..RunAheadChoices::default()
    }
}

pub(super) fn through_script() -> RunAheadChoices {
    RunAheadChoices {
        last: Stage::Script,
        ..RunAheadChoices::default()
    }
}

pub(super) fn script_only() -> RunOrder {
    order(through_script())
}

/// Research at the quick depth and a story bible, then the script.
fn everything() -> RunOrder {
    order(RunAheadChoices {
        research: true,
        depth: ResearchDepth::Quick,
        bible: true,
        marks: Marks::of(&[Mark::Fact, Mark::Fiction]),
        ..through_script()
    })
}

/// One research pass that finds a page, and what its writing makes of it.
fn research_answers(h: &Harness, texts: &[&str]) {
    h.researcher
        .notes
        .lock()
        .unwrap()
        .push(FakeResearcher::notes(
            "The probe launched.",
            &[(WIKI, "Probe")],
        ));
    h.answer(serde_json::json!({ "questions": [], "media_terms": [] }).to_string());
    h.answer(
        serde_json::json!({
            "entries": texts.iter().map(|text| serde_json::json!({
                "mark": "fact", "kind": "point", "name": "", "when": "",
                "text": text, "sources": [WIKI],
            })).collect::<Vec<_>>(),
        })
        .to_string(),
    );
}

fn bible_answer(h: &Harness) {
    h.answer(
        serde_json::json!({
            "entries": [{
                "kind": "person", "name": "Iara", "when": "", "text": "She keeps the logbook.",
            }],
        })
        .to_string(),
    );
}

/// Decides as Bardo's window does until the video's run ahead ends.
pub(super) fn to_the_end(app: &Bardo, video: VideoProjectId) -> RunState {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        app.advance_runs_ahead();
        check(app);
        let state = state(app, video);
        if state != RunState::Going {
            return state;
        }
        assert!(Instant::now() < deadline, "the run ahead never ended");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Runs the check a run ahead asked for, as Bardo's window does.
pub(super) fn check(app: &Bardo) {
    if let Some(check) = app.take_run_check() {
        app.run_checked(check.video, check.checks.run());
    }
}

pub(super) fn state(app: &Bardo, video: VideoProjectId) -> RunState {
    app.runs_ahead.latest_run(video).unwrap().unwrap().state
}

pub(super) fn halt(state: RunState) -> RunHalt {
    match state {
        RunState::Halted(halt) => halt,
        other => panic!("not halted: {other:?}"),
    }
}

pub(super) fn halted_at(reason: HaltReason, step: RunStepKind) -> RunState {
    RunState::Halted(RunHalt::at(reason, step))
}

pub(super) fn of_run(app: &Bardo) -> Vec<Job> {
    app.jobs()
        .into_iter()
        .filter(|job| job.run_ahead().is_some())
        .collect()
}

fn typed(mark: Mark, text: &str) -> EntryDraft {
    EntryDraft {
        mark,
        kind: EntryKind::Point,
        name: String::new(),
        when: String::new(),
        text: text.to_owned(),
        address: String::new(),
    }
}

pub(super) fn wait_until(what: &str, is: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !is() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

// Before it starts.

#[test]
fn nothing_starts_without_the_tick_under_the_risks_as_they_are_stated_now() {
    let (h, app, video) = ready();
    let cap = app.run_ahead_form(video.id).unwrap().cap;
    for accepted in [None, Some(0), Some(RISK_STATEMENT + 1)] {
        let order = RunOrder {
            accepted,
            cap: Some("1.00".into()),
            ..script_only()
        };
        assert!(matches!(
            app.start_run_ahead(video.id, &order),
            Err(RunAheadError::RisksNotAccepted)
        ));
    }
    assert_eq!(app.run_ahead(video.id).unwrap(), None);
    assert!(app.jobs().is_empty());
    assert!(h.text.requests().is_empty());
    assert_eq!(app.run_ahead_form(video.id).unwrap().cap, cap);
}

#[test]
fn an_archived_video_and_one_with_a_run_ahead_going_are_refused() {
    let (h, app, video) = ready();
    h.answer(SCRIPT.into());
    h.text.hold();
    app.start_run_ahead(video.id, &script_only()).unwrap();
    assert!(matches!(
        app.start_run_ahead(video.id, &script_only()),
        Err(RunAheadError::Refused(RunRefusal::Going))
    ));
    h.text.let_go();
    to_the_end(&app, video.id);

    let other = project(&app);
    app.archive_video(other.id).unwrap();
    assert_eq!(
        app.run_ahead_form(other.id).unwrap().refusal,
        Some(RunRefusal::Archived)
    );
    assert!(matches!(
        app.start_run_ahead(other.id, &script_only()),
        Err(RunAheadError::Refused(RunRefusal::Archived))
    ));
}

#[test]
fn a_video_whose_folder_is_away_is_refused_and_one_going_waits_for_it() {
    let h = Harness::new();
    let disk = Arc::new(bardo_storage::MemoryProjectFolders::default());
    let app = h.start_from(Repositories {
        project_folders: Arc::clone(&disk) as _,
        ..Repositories::shared_with_files(
            h.process_db(),
            Arc::clone(&h.secrets) as _,
            Arc::clone(&h.files) as _,
        )
    });
    priced(&app);
    let video = project(&app);
    let going = project(&app);
    // What it does once the folder is back: research first, then more.
    research_answers(&h, &["The probe launched."]);
    h.answer(SCRIPT.into());
    let choices = RunAheadChoices {
        research: true,
        depth: ResearchDepth::Quick,
        marks: Marks::of(&[Mark::Fact]),
        ..through_script()
    };
    app.jobs.pause(true);
    app.start_run_ahead(going.id, &order(choices)).unwrap();
    app.jobs.pause(false);
    done(&app, of_run(&app)[0].id());

    let owner = app.open_project().unwrap().unwrap().id;
    let folder = app.project_folder(owner).unwrap();
    let manifest = bardo_domain::ProjectFolders::manifest(&*disk, &folder).unwrap();
    disk.remove(&folder);
    app.check_folders_now();
    assert!(matches!(
        app.start_run_ahead(video.id, &script_only()),
        Err(RunAheadError::Refused(RunRefusal::FolderAway))
    ));
    assert!(!app.advance_runs_ahead());
    assert_eq!(
        app.run_ahead(going.id).unwrap().unwrap().now,
        Some(RunNow::Held)
    );
    assert_eq!(of_run(&app).len(), 1);

    disk.put_manifest(&folder, manifest);
    app.check_folders_now();
    assert_eq!(to_the_end(&app, going.id), RunState::Reached);
}

#[test]
fn a_posted_video_and_a_performance_capture_are_refused() {
    let s = crate::export::tests::rendered();
    priced(&s.app);
    let view = crate::export::tests::generated(&s);
    done(
        &s.app,
        s.app.start_export(&view, &[Network::YouTube]).unwrap(),
    );
    s.app
        .mark_posted(
            s.project.id,
            Network::YouTube,
            "https://youtube.com/shorts/dQw4w9WgXcQ",
            false,
        )
        .unwrap();
    assert!(matches!(
        s.app.start_run_ahead(s.project.id, &script_only()),
        Err(RunAheadError::Refused(RunRefusal::Posted))
    ));

    let s = crate::captures::tests::setup(13);
    let video = crate::narrations::tests::project(&s.app);
    s.imported(video.id, crate::CaptureVoiceChoice::Own);
    assert!(matches!(
        s.app.start_run_ahead(video.id, &script_only()),
        Err(RunAheadError::Refused(RunRefusal::Capture))
    ));
}

#[test]
fn a_video_past_its_stages_has_nothing_to_run_ahead_to() {
    let (h, app, _) = ready();
    let (video, _) = h.drawn_project(&app);
    app.set_project_production(video.id, Some(bardo_domain::ProductionMode::Economy))
        .unwrap();
    // The cut is built by itself, so its render is all that is left.
    let form = app.run_ahead_form(video.id).unwrap();
    assert_eq!(form.last_stages, [Stage::Render, Stage::Publish]);
    crate::render::tests::render_all(&app, video.id);
    let form = app.run_ahead_form(video.id).unwrap();
    assert_eq!(form.last_stages, [Stage::Publish]);
    assert_eq!(form.choices.last, Stage::Publish);
    assert!(app.run_ahead_offered(video.id));
    // Written and exported: what is left is to post it.
    h.answer(crate::export::tests::for_every_network());
    done(
        &app,
        app.generate_metadata(video.id, BudgetConsent::Ask).unwrap(),
    );
    let view = app.export_view(video.id).unwrap();
    done(&app, app.start_export(&view, &view.exportable()).unwrap());
    assert!(!app.run_ahead_offered(video.id));
    let form = app.run_ahead_form(video.id).unwrap();
    assert_eq!(form.refusal, Some(RunRefusal::NothingAhead));
    assert_eq!(app.run_ahead_refusal(video.id).unwrap(), form.refusal);
    assert!(form.last_stages.is_empty());
    assert!(matches!(
        app.start_run_ahead(video.id, &script_only()),
        Err(RunAheadError::Refused(RunRefusal::NothingAhead))
    ));
}

#[test]
fn the_form_offers_what_the_video_has_a_place_for() {
    let (_h, app, video) = ready();
    let form = app.run_ahead_form(video.id).unwrap();
    assert_eq!(form.refusal, None);
    assert_eq!(form.last_stages, LAST_STAGES);
    assert!(form.before_script);
    assert_eq!(form.marks, None);
    assert_eq!(form.choices.last, Stage::Render, "as far as it goes");
    assert!(form.choices.halt_on_flags);

    // Through Dossier it needs something to do there.
    let nothing = RunAheadChoices {
        last: Stage::Dossier,
        ..through_script()
    };
    assert!(matches!(
        app.start_run_ahead(video.id, &order(nothing)),
        Err(RunAheadError::NothingAsked)
    ));

    // And a research needs the marks of the dossier it starts.
    let unmarked = RunAheadChoices {
        research: true,
        ..through_script()
    };
    assert!(matches!(
        app.start_run_ahead(video.id, &order(unmarked)),
        Err(RunAheadError::NoMark)
    ));

    // With an entry confirmed, nothing comes before the script.
    app.start_dossier(video.id, Marks::of(&[Mark::Fact]))
        .unwrap();
    app.add_dossier_entry(video.id, &typed(Mark::Fact, "It launched."))
        .unwrap();
    let form = app.run_ahead_form(video.id).unwrap();
    assert!(!form.before_script);
    assert_eq!(
        form.last_stages,
        [
            Stage::Script,
            Stage::Narration,
            Stage::Scenes,
            Stage::Clips,
            Stage::Render,
            Stage::Publish
        ]
    );
    assert_eq!(form.marks, Some(Marks::of(&[Mark::Fact])));
    assert!(matches!(
        app.start_run_ahead(video.id, &order(nothing)),
        Err(RunAheadError::LastStage)
    ));
}

#[test]
fn the_estimate_adds_every_step_and_says_where_it_would_halt() {
    let (_h, app, video) = ready();
    let of = |order: &RunOrder, cap: Option<Money>| {
        let typed = cap.map(|cap| cap.to_string()).unwrap_or_default();
        app.run_ahead_estimate(video.id, &order.choices, &typed)
            .unwrap()
    };
    let script = of(&script_only(), None);
    let all = of(&everything(), None);
    assert!(script.estimate.total() > Money::ZERO);
    assert!(all.estimate.total() > script.estimate.total());
    assert_eq!((script.halt, all.halt), (None, None));

    // A cap the script alone fits under, and the research does not.
    let cap = Some(script.estimate.total());
    assert_eq!(of(&script_only(), cap).halt, None);
    assert_eq!(
        of(&everything(), cap).halt,
        Some(RunHalt::at(HaltReason::SpendCap, RunStepKind::Research))
    );
    // One the research fits under, and not the script after it: the steps
    // are added up.
    let research = of(
        &order(RunAheadChoices {
            last: Stage::Dossier,
            bible: false,
            ..everything().choices
        }),
        None,
    );
    assert_eq!(
        of(&everything(), Some(research.estimate.total())).halt,
        Some(RunHalt::at(HaltReason::SpendCap, RunStepKind::StoryBible))
    );
}

// Going through.

#[test]
fn a_run_ahead_writes_the_script_and_leaves_it_unseen() {
    let (h, app, video) = ready();
    *h.text.usage.lock().unwrap() = bardo_domain::TokenUsage {
        input_tokens: 3_000,
        output_tokens: 2_000,
        cached_input_tokens: 0,
    };
    h.answer(SCRIPT.into());
    let run = app
        .start_run_ahead(
            video.id,
            &RunOrder {
                cap: Some("5.00".into()),
                ..script_only()
            },
        )
        .unwrap();
    // It took its first step at once, through the script's own job.
    let job = of_run(&app).pop().unwrap();
    assert_eq!(job.kind(), JobKind::ScriptGeneration);
    assert_eq!(job.run_ahead(), Some(run));
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(of_run(&app).len(), 1);

    let view = app.run_ahead(video.id).unwrap().unwrap();
    assert_eq!(view.cap, Some(Money::parse("5.00").unwrap()));
    assert!(view.run_spent > Money::ZERO);
    assert_eq!(view.run_spent, view.spent);
    assert_eq!(view.now, None);
    let unseen = app.unseen_list(video.id).unwrap();
    assert_eq!(unseen.items.len(), 1);
    assert_eq!(unseen.items[0].label, "Where did the probe go?");
    assert_eq!(unseen.items[0].cost, Some(view.run_spent));
    assert_eq!(unseen.at(Stage::Script).count(), 1);
    // It went on past a script far under its length, that nothing read
    // the statements of, and says both (#853).
    assert!(matches!(unseen.length.unwrap().fit, LengthFit::Short(_)));
    assert!(unseen.states_unread);
    assert!(app.runs_ahead_shown().is_empty(), "nothing waits for it");

    app.mark_seen(video.id, &[unseen.items[0].thing]).unwrap();
    let seen = app.unseen_list(video.id).unwrap();
    assert!(seen.items.is_empty() && seen.length.is_none() && !seen.states_unread);
    app.close_run_ahead(video.id).unwrap();
    assert_eq!(app.run_ahead(video.id).unwrap(), None);
    // Nothing comes back by itself.
    assert!(!app.advance_runs_ahead());
    assert!(app.unseen_list(video.id).unwrap().items.is_empty());
}

#[test]
fn a_review_that_follows_the_script_neither_holds_nor_halts_the_run_and_its_notes_are_listed() {
    use bardo_domain::ReviewKind;

    let (h, app, video) = ready();
    app.set_video_review(video.id, ReviewKind::Script, Some(true))
        .unwrap();
    let estimate = |app: &Bardo| {
        app.run_ahead_estimate(video.id, &RunAheadChoices::default(), "")
            .unwrap()
            .estimate
    };
    let with = estimate(&app);
    app.set_video_review(video.id, ReviewKind::Script, None)
        .unwrap();
    assert!(with.providers[0].amount > estimate(&app).providers[0].amount);
    app.set_video_review(video.id, ReviewKind::Script, Some(true))
        .unwrap();

    h.answer(SCRIPT.into());
    h.text.reviews.lock().unwrap().push(
        serde_json::json!({"findings": [{
            "sentence": 3, "kind": "ending", "weight": "minor",
            "what": "It stops short.", "why": "", "mend": "",
        }]})
        .to_string(),
    );
    app.start_run_ahead(video.id, &script_only()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(app.unseen_list(video.id).unwrap().findings, 0);
    assert!(app.start_due_reviews());
    let review = app.jobs().pop().unwrap();
    assert_eq!(review.kind(), JobKind::ContentReview);
    done(&app, review.id());
    assert_eq!(state(&app, video.id), RunState::Reached);
    let unseen = app.unseen_list(video.id).unwrap();
    assert_eq!((unseen.items.len(), unseen.findings), (1, 1));
}

#[test]
fn research_and_the_story_bible_come_first_and_what_they_wrote_is_confirmed_unseen() {
    let (h, app, video) = ready();
    research_answers(&h, &["The crew was small.", "It launched in 1977."]);
    bible_answer(&h);
    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &everything()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);

    let kinds: Vec<_> = app
        .runs_ahead
        .run_steps(app.runs_ahead.latest_run(video.id).unwrap().unwrap().id)
        .unwrap()
        .iter()
        .map(|step| step.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            RunStepKind::Research,
            RunStepKind::ConfirmEntries,
            RunStepKind::StoryBible,
            RunStepKind::ConfirmEntries,
            RunStepKind::WriteScript,
        ]
    );
    assert_eq!(h.researcher.requests().len(), 1);
    // The research's plan and writing, bible, script; the check is asked apart.
    assert_eq!(
        h.text.requests().len() - h.text.dossier_check_requests().len(),
        4
    );
    let dossier = app.dossier_view(video.id).unwrap().dossier.unwrap();
    assert_eq!((dossier.confirmed(), dossier.waiting()), (3, 0));
    assert_eq!(dossier.marks(), Marks::of(&[Mark::Fact, Mark::Fiction]));

    // The one with a digit first, for it is the one to read.
    let unseen = app.unseen_list(video.id).unwrap();
    let entries: Vec<_> = unseen.at(Stage::Dossier).collect();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].label, "It launched in 1977.");
    assert!(entries[0].numbers);
    assert!(!entries[1].numbers && !entries[2].numbers);
    assert_eq!(unseen.at(Stage::Script).count(), 1);

    // Through the user's own hands, one is seen.
    let edited = entries[0].thing;
    app.edit_dossier_entry(video.id, edited.id.into(), &typed(Mark::Fact, "In 1977."))
        .unwrap();
    let unseen = app.unseen_list(video.id).unwrap();
    assert!(!unseen.is_unseen(edited));
    assert_eq!(unseen.at(Stage::Dossier).count(), 2);
}

#[test]
fn through_the_dossier_it_writes_no_script() {
    let (h, app, video) = ready();
    research_answers(&h, &["The crew was small."]);
    let choices = RunAheadChoices {
        last: Stage::Dossier,
        research: true,
        depth: ResearchDepth::Quick,
        marks: Marks::of(&[Mark::Fact]),
        ..through_script()
    };
    app.start_run_ahead(video.id, &order(choices)).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    let dossier = app.dossier_view(video.id).unwrap().dossier.unwrap();
    assert_eq!((dossier.confirmed(), dossier.waiting()), (1, 0));
    assert!(app.script(video.id).unwrap().script.is_none());
}

#[test]
fn it_waits_for_a_job_of_the_users() {
    let (h, app, video) = ready();
    app.start_dossier(video.id, Marks::of(&[Mark::Fact]))
        .unwrap();
    research_answers(&h, &["The crew was small."]);
    h.text.hold();
    let theirs = app
        .research_dossier(video.id, ResearchDepth::Quick, "", BudgetConsent::Ask)
        .unwrap();
    app.start_run_ahead(video.id, &script_only()).unwrap();
    app.advance_runs_ahead();
    assert!(of_run(&app).is_empty());
    assert_eq!(
        app.run_ahead(video.id).unwrap().unwrap().now,
        Some(RunNow::Waiting)
    );
    h.text.let_go();
    done(&app, theirs);
    // What the user's research wrote is theirs to read.
    let halted = halt(to_the_end(&app, video.id));
    assert_eq!(
        halted.reason,
        HaltReason::Yours {
            step: StepKind::ReviewDossier(1)
        }
    );
    assert!(of_run(&app).is_empty());
    assert!(app.unseen_list(video.id).unwrap().items.is_empty());
}

// Where it halts.

#[test]
fn it_halts_at_the_cap_before_paying_and_goes_on_once_it_is_raised() {
    let (h, app, video) = ready();
    app.start_run_ahead(
        video.id,
        &RunOrder {
            cap: Some("0.0001".into()),
            ..script_only()
        },
    )
    .unwrap();
    assert_eq!(
        state(&app, video.id),
        halted_at(HaltReason::SpendCap, RunStepKind::WriteScript)
    );
    assert!(app.jobs().is_empty() && h.text.requests().is_empty());
    assert_eq!(app.runs_ahead_shown().len(), 1);

    // Continue with nothing changed halts at the same place.
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(halt(state(&app, video.id)).reason, HaltReason::SpendCap);
    assert!(app.jobs().is_empty());

    let before = app.runs_ahead.latest_run(video.id).unwrap().unwrap();
    app.set_spend_cap(video.id, "9.00").unwrap();
    h.answer(SCRIPT.into());
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    let after = app.runs_ahead.latest_run(video.id).unwrap().unwrap();
    assert_eq!(after.id, before.id);
    assert_eq!(after.accepted, before.accepted);
    assert_eq!(after.choices, before.choices);
    assert!(after.continued_at.is_some());
}

#[test]
fn it_halts_at_a_budget_an_unpriced_model_and_a_missing_key() {
    let (_h, app, video) = ready();
    app.set_budget(Provider::Claude, "0.0001").unwrap();
    app.start_run_ahead(video.id, &script_only()).unwrap();
    assert_eq!(
        state(&app, video.id),
        halted_at(
            HaltReason::Budget {
                provider: KeyOf(Provider::Claude)
            },
            RunStepKind::WriteScript
        )
    );

    // Every text model Bardo offers has a price, so what the stage would ask
    // about one without is read from its question.
    let unpriced = SpendEstimate {
        unpriced: vec![(Provider::Claude, "claude-next".into())],
        ..SpendEstimate::default()
    };
    assert_eq!(
        asked(&unpriced),
        HaltReason::NoPrice {
            provider: KeyOf(Provider::Claude),
            model: "claude-next".into(),
        }
    );

    let (h, mut app, video) = ready();
    app.remove_provider_key(Provider::Claude).unwrap();
    let expected = RunHalt::at(
        HaltReason::MissingKey {
            provider: KeyOf(Provider::Claude),
        },
        RunStepKind::WriteScript,
    );
    assert_eq!(
        app.run_ahead_estimate(video.id, &through_script(), "")
            .unwrap()
            .halt,
        Some(expected.clone())
    );
    app.start_run_ahead(video.id, &script_only()).unwrap();
    assert_eq!(halt(state(&app, video.id)), expected);
    assert!(h.text.requests().is_empty() && app.jobs().is_empty());

    // The button to its row stands until the key is saved (#965).
    let ways = |app: &Bardo| app.run_ways_out(&app.run_ahead(video.id).unwrap().unwrap());
    assert_eq!(ways(&app), [WayOut::Key(Provider::Claude)]);
    app.save_provider_key(Provider::Claude, "sk-ant-test-0001")
        .unwrap();
    assert!(ways(&app).is_empty());
}

#[test]
fn a_failed_job_halts_it_and_only_the_user_pays_again() {
    let (h, app, video) = ready();
    *h.text.failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::Rejected,
        "the request was refused",
    ));
    app.start_run_ahead(video.id, &script_only()).unwrap();
    assert_eq!(
        to_the_end(&app, video.id),
        halted_at(HaltReason::JobFailed, RunStepKind::WriteScript)
    );
    let view = app.run_ahead(video.id).unwrap().unwrap();
    assert_eq!(view.job.as_ref().unwrap().state(), JobState::Failed);
    let asked = h.text.requests().len();
    assert!(!app.advance_runs_ahead());
    assert_eq!(h.text.requests().len(), asked);

    // What the strip says of it, with the reason and without.
    let RunState::Halted(halt) = view.run.state.clone() else {
        panic!("it halted");
    };
    assert_eq!(app.run_halt_detail(&halt, None), app.run_halt_advice(&halt));
    let said = app.run_halt_detail(&halt, view.job.as_deref());
    assert!(said.contains("Retry it in Jobs"), "{said}");
    assert!(!said.contains("to see why"), "{said}");
    // Nothing is tried again by itself, whatever Jobs says of the kind.
    let said = app.run_halt_said(&halt, JobFailureKind::ProviderUnavailable);
    assert!(!said.contains("automatically"), "{said}");

    // Retried from Jobs, the script is the run ahead's still: unseen.
    *h.text.failure.lock().unwrap() = None;
    h.answer(SCRIPT.into());
    let job = of_run(&app)[0].id();
    app.retry_job(job).unwrap();
    done(&app, job);
    assert_eq!(app.unseen_list(video.id).unwrap().items.len(), 1);
    assert_eq!(app.unseen_counts([video.id]).get(&video.id), Some(&1));
    // And going on finds it written.
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(state(&app, video.id), RunState::Reached);
    assert_eq!(of_run(&app).len(), 1);
}

#[test]
fn a_failed_research_is_not_paid_for_again_by_going_on() {
    let (h, app, video) = ready();
    *h.researcher.failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::Rejected,
        "the request was refused",
    ));
    let choices = RunAheadChoices {
        research: true,
        depth: ResearchDepth::Quick,
        marks: Marks::of(&[Mark::Fact]),
        ..through_script()
    };
    app.start_run_ahead(video.id, &order(choices)).unwrap();
    assert_eq!(
        to_the_end(&app, video.id),
        halted_at(HaltReason::JobFailed, RunStepKind::Research)
    );
    let asked = h.researcher.requests().len();
    h.answer(SCRIPT.into());
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(h.researcher.requests().len(), asked);
    assert!(app.script(video.id).unwrap().script.is_some());
}

#[test]
fn a_job_cancelled_in_jobs_stops_it() {
    let (h, app, video) = ready();
    h.text.hold();
    app.start_run_ahead(video.id, &script_only()).unwrap();
    let job = of_run(&app)[0].id();
    app.cancel_job(job).unwrap();
    h.text.let_go();
    wait_done(&app, job);
    assert_eq!(
        to_the_end(&app, video.id),
        halted_at(HaltReason::Stopped, RunStepKind::WriteScript)
    );
}

#[test]
fn flagged_statements_halt_it_only_when_asked_to() {
    for halts in [true, false] {
        let (h, app, video) = ready();
        app.start_dossier(video.id, Marks::of(&[Mark::Fact]))
            .unwrap();
        app.add_dossier_entry(video.id, &typed(Mark::Fact, "It launched in 1977."))
            .unwrap();
        h.answer(SCRIPT.into());
        h.text.dossier_check_with(&[
            (2, "It launched in 1977", "true", 1),
            (3, "It carried a golden record", "true", 0),
        ]);
        let choices = RunAheadChoices {
            halt_on_flags: halts,
            ..through_script()
        };
        app.start_run_ahead(video.id, &order(choices)).unwrap();
        let ended = to_the_end(&app, video.id);
        assert_eq!(app.unseen_list(video.id).unwrap().flags, 1);
        if halts {
            assert_eq!(
                ended,
                halted_at(HaltReason::Flags { open: 1 }, RunStepKind::WriteScript)
            );
            // Seen by the user, they halt it no more.
            app.continue_run_ahead(video.id).unwrap();
        }
        assert_eq!(state(&app, video.id), RunState::Reached);
        assert_eq!(of_run(&app).len(), 1);
    }
}

#[test]
fn a_step_that_comes_back_for_the_same_things_is_not_taken_twice() {
    let (h, app, video) = ready();
    h.answer(SCRIPT.into());
    // Held, so that starting it does not see the script and end the run.
    h.text.hold();
    app.start_run_ahead(video.id, &script_only()).unwrap();
    let job = of_run(&app)[0].id();
    h.text.let_go();
    done(&app, job);
    // The script is gone and its job says it is done: the next step is the
    // same one.
    h.db.execute_for_tests("DELETE FROM script").unwrap();
    app.advance_runs_ahead();
    assert_eq!(
        state(&app, video.id),
        halted_at(HaltReason::NoStepTwice, RunStepKind::WriteScript)
    );
    assert_eq!(of_run(&app).len(), 1);
}

#[test]
fn stop_starts_nothing_more_and_accepts_nothing() {
    let (h, app, video) = ready();
    research_answers(&h, &["The crew was small."]);
    h.text.hold();
    let choices = RunAheadChoices {
        research: true,
        depth: ResearchDepth::Quick,
        marks: Marks::of(&[Mark::Fact]),
        ..through_script()
    };
    app.start_run_ahead(video.id, &order(choices)).unwrap();
    wait_until("the research runs", || !of_run(&app)[0].never_ran());
    app.stop_run_ahead(video.id).unwrap();
    assert_eq!(
        state(&app, video.id),
        halted_at(HaltReason::Stopped, RunStepKind::Research)
    );
    // Its job goes on, and saves entries that wait.
    h.text.let_go();
    done(&app, of_run(&app)[0].id());
    assert!(!app.advance_runs_ahead());
    let dossier = app.dossier_view(video.id).unwrap().dossier.unwrap();
    assert_eq!((dossier.confirmed(), dossier.waiting()), (0, 1));
    assert_eq!(of_run(&app).len(), 1);

    // Taken on, it confirms what its own research wrote.
    h.answer(SCRIPT.into());
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(app.unseen_list(video.id).unwrap().items.len(), 2);
}

#[test]
fn stop_cancels_a_step_that_waits_for_its_turn_and_continue_takes_it_again() {
    let (h, app, video) = ready();
    let others: Vec<_> = (0..app.job_settings().max_running)
        .map(|_| app.start_test_job(crate::TestJob::succeeding()).unwrap())
        .collect();
    research_answers(&h, &["The crew was small."]);
    h.answer(SCRIPT.into());
    let choices = RunAheadChoices {
        research: true,
        depth: ResearchDepth::Quick,
        marks: Marks::of(&[Mark::Fact]),
        ..through_script()
    };
    app.start_run_ahead(video.id, &order(choices)).unwrap();
    assert!(of_run(&app)[0].never_ran());
    app.stop_run_ahead(video.id).unwrap();
    assert_eq!(of_run(&app)[0].state(), JobState::Cancelled);
    for other in others {
        app.cancel_job(other).unwrap();
    }
    assert!(h.text.requests().is_empty());

    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    // The research, taken this time, and the script.
    assert_eq!(of_run(&app).len(), 3);
}

#[test]
fn a_script_that_arrives_after_stop_is_unseen() {
    let (h, app, video) = ready();
    h.answer(SCRIPT.into());
    h.text.hold();
    app.start_run_ahead(video.id, &script_only()).unwrap();
    wait_until("the script is written", || !of_run(&app)[0].never_ran());
    app.stop_run_ahead(video.id).unwrap();
    h.text.let_go();
    done(&app, of_run(&app)[0].id());
    assert_eq!(app.unseen_list(video.id).unwrap().items.len(), 1);
    // Editing it is looking at it.
    app.edit_script(video.id, "Where did it go? Nobody knows.")
        .unwrap();
    assert!(app.unseen_list(video.id).unwrap().items.is_empty());
}

#[test]
fn an_archived_video_ends_its_run_ahead_for_good() {
    let (h, app, video) = ready();
    research_answers(&h, &["The crew was small."]);
    let choices = RunAheadChoices {
        research: true,
        depth: ResearchDepth::Quick,
        marks: Marks::of(&[Mark::Fact]),
        ..through_script()
    };
    // The run ahead stops looking before its research ends, or it would go
    // on to the script at once.
    app.jobs.pause(true);
    app.start_run_ahead(video.id, &order(choices)).unwrap();
    app.jobs.pause(false);
    done(&app, of_run(&app)[0].id());
    app.archive_video(video.id).unwrap();
    app.advance_runs_ahead();
    assert_eq!(halt(state(&app, video.id)).reason, HaltReason::Gone);
    app.unarchive_video(video.id).unwrap();
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(halt(state(&app, video.id)).reason, HaltReason::Gone);
    assert_eq!(of_run(&app).len(), 1);
}

// Closing Bardo.

#[test]
fn closing_bardo_between_two_steps_takes_none_twice() {
    let (h, app, video) = ready();
    research_answers(&h, &["The crew was small."]);
    bible_answer(&h);
    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &everything()).unwrap();
    let mut app = app;
    // Opened again after every step it takes.
    let deadline = Instant::now() + Duration::from_secs(60);
    while state(&app, video.id) == RunState::Going {
        assert!(Instant::now() < deadline);
        for job in of_run(&app) {
            done(&app, job.id());
        }
        drop(app);
        app = h.start();
        app.advance_runs_ahead();
    }
    assert_eq!(state(&app, video.id), RunState::Reached);
    assert_eq!(h.researcher.requests().len(), 1);
    assert_eq!(of_run(&app).len(), 3);
}

#[test]
fn a_script_whose_answer_was_lost_as_bardo_closed_halts_it() {
    let mut h = Harness::new();
    h.closing_wait = Some(Duration::from_millis(20));
    let app = h.start();
    priced(&app);
    let video = project(&app);
    h.text.hang.store(true, Ordering::SeqCst);
    app.start_run_ahead(video.id, &script_only()).unwrap();
    wait_until("the request is out", || {
        h.text.hanging.load(Ordering::SeqCst)
    });
    let asked = h.text.requests().len();
    drop(app);

    let app = h.start();
    assert_eq!(
        to_the_end(&app, video.id),
        halted_at(HaltReason::JobFailed, RunStepKind::WriteScript)
    );
    assert_eq!(h.text.requests().len(), asked, "sent once");
    h.text.release.store(true, Ordering::SeqCst);
}

/// *Scene writing* on a model of another provider than the texts': the key
/// asked for is that model's.
#[test]
fn a_run_ahead_asks_for_the_key_of_the_model_that_writes_scenes() {
    let (h, mut app, video) = ready();
    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &script_only()).unwrap();
    done(&app, of_run(&app)[0].id());
    let run = app.runs_ahead.latest_run(video.id).unwrap().unwrap();
    app.save_provider_key(Provider::OpenAi, "sk-openai")
        .unwrap();
    app.set_text_provider(bardo_domain::TextProvider::OpenAi)
        .unwrap();
    let asked = app.scene_step(&run, None, || {
        Err(CustomSceneError::NoWriterKey(
            bardo_domain::TextProvider::Claude,
        ))
    });
    assert_eq!(
        asked.unwrap(),
        Some(Err(HaltReason::MissingKey {
            provider: KeyOf(Provider::Claude)
        }))
    );
}

#[test]
fn a_job_queued_as_bardo_closed_is_taken_for_the_step_it_is() {
    let (h, app, video) = ready();
    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &script_only()).unwrap();
    done(&app, of_run(&app)[0].id());
    // As if it had closed after queueing the job and before noting it.
    let run = app.runs_ahead.latest_run(video.id).unwrap().unwrap();
    h.db.execute_for_tests("DELETE FROM run_ahead_step")
        .unwrap();
    // A job that ends at once lets the start itself see the end.
    app.runs_ahead
        .save_run(&RunAhead {
            state: RunState::Going,
            ended_at: None,
            ..run.clone()
        })
        .unwrap();
    drop(app);
    let app = h.start();
    app.advance_runs_ahead();
    assert_eq!(state(&app, video.id), RunState::Reached);
    let steps = app.runs_ahead.run_steps(run.id).unwrap();
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].job, Some(of_run(&app)[0].id()));
}

// What it leaves alone.

#[test]
fn it_writes_no_setting_template_or_library_row() {
    let (h, app, video) = ready();
    research_answers(&h, &["The crew was small."]);
    bible_answer(&h);
    h.answer(SCRIPT.into());
    let before = h.db.rows_by_table().unwrap();
    app.start_run_ahead(video.id, &everything()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    let after = h.db.rows_by_table().unwrap();
    let changed: Vec<&str> = after
        .iter()
        .filter(|(table, rows)| before.get(*table) != Some(rows))
        .map(|(table, _)| table.as_str())
        // The queue's own runner and leases.
        .filter(|table| !table.starts_with("job") && !table.starts_with("runner"))
        .collect();
    assert_eq!(changed, CHANGED);
}

/// The tables a run ahead through the script writes: its own, and those of
/// what it made for the video. A script keeps the wording its template had
/// (`template_version`), as any script does; the template stays.
const CHANGED: [&str; 12] = [
    "cost_record",
    "dossier",
    "dossier_check",
    "dossier_entry",
    "dossier_entry_source",
    "generation",
    "run_ahead",
    "run_ahead_last_choices",
    "run_ahead_step",
    "script",
    "template_version",
    "unseen",
];

#[test]
fn what_the_channels_last_run_ahead_was_asked_is_offered_and_the_tick_is_not() {
    let (h, app, video) = ready();
    h.answer(SCRIPT.into());
    let choices = RunAheadChoices {
        halt_on_flags: false,
        ..through_script()
    };
    app.start_run_ahead(video.id, &order(choices)).unwrap();
    to_the_end(&app, video.id);
    // Another video of the channel.
    let mut theme = bardo_domain::Theme::suggested(
        app.profile().id,
        video.channel.unwrap(),
        bardo_domain::Niche::new("space history").unwrap(),
        bardo_domain::ThemeIdea::new("The second probe", "").unwrap(),
        SystemTime::now(),
        0,
        None,
    );
    app.themes
        .save_themes(std::slice::from_ref(&theme))
        .unwrap();
    let second = theme.approve(SystemTime::now()).unwrap();
    app.themes.start_project(&theme, &second).unwrap();
    assert!(!app.run_ahead_form(second.id).unwrap().choices.halt_on_flags);
    // A channel of its own starts with what a first one has.
    let other = project(&app);
    assert!(app.run_ahead_form(other.id).unwrap().choices.halt_on_flags);
}

#[test]
fn a_version_starts_with_what_is_unseen_in_its_source() {
    let (h, app, video) = ready();
    research_answers(&h, &["The crew was small.", "It launched in 1977."]);
    let mut choices = everything().choices;
    choices.bible = false;
    h.answer(crate::scenes::tests::SCRIPT.into());
    app.start_run_ahead(video.id, &order(choices)).unwrap();
    to_the_end(&app, video.id);
    let seen = app
        .unseen_list(video.id)
        .unwrap()
        .at(Stage::Dossier)
        .next()
        .unwrap()
        .thing;
    app.mark_seen(video.id, &[seen]).unwrap();

    // A version is made of a planned video.
    done(
        &app,
        app.generate_narration(
            video.id,
            crate::PicturesConsent::Ask,
            BudgetConsent::Confirmed,
        )
        .unwrap(),
    );
    h.answer(crate::scenes::tests::plan_answer());
    done(
        &app,
        app.plan_scenes(video.id, false, BudgetConsent::Confirmed)
            .unwrap(),
    );
    let channel = app
        .create_channel(ChannelDraft {
            name: "Lost Signals".into(),
            niche: "space history".into(),
            language: bardo_domain::ContentLanguage::English,
            country: bardo_domain::Country::UnitedStates,
            default_persona: Some(app.personas().unwrap()[0].id),
            ..ChannelDraft::default()
        })
        .unwrap();
    h.answer(
        serde_json::json!({
            "title": "The Probe", "sentences": ["Once there was a probe.", "It flew far away.", "The signal vanished.", "Nobody knows why."],
        })
        .to_string(),
    );
    done(
        &app,
        app.make_version(video.id, channel.id, BudgetConsent::Ask)
            .unwrap(),
    );
    let version = app.versions(video.id).unwrap().made[0].project.clone();
    let unseen = app.unseen_list(version.id).unwrap();
    assert_eq!(unseen.at(Stage::Dossier).count(), 1);
    assert_eq!(
        unseen.items[0].label, "The crew was small.",
        "the one still unseen in the source"
    );
    assert_ne!(
        unseen.items[0].thing.id,
        app.unseen_list(video.id).unwrap().items[0].thing.id,
        "of its own copy"
    );
}

#[test]
fn the_risks_are_stated_by_the_last_stage() {
    let (_h, app, _) = ready();
    let through = |last, found_media| RunAheadChoices {
        last,
        found_media,
        music: false,
        thumbnail: false,
        ..RunAheadChoices::default()
    };
    let dossier = app.risk_statement(&through(Stage::Dossier, false), None);
    let script = app.risk_statement(&through(Stage::Script, false), None);
    assert!(!dossier.is_empty());
    assert!(script.len() >= dossier.len());
    // What nobody picked is said when it is asked for.
    let found = app.risk_statement(&through(Stage::Script, true), None);
    assert_eq!(found.len(), script.len() + 1);
    assert_ne!(
        script,
        app.risk_statement(
            &through(Stage::Script, false),
            Some(Money::parse("5").unwrap())
        )
    );
    let publish = through(Stage::Publish, false);
    let plain = app.risk_statement(&publish, None).len();
    let made = RunAheadChoices {
        music: true,
        thumbnail: true,
        ..publish
    };
    assert_eq!(app.risk_statement(&made, None).len(), plain + 2);
}

#[test]
fn ask_bardo_is_told_how_the_open_videos_run_ahead_stands() {
    let (h, app, video) = ready();
    let line = |app: &Bardo| {
        app.help_situation(None, Some(video.id))
            .lines(&app.catalog)
            .into_iter()
            .find(|line| line.starts_with("Running ahead"))
    };
    assert_eq!(line(&app), None);
    h.text.hold();
    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &script_only()).unwrap();
    assert_eq!(
        line(&app).unwrap(),
        "Running ahead through Script (script): going, at write script"
    );
    app.stop_run_ahead(video.id).unwrap();
    h.text.let_go();
    assert_eq!(
        line(&app).unwrap(),
        "Running ahead through Script (script): halted, the user stopped it"
    );
    app.close_run_ahead(video.id).unwrap();
    assert_eq!(line(&app), None);
}

/// An idea waiting on Themes, on a channel of its own.
fn idea(app: &Bardo, title: &str) -> bardo_domain::Theme {
    let channel = project(app).channel.unwrap();
    let theme = bardo_domain::Theme::suggested(
        app.profile().id,
        channel,
        bardo_domain::Niche::new("space history").unwrap(),
        bardo_domain::ThemeIdea::new(title, "Its last signal").unwrap(),
        SystemTime::now(),
        0,
        None,
    );
    app.themes
        .save_themes(std::slice::from_ref(&theme))
        .unwrap();
    theme
}

#[test]
fn an_approved_theme_opens_the_run_form_and_nothing_runs_until_start() {
    let h = Harness::new();
    let app = h.start();
    priced(&app);
    let theme = idea(&app, "The probe that went silent");

    // *Approve and run ahead…*: the approval, then the form.
    let video = app.approve_theme(theme.id).unwrap();
    assert!(app.run_ahead_offered(video.id));
    let form = app.run_ahead_form(video.id).unwrap();
    assert_eq!(form.refusal, None);
    assert!(form.before_script);
    assert!(form.last_stages.contains(&Stage::Script));
    app.run_ahead_estimate(video.id, &form.choices, "").unwrap();
    app.advance_runs_ahead();
    assert!(app.run_ahead(video.id).unwrap().is_none());
    assert!(app.jobs().is_empty());

    // Cancelled there, the video is as *Approve* left it.
    let kept = app
        .video_projects(theme.channel)
        .unwrap()
        .into_iter()
        .find(|kept| kept.id == video.id)
        .unwrap();
    assert_eq!(kept.theme, Some(theme.id));
    assert_eq!(kept.title, "The probe that went silent");
    assert_eq!(kept.spend_cap, video.spend_cap);

    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &script_only()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
}

#[test]
fn a_theme_approved_already_starts_no_second_video() {
    let h = Harness::new();
    let app = h.start();
    let theme = idea(&app, "The probe that went silent");
    app.approve_theme(theme.id).unwrap();
    let videos = app.video_projects(theme.channel).unwrap().len();
    assert!(app.approve_theme(theme.id).is_err());
    assert_eq!(app.video_projects(theme.channel).unwrap().len(), videos);
}
