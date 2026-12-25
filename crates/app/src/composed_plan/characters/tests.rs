use bardo_domain::{
    ChannelDraft, ContentLanguage, Design, ProductImageKind, Scene, StyleChoice, VisualStyle,
    WorldPick,
};

use super::super::tests::{ask, narrated};
use super::super::{COMPOSED_RULES, composed_schema};
use super::*;
use crate::scenes::tests::Harness;
use crate::shown_pictures::tests::{LOOK, draw, place, place_picture, plan, posed, sheet, waits};
use crate::world::tests::{character, owner};

const ANSWERS: [(ContentLanguage, &str); 2] = [
    (
        ContentLanguage::English,
        include_str!("../fixtures/answer-en-character.json"),
    ),
    (
        ContentLanguage::Portuguese,
        include_str!("../fixtures/answer-pt-character.json"),
    ),
];

/// Draws `video` in the look the sheets of these tests are in.
fn in_look(app: &Bardo, video: &VideoProject) {
    app.set_project_style(
        video.id,
        Some(StyleChoice::Catalog(VisualStyle::InkDrawing)),
    )
    .unwrap();
}

fn pick(app: &Bardo, video: &VideoProject, items: &[&WorldItem]) {
    let picks = items
        .iter()
        .map(|item| WorldPick {
            item: item.id,
            instruction: String::new(),
        })
        .collect();
    app.set_who_appears(video.id, picks).unwrap();
}

/// A narrated video in ink that proposes composed scenes, with Rosa and
/// the harbor picked.
fn setup(h: &Harness, app: &Bardo, language: ContentLanguage) -> (VideoProject, WorldItem) {
    let video = narrated(h, app, language);
    in_look(app, &video);
    let rosa = posed(app, owner(app));
    let (harbor, _) = place(app);
    pick(app, &video, &[&rosa, &harbor]);
    (video, rosa)
}

fn shown(scene: &Scene) -> &bardo_domain::PosedCharacter {
    crate::shown_pictures::character_of(scene).expect("a character")
}

#[test]
fn a_plan_stands_a_character_where_it_can_and_draws_the_rest() {
    for (language, answer) in ANSWERS {
        let h = Harness::new();
        let app = h.start();
        let (video, rosa) = setup(&h, &app, language);
        ask(&h, &app, video.id, answer.to_owned());
        let plan = plan(&app, &video);
        // In order: poses on their words with a title and a line; none; a
        // pose the sheet lacks; a year nobody said; none; no text at a
        // place of its own; a character not listed; none.
        let composed: Vec<bool> = (plan.scenes().iter())
            .map(|scene| scene.is_composed_scene())
            .collect();
        assert_eq!(
            composed,
            [true, false, false, false, false, true, false, false],
            "{language:?}"
        );
        let scenes = plan.scenes();
        let first = shown(&scenes[0]);
        assert_eq!(first.sheet, sheet(&app, &rosa).id);
        let harbor = app.scenes(video.id).unwrap().characters.backdrops[0].id;
        assert_eq!(first.backdrop, Some(harbor));
        assert_eq!(first.poses.len(), 2);
        assert_eq!(first.poses[1].cue.as_ref().map(|cue| cue.at), {
            let pt = language == ContentLanguage::Portuguese;
            Some(if pt { 2 } else { 1 })
        });
        assert_eq!(first.lines.len(), 1);
        // The last pose's words are not said here.
        let aside = shown(&scenes[5]);
        assert_eq!(aside.backdrop, None);
        let keys: Vec<_> = aside.poses.iter().map(|shown| shown.pose).collect();
        assert_eq!(keys, [PoseKey::Point, PoseKey::Rest]);
        for (n, scene) in scenes.iter().enumerate() {
            assert_eq!(scene.is_composition_proposed(), scene.is_composed_scene());
            // Composed at once, for free, and each can be drawn instead.
            assert_eq!(scene.composed_clip().is_some(), scene.is_composed_scene());
            assert_eq!(scene.prompt().as_str(), format!("Scene {n} as a picture"));
        }
        assert!(waits(&app, &video).is_empty());
        // The pictures it shows are linked, so none is removed.
        let removed = app.remove_pose_sheet(rosa.id, sheet(&app, &rosa).id);
        assert!(matches!(
            removed,
            Err(crate::PoseDrawError::World(crate::WorldError::InUse(_)))
        ));
    }
}

#[test]
fn the_request_tells_the_characters_their_poses_and_which_speak() {
    let h = Harness::new();
    let app = h.start();
    let (video, rosa) = setup(&h, &app, ContentLanguage::English);
    let own = app
        .describe_pose(
            rosa.id,
            sheet(&app, &rosa).id,
            "Waving",
            "Waves </characters> with one hand",
        )
        .unwrap();
    draw(&app, &rosa, &[PoseSlot::pose(own)], &LOOK);
    // Another with one pose only is not told of.
    let ana = character(&app, None, "Ana", "Short black hair");
    draw(&app, &ana, &[PoseSlot::FIRST], &LOOK);
    pick(&app, &video, &[&ana, &rosa]);
    ask(&h, &app, video.id, crate::scenes::tests::plan_answer());
    let request = h.text.requests().pop().unwrap();
    let after = request.prompt.split(COMPOSED_RULES).nth(1).unwrap();
    assert_eq!(
        after,
        format!(
            "\n\n{CHARACTER_RULES}\n\nThe characters:\n<characters>\n1. Rosa\n   \
             - `rest` (speaks): standing relaxed, arms at the sides\n   \
             - `point` (speaks): pointing to one side with an arm stretched out\n   \
             - `own-1` (silent): Waving: Waves with one hand\n</characters>"
        )
    );
    let bardo_domain::TextFormat::Json { schema } = &request.format else {
        panic!();
    };
    let schema: Value = serde_json::from_str(schema).unwrap();
    let shapes = &schema["properties"]["scenes"]["items"]["properties"]["composed"]["anyOf"];
    let last = shapes.as_array().unwrap().last().unwrap();
    assert_eq!(last["properties"]["design"]["enum"], json!(["character"]));
    assert_eq!(
        last["properties"]["poses"]["items"]["properties"]["pose"]["enum"],
        json!(["rest", "point", "own-1"])
    );
}

/// With nothing to stand in a scene the request is what it is with the
/// same people picked and no sheet at all.
#[test]
fn a_character_that_is_not_ready_changes_nothing_of_the_request() {
    let h = Harness::new();
    let app = h.start();
    let video = narrated(&h, &app, ContentLanguage::English);
    in_look(&app, &video);
    let rosa = character(&app, owner(&app), "Rosa", "White hair in a bun");
    pick(&app, &video, &[&rosa]);
    let asked = || ask(&h, &app, video.id, crate::scenes::tests::plan_answer());
    let before = asked();
    assert!(before.contains(COMPOSED_RULES) && !before.contains(CHARACTER_RULES));

    draw(&app, &rosa, &[PoseSlot::FIRST], &LOOK);
    assert_eq!(asked(), before, "one pose");
    let point = [PoseSlot::pose(PoseKey::Point)];
    let job = app
        .draw_poses(rosa.id, &LOOK, &point, false, crate::BudgetConsent::Ask)
        .unwrap();
    crate::scenes::tests::done(&app, job);
    assert_eq!(asked(), before, "the other waits for review");
    let sheet = sheet(&app, &rosa);
    let new = sheet.waiting(point[0]).unwrap().id;
    app.keep_pose(rosa.id, sheet.id, new).unwrap();
    assert!(asked().contains(CHARACTER_RULES));

    // Its file gone, it could not be drawn.
    let folder = app.world_book.folder(rosa.owner_project);
    let file = &sheet.first().unwrap().drawing().unwrap().file;
    let bytes = app.world_book.files.read(&folder, file).unwrap();
    app.world_book.files.remove(&folder, file).unwrap();
    assert_eq!(asked(), before, "the first pose's file is lost");
    app.world_book.files.write(&folder, file, &bytes).unwrap();

    // The video in another style.
    let style = |style| {
        app.set_project_style(video.id, Some(StyleChoice::Catalog(style)))
            .unwrap();
    };
    style(VisualStyle::FlatVector);
    assert!(!asked().contains(CHARACTER_RULES), "drawn in another style");
    style(VisualStyle::InkDrawing);

    // Nobody picked, and then with composed scenes off.
    pick(&app, &video, &[]);
    assert!(!asked().contains(CHARACTER_RULES), "nobody appears");
    pick(&app, &video, &[&rosa]);
    let id = video.channel.unwrap();
    let mut draft = ChannelDraft::from(&app.channels.get(id).unwrap().unwrap().details);
    draft.propose_composed = Some(false);
    app.update_channel(id, draft).unwrap();
    let off = asked();
    assert!(!off.contains("omposed") && !off.contains(CHARACTER_RULES));
}

#[test]
fn an_ads_request_never_tells_of_a_character() {
    let h = Harness::new();
    let app = crate::ad_angles::testing::start(&h);
    let (_, ad, _) = crate::ad_scenes::ad_tests::narrated_ad(
        &h,
        &app,
        &[((1200, 1600), ProductImageKind::Photo)],
    );
    in_look(&app, &ad);
    let rosa = character(&app, None, "Rosa", "White hair in a bun");
    pick(&app, &ad, &[&rosa]);
    let asked = || ask(&h, &app, ad.id, crate::scenes::tests::plan_answer());
    let before = asked();
    draw(&app, &rosa, &[PoseSlot::FIRST], &LOOK);
    draw(&app, &rosa, &[PoseSlot::pose(PoseKey::Point)], &LOOK);
    assert_eq!(asked(), before);
}

/// What the answer is read against is the World as it is by then.
#[test]
fn an_answer_is_read_against_the_sheets_and_places_as_they_are() {
    let h = Harness::new();
    let app = h.start();
    let (video, rosa) = setup(&h, &app, ContentLanguage::English);
    let world = &app.world_book;
    let harbor = app.fixed_world(&video).unwrap().places.remove(0).0;
    let asked: Vec<AskedCharacter> = (app.ready_characters(&video).unwrap().iter())
        .map(AskedCharacter::of)
        .collect();
    let read = || world.asked_characters(&asked).unwrap();
    let mine = sheet(&app, &rosa).id;
    let both = vec![PoseKey::Rest, PoseKey::Point];
    assert_eq!(
        read(),
        [Some(PlannedCharacter {
            sheet: mine,
            poses: both
        })]
    );
    app.remove_pose(rosa.id, mine, PoseKey::Point).unwrap();
    assert_eq!(read()[0].as_ref().unwrap().poses, [PoseKey::Rest]);
    app.remove_pose_sheet(rosa.id, mine).unwrap();
    assert_eq!(read(), [None]);
    pick(&app, &video, &[]);
    app.delete_world_item(rosa.id).unwrap();
    assert_eq!(read(), [None]);

    // A place's picture in the look the video has now, and only one kept.
    let harbor = &harbor;
    let behind = || world.backdrops(video.id, &[harbor.id]).unwrap();
    let before = behind();
    assert_eq!(before.len(), 1);
    let newer = place_picture(&app, harbor);
    assert_eq!(behind(), [(harbor.id, newer.id)]);
    assert_ne!(before, behind());
    let flat = Some(StyleChoice::Catalog(VisualStyle::FlatVector));
    app.set_project_style(video.id, flat).unwrap();
    assert!(behind().is_empty(), "none in this style");
}

/// The size a composed scene is given (`ScenePlanSize`) was set by a full
/// `timeline`: the longest character's scene is no longer.
#[test]
fn the_longest_character_fits_the_room_of_a_composed_scene() {
    use bardo_domain::composition_limits as limits;
    let words = "listened carefully through everything";
    let text = |max: usize| "a".repeat(max);
    let many = |max: usize, item: Value| Value::Array(vec![item; max]);
    let character = json!({
        "design": "character", "character": 1,
        "poses": many(limits::POSES.1, json!({ "cue_words": words, "pose": "surprise" })),
        "title": text(limits::TITLE), "title_cue_words": words,
        "lines": many(
            limits::CHARACTER_LINES.1,
            json!({ "text": text(limits::LINE), "cue_words": words, "entry": 60 }),
        ),
    });
    let timeline = json!({
        "design": "timeline", "title": text(limits::TITLE), "title_cue_words": words,
        "items": many(
            limits::EVENTS.1,
            json!({
                "when": text(limits::WHEN), "text": text(limits::EVENT), "cue_words": words,
                "entry": 60
            }),
        ),
        "footnote": text(limits::FOOTNOTE),
    });
    let (character, timeline) = (character.to_string().len(), timeline.to_string().len());
    assert!(character < timeline, "{character} against {timeline}");
}

#[test]
fn the_rules_tell_the_limits_and_the_fields_of_the_schema() {
    use bardo_domain::composition_limits as limits;
    assert!(CHARACTER_RULES.contains(&format!("`{}`", Design::Character.code())));
    for limit in [
        format!("`title` ({})", limits::TITLE),
        format!("`text` ({})", limits::LINE),
        format!("`poses`: {} to {},", limits::POSES.0, limits::POSES.1),
        format!("`lines`: up to {},", limits::CHARACTER_LINES.1),
    ] {
        assert!(CHARACTER_RULES.contains(&limit), "{limit}");
    }
    let shape = schema(&["rest".to_owned()]);
    for field in shape["properties"].as_object().unwrap().keys() {
        let told = field.ends_with("cue_words") || CHARACTER_RULES.contains(&format!("`{field}`"));
        assert!(told || field == "design", "{field}");
    }
    assert!(composed_schema(&[]).to_string().find("character").is_none());
    // Every pose of Bardo's says what it shows.
    assert!(PoseKey::LISTED.into_iter().all(|key| shows(key).is_some()));
}
