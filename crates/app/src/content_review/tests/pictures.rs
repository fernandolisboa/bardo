//! The AI review of the scenes' pictures (#791).

use bardo_domain::{GenerationId, JobFailureKind, ReviewModel, ReviewedThing, ScenePlan};

use super::*;
use crate::scenes::tests::cast_project;
use crate::{MadeReviews, SceneError};

fn on(picture: i64, kind: &str, weight: &str, what: &str) -> serde_json::Value {
    serde_json::json!({
        "picture": picture, "kind": kind, "weight": weight,
        "what": what, "why": "It looks careless.", "mend": "Show five fingers.",
    })
}

fn pictures(app: &Bardo, video: &VideoProject) -> MadeReviews {
    app.scenes(video.id).unwrap().reviews
}

fn plan_of(app: &Bardo, video: &VideoProject) -> ScenePlan {
    app.scenes(video.id).unwrap().plan.unwrap()
}

fn in_use(plan: &ScenePlan, scene: usize) -> GenerationId {
    plan.scenes()[scene].image().unwrap().generation.id
}

fn look_over(app: &Bardo, video: &VideoProject) -> Job {
    let id = app.review_pictures(video.id, BudgetConsent::Ask).unwrap();
    wait_done(app, id)
}

fn labels(request: &TextRequest) -> Vec<String> {
    request
        .images
        .iter()
        .map(|image| image.label.clone().unwrap())
        .collect()
}

fn switch_pictures_on(app: &Bardo, video: &VideoProject) {
    app.set_video_review(video.id, ReviewKind::Pictures, Some(true))
        .unwrap();
}

fn draw(app: &Bardo, video: &VideoProject) -> JobId {
    let id = app
        .generate_scene_images(video.id, BudgetConsent::Ask)
        .unwrap();
    done(app, id);
    id
}

fn draw_again(app: &Bardo, video: &VideoProject, scene: usize) {
    let id = app
        .regenerate_scene_image(video.id, scene, BudgetConsent::Ask)
        .unwrap();
    done(app, id);
}

/// A video of eight scenes, all drawn: more than one call reads.
fn eight_scenes(h: &Harness, app: &Bardo) -> VideoProject {
    let video = project(app);
    let sentences: Vec<String> = (1..=8)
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
    let scenes: Vec<serde_json::Value> = (0..8)
        .map(|n| serde_json::json!({"first_sentence": n, "prompt": format!("Station {n}")}))
        .collect();
    h.answer(serde_json::json!({ "scenes": scenes }).to_string());
    done(
        app,
        app.plan_scenes(video.id, false, BudgetConsent::Ask)
            .unwrap(),
    );
    draw(app, &video);
    assert_eq!(plan_of(app, &video).scenes().len(), 8);
    video
}

#[test]
fn the_pictures_are_read_with_their_scenes_and_the_portraits_they_were_drawn_with() {
    let h = Harness::new();
    let app = h.start();
    let video = cast_project(&h, &app);
    assert_eq!(pictures(&app, &video).estimate, None, "nothing drawn yet");
    assert!(matches!(
        app.review_pictures(video.id, BudgetConsent::Ask),
        Err(SceneError::NoPictures)
    ));
    draw(&app, &video);
    let before = pictures(&app, &video);
    assert_eq!((before.count(), before.unread()), (3, 3));
    assert!(before.estimate.is_some());
    assert!(!before.follows);
    assert!(h.text.review_requests().is_empty(), "nothing by itself");

    answer(
        &h.text,
        &[
            on(
                3,
                "wrong_count",
                "serious",
                "The chef has &lt;six> fingers.",
            ),
            on(1, "watermark", "minor", "A signature in the corner."),
            on(9, "deformed", "serious", "Of no picture there is."),
        ],
    );
    let job = look_over(&app, &video);
    assert_eq!(job.state(), JobState::Done);
    assert_eq!(app.job_name(&job), Text::PictureReviewTitle);
    let request = h.text.review_requests().pop().unwrap();
    assert_eq!(
        labels(&request),
        ["Portrait A:", "Picture 1:", "Picture 2:", "Picture 3:"]
    );
    assert_eq!(request.model, bardo_domain::TextModel::Main);
    for said in [
        "Portrait A above is of the chef.",
        "Narration: ",
        "Prompt it was drawn from: The probe drifting away from Earth",
        "Who appears: the chef, A man in his fifties",
    ] {
        assert!(request.prompt.contains(said), "{said}: {}", request.prompt);
    }
    assert_eq!(request.prompt.matches("Drawn after Portrait A.").count(), 2);

    let view = pictures(&app, &video);
    assert_eq!((view.unread(), view.open()), (0, 2), "one named no picture");
    assert_eq!(
        (view.to_look_at(0), view.to_look_at(1), view.to_look_at(2)),
        (1, 0, 1)
    );
    assert_eq!(view.serious(), [2]);
    assert_eq!(view.scenes_to_look_at(), 2);
    assert_eq!(view.scenes_serious(), 1);
    assert_eq!(
        (view.serious_to_look_at(2), view.serious_to_look_at(5)),
        (1, 0)
    );
    let note = &view.scenes[2][0].review.as_ref().unwrap().open[0];
    assert_eq!(note.what, "The chef has <six> fingers.");
    assert_eq!(note.kind, Some(FindingKind::WrongCount));
    // Its cost is an AI check's, under the video.
    let costs = h.db.project_costs(video.id).unwrap();
    assert!(
        costs
            .iter()
            .any(|cost| cost.purpose == CostPurpose::PictureReview && cost.job == Some(job.id()))
    );
    // Read again only when asked, and then all of them.
    assert_eq!(look_over(&app, &video).state(), JobState::Done);
    let request = h.text.review_requests().pop().unwrap();
    assert_eq!(request.images.len(), 4, "all again");
    assert_eq!(pictures(&app, &video).open(), 0);
}

#[test]
fn a_run_that_stopped_between_calls_goes_on_with_the_pictures_left() {
    let h = Harness::new();
    let app = h.start();
    let video = eight_scenes(&h, &app);
    answer(&h.text, &[on(6, "deformed", "serious", "A melted dish.")]);
    h.text.reviews.lock().unwrap().push("Fine!".to_owned());
    let job = look_over(&app, &video);
    assert_eq!(job.state(), JobState::Failed);
    let sizes = || -> Vec<usize> {
        h.text
            .review_requests()
            .iter()
            .map(|request| request.images.len())
            .collect()
    };
    assert_eq!(sizes(), [6, 2]);
    let view = pictures(&app, &video);
    assert_eq!((view.unread(), view.to_look_at(5)), (2, 1), "kept");
    assert_eq!(view.job.as_ref().unwrap().id(), job.id());
    let (_, left) = app.review_call_left(&job).unwrap();
    assert_eq!(left.len(), 1, "only the last call is left to pay for");

    app.retry_job(job.id()).unwrap();
    assert_eq!(wait_done(&app, job.id()).state(), JobState::Done);
    assert_eq!(sizes(), [6, 2, 2]);
    let view = pictures(&app, &video);
    assert_eq!((view.unread(), view.open()), (0, 1));
}

#[test]
fn a_picture_drawn_again_is_the_only_one_read_again_and_takes_no_notes_along() {
    let h = Harness::new();
    let app = h.start();
    let (video, plan) = h.drawn_project(&app);
    answer(&h.text, &[on(1, "deformed", "serious", "Two noses.")]);
    look_over(&app, &video);
    let first = in_use(&plan, 0);
    let count = || h.db.reviews(video.id).unwrap().len();
    assert_eq!(count(), 3);

    draw_again(&app, &video, 0);
    // The new one waits, unread, before the one in use with its note.
    let view = pictures(&app, &video);
    assert_eq!(view.unread(), 1);
    assert!(view.scenes[0][0].pending && view.scenes[0][0].review.is_none());
    assert_eq!(view.scenes[0][1].open(), 1);
    assert_eq!(view.to_look_at(0), 0, "the row speaks of the one it shows");
    assert_eq!(view.serious(), [0], "a clip would start from the old one");
    answer(&h.text, &[on(1, "watermark", "minor", "A logo.")]);
    look_over(&app, &video);
    let request = h.text.review_requests().pop().unwrap();
    assert_eq!(labels(&request), ["Picture 1:"]);

    // Accepted, it takes its own notes along, and the old one's are gone.
    app.accept_scene_image(video.id, 0).unwrap();
    let view = pictures(&app, &video);
    assert_eq!(view.scenes[0].len(), 1);
    assert_ne!(view.scenes[0][0].thing.name, first.to_string());
    let review = view.scenes[0][0].review.as_ref().unwrap();
    assert_eq!(review.open[0].what, "A logo.");
    assert!(view.serious().is_empty());
    assert_eq!((view.unread(), count()), (0, 3));

    // One turned down takes its notes with it.
    draw_again(&app, &video, 1);
    look_over(&app, &video);
    assert_eq!(count(), 4);
    app.reject_scene_image(video.id, 1).unwrap();
    assert_eq!(count(), 3);
    assert_eq!(pictures(&app, &video).unread(), 0);
}

#[test]
fn a_note_put_aside_stays_aside_and_can_come_back() {
    let h = Harness::new();
    let app = h.start();
    let (video, plan) = h.drawn_project(&app);
    answer(&h.text, &[on(2, "deformed", "serious", "Two noses.")]);
    look_over(&app, &video);
    let review = pictures(&app, &video).scenes[1][0].review.clone().unwrap();
    let put = |aside| {
        app.dismiss_made_finding(
            &ReviewedThing::picture(video.id, in_use(&plan, 1)),
            review.reviewed_at,
            0,
            aside,
        )
        .unwrap()
    };
    assert!(put(true));
    let view = pictures(&app, &video);
    assert_eq!((view.open(), view.serious()), (0, vec![]));
    assert!(put(false));
    assert_eq!(pictures(&app, &video).serious(), [1]);
}

#[test]
fn by_itself_it_joins_the_drawings_estimate_and_reads_what_that_drawing_made() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.planned_project(&app);
    let alone = app.scenes(video.id).unwrap();
    switch_pictures_on(&app, &video);
    let with = app.scenes(video.id).unwrap();
    assert!(with.reviews.follows);
    let total = |estimate: &Option<SpendEstimate>| estimate.as_ref().unwrap().total();
    assert!(total(&with.images_estimate) > total(&alone.images_estimate));
    assert!(with.image_estimates[0].total() > alone.image_estimates[0].total());

    let drawing = draw(&app, &video);
    assert!(app.review_due_after(drawing, ReviewKind::Pictures));
    assert_eq!(follow(&app).state(), JobState::Done);
    assert_eq!(pictures(&app, &video).unread(), 0);
    assert!(!app.start_due_reviews(), "once");

    // A drawing asked for while another's check is due keeps both.
    draw_again(&app, &video, 0);
    draw_again(&app, &video, 1);
    assert_eq!(h.db.due_reviews().unwrap().len(), 2);
    while app.start_due_reviews() {
        for job in review_jobs(&app) {
            wait_done(&app, job.id());
        }
    }
    assert_eq!(h.text.review_requests().len(), 3);
    assert_eq!(pictures(&app, &video).unread(), 0);
}

#[test]
fn a_checker_without_a_key_holds_the_check_and_never_the_drawing() {
    let (h, mut app, _) = checked_by_openai();
    let (video, _) = h.planned_project(&app);
    switch_pictures_on(&app, &video);
    app.remove_provider_key(Provider::OpenAi).unwrap();
    assert!(!pictures(&app, &video).follows, "nobody could do it");
    draw(&app, &video);
    assert!(app.start_due_reviews());
    assert_eq!(pictures(&app, &video).held, Some(ReviewHeld::NoKey));
    assert!(matches!(
        app.review_pictures(video.id, BudgetConsent::Ask),
        Err(SceneError::Checker(_))
    ));
}

#[test]
fn the_quick_model_reads_them_only_when_picked() {
    let h = Harness::new();
    let mut app = h.start();
    let (video, _) = h.drawn_project(&app);
    assert_eq!(app.picture_review_model(), ReviewModel::Main);
    let main = pictures(&app, &video).estimate.unwrap().total();
    app.set_picture_review_model(ReviewModel::Quick).unwrap();
    assert!(pictures(&app, &video).estimate.unwrap().total() < main);
    look_over(&app, &video);
    let request = h.text.review_requests().pop().unwrap();
    assert_eq!(request.model, bardo_domain::TextModel::Quick);
}

#[test]
fn a_picture_whose_file_is_gone_leaves_the_others_to_be_read() {
    let h = Harness::new();
    let app = h.start();
    let (video, plan) = h.drawn_project(&app);
    let file = &plan.scenes()[1].image().unwrap().file;
    h.files.remove(video.id, file).unwrap();
    let job = look_over(&app, &video);
    assert_eq!(job.state(), JobState::Failed);
    assert_eq!(job.failure().unwrap().kind, JobFailureKind::Files);
    assert_eq!(h.text.review_requests()[0].images.len(), 2);
    let view = pictures(&app, &video);
    assert_eq!(view.unread(), 1);
    assert!(view.scenes[1][0].review.is_none());
}

#[test]
fn a_picture_counts_as_what_each_provider_documents() {
    use super::super::pictures::picture_tokens;
    let wide = (1024, 576);
    assert_eq!(picture_tokens(Provider::Claude, wide), 37 * 21);
    assert_eq!(picture_tokens(Provider::OpenAi, wide), 692);
    assert_eq!(picture_tokens(Provider::Gemini, wide), 6 * 258);
    assert_eq!(picture_tokens(Provider::Gemini, (384, 384)), 258);
}
