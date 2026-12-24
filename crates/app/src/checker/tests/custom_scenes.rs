//! The writing of custom scenes on the Google AI plan, which takes no
//! pictures (#741).

use std::path::PathBuf;

use bardo_domain::ClaudeRoute;
use bardo_domain::JobFailureKind::GooglePlanCannotTake;

use super::*;

/// A checker that could not see the frames is said before the page is
/// written, and not after it was paid for.
#[test]
fn the_google_plan_never_starts_a_writing() {
    for (writer, checker) in [
        (TextProvider::Claude, TextProvider::Google),
        (TextProvider::Google, TextProvider::Claude),
    ] {
        let mut s = Scene::new();
        let (video, _) = s.h.planned_project(&s.app);
        s.set(writer, checker);
        s.app.set_scene_custom(video.id, 0, "A tide").unwrap();
        let google = s.app.claude_route.google.clone();
        google.set_first(ClaudeRoute::Plan);
        google.set_terms(true);
        google.set_program(Some(PathBuf::from(PROGRAM)));
        let before = s.asked(TextProvider::Claude);
        let id = s
            .app
            .write_custom_scenes(video.id, BudgetConsent::Ask)
            .unwrap();
        let job = wait_done(&s.app, id);
        assert_eq!(job.state(), JobState::Failed, "{writer:?}");
        assert_eq!(job.failure().unwrap().kind, GooglePlanCannotTake);
        assert_eq!(s.asked(TextProvider::Google), 0);
        assert_eq!(s.asked(TextProvider::Claude), before);
    }
}
