use bardo_domain::{Design, PoseSheetId, ShownPose, StyleChoice, VisualStyle};

use super::*;
use crate::composed_scenes::tests::settle;
use crate::scenes::tests::Harness;
use crate::shown_pictures::tests::{
    LOOK, Setup, clip, draw, place, place_picture, place_picture_in, plan, posed, scene_of, setup,
    sheet, show, waits,
};
use crate::world::tests::{character, owner};
use crate::{ComposedDraft, FormProblem};

const OTHER: Look = Look::Style(VisualStyle::FlatVector);

fn choices(app: &Bardo, video: &VideoProject) -> CharacterChoices {
    app.scenes(video.id).unwrap().characters
}

fn names(choices: &CharacterChoices) -> Vec<&str> {
    (choices.characters.iter())
        .map(|choice| choice.item.name())
        .collect()
}

/// Only characters with a pose in use, those of *Who appears* first; the
/// one to draw is the first with none.
#[test]
fn characters_with_a_pose_are_offered_those_who_appear_first() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    let nobody = choices(&app, &video);
    assert!(nobody.characters.is_empty());
    assert_eq!(nobody.to_draw, None, "the World has no character yet");

    let blank = character(&app, owner(&app), "Ana", "Short black hair, a blue coat");
    let none = choices(&app, &video);
    assert!(none.characters.is_empty());
    assert_eq!(none.to_draw.as_ref().map(|item| item.id), Some(blank.id));

    let rosa = posed(&app, owner(&app));
    let world = character(&app, None, "Bento", "A bald man with a red beard");
    draw(&app, &world, &[PoseSlot::FIRST], &LOOK);
    assert_eq!(names(&choices(&app, &video)), ["Rosa", "Bento"]);

    let pick = bardo_domain::WorldPick {
        item: world.id,
        instruction: String::new(),
    };
    app.set_who_appears(video.id, vec![pick]).unwrap();
    let picked = choices(&app, &video);
    assert_eq!(names(&picked), ["Bento", "Rosa"]);
    assert!(picked.characters[0].picked && !picked.characters[1].picked);

    // An archived one is offered only where a scene shows it already.
    app.archive_world_item(rosa.id, true).unwrap();
    assert_eq!(names(&choices(&app, &video)), ["Bento"]);
    show(&app, &video, 0, scene_of(&sheet(&app, &rosa), None));
    assert_eq!(names(&choices(&app, &video)), ["Bento", "Rosa"]);
}

#[test]
fn a_sheet_offers_the_poses_in_use_and_says_which_speak() {
    let Setup {
        h: _h,
        app,
        video,
        rosa,
    } = setup();
    // One that waits for review is not offered.
    app.draw_poses(
        rosa.id,
        &LOOK,
        &[PoseSlot::pose(PoseKey::Think)],
        false,
        crate::BudgetConsent::Ask,
    )
    .unwrap();
    settle(&app);
    draw_other_pose_without_mouth(&app, &rosa);
    let choices = choices(&app, &video);
    let sheet = &choices.characters[0].sheets[0];
    let poses: Vec<_> = (sheet.poses.iter())
        .map(|pose| (pose.key, pose.speaks))
        .collect();
    assert_eq!(poses[0], (PoseKey::Rest, true));
    assert!(poses.contains(&(PoseKey::Point, true)));
    assert!(poses.contains(&(PoseKey::Doubt, false)));
}

/// The pose in doubt, kept, with no mouth; one that waits keeps waiting.
fn draw_other_pose_without_mouth(app: &Bardo, rosa: &WorldItem) {
    let slot = PoseSlot::pose(PoseKey::Doubt);
    let job = app
        .draw_poses(rosa.id, &LOOK, &[slot], false, crate::BudgetConsent::Ask)
        .unwrap();
    crate::scenes::tests::done(app, job);
    let sheet = sheet(app, rosa);
    let new = sheet.waiting(slot).unwrap().id;
    app.keep_pose(rosa.id, sheet.id, new).unwrap();
}

/// A change of style leaves the scene as it is and says so; the sheet in
/// the new one takes over by the poses' keys.
#[test]
fn a_sheet_in_another_style_is_marked_and_changed_by_its_poses() {
    let Setup {
        h: _h,
        app,
        video,
        rosa,
    } = setup();
    let old = sheet(&app, &rosa);
    show(&app, &video, 0, scene_of(&old, None));
    draw(&app, &rosa, &[PoseSlot::FIRST], &OTHER);
    let before = clip(&app, &video, 0);
    app.set_project_style(
        video.id,
        Some(StyleChoice::Catalog(VisualStyle::FlatVector)),
    )
    .unwrap();
    settle(&app);
    assert_eq!(clip(&app, &video, 0), before, "nothing changes by itself");

    let choices = choices(&app, &video);
    assert_eq!(choices.look, Some(OTHER));
    let sheets = &choices.characters[0].sheets;
    let flags: Vec<_> = sheets.iter().map(|sheet| sheet.in_look).collect();
    assert_eq!(flags, [true, false], "the video's look first");
    let mut draft = CharacterDraft::default();
    choices.pick_first(&mut draft);
    assert_eq!(draft.sheet, Some(sheets[0].id()));

    let mut draft = CharacterDraft {
        sheet: Some(old.id),
        poses: vec![
            ShownPose {
                pose: PoseKey::Rest,
                cue: None,
            },
            ShownPose {
                pose: PoseKey::Point,
                cue: None,
            },
        ],
        ..CharacterDraft::default()
    };
    choices.pick_first(&mut draft);
    assert_eq!(draft.sheet, Some(old.id), "one picked stays");
    choices.turn_to(&mut draft, sheets[0].id());
    assert_eq!(draft.sheet, Some(sheets[0].id()));
    assert_eq!(draft.poses[1].pose, PoseKey::Point);
    assert_eq!(sheets[0].pose(PoseKey::Point), None, "marked on the form");
    choices.turn_to(&mut draft, PoseSheetId::new());
    assert_eq!(
        draft.sheet,
        Some(sheets[0].id()),
        "an unknown one is no way"
    );
}

/// Each sheet numbers the user's own poses, so they are matched by name.
#[test]
fn an_own_pose_is_found_in_another_sheet_by_its_name() {
    let Setup {
        h: _h,
        app,
        video,
        rosa,
    } = setup();
    let other = {
        draw(&app, &rosa, &[PoseSlot::FIRST], &OTHER);
        let sheets = app.pose_sheets(rosa.id).unwrap();
        sheets
            .into_iter()
            .find(|sheet| sheet.look == OTHER)
            .unwrap()
    };
    let first = sheet_in(&app, &rosa, &LOOK);
    let gesture = "The right hand raised, waving";
    let waves = app
        .describe_pose(rosa.id, first.id, "Waving", gesture)
        .unwrap();
    let bows = app
        .describe_pose(rosa.id, first.id, "Bowing", "Bent forward")
        .unwrap();
    draw(
        &app,
        &rosa,
        &[PoseSlot::pose(waves), PoseSlot::pose(bows)],
        &LOOK,
    );
    app.describe_pose(rosa.id, other.id, "Sitting", "On a stool")
        .unwrap();
    let there = app
        .describe_pose(rosa.id, other.id, "Waving", gesture)
        .unwrap();
    assert_ne!(there, waves);
    draw(&app, &rosa, &[PoseSlot::pose(there)], &OTHER);

    let choices = choices(&app, &video);
    let shown = |pose| ShownPose { pose, cue: None };
    let mut draft = CharacterDraft {
        sheet: Some(first.id),
        poses: vec![shown(waves), shown(bows), shown(PoseKey::Point)],
        ..CharacterDraft::default()
    };
    choices.turn_to(&mut draft, other.id);
    let poses: Vec<_> = draft.poses.iter().map(|shown| shown.pose).collect();
    assert_eq!(poses, [there, PoseKey::Rest, PoseKey::Point]);
}

fn sheet_in(app: &Bardo, rosa: &WorldItem, look: &Look) -> PoseSheet {
    let sheets = app.pose_sheets(rosa.id).unwrap();
    sheets
        .into_iter()
        .find(|sheet| sheet.look == *look)
        .unwrap()
}

#[test]
fn a_places_pictures_stand_behind_and_a_newer_one_is_offered() {
    let Setup {
        h: _h,
        app,
        video,
        rosa,
    } = setup();
    let (harbor, picture) = place(&app);
    let offered = choices(&app, &video).backdrops;
    assert_eq!(offered.len(), 1);
    assert_eq!(offered[0].id, picture.id);
    assert_eq!(offered[0].name, "The harbor");
    assert!(offered[0].path.ends_with(&picture.file));

    show(
        &app,
        &video,
        0,
        scene_of(&sheet(&app, &rosa), Some(&picture)),
    );
    assert!(choices(&app, &video).replaced.is_empty());
    // One in another style stands beside it, and is no newer one of it,
    // even when the video turns to that style.
    let other = VisualStyle::FlatVector;
    let beside = place_picture_in(&app, &harbor, Look::Style(other));
    app.set_project_style(video.id, Some(StyleChoice::Catalog(other)))
        .unwrap();
    let both = choices(&app, &video);
    assert!(both.replaced.is_empty());
    assert_eq!(both.backdrops[0].id, beside.id, "the video's style first");
    let newer = place_picture(&app, &harbor);
    let after = choices(&app, &video);
    assert_eq!(after.replaced, vec![(picture.id, Some(newer.id))]);
}

/// The acceptance of #826: the scene's drawing and its clip are there when
/// it turns back.
#[test]
fn a_scene_turned_to_a_character_and_back_keeps_its_drawing_and_clip() {
    let Setup {
        h,
        app,
        video,
        rosa,
    } = setup();
    let paid = h.images.requests.lock().unwrap().len();
    let before = plan(&app, &video).scenes()[2].clone();
    let mut draft = ComposedDraft::new(Design::Character);
    choices(&app, &video).pick_first(&mut draft.character);
    app.save_composition(video.id, 2, draft.to_composition().unwrap())
        .unwrap();
    settle(&app);
    let composed = clip(&app, &video, 2);
    assert!(waits(&app, &video).is_empty());

    app.set_scene_drawn(video.id, 2).unwrap();
    let back = plan(&app, &video).scenes()[2].clone();
    assert!(!back.is_composed_scene());
    assert_eq!(back.image(), before.image());
    assert_eq!(back.clip(), before.clip());
    app.turn_composed(video.id, 2).unwrap();
    settle(&app);
    assert_eq!(clip(&app, &video, 2), composed);
    assert_eq!(h.images.requests.lock().unwrap().len(), paid, "all free");
    let _ = rosa;
}

/// In an ad, loose or not, the design is offered by hand like the others.
#[test]
fn an_ad_shows_a_character_by_hand() {
    use crate::ad_scenes::ad_tests as ads;
    for loose in [false, true] {
        let h = Harness::new();
        let app = crate::ad_angles::testing::start(&h);
        let images = &ads::A_SCREEN_AND_A_PHOTO;
        let (_, video, _) = match loose {
            true => ads::narrated_loose_ad(&h, &app, images),
            false => ads::narrated_ad(&h, &app, images),
        };
        ads::plan_with(&h, &app, &video, ads::usual());
        let rosa = character(&app, None, "Rosa", "White hair in a bun");
        draw(&app, &rosa, &[PoseSlot::FIRST], &LOOK);
        let mut draft = ComposedDraft::new(Design::Character);
        assert_eq!(draft.errors().form, Some(FormProblem::NoCharacter));
        choices(&app, &video).pick_first(&mut draft.character);
        app.save_composition(video.id, 0, draft.to_composition().unwrap())
            .unwrap();
        settle(&app);
        assert!(plan(&app, &video).scenes()[0].is_composed_scene());
        assert!(!clip(&app, &video, 0).is_empty(), "loose: {loose}");
    }
}
