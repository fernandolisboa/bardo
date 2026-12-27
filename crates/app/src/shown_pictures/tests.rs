use std::time::{Duration, SystemTime};

use bardo_domain::{
    Composition, Look, Mouth, Network, PoseKey, PoseSheet, PoseSlot, ReferencePicture, ScenePlan,
    ScenePlanRepository, VideoProject, VisualStyle, WorldItem, WorldItemDraft, WorldKind,
};

use super::*;
use crate::BudgetConsent;
use crate::composed_scenes::tests::settle;
use crate::pose_sheets::PoseDrawError;
use crate::scenes::tests::{Harness, done};
use crate::world::WorldError;
use crate::world::tests::{character, owner};

pub(crate) const LOOK: Look = Look::Style(VisualStyle::InkDrawing);

/// A video whose scenes are drawn, and a character with its first pose,
/// the pose that points and the wide mouth of both, all kept.
pub(crate) struct Setup {
    pub h: Harness,
    pub app: Bardo,
    pub video: VideoProject,
    pub rosa: WorldItem,
}

pub(crate) fn setup() -> Setup {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    let rosa = posed(&app, owner(&app));
    Setup {
        h,
        app,
        video,
        rosa,
    }
}

pub(crate) fn posed(app: &Bardo, owner: Option<ProjectId>) -> WorldItem {
    let rosa = character(app, owner, "Rosa", "White hair in a bun, green shawl");
    draw(app, &rosa, &[PoseSlot::FIRST], &LOOK);
    draw(app, &rosa, &[PoseSlot::pose(PoseKey::Point)], &LOOK);
    let mouths = [PoseKey::Rest, PoseKey::Point].map(|pose| PoseSlot::mouth(pose, Mouth::Wide));
    draw(app, &rosa, &mouths, &LOOK);
    rosa
}

/// Draws `slots`, over what is kept, and keeps them.
pub(crate) fn draw(app: &Bardo, rosa: &WorldItem, slots: &[PoseSlot], look: &Look) {
    let job = app
        .draw_poses(rosa.id, look, slots, true, BudgetConsent::Ask)
        .unwrap();
    done(app, job);
    for sheet in app.pose_sheets(rosa.id).unwrap() {
        for picture in sheet.pictures.iter().filter(|picture| picture.is_waiting()) {
            app.keep_pose(rosa.id, sheet.id, picture.id).unwrap();
        }
    }
    settle(app);
}

pub(crate) fn sheet(app: &Bardo, rosa: &WorldItem) -> PoseSheet {
    app.pose_sheets(rosa.id).unwrap().remove(0)
}

/// The character of `sheet` at rest beside a title.
pub(crate) fn scene_of(sheet: &PoseSheet, backdrop: Option<&ReferencePicture>) -> Composition {
    let mut value = serde_json::json!({
        "format": 2,
        "design": "character",
        "sheet": sheet.id.to_string(),
        "poses": [{ "pose": "rest" }],
        "title": "Why the signal fades",
    });
    if let Some(backdrop) = backdrop {
        value["backdrop"] = backdrop.id.to_string().into();
    }
    Composition::read(&value.to_string()).unwrap()
}

pub(crate) fn plan(app: &Bardo, video: &VideoProject) -> ScenePlan {
    app.scene_plans.scene_plan(video.id).unwrap().unwrap()
}

/// Makes scene `index` of `video` this composition, and composes it.
pub(crate) fn show(app: &Bardo, video: &VideoProject, index: usize, composition: Composition) {
    let mut plan = plan(app, video);
    plan.set_scene_composed(index, Some(composition), SystemTime::now())
        .unwrap();
    app.scene_plans.save_scene_plan(&plan).unwrap();
    done(app, app.compose_waiting(video.id).unwrap().unwrap());
}

/// Gives scene 0 of `video` another title and tries to compose it.
fn retitle(app: &Bardo, video: &VideoProject, rosa: &WorldItem) {
    let mut scenes = plan(app, video);
    let mut value: serde_json::Value =
        serde_json::from_str(&scene_of(&sheet(app, rosa), None).to_json()).unwrap();
    value["title"] = "Far away".into();
    let composition = Composition::read(&value.to_string()).unwrap();
    scenes
        .set_scene_composed(0, Some(composition), SystemTime::now())
        .unwrap();
    app.scene_plans.save_scene_plan(&scenes).unwrap();
    let job = app.compose_waiting(video.id).unwrap().unwrap();
    crate::scenes::tests::wait_done(app, job);
}

pub(crate) fn clip(app: &Bardo, video: &VideoProject, index: usize) -> String {
    plan(app, video).scenes()[index]
        .composed_clip()
        .expect("a clip")
        .fingerprint
        .clone()
}

pub(crate) fn waits(app: &Bardo, video: &VideoProject) -> Vec<usize> {
    app.scenes(video.id).unwrap().to_compose
}

/// The file of `slot`'s kept picture.
fn kept(app: &Bardo, rosa: &WorldItem, slot: PoseSlot) -> String {
    let sheet = sheet(app, rosa);
    let picture = sheet
        .pictures
        .iter()
        .find(|picture| picture.slot == slot && picture.is_kept())
        .unwrap();
    picture.drawing().unwrap().file.clone()
}

fn on_disk(app: &Bardo, item: &WorldItem, file: &str) -> bool {
    let folder = app.world_book.folder(item.owner_project);
    app.world_book.files.read(&folder, file).is_ok()
}

fn in_use<E: Into<PoseDrawError>>(refused: Result<(), E>) -> Vec<String> {
    match refused.map_err(Into::into) {
        Err(PoseDrawError::World(WorldError::InUse(videos))) => videos,
        other => panic!("{other:?}"),
    }
}

/// A place with a kept picture.
pub(crate) fn place(app: &Bardo) -> (WorldItem, ReferencePicture) {
    let place = app
        .create_world_item(
            owner(app),
            WorldKind::Place,
            WorldItemDraft {
                name: "The harbor".into(),
                appearance: "A stone harbor at dusk".into(),
                ..WorldItemDraft::default()
            },
        )
        .unwrap();
    let picture = place_picture(app, &place);
    (place, picture)
}

pub(crate) fn place_picture(app: &Bardo, place: &WorldItem) -> ReferencePicture {
    place_picture_in(app, place, LOOK)
}

pub(crate) fn place_picture_in(app: &Bardo, place: &WorldItem, look: Look) -> ReferencePicture {
    let job = app
        .draw_world_picture(place.id, look, BudgetConsent::Ask)
        .unwrap();
    done(app, job);
    let picture = app
        .world_book
        .world
        .pictures(place.id)
        .unwrap()
        .into_iter()
        .find(|picture| !picture.kept)
        .unwrap();
    app.keep_world_picture(place.id, picture.id).unwrap();
    picture
}

#[test]
fn a_character_is_drawn_into_a_clip_and_a_new_pose_draws_it_again() {
    let Setup {
        h,
        app,
        video,
        rosa,
    } = setup();
    let asked = h.images.figures().len();
    show(&app, &video, 0, scene_of(&sheet(&app, &rosa), None));
    assert_eq!(h.images.figures().len(), asked, "composing is free");
    assert!(waits(&app, &video).is_empty());
    let first = clip(&app, &video, 0);
    let card = (app.world(rosa.owner_project, false).unwrap())
        .into_iter()
        .find(|card| card.character.id == rosa.id)
        .unwrap();
    assert!(card.uses.iter().any(|used| used.video == video.id));
    let old = kept(&app, &rosa, PoseSlot::FIRST);

    // A pose the scene does not show changes nothing.
    draw(&app, &rosa, &[PoseSlot::pose(PoseKey::Point)], &LOOK);
    assert_eq!(clip(&app, &video, 0), first);
    // One that waits for review neither.
    let job = app
        .draw_poses(rosa.id, &LOOK, &[PoseSlot::FIRST], true, BudgetConsent::Ask)
        .unwrap();
    done(&app, job);
    assert!(waits(&app, &video).is_empty());

    let sheet = sheet(&app, &rosa);
    let waiting = sheet.pictures.iter().find(|p| p.is_waiting()).unwrap();
    app.keep_pose(rosa.id, sheet.id, waiting.id).unwrap();
    settle(&app);
    assert!(waits(&app, &video).is_empty(), "composed by itself");
    assert_ne!(clip(&app, &video, 0), first);
    assert!(!on_disk(&app, &rosa, &old), "nothing shows it any more");
}

#[test]
fn a_video_that_went_out_shows_the_same_after_its_pose_is_replaced() {
    let Setup {
        h: _h,
        app,
        video,
        rosa,
    } = setup();
    show(&app, &video, 0, scene_of(&sheet(&app, &rosa), None));
    let out = clip(&app, &video, 0);
    app.keep_graphics(
        video.id,
        app.composed_graphics(&video).unwrap(),
        &app.shown_now(video.id).unwrap(),
    );
    let old = kept(&app, &rosa, PoseSlot::FIRST);
    draw(&app, &rosa, &[PoseSlot::FIRST], &LOOK);
    assert_eq!(clip(&app, &video, 0), out, "what went out stays");
    assert!(waits(&app, &video).is_empty());
    assert!(on_disk(&app, &rosa, &old));
    let view = app.video_graphics_view(video.id).unwrap();
    assert_eq!(view.composed_again, 1, "its picture differs by now");

    app.follow_graphics_again(video.id).unwrap();
    settle(&app);
    assert_ne!(clip(&app, &video, 0), out);
    assert!(!on_disk(&app, &rosa, &old), "let go with the last link");
    assert_eq!(app.video_graphics_view(video.id).unwrap().composed_again, 0);
}

#[test]
fn a_video_pinned_before_it_had_a_character_keeps_its_pictures_when_it_goes_out_again() {
    let Setup {
        h: _h,
        app,
        video,
        rosa,
    } = setup();
    let title =
        Composition::read(r#"{"format": 1, "design": "title", "title": "Voyager"}"#).unwrap();
    show(&app, &video, 1, title);
    let graphics = app.composed_graphics(&video).unwrap();
    app.keep_graphics(video.id, graphics, &[]);
    assert!(app.themes.pinned_graphics(video.id).unwrap().is_some());

    show(&app, &video, 0, scene_of(&sheet(&app, &rosa), None));
    let out = clip(&app, &video, 0);
    app.keep_graphics(video.id, graphics, &app.shown_now(video.id).unwrap());
    draw(&app, &rosa, &[PoseSlot::FIRST], &LOOK);
    assert_eq!(clip(&app, &video, 0), out);
}

/// A render made with a pose that was replaced since: its files are still
/// there when it goes out, and its scenes come back to them.
#[test]
fn an_old_render_sent_out_after_a_pose_was_replaced_finds_its_pictures() {
    let s = crate::export::tests::rendered();
    let (app, video) = (&s.app, &s.project);
    let rosa = posed(app, owner(app));
    show(app, video, 0, scene_of(&sheet(app, &rosa), None));
    crate::render::tests::render_all(app, video.id);
    let made = clip(app, video, 0);
    let old = kept(app, &rosa, PoseSlot::FIRST);
    draw(app, &rosa, &[PoseSlot::FIRST], &LOOK);
    assert_ne!(clip(app, video, 0), made);
    assert!(on_disk(app, &rosa, &old), "the render shows it");

    let view = crate::export::tests::generated(&s);
    done(app, app.start_export(&view, &[Network::YouTube]).unwrap());
    settle(app);
    assert_eq!(clip(app, video, 0), made, "composed again as it went out");
}

#[test]
fn what_a_scene_shows_is_not_removed_and_the_refusal_names_the_video() {
    let Setup {
        h: _h,
        app,
        video,
        rosa,
    } = setup();
    let (harbor, picture) = place(&app);
    let composition = scene_of(&sheet(&app, &rosa), Some(&picture));
    show(&app, &video, 0, composition);
    let titles = vec![video.title.clone()];
    let sheet_now = sheet(&app, &rosa);
    let id = |slot| {
        sheet_now
            .pictures
            .iter()
            .find(|picture| picture.slot == slot && picture.is_kept())
            .unwrap()
            .id
    };
    let mouth = PoseSlot::mouth(PoseKey::Rest, Mouth::Wide);
    assert_eq!(
        in_use(app.discard_pose(rosa.id, sheet_now.id, id(mouth))),
        titles
    );
    assert_eq!(
        in_use(app.remove_pose(rosa.id, sheet_now.id, PoseKey::Rest)),
        titles
    );
    assert_eq!(in_use(app.remove_pose_sheet(rosa.id, sheet_now.id)), titles);
    assert_eq!(in_use(app.delete_world_item(rosa.id)), titles);
    assert_eq!(in_use(app.delete_world_item(harbor.id)), titles);
    // Nothing shows the pose that points.
    app.remove_pose(rosa.id, sheet_now.id, PoseKey::Point)
        .unwrap();

    // Only an archived video shows them: they leave the World, and their
    // files stay for it.
    let files = [kept(&app, &rosa, PoseSlot::FIRST), kept(&app, &rosa, mouth)];
    let before = clip(&app, &video, 0);
    app.archive_video(video.id).unwrap();
    app.delete_world_item(rosa.id).unwrap();
    app.delete_world_item(harbor.id).unwrap();
    assert!(files.iter().all(|file| on_disk(&app, &rosa, file)));
    assert!(on_disk(&app, &harbor, &picture.file));
    let wanted = app
        .wanted_fingerprints(&video, &plan(&app, &video))
        .unwrap();
    assert_eq!(wanted[0].as_ref(), Some(&before), "it composes as before");
}

#[test]
fn a_place_keeps_the_picture_a_scene_named_when_another_is_kept() {
    let Setup {
        h: _h,
        app,
        video,
        rosa,
    } = setup();
    let (harbor, picture) = place(&app);
    show(
        &app,
        &video,
        0,
        scene_of(&sheet(&app, &rosa), Some(&picture)),
    );
    let before = clip(&app, &video, 0);
    let newer = place_picture(&app, &harbor);
    assert_ne!(newer.file, picture.file);
    assert!(on_disk(&app, &harbor, &picture.file));
    settle(&app);
    assert_eq!(clip(&app, &video, 0), before);
    assert!(waits(&app, &video).is_empty());

    // Its scene shows another: the old one goes.
    show(&app, &video, 0, scene_of(&sheet(&app, &rosa), Some(&newer)));
    app.world_book.sweep_shown();
    assert!(!on_disk(&app, &harbor, &picture.file));
}

#[test]
fn a_lost_file_keeps_the_clip_and_holds_only_a_scene_that_needs_another() {
    let Setup {
        h: _h,
        app,
        video,
        rosa,
    } = setup();
    show(&app, &video, 0, scene_of(&sheet(&app, &rosa), None));
    let before = clip(&app, &video, 0);
    let missing = || {
        app.missing_picture(video.id, &plan(&app, &video).scenes()[0])
            .unwrap()
    };
    assert_eq!(missing(), None);
    let folder = app.world_book.folder(rosa.owner_project);
    let file = kept(&app, &rosa, PoseSlot::FIRST);
    let bytes = app.world_book.files.read(&folder, &file).unwrap();
    app.world_book.files.remove(&folder, &file).unwrap();
    assert_eq!(missing(), Some(MissingPicture::File));
    assert!(waits(&app, &video).is_empty(), "the clip it has serves");

    // Another title needs another clip, which cannot be drawn.
    retitle(&app, &video, &rosa);
    assert_eq!(clip(&app, &video, 0), before);
    assert_eq!(waits(&app, &video), vec![0], "the render waits");

    app.world_book.files.write(&folder, &file, &bytes).unwrap();
    done(&app, app.compose_waiting(video.id).unwrap().unwrap());
    assert!(waits(&app, &video).is_empty());
    assert_ne!(clip(&app, &video, 0), before);
}

#[test]
fn a_channel_that_shows_its_projects_character_does_not_move() {
    let Setup {
        h: _h,
        app,
        video,
        rosa,
    } = setup();
    let channel = video.channel.unwrap();
    assert!(app.move_channel_blocks(channel).unwrap().is_empty());
    show(&app, &video, 0, scene_of(&sheet(&app, &rosa), None));
    assert_eq!(
        app.move_channel_blocks(channel).unwrap(),
        [crate::MoveBlock::ProjectItems]
    );
    app.make_item_global(bardo_domain::LibraryItem::World(rosa.id), None, true)
        .unwrap();
    settle(&app);
    assert!(app.move_channel_blocks(channel).unwrap().is_empty());
    assert!(waits(&app, &video).is_empty(), "the files moved with it");
    let track = app.missing_picture(video.id, &plan(&app, &video).scenes()[0]);
    assert_eq!(track.unwrap(), None);
}

#[test]
fn a_photographic_sheet_in_the_cut_needs_the_disclosure() {
    let Setup {
        h: _h,
        app,
        video,
        rosa,
    } = setup();
    show(&app, &video, 0, scene_of(&sheet(&app, &rosa), None));
    assert!(!app.needs_disclosure(video.id).unwrap(), "ink on paper");
    let photo = Look::Style(VisualStyle::Photorealistic);
    let ana = character(&app, owner(&app), "Ana", "A woman of thirty, red coat");
    draw(&app, &ana, &[PoseSlot::FIRST], &photo);
    show(&app, &video, 0, scene_of(&sheet(&app, &ana), None));
    assert!(app.needs_disclosure(video.id).unwrap());
}

#[test]
fn the_mouth_moves_with_the_narration_only_when_the_character_speaks() {
    let Setup {
        h,
        app,
        video,
        rosa,
    } = setup();
    let character = scene_of(&sheet(&app, &rosa), None);
    let track = |speaks: bool| {
        let mut value: serde_json::Value = serde_json::from_str(&character.to_json()).unwrap();
        value["speaks"] = speaks.into();
        let composition = Composition::read(&value.to_string()).unwrap();
        let narration = app.narrations.narration(video.id).unwrap();
        let plan = plan(&app, &video);
        let scene = &plan.scenes()[0];
        let words = crate::composed_scenes::scene_words(narration.as_ref(), scene);
        app.world_book
            .track(
                video.id,
                composition.character().unwrap(),
                (narration.as_ref(), &words),
                (scene.start, scene.end),
            )
            .unwrap()
            .unwrap()
    };
    let media = &h.media;
    let source = TrackSource {
        book: app.world_book.clone(),
        video: video.id,
    };
    let mouth = |track: &SceneTrack| {
        source
            .mouth(
                media.as_ref(),
                app.files.as_ref(),
                track,
                Duration::from_secs(3),
            )
            .unwrap()
    };
    assert!(
        mouth(&track(true)).iter().any(|step| step.mouth.is_some()),
        "it opens"
    );
    assert!(track(false).voice.is_none(), "another voice speaks");
    assert!(mouth(&track(false)).is_empty());
}

/// A linked copy's scenes follow the original, hold its removals, and wait
/// for a file that has not arrived.
#[test]
fn a_linked_copys_scenes_follow_the_original() {
    let h = Harness::new();
    let app = h.start();
    let (space, _sea) = crate::sharing::tests::two_projects(&app);
    let rosa = posed(&app, Some(space));
    let item = bardo_domain::LibraryItem::World(rosa.id);
    app.set_item_shareable(item, true).unwrap();
    let bardo_domain::LibraryItem::World(copy) = app
        .import_item(item, bardo_domain::CopyKind::Linked, None)
        .unwrap()
    else {
        panic!("a world item");
    };
    let copy = app.world_book.world.character(copy).unwrap().unwrap();
    let (video, _) = h.drawn_project(&app);
    show(&app, &video, 0, scene_of(&sheet(&app, &copy), None));
    let before = clip(&app, &video, 0);
    draw(&app, &rosa, &[PoseSlot::FIRST], &LOOK);
    let after = clip(&app, &video, 0);
    assert_ne!(after, before);
    let original = sheet(&app, &rosa);
    assert_eq!(
        in_use(app.remove_pose(rosa.id, original.id, PoseKey::Rest)),
        vec![video.title.clone()]
    );

    let folder = app.world_book.folder(copy.owner_project);
    let file = kept(&app, &copy, PoseSlot::FIRST);
    app.world_book.files.remove(&folder, &file).unwrap();
    retitle(&app, &video, &copy);
    assert_eq!(clip(&app, &video, 0), after);
    app.item_sharing(bardo_domain::LibraryItem::World(copy.id))
        .unwrap();
    settle(&app);
    assert!(waits(&app, &video).is_empty(), "composed as the file came");
    assert_ne!(clip(&app, &video, 0), after);
}

/// The pacing check counts a change of pose as a change of picture.
#[test]
fn a_change_of_pose_is_a_change_of_picture() {
    let h = Harness::new();
    *h.speech.length.lock().unwrap() = Duration::from_secs(20);
    let mut app = h.start();
    let (video, _) = h.drawn_project(&app);
    let rosa = posed(&app, owner(&app));
    app.set_still_limit(bardo_domain::VideoFormat::Long, 2)
        .unwrap();
    let mut value: serde_json::Value =
        serde_json::from_str(&scene_of(&sheet(&app, &rosa), None).to_json()).unwrap();
    value.as_object_mut().unwrap().remove("title");
    show(
        &app,
        &video,
        0,
        Composition::read(&value.to_string()).unwrap(),
    );
    let scene = plan(&app, &video).scenes()[0].clone();
    let still = || {
        let review = app.render_review(video.id).unwrap();
        let stretches = review.pacing.unwrap().stretches;
        let first = stretches.iter().find(|still| still.at < scene.end);
        first.map_or(Duration::ZERO, |still| still.length)
    };
    // The cut counts in whole frames.
    let whole = scene.duration() - Duration::from_millis(50);
    assert!(still() > whole, "one pose stands still");

    let narration = app.narrations.narration(video.id).unwrap();
    let words = crate::composed_scenes::scene_words(narration.as_ref(), &scene);
    let at = words.len() / 2;
    let word = &words.words()[at].word;
    value["poses"] = serde_json::json!([
        { "pose": "rest" },
        { "pose": "point", "cue": { "at": at, "word": word } },
    ]);
    show(
        &app,
        &video,
        0,
        Composition::read(&value.to_string()).unwrap(),
    );
    assert!(still() < whole);
}

/// The pictures of `slots` drawn again and waiting for review.
fn waiting(app: &Bardo, rosa: &WorldItem, slots: &[PoseSlot]) -> (PoseSheetId, Vec<PosePictureId>) {
    let job = app
        .draw_poses(rosa.id, &LOOK, slots, true, BudgetConsent::Ask)
        .unwrap();
    done(app, job);
    let sheet = sheet(app, rosa);
    let new = sheet.pictures.iter().filter(|picture| picture.is_waiting());
    (sheet.id, new.map(|picture| picture.id).collect())
}

/// Before a pose is kept, the World says how many scenes it composes
/// again: those that show it, and no others.
#[test]
fn the_scenes_a_new_pose_changes_are_counted_before_it_is_kept() {
    let Setup {
        h: _h,
        app,
        video,
        rosa,
    } = setup();
    let at_rest = scene_of(&sheet(&app, &rosa), None);
    show(&app, &video, 0, at_rest.clone());
    show(&app, &video, 1, at_rest);
    let (id, point) = waiting(&app, &rosa, &[PoseSlot::pose(PoseKey::Point)]);
    let count =
        |pictures: &[PosePictureId]| app.scenes_a_pose_changes(rosa.id, id, pictures).unwrap();
    assert_eq!(count(&point), 0, "no scene shows it");
    let (_, both) = waiting(&app, &rosa, &[PoseSlot::FIRST]);
    let first: Vec<_> = both
        .iter()
        .copied()
        .filter(|id| !point.contains(id))
        .collect();
    assert_eq!(count(&first), 2);
    assert_eq!(count(&both), 2, "each scene once");
    assert_eq!(count(&[]), 0);

    // What is said is what happens.
    let before = [clip(&app, &video, 0), clip(&app, &video, 1)];
    app.keep_pose(rosa.id, id, first[0]).unwrap();
    settle(&app);
    assert_ne!(clip(&app, &video, 0), before[0]);
    assert_ne!(clip(&app, &video, 1), before[1]);
    assert_eq!(count(&first), 0, "in use by now");

    // A video that went out keeps its pictures.
    app.keep_graphics(
        video.id,
        app.composed_graphics(&video).unwrap(),
        &app.shown_now(video.id).unwrap(),
    );
    let (_, newer) = waiting(&app, &rosa, &[PoseSlot::FIRST]);
    assert_eq!(count(&newer), 0);
}

/// Scenes of a linked copy are among those counted on the original.
#[test]
fn a_linked_copys_scenes_are_counted_on_the_original() {
    let h = Harness::new();
    let app = h.start();
    let (space, _sea) = crate::sharing::tests::two_projects(&app);
    let rosa = posed(&app, Some(space));
    let item = bardo_domain::LibraryItem::World(rosa.id);
    app.set_item_shareable(item, true).unwrap();
    let bardo_domain::LibraryItem::World(copy) = app
        .import_item(item, bardo_domain::CopyKind::Linked, None)
        .unwrap()
    else {
        panic!("a world item");
    };
    let copy = app.world_book.world.character(copy).unwrap().unwrap();
    let (video, _) = h.drawn_project(&app);
    show(&app, &video, 0, scene_of(&sheet(&app, &copy), None));
    let (id, new) = waiting(&app, &rosa, &[PoseSlot::FIRST]);
    assert_eq!(app.scenes_a_pose_changes(rosa.id, id, &new).unwrap(), 1);
}

/// Moving the clip away from the words it speaks is said in the inspector
/// and in the render review, and locks nothing.
#[test]
fn a_clip_moved_from_its_words_says_the_mouth_does_not_follow() {
    use crate::{EditAction, Editor};
    let Setup {
        h: _h,
        app,
        video,
        rosa,
    } = setup();
    show(&app, &video, 0, scene_of(&sheet(&app, &rosa), None));
    let mut editor: Editor = app.open_editor(video.id).unwrap();
    let apart = || -> usize {
        let clips = app.editor_view(video.id).unwrap().clips;
        let mut scenes = clips.iter().filter_map(|clip| clip.composed_scene);
        usize::from(scenes.next().unwrap().mouth_apart)
    };
    assert_eq!(apart(), 0);
    assert_eq!(app.render_review(video.id).unwrap().mouths_apart, 0);
    app.edit(&mut editor, EditAction::Reorder { from: 0, to: 1 })
        .unwrap();
    assert_eq!(apart(), 1);
    let review = app.render_review(video.id).unwrap();
    assert_eq!(review.mouths_apart, 1);
    let gate = bardo_domain::Gate::MouthsApart(1);
    assert!(review.gates.contains(&gate));
    assert!(!gate.blocks());
}

/// The render names the scenes that wait for a clip nobody can draw.
#[test]
fn the_render_names_the_scenes_with_a_picture_missing() {
    use crate::{EditAction, Editor};

    let Setup {
        h: _h,
        app,
        video,
        rosa,
    } = setup();
    show(&app, &video, 0, scene_of(&sheet(&app, &rosa), None));
    let folder = app.world_book.folder(rosa.owner_project);
    let file = kept(&app, &rosa, PoseSlot::FIRST);
    app.world_book.files.remove(&folder, &file).unwrap();
    let view = app.scenes(video.id).unwrap();
    assert_eq!(view.missing_pictures, vec![(0, MissingPicture::File)]);
    let review = app.render_review(video.id).unwrap();
    assert!(review.scenes_missing_pictures.is_empty(), "its clip serves");
    retitle(&app, &video, &rosa);
    let review = app.render_review(video.id).unwrap();
    assert_eq!(review.scenes_missing_pictures, vec![0]);
    assert!(review.scenes_to_compose);
    // No other scene waits, so there is nothing to compose now.
    assert_eq!(review.scenes_can_compose, 0);
    assert_eq!((review.scenes_waited_for(), review.composable()), (1, 0));
    // A clip that shows nothing has no mouth to be out of step.
    let mut editor: Editor = app.open_editor(video.id).unwrap();
    app.edit(&mut editor, EditAction::Reorder { from: 0, to: 1 })
        .unwrap();
    let clips = app.editor_view(video.id).unwrap().clips;
    let mut scenes = clips.iter().filter_map(|clip| clip.composed_scene);
    let scene = scenes.next().unwrap();
    assert!(scene.character);
    let review = app.render_review(video.id).unwrap();
    assert_eq!(review.mouths_apart, 0);
}
