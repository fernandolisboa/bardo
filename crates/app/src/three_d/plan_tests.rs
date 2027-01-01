//! Relief maps in the plan's request and in its answer.

use bardo_domain::{ChannelDraft, TextFormat, TextRequest, ThreeDState, VideoProjectId};
use serde_json::{Value, json};

use super::plan::MAP_RULES;
use super::tests::pass;
use crate::scenes::tests::{Harness, done, plan_answer};
use crate::{Bardo, BudgetConsent};

fn propose(app: &Bardo, on: bool) {
    for channel in app.channels().unwrap() {
        let mut draft = ChannelDraft::from(&channel.details);
        draft.propose_maps = Some(on);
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

#[test]
fn a_plan_asks_for_maps_only_with_the_setting_on_and_a_blender_that_passed() {
    let h = Harness::new();
    let app = h.start();
    let video = h.narrated_project(&app);
    let off = plan(&h, &app, video.id, plan_answer());

    // On, with no Blender that passed: byte for byte the same.
    propose(&app, true);
    assert_eq!(plan(&h, &app, video.id, plan_answer()), off);

    pass(&h, &app);
    let on = plan(&h, &app, video.id, plan_answer());
    assert_eq!(on.instructions, off.instructions);
    let text = format!("{}\n\n{MAP_RULES}", off.prompt.trim_end());
    assert_eq!(on.prompt, text);
    let TextFormat::Json { schema } = &on.format else {
        panic!("the plan is asked for as JSON");
    };
    let schema: Value = serde_json::from_str(schema).unwrap();
    let scene = &schema["properties"]["scenes"]["items"];
    assert!(scene["properties"]["map"].is_object());
    assert!(
        (scene["required"].as_array().unwrap()).contains(&json!("map")),
        "every field is required"
    );
    assert!(on.answer_tokens > off.answer_tokens);

    propose(&app, false);
    assert_eq!(plan(&h, &app, video.id, plan_answer()), off);
}

#[test]
fn an_ad_is_never_asked_for_maps() {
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
    pass(&h, &app);
    assert_eq!(plan(&h, &app, ad.id, plan_answer()), off);
}

/// A model names a place; where it is comes from Bardo's own list.
#[test]
fn a_proposed_map_waits_to_be_set_up_and_a_place_nobody_knows_is_drawn() {
    let h = Harness::new();
    let app = h.start();
    let video = h.narrated_project(&app);
    propose(&app, true);
    pass(&h, &app);
    let map = |centre: &str, country: &str| {
        json!({
            "centre": centre, "country": country, "width_km": 9_000,
            "subject": "Where the probe left from.",
        })
    };
    let mut answer: Value = serde_json::from_str(&plan_answer()).unwrap();
    answer["scenes"][0]["map"] = map("Lisbon", "Portugal");
    answer["scenes"][2]["map"] = map("Atlantis City of Gold", "Nowhere");
    plan(&h, &app, video.id, answer.to_string());

    let view = app.scenes(video.id).unwrap();
    let plan = view.plan.as_ref().unwrap();
    let maps: Vec<bool> = (plan.scenes().iter())
        .map(|scene| scene.is_three_d_scene())
        .collect();
    assert_eq!(maps, [true, false, false]);
    assert_eq!(view.three_d.scene(0).unwrap().state, ThreeDState::ToSetUp);
    let scene = plan.scenes()[0].three_d_scene().unwrap();
    let proposed = scene.map().unwrap();
    assert_eq!(proposed.width_km, 1_500, "no wider than a map goes");
    assert!((proposed.centre.at.latitude() - 38.7).abs() < 0.3);
    assert_eq!(scene.subject(), Some("Where the probe left from."));
    // Nothing was fetched and nothing drawn.
    assert!(h.tiles.asked.lock().unwrap().is_empty());
    assert!(h.blender.asked.lock().unwrap().is_empty());
    // Its prompt is there to draw it instead.
    assert!(plan.scenes()[0].prompt().as_str().contains("launch pad"));
}
