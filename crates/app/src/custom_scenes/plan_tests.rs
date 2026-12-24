//! Custom scenes in the plan's request and in its answer.

use bardo_domain::{ChannelDraft, CustomState, TextFormat, TextRequest, VideoProjectId};
use serde_json::{Value, json};

use super::plan::CUSTOM_RULES;
use crate::scenes::tests::{Harness, done, plan_answer};
use crate::{Bardo, BudgetConsent};

fn propose(app: &Bardo, on: bool) {
    for channel in app.channels().unwrap() {
        let mut draft = ChannelDraft::from(&channel.details);
        draft.propose_custom = Some(on);
        app.update_channel(channel.id, draft).unwrap();
    }
}

fn plan(h: &Harness, app: &Bardo, video: VideoProjectId, answer: String) -> TextRequest {
    h.answer(answer);
    done(
        app,
        app.plan_scenes(video, true, BudgetConsent::Ask).unwrap(),
    );
    h.text.requests().pop().unwrap()
}

fn schema(request: &TextRequest) -> Value {
    let TextFormat::Json { schema } = &request.format else {
        panic!("the plan is asked for as JSON");
    };
    serde_json::from_str(schema).unwrap()
}

#[test]
fn a_plan_asks_for_them_only_with_the_setting_on_and_a_browser_that_films() {
    let h = Harness::new();
    let app = h.start();
    let video = h.narrated_project(&app);
    let off = plan(&h, &app, video.id, plan_answer());

    // On, with no browser known to film: byte for byte the same.
    propose(&app, true);
    assert_eq!(plan(&h, &app, video.id, plan_answer()), off);

    app.custom.room.test_all(&());
    let on = plan(&h, &app, video.id, plan_answer());
    assert_eq!(on.instructions, off.instructions);
    let text = format!("{}\n\n{CUSTOM_RULES}", off.prompt.trim_end());
    assert_eq!(on.prompt, text);
    let scene = &schema(&on)["properties"]["scenes"]["items"];
    assert!(scene["properties"]["custom"].is_object());
    assert!(
        scene["required"]
            .as_array()
            .unwrap()
            .contains(&json!("custom"))
    );
    assert!(on.answer_tokens > off.answer_tokens);

    // A browser that no longer films takes them away again.
    *h.filmer.no_browser.lock().unwrap() = true;
    app.custom.room.test_all(&());
    assert_eq!(plan(&h, &app, video.id, plan_answer()), off);
    propose(&app, false);
    assert_eq!(plan(&h, &app, video.id, plan_answer()), off);
}

#[test]
fn an_ad_is_never_asked_for_them() {
    let h = Harness::new();
    let app = crate::ad_angles::testing::start(&h);
    let photo = (1200, 1600);
    let (_, ad, _) = crate::ad_scenes::ad_tests::narrated_ad(
        &h,
        &app,
        &[(photo, bardo_domain::ProductImageKind::Photo)],
    );
    let off = plan(&h, &app, ad.id, plan_answer());
    propose(&app, true);
    app.custom.room.test_all(&());
    assert_eq!(plan(&h, &app, ad.id, plan_answer()), off);
}

/// What it proposes waits to be written, with nothing spent on it.
#[test]
fn a_proposed_scene_waits_to_be_written() {
    let h = Harness::new();
    let app = h.start();
    let video = h.narrated_project(&app);
    propose(&app, true);
    app.custom.room.test_all(&());
    let mut answer: Value = serde_json::from_str(&plan_answer()).unwrap();
    answer["scenes"][1]["custom"] = json!({"subject": "The probe grows small."});
    // One with nothing to show is drawn.
    answer["scenes"][2]["custom"] = json!({"subject": " "});
    let asked = h.text.requests().len();
    plan(&h, &app, video.id, answer.to_string());
    assert_eq!(h.text.requests().len(), asked + 1);

    let view = app.scenes(video.id).unwrap();
    let plan = view.plan.as_ref().unwrap();
    let custom: Vec<bool> = (plan.scenes().iter())
        .map(|scene| scene.is_custom_scene())
        .collect();
    assert_eq!(custom, [false, true, false]);
    assert_eq!(view.custom.scene(1).unwrap().state, CustomState::ToWrite);
    assert_eq!(view.missing_images(), 2);
    assert!(view.custom.estimate.is_some());
    // Its prompt is there to draw it instead.
    assert!(plan.scenes()[1].prompt().as_str().contains("drifting away"));
    assert_eq!(plan.paid_custom_scenes(), 0);
}
