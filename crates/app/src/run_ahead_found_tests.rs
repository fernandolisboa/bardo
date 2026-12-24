//! Runs ahead that use found media (#512), over a bank and a reviewer that
//! answer what the test says.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use bardo_domain::{
    BankCode, BankError, CandidateState, FOUND_APPROVED_MAX, Mark, MediaCandidate, ProviderFailure,
    ProviderFailureKind, ResearchDepth,
};

use super::tests::{halt, halted_at, of_run, order, priced, state, through_script, to_the_end};
use super::*;
use crate::RunOrder;
use crate::media_pool::testing::{FakeBank, file_of, picture, result};
use crate::product_sheets::testing::FakeResearcher;
use crate::scenes::tests::{Harness, done, project};

const WIKI: &str = "https://en.wikipedia.org/wiki/Probe";
const SCRIPT: &str = "Where did the probe go? It launched in 1977. It carried a golden record.";

/// A Bardo with one bank, on, and a video about to be researched.
fn with_bank(code: BankCode) -> (Harness, Arc<FakeBank>, Bardo, VideoProject) {
    let mut h = Harness::new();
    let bank = Arc::new(FakeBank::new(code));
    h.banks = vec![Arc::clone(&bank) as _];
    let app = h.start();
    priced(&app);
    let video = project(&app);
    (h, bank, app, video)
}

fn with_found_media() -> RunOrder {
    order(RunAheadChoices {
        research: true,
        found_media: true,
        depth: ResearchDepth::Quick,
        marks: Marks::of(&[Mark::Fact]),
        ..through_script()
    })
}

/// A research that plans the term "moon" and writes one entry.
fn research_answers(h: &Harness) {
    h.researcher
        .notes
        .lock()
        .unwrap()
        .push(FakeResearcher::notes(
            "The probe launched.",
            &[(WIKI, "Probe")],
        ));
    h.answer(
        serde_json::json!({
            "questions": [], "media_terms": [{"term": "moon", "shows": "the Moon"}],
        })
        .to_string(),
    );
    h.answer(
        serde_json::json!({"entries": [{
            "mark": "fact", "kind": "event", "name": "Apollo 11", "when": "",
            "text": "The probe launched.", "sources": [WIKI],
        }]})
        .to_string(),
    );
}

/// The bank finds one picture under each licence, in this order, and gives its
/// file.
fn finds(h: &Harness, bank: &FakeBank, licences: &[&str]) {
    let results: Vec<_> = licences
        .iter()
        .zip(1..)
        .map(|(licence, n)| result(bank.code, n, licence))
        .collect();
    for one in &results {
        file_of(h, bank, one, picture(800, 600));
    }
    bank.answer("moon", results);
}

/// One review's answer: each thumbnail's fit and warnings.
fn review_answer(h: &Harness, reviews: &[(u8, &[&str])]) {
    let reviews: Vec<_> = reviews
        .iter()
        .zip(1..)
        .map(|((fit, warnings), n)| {
            serde_json::json!({
                "thumbnail": n, "summary": "A picture", "look": "1960s colour photo",
                "fit": fit, "reason": "It fits", "entries": [], "warnings": warnings,
            })
        })
        .collect();
    h.answer(serde_json::json!({ "reviews": reviews }).to_string());
}

/// The candidates by the bank's number, first to last.
fn candidates(app: &Bardo, video: &VideoProject) -> Vec<MediaCandidate> {
    let mut all = app.media_pool.candidates(video.id).unwrap();
    all.sort_by_key(|candidate| candidate.result_id.parse::<u32>().unwrap());
    all
}

fn approved(app: &Bardo, video: &VideoProject) -> Vec<u32> {
    candidates(app, video)
        .iter()
        .filter(|candidate| candidate.state == CandidateState::Approved)
        .map(|candidate| candidate.result_id.parse().unwrap())
        .collect()
}

fn unseen_found(app: &Bardo, video: &VideoProject) -> Vec<UnseenItem> {
    app.unseen_list(video.id)
        .unwrap()
        .items
        .into_iter()
        .filter(|item| item.thing.kind == UnseenKind::FoundMedia)
        .collect()
}

fn kinds(app: &Bardo) -> Vec<JobKind> {
    of_run(app).iter().map(Job::kind).collect()
}

fn steps(app: &Bardo, video: &VideoProject) -> Vec<RunStepKind> {
    let run = app.runs_ahead.latest_run(video.id).unwrap().unwrap();
    app.runs_ahead
        .run_steps(run.id)
        .unwrap()
        .iter()
        .map(|step| step.kind)
        .collect()
}

/// What its strip says of having used none.
fn found_none(app: &Bardo, video: &VideoProject) -> Option<Text> {
    app.run_ahead(video.id).unwrap().unwrap().found_none
}

#[test]
fn it_searches_reviews_approves_what_passes_and_writes_the_script_after() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    research_answers(&h);
    finds(&h, &bank, &["cc-by-4.0"; 5]);
    review_answer(
        &h,
        &[
            (70, &[]),
            (69, &[]),
            (95, &["person"]),
            (90, &[]),
            (99, &["watermark"]),
        ],
    );
    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &with_found_media()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(found_none(&app, &video), None);

    assert_eq!(
        steps(&app, &video),
        [
            RunStepKind::Research,
            RunStepKind::ConfirmEntries,
            RunStepKind::SearchMedia,
            RunStepKind::ReviewMedia,
            RunStepKind::ApproveMedia,
            RunStepKind::ApproveMedia,
            RunStepKind::WriteScript,
        ]
    );
    // Only the ones that pass, and both files are there before the script.
    assert_eq!(approved(&app, &video), [1, 4]);
    assert_eq!(bank.downloads.load(Ordering::SeqCst), 2);
    let held = candidates(&app, &video);
    assert!(held[0].asset.is_some() && held[3].asset.is_some());
    assert_eq!(kinds(&app).last(), Some(&JobKind::ScriptGeneration));
    // The review was sent the name of the entry it confirmed.
    assert!(
        h.text
            .requests()
            .iter()
            .any(|request| request.prompt.contains("1. Apollo 11"))
    );
    // Credited as any found media: each asset has its licence record.
    let rights = app.media_rights.media_rights(video.id).unwrap();
    assert_eq!(rights.licences.len(), 2);

    let unseen = unseen_found(&app, &video);
    assert_eq!(unseen.len(), 2);
    assert!(unseen.iter().all(|item| item.picture.is_some()));
    assert_eq!(unseen[0].label, "Moon 4, by someone space · CC BY 4.0");
    app.mark_seen(video.id, &[unseen[0].thing]).unwrap();
    // Editing how one looks is looking at it.
    app.edit_look_line(video.id, unseen[1].thing.id.into(), "A grey plain")
        .unwrap();
    assert!(unseen_found(&app, &video).is_empty());
}

#[test]
fn what_waited_before_is_neither_read_nor_approved() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    app.start_dossier(video.id, Marks::of(&[Mark::Fact]))
        .unwrap();
    app.add_dossier_media_term(video.id, "crater", "").unwrap();
    bank.answer("crater", vec![result(BankCode::Commons, 50, "cc-by-4.0")]);
    done(&app, app.search_media_banks(video.id, &[]).unwrap());
    // One the user had reviewed, with nothing against it.
    review_answer(&h, &[(100, &[])]);
    done(
        &app,
        app.review_candidates(video.id, BudgetConsent::Ask).unwrap(),
    );
    // And one they had not.
    bank.answer(
        "crater",
        vec![
            result(BankCode::Commons, 50, "cc-by-4.0"),
            result(BankCode::Commons, 51, "cc-by-4.0"),
        ],
    );
    done(&app, app.search_media_banks(video.id, &[]).unwrap());

    research_answers(&h);
    finds(&h, &bank, &["cc-by-4.0"]);
    review_answer(&h, &[(80, &[])]);
    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &with_found_media()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(approved(&app, &video), [1]);
    let held = candidates(&app, &video);
    assert!(held[2].review.is_none(), "nobody asked for it to be read");
}

#[test]
fn a_licence_bardo_does_not_offer_is_never_approved() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    research_answers(&h);
    // ShareAlike is off unless the user turned it on.
    finds(&h, &bank, &["cc-by-sa-4.0", "cc-by-nc-4.0", "cc0"]);
    review_answer(&h, &[(100, &[]), (100, &[]), (100, &[])]);
    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &with_found_media()).unwrap();
    to_the_end(&app, video.id);
    let offered = |candidate: &MediaCandidate| candidate.licence.offered(false);
    assert!(
        candidates(&app, &video)
            .iter()
            .filter(|candidate| candidate.state == CandidateState::Approved)
            .all(offered)
    );
    assert_eq!(approved(&app, &video), [3]);
}

#[test]
fn thirty_are_approved_at_most() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    research_answers(&h);
    finds(&h, &bank, &["cc-by-4.0"; 34]);
    for batch in [12, 12, 10] {
        review_answer(&h, &vec![(75, &[] as &[&str]); batch]);
    }
    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &with_found_media()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    let waiting = candidates(&app, &video)
        .iter()
        .filter(|candidate| candidate.state == CandidateState::Waiting)
        .count();
    assert_eq!(waiting, 34 - FOUND_APPROVED_MAX);
    assert_eq!(unseen_found(&app, &video).len(), FOUND_APPROVED_MAX);
}

#[test]
fn without_the_choice_nothing_is_searched_and_it_needs_a_research() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    research_answers(&h);
    finds(&h, &bank, &["cc-by-4.0"]);
    h.answer(SCRIPT.into());
    let mut asked = with_found_media();
    asked.choices.found_media = false;
    app.start_run_ahead(video.id, &asked).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(found_none(&app, &video), None, "nobody asked for any");
    assert!(bank.searches().is_empty());

    let other = project(&app);
    h.answer(SCRIPT.into());
    let mut asked = with_found_media();
    asked.choices.research = false;
    app.start_run_ahead(other.id, &asked).unwrap();
    assert_eq!(to_the_end(&app, other.id), RunState::Reached);
    assert!(bank.searches().is_empty());
    let run = app.runs_ahead.latest_run(other.id).unwrap().unwrap();
    assert!(!run.choices.found_media);
}

#[test]
fn with_no_bank_on_it_goes_on_without_and_the_form_says_so() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    let choices = with_found_media().choices;
    let of = |app: &Bardo| {
        app.run_ahead_estimate(video.id, &choices, "")
            .unwrap()
            .estimate
            .total()
    };
    assert!(app.run_ahead_form(video.id).unwrap().banks_on);
    let with = of(&app);
    for bank in app.banks_switched_on().unwrap() {
        app.set_media_bank_on(bank, false).unwrap();
    }
    assert!(!app.run_ahead_form(video.id).unwrap().banks_on);
    assert!(of(&app) < with, "no review to pay for");
    research_answers(&h);
    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &with_found_media()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(found_none(&app, &video), Some(Text::RunAheadFoundNoneAdded));
    assert!(bank.searches().is_empty());
}

#[test]
fn a_bank_that_does_not_answer_halts_nothing() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    research_answers(&h);
    *bank.failing.lock().unwrap() = Some(BankError::Unreachable("down".into()));
    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &with_found_media()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(found_none(&app, &video), Some(Text::RunAheadFoundNoneAdded));
    assert!(!kinds(&app).contains(&JobKind::MediaReview));
}

#[test]
fn the_review_is_held_to_the_cap_before_it_is_paid_for() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    research_answers(&h);
    finds(&h, &bank, &["cc-by-4.0"]);
    h.text.hold();
    app.start_run_ahead(video.id, &with_found_media()).unwrap();
    // The research may go; what is left of the cap is less than a review.
    app.set_spend_cap(video.id, "0.000001").unwrap();
    h.text.let_go();
    assert_eq!(
        to_the_end(&app, video.id),
        halted_at(HaltReason::SpendCap, RunStepKind::ReviewMedia)
    );
    assert!(!kinds(&app).contains(&JobKind::MediaReview));
    assert!(approved(&app, &video).is_empty());
    assert_eq!(
        found_none(&app, &video),
        None,
        "Continue may still use some"
    );

    app.set_spend_cap(video.id, "20").unwrap();
    review_answer(&h, &[(80, &[])]);
    h.answer(SCRIPT.into());
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(approved(&app, &video), [1]);
}

#[test]
fn a_failed_review_is_not_paid_for_again_and_nothing_unread_is_approved() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    research_answers(&h);
    finds(&h, &bank, &["cc-by-4.0"; 13]);
    review_answer(&h, &[(90, &[][..]); 12]);
    h.answer("not json".into());
    app.start_run_ahead(video.id, &with_found_media()).unwrap();
    assert_eq!(
        to_the_end(&app, video.id),
        halted_at(HaltReason::JobFailed, RunStepKind::ReviewMedia)
    );
    assert!(approved(&app, &video).is_empty());
    h.answer(SCRIPT.into());
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    // What was read and paid for is used; the one nobody read waits.
    assert_eq!(approved(&app, &video), (1..=12).collect::<Vec<u32>>());
    let reviews = kinds(&app)
        .into_iter()
        .filter(|kind| *kind == JobKind::MediaReview)
        .count();
    assert_eq!(reviews, 1);
}

#[test]
fn a_file_that_does_not_come_halts_it_and_continue_goes_on_without_it() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    research_answers(&h);
    let results = vec![
        result(BankCode::Commons, 1, "cc-by-4.0"),
        result(BankCode::Commons, 2, "cc-by-4.0"),
    ];
    // The bank has the first one's page and not its file.
    file_of(&h, &bank, &results[1], picture(800, 600));
    bank.answer("moon", results);
    review_answer(&h, &[(90, &[]), (80, &[])]);
    app.start_run_ahead(video.id, &with_found_media()).unwrap();
    let halted = halt(to_the_end(&app, video.id));
    assert_eq!(
        halted,
        RunHalt::at(HaltReason::JobFailed, RunStepKind::ApproveMedia)
    );
    assert!(app.run_halt_advice(&halted).contains("without that file"));
    let view = app.run_ahead(video.id).unwrap().unwrap();
    assert_eq!(
        app.run_halt_title(&halted, view.job.as_deref()),
        "“Moon 1” could not be downloaded"
    );
    for job in of_run(&app) {
        crate::scenes::tests::wait_done(&app, job.id());
    }
    let asked = bank.downloads.load(Ordering::SeqCst);
    h.answer(SCRIPT.into());
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert_eq!(bank.downloads.load(Ordering::SeqCst), asked);
    assert!(candidates(&app, &video)[1].asset.is_some());
}

#[test]
fn a_file_bardo_refuses_goes_back_to_waiting_and_is_not_approved_again() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    research_answers(&h);
    let one = result(BankCode::Commons, 1, "cc-by-4.0");
    file_of(&h, &bank, &one, picture(20_000, 600));
    bank.answer("moon", vec![one]);
    review_answer(&h, &[(90, &[])]);
    app.start_run_ahead(video.id, &with_found_media()).unwrap();
    assert_eq!(
        halt(to_the_end(&app, video.id)).at,
        Some(RunStepKind::ApproveMedia)
    );
    assert!(approved(&app, &video).is_empty());
    assert!(unseen_found(&app, &video).is_empty(), "nothing to look at");
    h.answer(SCRIPT.into());
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert!(approved(&app, &video).is_empty());
    assert_eq!(bank.downloads.load(Ordering::SeqCst), 1);
}

#[test]
fn bardo_closing_between_the_steps_takes_none_twice_and_leaves_no_approval_behind() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    research_answers(&h);
    finds(&h, &bank, &["cc-by-4.0"; 3]);
    review_answer(&h, &[(90, &[]), (80, &[]), (75, &[])]);
    h.answer(SCRIPT.into());
    // No answer comes while it decides, so that it never takes the step
    // after the review before the loop saw the review end.
    h.text.held.store(true, Ordering::SeqCst);
    app.start_run_ahead(video.id, &with_found_media()).unwrap();
    let mut app = app;
    let mut cut = false;
    while state(&app, video.id) == RunState::Going {
        h.text.held.store(false, Ordering::SeqCst);
        for job in of_run(&app) {
            done(&app, job.id());
        }
        h.text.held.store(true, Ordering::SeqCst);
        let run = app.runs_ahead.latest_run(video.id).unwrap().unwrap();
        // As if it had closed after approving one and before asking for its
        // file.
        let held = candidates(&app, &video);
        if !cut && held.len() == 3 && held.iter().all(|one| one.review.is_some()) {
            cut = true;
            app.runs_ahead
                .note_unseen(&[Unseen {
                    project: video.id,
                    thing: UnseenThing::found(held[1].id),
                    run: Some(run.id),
                    made_at: whole_millis(SystemTime::now()),
                    seen: None,
                }])
                .unwrap();
            let mut one = held[1].clone();
            one.approve(false).unwrap();
            app.media_pool.update_candidate(&one).unwrap();
        }
        drop(app);
        app = h.start();
        app.advance_runs_ahead();
    }
    assert!(cut);
    assert_eq!(state(&app, video.id), RunState::Reached);
    assert_eq!(approved(&app, &video), [1, 2, 3]);
    assert!(
        candidates(&app, &video)
            .iter()
            .all(|one| one.asset.is_some())
    );
    assert_eq!(bank.downloads.load(Ordering::SeqCst), 3);
    assert_eq!(unseen_found(&app, &video).len(), 3);
    let count = |kind| kinds(&app).into_iter().filter(|one| *one == kind).count();
    assert_eq!(count(JobKind::MediaSearch), 1);
    assert_eq!(count(JobKind::MediaReview), 1);
}

#[test]
fn a_version_starts_with_the_found_media_nobody_looked_at() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    research_answers(&h);
    finds(&h, &bank, &["cc-by-4.0"; 2]);
    review_answer(&h, &[(90, &[]), (80, &[])]);
    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &with_found_media()).unwrap();
    to_the_end(&app, video.id);
    let seen = unseen_found(&app, &video)[0].thing;
    app.mark_seen(video.id, &[seen]).unwrap();

    let version = project(&app);
    let copies = bardo_domain::copied_pool(
        &app.media_pool.candidates(video.id).unwrap(),
        version.id,
        &HashMap::new(),
    );
    app.media_pool.add_candidates(&copies).unwrap();
    for _ in 0..2 {
        carry_unseen_found(&*app.runs_ahead, &*app.media_pool, video.id, version.id).unwrap();
    }
    let carried = unseen_found(&app, &version);
    assert_eq!(carried.len(), 1);
    assert_eq!(carried[0].label, unseen_found(&app, &video)[0].label);
    assert_ne!(carried[0].thing, unseen_found(&app, &video)[0].thing);
}

#[test]
fn the_estimate_holds_the_whole_review_and_asks_for_its_key() {
    let (_h, _bank, app, video) = with_bank(BankCode::Commons);
    let choices = with_found_media().choices;
    let without = RunAheadChoices {
        found_media: false,
        ..choices
    };
    let total = |choices: &RunAheadChoices| {
        app.run_ahead_estimate(video.id, choices, "")
            .unwrap()
            .estimate
            .total()
    };
    assert!(total(&choices) > total(&without));
    // Halted where the review would pass the cap.
    let dossier = RunAheadChoices {
        last: Stage::Dossier,
        ..without
    };
    let cap = total(&dossier).to_string();
    let halt = app.run_ahead_estimate(video.id, &choices, &cap).unwrap();
    assert_eq!(
        halt.halt,
        Some(RunHalt::at(HaltReason::SpendCap, RunStepKind::ReviewMedia))
    );
}

#[test]
fn it_says_when_nothing_it_found_passed() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    research_answers(&h);
    finds(&h, &bank, &["cc-by-4.0"; 2]);
    review_answer(&h, &[(69, &[]), (95, &["person"])]);
    h.answer(SCRIPT.into());
    app.start_run_ahead(video.id, &with_found_media()).unwrap();
    assert_eq!(to_the_end(&app, video.id), RunState::Reached);
    assert!(approved(&app, &video).is_empty());
    assert_eq!(
        found_none(&app, &video),
        Some(Text::RunAheadFoundNonePassed)
    );
}

#[test]
fn it_says_it_used_none_when_the_script_halts_it() {
    let (h, bank, app, video) = with_bank(BankCode::Commons);
    research_answers(&h);
    finds(&h, &bank, &["cc-by-4.0"]);
    h.answer("not json".into());
    app.start_run_ahead(video.id, &with_found_media()).unwrap();
    assert_eq!(
        to_the_end(&app, video.id),
        halted_at(HaltReason::JobFailed, RunStepKind::ReviewMedia)
    );
    assert_eq!(found_none(&app, &video), None, "it is not past them");
    *h.text.failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::Rejected,
        "the request was refused",
    ));
    app.continue_run_ahead(video.id).unwrap();
    assert_eq!(
        halt(to_the_end(&app, video.id)).at,
        Some(RunStepKind::WriteScript)
    );
    assert_eq!(
        found_none(&app, &video),
        Some(Text::RunAheadFoundNonePassed)
    );
}
