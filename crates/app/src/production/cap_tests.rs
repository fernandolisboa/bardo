//! The question before a step past the video's cap (#978): its sums agree
//! for every step, and a step that adds nothing does not ask.

use bardo_domain::{CostPurpose, JobState, Money, Provider, VideoProject};

use super::{PlannedCall, StepMakes};
use crate::clips::tests::channel_drafts;
use crate::scenes::tests::{Harness, cast_answer, done, on_the_plan, plan_answer, wait_done};
use crate::{Bardo, BudgetConsent, CapReached, SceneError};

const ASK: BudgetConsent = BudgetConsent::Ask;
const YES: BudgetConsent = BudgetConsent::Confirmed;

fn left(app: &Bardo, video: &VideoProject) -> Money {
    let view = app.production(video.id).unwrap();
    view.estimate(view.mode).unwrap().remaining
}

/// What the question of a refused step says of the cap: what it adds takes
/// the video past it.
fn asked<T: std::fmt::Debug>(refused: Result<T, SceneError>) -> CapReached {
    let Err(SceneError::OverBudget(estimate)) = refused else {
        panic!("it should ask: {refused:?}");
    };
    let cap = estimate.cap.expect("the cap");
    assert_eq!(cap.step, estimate.total());
    assert!(cap.spent.saturating_add(cap.step) > cap.cap);
    cap
}

/// A video past its cap from the start.
fn capped(app: &Bardo, video: &VideoProject) {
    app.set_spend_cap(video.id, "0.0001").unwrap();
}

#[test]
fn a_step_the_video_lacks_is_no_part_of_the_rest() {
    let h = Harness::new();
    let app = h.start();
    let video = h.narrated_project(&app);
    capped(&app, &video);

    // The plan: the rest is the pictures and the clips.
    let before = left(&app, &video);
    let plan = asked(app.plan_scenes(video.id, false, ASK));
    assert!(plan.rest < before && !plan.rest.is_zero());
    h.answer(cast_answer());
    done(&app, app.plan_scenes(video.id, false, YES).unwrap());

    // The pictures, the portrait they need among them: what the question
    // says is left is what is left once they are drawn.
    let before = left(&app, &video);
    let images = asked(app.generate_scene_images(video.id, ASK));
    let one = asked(app.regenerate_scene_image(video.id, 0, ASK));
    assert!(images.rest < one.rest && one.rest < before);
    done(&app, app.regenerate_scene_image(video.id, 0, YES).unwrap());
    // The two others, at the price the first one taught.
    let after = left(&app, &video);
    let apart = one.rest.saturating_sub(after);
    assert!(
        after <= one.rest && apart < Money::from_cents(2),
        "{after:?} {one:?}"
    );
    done(&app, app.generate_scene_images(video.id, YES).unwrap());
    assert_eq!(left(&app, &video), images.rest);
}

#[test]
fn a_step_that_makes_something_again_leaves_the_rest_as_it_was() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    capped(&app, &video);
    let rest = left(&app, &video);
    assert!(!rest.is_zero());
    let again = asked(app.regenerate_scene_image(video.id, 0, ASK));
    assert_eq!(again.rest, rest);
    assert_eq!(asked(app.plan_scenes(video.id, true, ASK)).rest, rest);
}

#[test]
fn a_draft_leaves_its_final_in_the_rest_and_the_final_nothing() {
    let h = Harness::new();
    h.clips.offer_drafts(false);
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    channel_drafts(&app, &video, true);
    capped(&app, &video);

    let full = asked(app.generate_scene_clip_full(video.id, 0, ASK));
    let draft = asked(app.generate_scene_clip(video.id, 0, ASK));
    assert!(full.rest < draft.rest);
    done(&app, app.generate_scene_clip(video.id, 0, YES).unwrap());
    assert_eq!(left(&app, &video), draft.rest);
    app.accept_scene_clip(video.id, 0).unwrap();

    let last = asked(app.finish_scene_draft(video.id, 0, ASK));
    assert_eq!(last.rest, full.rest);
    done(&app, app.finish_scene_draft(video.id, 0, YES).unwrap());
    assert_eq!(left(&app, &video), last.rest);
    app.accept_scene_clip(video.id, 0).unwrap();

    // Made again, it is no part of what is left.
    let again = asked(app.generate_scene_clip_full(video.id, 0, ASK));
    assert_eq!(again.rest, last.rest);
    let all = asked(app.generate_missing_clips(video.id, ASK));
    assert!(all.rest < last.rest);
    done(&app, app.generate_missing_clips(video.id, YES).unwrap());
    assert_eq!(left(&app, &video), all.rest);
}

#[test]
fn a_retry_is_no_part_of_the_rest_either() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.planned_project(&app);
    h.images.decline("drifting away");
    let job = app.generate_scene_images(video.id, YES).unwrap();
    assert_eq!(wait_done(&app, job).state(), JobState::Failed);
    capped(&app, &video);
    let before = left(&app, &video);
    let cap = app.retry_question(job).unwrap().cap.unwrap();
    assert!(cap.rest < before, "{cap:?} {before:?}");
}

#[test]
fn the_line_says_what_the_step_adds_and_what_is_left_besides_it() {
    let h = Harness::new();
    let app = h.start();
    let video = h.narrated_project(&app);
    capped(&app, &video);
    let Err(SceneError::OverBudget(mut estimate)) = app.plan_scenes(video.id, false, ASK) else {
        panic!("it should ask");
    };
    let line = |estimate: &crate::SpendEstimate| app.cap_reached_text(estimate).unwrap();
    let cap = estimate.cap.unwrap();
    let said = line(&estimate);
    assert!(said.starts_with("This video has cost"), "{said}");
    assert!(said.contains("this step adds about $"), "{said}");
    let rest = format!(
        "Besides this step, what is left of the video usually costs about {}",
        app.money(cap.rest)
    );
    assert!(said.contains(&rest), "{said}");
    // The last thing to pay for leaves no amount to say.
    estimate.cap = Some(CapReached {
        rest: Money::ZERO,
        ..cap
    });
    let said = line(&estimate);
    assert!(said.ends_with("no other cost for the video."), "{said}");
    // Of a batch, one video's own part is said, not the batch's.
    estimate.cap = Some(CapReached {
        step: Money::from_cents(3),
        one_of_several: true,
        ..cap
    });
    let said = line(&estimate);
    assert!(said.starts_with("One of these videos"), "{said}");
    assert!(said.contains("adds about $0.03 to it"), "{said}");
}

#[test]
fn a_step_on_a_plan_does_not_ask_past_the_cap() {
    let h = Harness::new();
    let mut app = h.start();
    let video = h.narrated_project(&app);
    capped(&app, &video);
    asked(app.plan_scenes(video.id, false, ASK));

    on_the_plan(&h, &mut app);
    h.answer(plan_answer());
    done(&app, app.plan_scenes(video.id, false, ASK).unwrap());
    // What is paid for still asks.
    asked(app.generate_scene_images(video.id, ASK));

    // So does what nobody knows the price of, and it says so.
    let nameless = PlannedCall::new(Provider::Kling, CostPurpose::SceneClip, 1)
        .with_model("nameless-9")
        .with_video_seconds(5);
    let estimate = app
        .check_step_budget(
            video.id,
            std::slice::from_ref(&nameless),
            &StepMakes::default(),
            ASK,
        )
        .unwrap()
        .unwrap_err();
    assert!(estimate.is_partial());
    let line = app.cap_reached_text(&estimate).unwrap();
    assert!(line.contains("what this step adds is not known"), "{line}");

    // A job already running holds its calls to the same rule.
    let free = PlannedCall::new(Provider::Claude, CostPurpose::Script, 1);
    let free = app.cost_book.settled(&free);
    let may = |calls: &[PlannedCall]| app.cost_book.may_pay_together(calls, Some(video.id));
    assert_eq!(may(&free), Ok(()));
    let paid = crate::scenes::images_call(&crate::pictures::default_picture(), 1);
    assert!(may(&[paid]).unwrap_err().contains("spending cap"));
}
