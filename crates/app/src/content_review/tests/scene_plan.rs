//! The AI review of a scene plan (#793).

use bardo_domain::{
    EntryDraft, EntryKind, FindingKind, JobFailureKind, Mark, Marks, ReviewedThing, ScenePlan,
    StyleChoice, VideoFormat, VisualStyle,
};

use super::*;
use crate::scenes::tests::{cast_project, plan_answer};
use crate::{EditAction, MadeReviews, SceneError};

fn on(scene: i64, other: i64, kind: &str, weight: &str, what: &str) -> serde_json::Value {
    serde_json::json!({
        "scene": scene, "other": other, "kind": kind, "weight": weight,
        "what": what, "why": "Viewers lose the thread.", "mend": "Show the signal fading.",
    })
}

fn said(app: &Bardo, video: &VideoProject) -> MadeReviews {
    app.scenes(video.id).unwrap().plan_reviews
}

fn plan_of(app: &Bardo, video: &VideoProject) -> ScenePlan {
    app.scenes(video.id).unwrap().plan.unwrap()
}

fn check(app: &Bardo, video: &VideoProject) -> Job {
    let id = app.review_scene_plan(video.id, BudgetConsent::Ask).unwrap();
    wait_done(app, id)
}

fn switch_plans_on(app: &Bardo, video: &VideoProject) {
    app.set_video_review(video.id, ReviewKind::ScenePlan, Some(true))
        .unwrap();
}

fn plan_again(h: &Harness, app: &Bardo, video: &VideoProject) -> JobId {
    h.answer(plan_answer());
    let id = app
        .plan_scenes(video.id, false, BudgetConsent::Ask)
        .unwrap();
    done(app, id);
    id
}

/// How many notes are open on each scene; `None` for one not read as it is.
fn notes(app: &Bardo, video: &VideoProject) -> Vec<Option<usize>> {
    said(app, video)
        .scenes
        .iter()
        .map(|scene| Some(scene.first()?.review.as_ref()?.open.len()))
        .collect()
}

/// A video with a plan of `n` scenes, none drawn.
fn long_plan(h: &Harness, app: &Bardo, n: usize) -> VideoProject {
    let video = project(app);
    let sentences: Vec<String> = (1..=n)
        .map(|n| format!("The probe passes its station number {n} on the way out."))
        .collect();
    h.answer(sentences.join(" "));
    done(
        app,
        app.generate_script(video.id, BudgetConsent::Ask).unwrap(),
    );
    done(
        app,
        app.generate_narration(video.id, crate::PicturesConsent::Ask, BudgetConsent::Ask)
            .unwrap(),
    );
    let scenes: Vec<serde_json::Value> = (0..n)
        .map(|at| serde_json::json!({"first_sentence": at, "prompt": format!("Station {}.", at + 1)}))
        .collect();
    h.answer(serde_json::json!({ "scenes": scenes }).to_string());
    done(
        app,
        app.plan_scenes(video.id, false, BudgetConsent::Ask)
            .unwrap(),
    );
    assert_eq!(plan_of(app, &video).scenes().len(), n);
    video
}

/// The numbers of the scenes a request asks about, and of those beside.
fn numbers(request: &TextRequest) -> (Vec<usize>, Vec<usize>) {
    let of = |text: &str| -> Vec<usize> {
        text.split("<scene number=\"")
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap().parse().unwrap())
            .collect()
    };
    match request.prompt.split_once("<others>") {
        Some((read, beside)) => (of(read), of(beside)),
        None => (of(&request.prompt), Vec::new()),
    }
}

#[test]
fn the_prompts_are_read_with_the_narration_and_who_comes_back() {
    let h = Harness::new();
    let app = h.start();
    let video = cast_project(&h, &app);
    app.set_project_style(
        video.id,
        Some(StyleChoice::Catalog(VisualStyle::Watercolor)),
    )
    .unwrap();
    let before = said(&app, &video);
    assert_eq!((before.count(), before.unread()), (3, 3));
    assert!(before.estimate.is_some() && !before.follows);
    assert!(h.text.review_requests().is_empty(), "nothing by itself");

    answer(
        &h.text,
        &[
            on(
                3,
                1,
                "two_ways",
                "minor",
                "The chef is &lt;young> here and in his fifties elsewhere.",
            ),
            on(2, 0, "not_the_scene", "serious", "No signal is lost in it."),
            on(9, 0, "hard_to_draw", "serious", "Of no scene there is."),
        ],
    );
    let job = check(&app, &video);
    assert_eq!(job.state(), JobState::Done);
    assert_eq!(app.job_name(&job), Text::PlanReviewTitle);
    let request = h.text.review_requests().pop().unwrap();
    assert!(request.images.is_empty());
    assert_eq!(request.model, bardo_domain::TextModel::Main);
    assert_eq!(numbers(&request), (vec![1, 2, 3], Vec::new()));
    for given in [
        "Title: The probe that never came home",
        "The style every picture is drawn in: ",
        "- the chef: A man in his fifties, brown skin",
        "Narration: ",
        "Prompt: The probe drifting away from Earth",
        "Who or what comes back in it: the chef",
    ] {
        assert!(
            request.prompt.contains(given),
            "{given}: {}",
            request.prompt
        );
    }

    let view = said(&app, &video);
    assert_eq!((view.unread(), view.open()), (0, 2));
    assert_eq!((view.scenes_to_look_at(), view.scenes_serious()), (2, 1));
    let note = &view.scenes[2][0].review.as_ref().unwrap().open[0];
    assert_eq!(note.place, Some(0), "held against the first scene");
    assert!(note.what.contains("<young>"));
    // Its cost is an AI check's, under the video.
    let costs = h.db.project_costs(video.id).unwrap();
    assert!(costs.iter().any(|cost| {
        cost.purpose == CostPurpose::ScenePlanReview && cost.job == Some(job.id())
    }));
    // Nothing of the plan moved.
    assert_eq!(
        plan_of(&app, &video).scenes()[1].prompt().as_str(),
        "The probe drifting away from Earth"
    );
}

#[test]
fn an_edited_scene_loses_its_notes_and_is_the_only_one_read_again() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.planned_project(&app);
    answer(
        &h.text,
        &[
            on(1, 0, "hard_to_draw", "minor", "It asks for a date."),
            on(2, 1, "looks_alike", "minor", "The same probe again."),
            on(2, 0, "not_the_scene", "serious", "No signal in it."),
        ],
    );
    check(&app, &video);
    assert_eq!(notes(&app, &video), [Some(1), Some(2), Some(0)]);
    let all = said(&app, &video).estimate.unwrap().total();

    app.edit_scene_prompt(video.id, 0, "The probe, close, on the pad")
        .unwrap();
    // The second scene's note about the two of them goes, its own stays.
    assert_eq!(notes(&app, &video), [None, Some(1), Some(0)]);
    assert!(said(&app, &video).estimate.unwrap().total() < all);
    answer(
        &h.text,
        &[on(2, 1, "looks_alike", "minor", "Still the same.")],
    );
    check(&app, &video);
    let request = h.text.review_requests().pop().unwrap();
    assert_eq!(numbers(&request), (vec![1], vec![2]));
    let view = said(&app, &video);
    assert_eq!(notes(&app, &video), [Some(1), Some(1), Some(0)]);
    let note = &view.scenes[0][0].review.as_ref().unwrap().open[0];
    assert_eq!(note.place, Some(1), "said on the scene that was read");
    // With none left to read, they are all read again.
    check(&app, &video);
    let request = h.text.review_requests().pop().unwrap();
    assert_eq!(numbers(&request).0, [1, 2, 3]);
    assert_eq!(notes(&app, &video), [Some(0); 3]);
}

#[test]
fn a_long_still_the_pacing_check_lists_is_said_only_there() {
    let h = Harness::new();
    *h.speech.length.lock().unwrap() = Duration::from_secs(20);
    let mut app = h.start();
    app.set_still_limit(VideoFormat::Long, 30).unwrap();
    let (video, _) = h.drawn_project(&app);
    let mut editor = app.open_editor(video.id).unwrap();
    app.edit(&mut editor, EditAction::MotionEverywhere(None))
        .unwrap();
    answer(
        &h.text,
        &[
            on(1, 0, "long_still", "serious", "It stays."),
            on(1, 0, "hard_to_draw", "minor", "It asks for text."),
        ],
    );
    check(&app, &video);
    // Nothing is over the limit: the model's word stands alone.
    let open = |app: &Bardo| {
        let view = said(app, &video);
        let kinds: Vec<_> = (view.scenes[0][0].review.as_ref().unwrap().open.iter())
            .map(|finding| finding.kind.unwrap())
            .collect();
        assert_eq!(app.open_plan_findings(video.id).unwrap(), kinds.len());
        kinds
    };
    let both = [FindingKind::LongStill, FindingKind::HardToDraw];
    assert_eq!(open(&app), both);
    app.set_still_limit(VideoFormat::Long, 2).unwrap();
    assert!(app.editor_view(video.id).unwrap().pacing.is_some());
    assert_eq!(open(&app), [FindingKind::HardToDraw]);
    // The scene is still read, and nothing is asked for again.
    assert_eq!(said(&app, &video).scenes[0].len(), 1);
    // With its picture moving, the cut has nothing to say of it.
    app.edit(
        &mut editor,
        EditAction::VaryMotion {
            strength: bardo_domain::MotionStrength::Subtle,
            depth: false,
        },
    )
    .unwrap();
    assert_eq!(open(&app), both);
}

#[test]
fn a_new_plan_starts_with_no_review_and_the_old_ones_are_let_go() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.planned_project(&app);
    answer(&h.text, &[on(1, 0, "long_still", "serious", "It stays.")]);
    check(&app, &video);
    // The very same scenes, planned again.
    plan_again(&h, &app, &video);
    assert_eq!(notes(&app, &video), [None; 3]);
    let view = said(&app, &video);
    assert_eq!((view.open(), view.job), (0, None));
    check(&app, &video);
    assert_eq!(h.db.reviews(video.id).unwrap().len(), 3);
}

#[test]
fn a_long_plan_goes_in_parts_each_kept_before_the_next() {
    let h = Harness::new();
    let app = h.start();
    let video = long_plan(&h, &app, 43);
    answer(
        &h.text,
        &[on(40, 0, "hard_to_draw", "minor", "It asks for text.")],
    );
    h.text.reviews.lock().unwrap().push("Fine!".to_owned());
    let job = check(&app, &video);
    assert_eq!(job.state(), JobState::Failed);
    assert_eq!(
        job.failure().unwrap().kind,
        JobFailureKind::UnexpectedAnswer
    );
    let requests = h.text.review_requests();
    assert_eq!(requests.len(), 2);
    let (read, beside) = numbers(&requests[0]);
    assert_eq!((read.len(), beside.len()), (40, 0), "the next reads 41");
    assert_eq!(numbers(&requests[1]), (vec![41, 42, 43], vec![40]));
    let view = said(&app, &video);
    assert_eq!((view.unread(), view.to_look_at(39)), (3, 1), "kept");
    assert_eq!(view.job.as_ref().unwrap().id(), job.id());
    let (_, left) = app.review_call_left(&job).unwrap();
    assert_eq!(left.len(), 1, "only the last part is left to pay for");

    app.retry_job(job.id()).unwrap();
    assert_eq!(wait_done(&app, job.id()).state(), JobState::Done);
    assert_eq!(h.text.review_requests().len(), 3);
    let view = said(&app, &video);
    assert_eq!((view.unread(), view.open()), (0, 1));
}

#[test]
fn by_itself_it_joins_the_plans_price_and_never_that_of_the_drawing() {
    let h = Harness::new();
    let app = h.start();
    let video = h.narrated_project(&app);
    let total = |estimate: &Option<SpendEstimate>| estimate.as_ref().unwrap().total();
    let alone = total(&app.scenes(video.id).unwrap().plan_estimate);
    let calls = |app: &Bardo| {
        app.calls_ahead(&video)
            .unwrap()
            .into_iter()
            .filter(|call| call.purpose == CostPurpose::ScenePlanReview)
            .count()
    };
    assert_eq!(calls(&app), 0);
    switch_plans_on(&app, &video);
    assert_eq!(calls(&app), 1, "a run ahead counts it");
    let with = app.scenes(video.id).unwrap();
    assert!(with.plan_reviews.follows, "said before there is a plan");
    assert!(total(&with.plan_estimate) > alone);

    let planning = plan_again(&h, &app, &video);
    assert_eq!(calls(&app), 0, "its plan is made");
    assert!(app.review_due_after(planning, ReviewKind::ScenePlan));
    let on_draw = total(&app.scenes(video.id).unwrap().images_estimate);
    answer(&h.text, &[on(2, 0, "hard_to_draw", "minor", "A chart.")]);
    assert_eq!(follow(&app).state(), JobState::Done);
    assert_eq!(notes(&app, &video), [Some(0), Some(1), Some(0)]);
    assert!(!app.start_due_reviews(), "once");
    // The estimate of drawing is the same, with the check on and off.
    let view = app.scenes(video.id).unwrap();
    assert_eq!(total(&view.images_estimate), on_draw);
    app.set_video_review(video.id, ReviewKind::ScenePlan, Some(false))
        .unwrap();
    let view = app.scenes(video.id).unwrap();
    assert_eq!(total(&view.images_estimate), on_draw);
    assert_eq!(total(&view.plan_estimate), alone);
}

#[test]
fn a_plan_made_again_before_its_check_began_is_checked_once() {
    let h = Harness::new();
    let app = h.start();
    let video = h.narrated_project(&app);
    switch_plans_on(&app, &video);
    plan_again(&h, &app, &video);
    plan_again(&h, &app, &video);
    assert_eq!(h.db.due_reviews().unwrap().len(), 1);
    assert_eq!(follow(&app).state(), JobState::Done);
    assert_eq!(h.text.review_requests().len(), 1);
    assert_eq!(said(&app, &video).unread(), 0);
}

#[test]
fn a_checker_without_a_key_holds_the_check_and_never_the_plan() {
    let (h, mut app, openai) = checked_by_openai();
    let video = h.narrated_project(&app);
    switch_plans_on(&app, &video);
    app.remove_provider_key(Provider::OpenAi).unwrap();
    assert!(!said(&app, &video).follows, "nobody could do it");
    plan_again(&h, &app, &video);
    assert!(app.start_due_reviews());
    assert_eq!(said(&app, &video).held, Some(ReviewHeld::NoKey));
    assert!(matches!(
        app.review_scene_plan(video.id, BudgetConsent::Ask),
        Err(SceneError::Checker(_))
    ));
    app.save_provider_key(Provider::OpenAi, "sk-proj-test-review-0001")
        .unwrap();
    check(&app, &video);
    assert_eq!(openai.review_requests().len(), 1, "by the checker");
    assert_eq!(said(&app, &video).held, None);
}

#[test]
fn a_note_put_aside_stays_aside_and_can_come_back() {
    let h = Harness::new();
    let app = h.start();
    let (video, plan) = h.planned_project(&app);
    answer(
        &h.text,
        &[on(2, 0, "not_the_scene", "serious", "No signal.")],
    );
    check(&app, &video);
    let review = said(&app, &video).scenes[1][0].review.clone().unwrap();
    let put = |aside| {
        app.dismiss_made_finding(
            &ReviewedThing::scene(video.id, plan.id, 1),
            review.reviewed_at,
            0,
            aside,
        )
        .unwrap()
    };
    assert!(put(true));
    let view = said(&app, &video);
    assert_eq!((view.open(), view.scenes_serious()), (0, 0));
    assert_eq!(app.open_plan_findings(video.id).unwrap(), 0);
    assert!(put(false));
    assert_eq!(app.open_plan_findings(video.id).unwrap(), 1);
}

#[test]
fn the_names_the_dossier_confirmed_go_along_and_no_other() {
    let h = Harness::new();
    let app = h.start();
    let video = h.narrated_project(&app);
    app.start_dossier(video.id, Marks::of(&[Mark::Fact]))
        .unwrap();
    for (name, when) in [("Ada <Lovelace>", ""), ("Launch", "1977"), ("", "1980")] {
        app.add_dossier_entry(
            video.id,
            &EntryDraft {
                mark: Mark::Fact,
                kind: EntryKind::Event,
                name: name.to_owned(),
                when: when.to_owned(),
                text: "It happened, the notes say.".to_owned(),
                address: String::new(),
            },
        )
        .unwrap();
    }
    plan_again(&h, &app, &video);
    check(&app, &video);
    let prompt = h.text.review_requests().pop().unwrap().prompt;
    let names = prompt
        .split_once("<names>")
        .and_then(|(_, rest)| rest.split_once("</names>"))
        .unwrap()
        .0;
    assert_eq!(
        names.trim(),
        "- Ada &lt;Lovelace> (event)\n- Launch (event, 1977)"
    );
}
