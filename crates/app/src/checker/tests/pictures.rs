//! The check of the scenes' pictures on the Google AI plan, which takes no
//! pictures (#791).

use std::path::PathBuf;

use bardo_domain::JobFailureKind::GooglePlanCannotTake;
use bardo_domain::{ClaudeRoute, ClaudeRouteSwitches, Money};

use super::*;

#[test]
fn the_google_plan_refuses_the_pictures_before_anything_is_sent() {
    let mut s = Scene::new();
    s.set(TextProvider::Claude, TextProvider::Google);
    let (video, _) = s.h.drawn_project(&s.app);
    let google = s.app.claude_route.google.clone();
    google.set_first(ClaudeRoute::Plan);
    google.set_terms(true);
    google.set_program(Some(PathBuf::from(PROGRAM)));
    let read = || {
        let id = s.app.review_pictures(video.id, BudgetConsent::Ask).unwrap();
        wait_done(&s.app, id)
    };
    let job = read();
    assert_eq!(job.state(), JobState::Failed);
    assert_eq!(job.failure().unwrap().kind, GooglePlanCannotTake);
    assert_eq!(s.asked(TextProvider::Google), 0);
    // This job may go to the key, priced.
    let offer = s.app.claude_route_offer(&job).unwrap();
    assert_eq!(offer.other, Some(ClaudeRoute::ApiKey));
    assert!(offer.price.unwrap() > Money::ZERO);

    google.set_switches(ClaudeRouteSwitches {
        to_plan: false,
        to_key: true,
    });
    assert_eq!(read().state(), JobState::Done);
    assert_eq!(s.google.review_requests().len(), 1);
    assert_eq!(s.app.scenes(video.id).unwrap().reviews.unread(), 0);
}
