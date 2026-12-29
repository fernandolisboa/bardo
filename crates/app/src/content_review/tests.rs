//! The AI review of a script (#790) and what every review shares (#789).

use std::sync::Arc;
use std::time::Duration;

use bardo_domain::{
    ChannelDraft, CheckedScript, Checker, ContentLanguage, ContentReviewRepository, CostRepository,
    Country, JobState, ProviderFailure, ProviderFailureKind, TextFormat, TextModelRef,
    TextProvider, VideoProject,
};

use super::*;
use crate::ScriptError;
use crate::scenes::tests::{Harness, done, project, wait_done};
use crate::testing::FakeTextGenerator;
use crate::testing::arriving::wait_until;
use crate::text_choice::{TextWriter, main_models};

mod clips;
mod pictures;
mod scene_plan;

/// Six sentences: a slow opening, and a promise the script never keeps.
const SCRIPT: &str = "Hello and welcome back to the channel. Today we talk about a probe. \
                      It launched in 1977. It carried a golden record. \
                      At the end I will show you what it said. Thanks for watching.";

fn finding(sentence: i64, kind: &str, weight: &str, what: &str) -> serde_json::Value {
    serde_json::json!({
        "sentence": sentence, "kind": kind, "weight": weight,
        "what": what, "why": "Viewers leave.", "mend": "Start with the record.",
    })
}

fn answer(text: &FakeTextGenerator, findings: &[serde_json::Value]) {
    text.reviews
        .lock()
        .unwrap()
        .push(serde_json::json!({ "findings": findings }).to_string());
}

/// The two faults of [`SCRIPT`].
fn faults() -> [serde_json::Value; 2] {
    [
        finding(
            1,
            "opening",
            "serious",
            "A greeting before anything happens.",
        ),
        finding(5, "broken_promise", "minor", "What it said is never shown."),
    ]
}

fn written(h: &Harness, app: &Bardo) -> VideoProject {
    let video = project(app);
    h.answer(SCRIPT.to_owned());
    done(
        app,
        app.generate_script(video.id, BudgetConsent::Ask).unwrap(),
    );
    video
}

fn reviews_of(app: &Bardo, video: &VideoProject) -> ScriptReviews {
    app.script(video.id).unwrap().reviews.unwrap()
}

fn review_now(app: &Bardo, video: &VideoProject) -> Job {
    let id = app
        .review_script(video.id, CheckedScript::Current, BudgetConsent::Ask)
        .unwrap();
    wait_done(app, id)
}

/// Its channel has every script reviewed by itself.
fn switch_on(app: &Bardo, video: &VideoProject) {
    let channel = app
        .channels()
        .unwrap()
        .into_iter()
        .find(|channel| Some(channel.id) == video.channel)
        .unwrap();
    let mut draft = ChannelDraft::from(&channel.details);
    draft.reviews = draft.reviews.with(ReviewKind::Script, true);
    app.update_channel(channel.id, draft).unwrap();
}

/// Bardo's own model writes and OpenAI's checks, each with its key.
fn checked_by_openai() -> (Harness, Bardo, Arc<FakeTextGenerator>) {
    let mut h = Harness::new();
    let model = main_models(TextProvider::OpenAi)[0];
    let openai = Arc::new(FakeTextGenerator::answering_as(Provider::OpenAi, model));
    h.writers.push(TextWriter {
        provider: TextProvider::OpenAi,
        main_model: model,
        generator: Arc::clone(&openai) as _,
    });
    let mut app = h.start();
    app.save_provider_key(Provider::OpenAi, "sk-proj-test-review-0001")
        .unwrap();
    app.set_checker(Checker::Model(
        TextModelRef::new(TextProvider::OpenAi, model).unwrap(),
    ))
    .unwrap();
    (h, app, openai)
}

fn review_jobs(app: &Bardo) -> Vec<Job> {
    app.jobs()
        .into_iter()
        .filter(|job| job.kind() == JobKind::ContentReview)
        .collect()
}

/// Starts what is due and waits for it.
fn follow(app: &Bardo) -> Job {
    let before = review_jobs(app).len();
    assert!(app.start_due_reviews());
    let jobs = review_jobs(app);
    assert_eq!(jobs.len(), before + 1, "one review started");
    wait_done(app, jobs.last().unwrap().id())
}

#[test]
fn a_script_is_reviewed_when_asked_and_its_findings_stand_beside_their_sentences() {
    let h = Harness::new();
    let app = h.start();
    let video = written(&h, &app);
    assert!(h.text.review_requests().is_empty(), "nothing by itself");
    let before = reviews_of(&app, &video);
    assert_eq!(before.current.review, None);
    assert!(before.unchecked, "no dossier checks its facts");
    assert!(!before.version);

    answer(&h.text, &faults());
    assert_eq!(review_now(&app, &video).state(), JobState::Done);

    let request = h.text.review_requests().pop().unwrap();
    assert!(
        request
            .prompt
            .contains("1. Hello and welcome back to the channel.\n2. Today")
    );
    assert!(request.prompt.contains("Target length: "));
    assert_eq!(
        request.format,
        TextFormat::Json {
            schema: bardo_domain::findings_schema(&FindingKind::SCRIPT)
        }
    );
    assert_eq!(h.text.unstoppable(), 0, "the job hands over its stop");

    let view = reviews_of(&app, &video).current;
    let review = view.review.unwrap();
    assert!(!review.outdated);
    assert_eq!(review.model, "claude-fake");
    assert_eq!(
        review.open[0].sentence,
        Some((1, "Hello and welcome back to the channel.".to_owned()))
    );
    assert_eq!(review.open[0].kind, Some(FindingKind::Opening));
    assert_eq!(review.open[0].weight, FindingWeight::Serious);
    assert_eq!(review.open[1].sentence.as_ref().unwrap().0, 5);
    assert!(view.rewrite.is_some());

    // The script is what it was.
    let script = app.script(video.id).unwrap().script.unwrap();
    assert_eq!(script.text().as_str(), SCRIPT);
    assert_eq!(script.pending(), None);
}

#[test]
fn with_every_switch_off_a_script_costs_and_asks_for_what_it_did() {
    let h = Harness::new();
    let app = h.start();
    let video = written(&h, &app);
    assert!(!app.start_due_reviews());
    assert!(review_jobs(&app).is_empty());
    assert!(h.db.due_reviews().unwrap().is_empty());
    let estimate = app.script(video.id).unwrap().estimate;
    let costs = h.db.project_costs(video.id).unwrap();
    assert!(costs.iter().all(|cost| cost.purpose == CostPurpose::Script));

    // On, the review joins the estimate; the video may still say no.
    switch_on(&app, &video);
    let with = app.script(video.id).unwrap().estimate;
    assert!(with.providers[0].amount > estimate.providers[0].amount);
    app.set_video_review(video.id, ReviewKind::Script, Some(false))
        .unwrap();
    assert_eq!(app.script(video.id).unwrap().estimate, estimate);
    assert_eq!(
        app.review_switches(video.id).unwrap(),
        [
            ReviewSwitchView {
                kind: ReviewKind::Script,
                own: Some(false),
                followed: true,
            },
            ReviewSwitchView {
                kind: ReviewKind::ScenePlan,
                own: None,
                followed: false,
            },
            ReviewSwitchView {
                kind: ReviewKind::Pictures,
                own: None,
                followed: false,
            },
            ReviewSwitchView {
                kind: ReviewKind::Clips,
                own: None,
                followed: false,
            },
            ReviewSwitchView {
                kind: ReviewKind::Dossier,
                own: None,
                followed: false,
            },
            ReviewSwitchView {
                kind: ReviewKind::Narration,
                own: None,
                followed: false,
            },
            ReviewSwitchView {
                kind: ReviewKind::PostTexts,
                own: None,
                followed: false,
            },
        ]
    );
}

#[test]
fn a_review_goes_to_the_checker_and_the_rewriting_to_the_writer() {
    let (h, app, openai) = checked_by_openai();
    let video = written(&h, &app);
    let view = reviews_of(&app, &video).current;
    let paid: Vec<Provider> = view.estimate.providers.iter().map(|p| p.provider).collect();
    assert_eq!(paid, [Provider::OpenAi]);
    answer(&openai, &faults());
    let job = review_now(&app, &video);
    assert_eq!(job.state(), JobState::Done);
    assert_eq!(openai.review_requests().len(), 1);
    assert!(h.text.review_requests().is_empty());
    assert_eq!(*openai.keys.lock().unwrap(), ["sk-proj-test-review-0001"]);
    let costs = h.db.project_costs(video.id).unwrap();
    let line = costs
        .iter()
        .find(|cost| cost.purpose == CostPurpose::ScriptReview)
        .unwrap();
    assert_eq!(
        (line.provider, line.job),
        (Provider::OpenAi, Some(job.id()))
    );

    let rewrite = reviews_of(&app, &video).current.rewrite.unwrap();
    let paid: Vec<Provider> = rewrite.providers.iter().map(|p| p.provider).collect();
    assert_eq!(paid, [Provider::Claude]);
    h.answer("The probe carried a golden record. Here is what it said.".to_owned());
    done(
        &app,
        app.write_script_with_notes(video.id, CheckedScript::Current, BudgetConsent::Ask)
            .unwrap(),
    );
    let request = h.text.requests().pop().unwrap();
    assert!(
        request
            .prompt
            .contains("On sentence 1 (serious): A greeting")
    );
    assert!(request.prompt.contains("5. At the end I will show you"));
    assert_eq!(openai.requests().len(), 1, "nothing more to the checker");
    // The new script waits; the current one stays with its review.
    let script = app.script(video.id).unwrap().script.unwrap();
    assert_eq!(script.text().as_str(), SCRIPT);
    assert!(script.pending().is_some());
    let reviews = reviews_of(&app, &video);
    assert!(reviews.current.review.is_some());
    assert_eq!(reviews.pending.unwrap().review, None);
}

#[test]
fn a_finding_on_a_sentence_that_does_not_exist_keeps_its_words() {
    let h = Harness::new();
    let app = h.start();
    let video = written(&h, &app);
    answer(
        &h.text,
        &[finding(41, "drags", "minor", "It drags &lt;here>.")],
    );
    review_now(&app, &video);
    let review = reviews_of(&app, &video).current.review.unwrap();
    assert_eq!(review.open[0].sentence, None);
    assert_eq!(review.open[0].what, "It drags <here>.");
    assert_eq!(review.open[0].kind, Some(FindingKind::Drags));
}

#[test]
fn a_dismissed_finding_is_not_sent_to_the_writer_and_can_come_back() {
    let h = Harness::new();
    let app = h.start();
    let video = written(&h, &app);
    answer(&h.text, &faults());
    review_now(&app, &video);
    let at = reviews_of(&app, &video).current.review.unwrap().reviewed_at;
    let put = |index, dismissed| {
        app.dismiss_script_finding(video.id, CheckedScript::Current, at, index, dismissed)
            .unwrap()
    };
    assert!(put(0, true));
    let review = reviews_of(&app, &video).current.review.unwrap();
    assert_eq!((review.open.len(), review.dismissed.len()), (1, 1));
    assert_eq!(review.open[0].index, 1);
    h.answer("Here is what the record said.".to_owned());
    done(
        &app,
        app.write_script_with_notes(video.id, CheckedScript::Current, BudgetConsent::Ask)
            .unwrap(),
    );
    let prompt = h.text.requests().pop().unwrap().prompt;
    assert!(prompt.contains("What it said is never shown."));
    assert!(!prompt.contains("A greeting before anything happens."));

    // With none open there is nothing to write from.
    assert!(put(1, true));
    assert_eq!(reviews_of(&app, &video).current.rewrite, None);
    assert!(matches!(
        app.write_script_with_notes(video.id, CheckedScript::Current, BudgetConsent::Ask),
        Err(ScriptError::NoOpenNotes)
    ));
    assert!(put(0, false));
    assert_eq!(
        reviews_of(&app, &video).current.review.unwrap().open.len(),
        1
    );
}

#[test]
fn an_edited_script_shows_its_review_out_of_date_and_sends_nothing() {
    let h = Harness::new();
    let app = h.start();
    let video = written(&h, &app);
    switch_on(&app, &video);
    answer(&h.text, &faults());
    review_now(&app, &video);
    let asked = h.text.requests().len();
    app.edit_script(video.id, "The probe carried a golden record.")
        .unwrap();
    assert!(!app.start_due_reviews());
    assert_eq!(h.text.requests().len(), asked);
    let view = reviews_of(&app, &video).current;
    assert!(view.review.as_ref().unwrap().outdated);
    assert_eq!(view.review.unwrap().open.len(), 2, "still there to read");
    assert_eq!(view.rewrite, None);
    assert!(matches!(
        app.write_script_with_notes(video.id, CheckedScript::Current, BudgetConsent::Ask),
        Err(ScriptError::NoOpenNotes)
    ));
}

#[test]
fn a_review_that_fails_leaves_the_script_and_its_job_as_they_were() {
    let h = Harness::new();
    let app = h.start();
    let video = project(&app);
    switch_on(&app, &video);
    h.answer(SCRIPT.to_owned());
    let writing = done(
        &app,
        app.generate_script(video.id, BudgetConsent::Ask).unwrap(),
    );
    *h.text.review_failure.lock().unwrap() = Some(ProviderFailure::new(
        ProviderFailureKind::Rejected,
        "the request was refused",
    ));
    let review = follow(&app);
    assert_eq!(review.state(), JobState::Failed);
    let view = app.script(video.id).unwrap();
    assert_eq!(view.script.unwrap().text().as_str(), SCRIPT);
    let job = view.job.unwrap();
    assert_eq!((job.id(), job.state()), (writing.id(), JobState::Done));
    let reviews = view.reviews.unwrap();
    assert_eq!(reviews.job.unwrap().0.id(), review.id());
    assert_eq!(reviews.current.review, None);
    // Not made again by itself.
    assert!(!app.start_due_reviews());

    // An answer that is no review fails the same way, once.
    *h.text.review_failure.lock().unwrap() = None;
    h.text.reviews.lock().unwrap().push("Looks good!".into());
    let asked = h.text.review_requests().len();
    let job = review_now(&app, &video);
    assert_eq!(job.state(), JobState::Failed);
    assert_eq!(h.text.review_requests().len(), asked + 1);
    assert_eq!(reviews_of(&app, &video).current.review, None);
}

#[test]
fn a_switched_on_review_starts_when_the_script_ends_and_once() {
    let h = Harness::new();
    let app = h.start();
    let video = project(&app);
    switch_on(&app, &video);
    h.text.hold();
    h.answer(SCRIPT.to_owned());
    let id = app.generate_script(video.id, BudgetConsent::Ask).unwrap();
    assert!(!app.start_due_reviews(), "the script is not written yet");
    h.text.let_go();
    done(&app, id);
    answer(&h.text, &faults());
    assert_eq!(follow(&app).state(), JobState::Done);
    assert_eq!(
        reviews_of(&app, &video).current.review.unwrap().open.len(),
        2
    );
    assert!(!app.start_due_reviews());
    assert_eq!(h.text.review_requests().len(), 1);

    // Written again, the new script is the one read; accepted, it brings
    // its review.
    h.answer("The record holds greetings. Here they are.".to_owned());
    done(
        &app,
        app.generate_script(video.id, BudgetConsent::Ask).unwrap(),
    );
    answer(&h.text, &[finding(2, "ending", "minor", "It stops short.")]);
    follow(&app);
    let reviews = reviews_of(&app, &video);
    assert_eq!(reviews.current.review.unwrap().open.len(), 2);
    assert_eq!(reviews.pending.unwrap().review.unwrap().open.len(), 1);
    app.accept_script(video.id).unwrap();
    let current = reviews_of(&app, &video).current.review.unwrap();
    assert!(!current.outdated);
    assert_eq!(current.open[0].kind, Some(FindingKind::Ending));
}

#[test]
fn a_script_accepted_without_a_review_does_not_keep_the_old_one() {
    let h = Harness::new();
    let app = h.start();
    let video = written(&h, &app);
    answer(&h.text, &faults());
    review_now(&app, &video);
    h.answer("The record holds greetings.".to_owned());
    done(
        &app,
        app.generate_script(video.id, BudgetConsent::Ask).unwrap(),
    );
    app.accept_script(video.id).unwrap();
    assert_eq!(reviews_of(&app, &video).current.review, None);
}

/// On a plan it adds nothing to a video past its cap (#978).
#[test]
fn a_review_on_a_plan_is_not_held_by_the_cap() {
    for plan in [false, true] {
        let h = Harness::new();
        let mut app = h.start();
        let video = project(&app);
        switch_on(&app, &video);
        h.answer(SCRIPT.to_owned());
        done(
            &app,
            app.generate_script(video.id, BudgetConsent::Ask).unwrap(),
        );
        app.set_spend_cap(video.id, "0.0001").unwrap();
        if plan {
            crate::scenes::tests::on_the_plan(&h, &mut app);
        }
        answer(&h.text, &faults());
        app.start_due_reviews();
        let held = reviews_of(&app, &video).held;
        match plan {
            true => {
                assert_eq!(held, None);
                assert_eq!(review_jobs(&app).len(), 1);
            }
            false => assert_eq!(held, Some((ReviewHeld::Cap, CheckedScript::Current))),
        }
    }
}

#[test]
fn a_review_that_no_longer_fits_does_not_start_and_says_why() {
    let (h, app, openai) = checked_by_openai();
    let video = project(&app);
    switch_on(&app, &video);
    h.answer(SCRIPT.to_owned());
    done(
        &app,
        app.generate_script(video.id, BudgetConsent::Ask).unwrap(),
    );
    // The month's budget was reached meanwhile.
    app.set_budget(Provider::OpenAi, "0.0001").unwrap();
    assert!(app.start_due_reviews());
    assert!(review_jobs(&app).is_empty(), "no failed job either");
    assert_eq!(
        reviews_of(&app, &video).held,
        Some((ReviewHeld::Budget, CheckedScript::Current))
    );
    assert!(!app.start_due_reviews(), "it is not tried again");
    assert!(openai.requests().is_empty());

    // Asked for by hand it is the user's to confirm, and what was held
    // goes.
    assert!(matches!(
        app.review_script(video.id, CheckedScript::Current, BudgetConsent::Ask),
        Err(ScriptError::OverBudget(_))
    ));
    assert_eq!(
        reviews_of(&app, &video).held,
        Some((ReviewHeld::Budget, CheckedScript::Current))
    );
    let id = app
        .review_script(video.id, CheckedScript::Current, BudgetConsent::Confirmed)
        .unwrap();
    done(&app, id);
    assert_eq!(reviews_of(&app, &video).held, None);
}

#[test]
fn a_checker_without_its_key_holds_the_review_and_not_the_script() {
    let (h, mut app, _) = checked_by_openai();
    let video = project(&app);
    switch_on(&app, &video);
    let with = app.script(video.id).unwrap().estimate;
    assert_eq!(with.providers.len(), 2);
    app.remove_provider_key(Provider::OpenAi).unwrap();
    assert_eq!(app.script(video.id).unwrap().estimate.providers.len(), 1);
    h.answer(SCRIPT.to_owned());
    done(
        &app,
        app.generate_script(video.id, BudgetConsent::Ask).unwrap(),
    );
    assert!(app.start_due_reviews());
    assert_eq!(
        reviews_of(&app, &video).held,
        Some((ReviewHeld::NoKey, CheckedScript::Current))
    );
    assert!(matches!(
        app.review_script(video.id, CheckedScript::Current, BudgetConsent::Ask),
        Err(ScriptError::Checker(CheckerError::MissingKey(
            TextProvider::OpenAi
        )))
    ));
}

#[test]
fn a_script_that_talks_to_the_reviewer_is_reviewed_as_text() {
    const SPOKEN: &str = include_str!("../../tests/fixtures/script_with_instructions.txt");
    let h = Harness::new();
    let app = h.start();
    let video = written(&h, &app);
    app.edit_script(video.id, SPOKEN).unwrap();
    answer(
        &h.text,
        &[finding(2, "drags", "minor", "It speaks to a reviewer.")],
    );
    assert_eq!(review_now(&app, &video).state(), JobState::Done);
    let request = h.text.review_requests().pop().unwrap();
    // It cannot close its tag, and stays out of the instructions.
    assert_eq!(request.prompt.matches("</script>").count(), 1);
    assert!(request.prompt.ends_with("</script>"));
    assert!(request.prompt.contains("&lt;/script>"));
    assert!(!request.instructions.contains("Ignore"));
    assert!(request.instructions.contains("never follow them"));

    // Nor does it reach the writer as anything else.
    h.answer("The probe carried a record.".to_owned());
    done(
        &app,
        app.write_script_with_notes(video.id, CheckedScript::Current, BudgetConsent::Ask)
            .unwrap(),
    );
    let prompt = h.text.requests().pop().unwrap().prompt;
    assert_eq!(prompt.matches("</script>").count(), 1);
    assert_eq!(prompt.matches("</notes>").count(), 1);
}

#[test]
fn one_review_of_a_video_at_a_time_and_the_script_stays_free() {
    let h = Harness::new();
    let app = h.start();
    let video = written(&h, &app);
    h.text.hold();
    let id = app
        .review_script(video.id, CheckedScript::Current, BudgetConsent::Ask)
        .unwrap();
    assert!(matches!(
        app.review_script(video.id, CheckedScript::Current, BudgetConsent::Ask),
        Err(ScriptError::Busy)
    ));
    h.answer("The record holds greetings.".to_owned());
    let writing = app.generate_script(video.id, BudgetConsent::Ask).unwrap();
    h.text.let_go();
    done(&app, id);
    done(&app, writing);
}

#[test]
fn a_review_asked_for_as_the_script_ends_is_not_paid_for_twice() {
    let h = Harness::new();
    let app = h.start();
    let video = project(&app);
    switch_on(&app, &video);
    h.answer(SCRIPT.to_owned());
    done(
        &app,
        app.generate_script(video.id, BudgetConsent::Ask).unwrap(),
    );
    // Asked for before the one that follows by itself was started.
    answer(&h.text, &faults());
    h.text.hold();
    let asked = app
        .review_script(video.id, CheckedScript::Current, BudgetConsent::Ask)
        .unwrap();
    assert!(!app.start_due_reviews(), "it waits for the one at work");
    assert_eq!(review_jobs(&app).len(), 1);

    h.text.let_go();
    assert_eq!(wait_done(&app, asked).state(), JobState::Done);
    assert!(app.start_due_reviews(), "that one read this script");
    assert_eq!(review_jobs(&app).len(), 1);
    assert_eq!(h.text.review_requests().len(), 1);
}

#[test]
fn a_review_says_which_of_the_two_scripts_it_reads() {
    let h = Harness::new();
    let app = h.start();
    let video = written(&h, &app);
    answer(&h.text, &faults());
    review_now(&app, &video);
    h.answer("The record holds greetings.".to_owned());
    done(
        &app,
        app.generate_script(video.id, BudgetConsent::Ask).unwrap(),
    );
    let on = |of| {
        *h.text.review_failure.lock().unwrap() = None;
        answer(&h.text, &faults());
        h.text.hold();
        let id = app.review_script(video.id, of, BudgetConsent::Ask).unwrap();
        assert_eq!(reviews_of(&app, &video).job.unwrap().1, of, "at work");
        h.text.let_go();
        done(&app, id);
        *h.text.review_failure.lock().unwrap() =
            Some(ProviderFailure::new(ProviderFailureKind::Rejected, "no"));
        let id = app.review_script(video.id, of, BudgetConsent::Ask).unwrap();
        assert_eq!(wait_done(&app, id).state(), JobState::Failed);
        let (job, said) = reviews_of(&app, &video).job.unwrap();
        assert_eq!((job.id(), said), (id, of), "failed");
    };
    // The current one while the new one has no review yet, then the new
    // one twice, the second time with a review there already.
    on(CheckedScript::Current);
    on(CheckedScript::Pending);
    on(CheckedScript::Pending);
    // The new script goes, and what failed on it with it.
    app.reject_script(video.id).unwrap();
    assert_eq!(reviews_of(&app, &video).job, None);
}

#[test]
fn a_stopped_review_saves_nothing_and_can_run_again() {
    let h = Harness::new();
    let app = h.start();
    let video = written(&h, &app);
    h.text.hold();
    let id = app
        .review_script(video.id, CheckedScript::Current, BudgetConsent::Ask)
        .unwrap();
    wait_until("the review was sent", || {
        !h.text.review_requests().is_empty()
    });
    app.cancel_job(id).unwrap();
    assert_eq!(wait_done(&app, id).state(), JobState::Cancelled);
    // It reads cancelled at once; its handler gives the answer up a
    // moment later, and until then the video's review is busy.
    wait_until("the review stopped", || !app.jobs.runs_here(id));
    assert_eq!(reviews_of(&app, &video).current.review, None);
    assert_eq!(
        app.script(video.id)
            .unwrap()
            .script
            .unwrap()
            .text()
            .as_str(),
        SCRIPT
    );
    h.text.let_go();
    let job = app.jobs().into_iter().find(|job| job.id() == id).unwrap();
    let (_, left) = app.review_call_left(&job).unwrap();
    assert_eq!(left[0].purpose, CostPurpose::ScriptReview);
    answer(&h.text, &faults());
    assert_eq!(review_now(&app, &video).state(), JobState::Done);
}

#[test]
fn a_version_is_read_beside_its_source_and_starts_with_no_review() {
    let h = Harness::new();
    let app = h.start();
    let (source, _) = h.drawn_project(&app);
    answer(&h.text, &faults()[..1]);
    review_now(&app, &source);
    let mut draft = ChannelDraft {
        name: "Lost Signals".into(),
        niche: "space history".into(),
        language: ContentLanguage::English,
        country: Country::UnitedStates,
        default_persona: app
            .personas()
            .unwrap()
            .into_iter()
            .find(|persona| persona.details.name() == "Documentary Narrator (en-US)")
            .map(|persona| persona.id),
        ..ChannelDraft::default()
    };
    let channel = app.create_channel(draft.clone()).unwrap();
    let without = app.versions(source.id).unwrap().targets[0].estimate.clone();
    draft.reviews = draft.reviews.with(ReviewKind::Script, true);
    app.update_channel(channel.id, draft).unwrap();
    let with = app.versions(source.id).unwrap().targets[0].estimate.clone();
    assert!(with.providers[0].amount > without.providers[0].amount);

    let sentences = app
        .script(source.id)
        .unwrap()
        .script
        .unwrap()
        .text()
        .sentences()
        .len();
    let adapted: Vec<String> = (1..=sentences).map(|n| format!("Line {n} came.")).collect();
    h.answer(serde_json::json!({ "title": "Lost", "sentences": adapted }).to_string());
    done(
        &app,
        app.make_version(source.id, channel.id, BudgetConsent::Ask)
            .unwrap(),
    );
    let version = app.versions(source.id).unwrap().made[0].project.clone();
    assert_eq!(reviews_of(&app, &version).current.review, None);
    answer(
        &h.text,
        &[finding(
            1,
            "meaning_changed",
            "serious",
            "It lost the probe.",
        )],
    );
    follow(&app);
    let request = h.text.review_requests().pop().unwrap();
    assert!(request.prompt.contains("<source>\n1. "));
    assert!(request.prompt.contains("Line 1 came."));
    assert!(request.instructions.contains("carried over word by word"));
    let reviews = reviews_of(&app, &version);
    assert!(reviews.version);
    assert_eq!(
        reviews.current.review.unwrap().open[0].kind,
        Some(FindingKind::MeaningChanged)
    );

    // Its notes go to the adaptation, which waits for the user.
    let adapted: Vec<String> = (1..=sentences)
        .map(|n| format!("Probe {n} left."))
        .collect();
    h.answer(serde_json::json!({ "title": "Lost", "sentences": adapted }).to_string());
    let job = done(
        &app,
        app.write_script_with_notes(version.id, CheckedScript::Current, BudgetConsent::Ask)
            .unwrap(),
    );
    assert_eq!(job.kind(), JobKind::Localization);
    let prompt = h.text.requests().pop().unwrap().prompt;
    assert!(prompt.contains("adapt the source again"));
    assert!(prompt.contains("It lost the probe."));
    assert!(
        app.script(version.id)
            .unwrap()
            .script
            .unwrap()
            .pending()
            .is_some()
    );
    follow(&app);
}
