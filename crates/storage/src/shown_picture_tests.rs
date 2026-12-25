use std::rc::Rc;
use std::time::{Duration, SystemTime};

use bardo_domain::{
    Composition, CopyKind, FigureMeasure, LibraryItem, Look, Mouth, MouthFound, MouthPatch,
    PictureOrigin, PictureProvenance, PoseDrawing, PosePicture, PoseSheet, PoseSheetRepository,
    PoseSlot, PoseState, ProductPictures, ProfileRepository, ProjectRepository, Provider,
    ReferencePicture, ScenePlan, ScenePlanRepository, SharingRepository, UiLanguage, UserProfile,
    VisualStyle, WorldItem, WorldItemDetails, WorldItemDraft, WorldKind, WorldRepository,
};
use serde_json::json;

use super::*;
use crate::scene::tests as scenes;

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

struct Setup {
    db: Rc<Database>,
    owner: ProfileId,
    space: ProjectId,
    sea: ProjectId,
}

fn setup() -> Setup {
    let db = Database::open_in_memory().unwrap();
    let profile = UserProfile::new(UiLanguage::EnUs);
    ProfileRepository::save(&db, &profile).unwrap();
    let space = crate::project::test_project(&db, profile.id);
    let sea = crate::project::test_project(&db, profile.id);
    Setup {
        db: Rc::new(db),
        owner: profile.id,
        space,
        sea,
    }
}

fn item(s: &Setup, project: Option<ProjectId>, kind: WorldKind, name: &str) -> WorldItemId {
    let details = WorldItemDetails::validate(WorldItemDraft {
        name: name.into(),
        appearance: "As it looks.".into(),
        ..WorldItemDraft::default()
    })
    .unwrap();
    let item = WorldItem::new(s.owner, project, kind, details, at(1));
    s.db.save_character(&item).unwrap();
    item.id
}

/// Draws `slot` of `sheet` and keeps it, as the World does.
fn keep(s: &Setup, sheet: &PoseSheet, slot: PoseSlot, file: &str) {
    let now = only(s, sheet.character);
    let picture = PosePicture {
        id: PosePictureId::new(),
        number: now.next_number(),
        slot,
        state: PoseState::Waiting(PoseDrawing {
            file: file.into(),
            provider: Provider::Gemini,
            model: "m".into(),
            prompt: "p".into(),
            from: None,
            measure: FigureMeasure {
                width: 864,
                height: 1_152,
                head_top: 60,
                head_middle: 430,
                head_width: 240,
                bottom: 1_150,
            },
            mouth: slot.mouth.map(|_| MouthFound {
                patch: Some(MouthPatch {
                    x: 380,
                    y: 300,
                    width: 90,
                    height: 70,
                }),
                doubtful: false,
            }),
        }),
        at: at(5),
        job: None,
    };
    s.db.save_pose_picture(&now, &picture).unwrap();
    let dropped: Vec<_> = only(s, sheet.character)
        .dropped_by_keeping(picture.id)
        .unwrap()
        .iter()
        .map(|picture| picture.id)
        .collect();
    s.db.keep_pose_picture(picture.id, &dropped).unwrap();
}

fn only(s: &Setup, character: WorldItemId) -> PoseSheet {
    let mut sheets = s.db.pose_sheets(character).unwrap();
    assert_eq!(sheets.len(), 1);
    sheets.remove(0)
}

/// A character with the first pose and one mouth of it.
fn fox(s: &Setup, project: Option<ProjectId>) -> PoseSheet {
    let fox = item(s, project, WorldKind::Character, "Fox");
    let sheet = PoseSheet::new(fox, 1, Look::Style(VisualStyle::ClayStopMotion), at(2));
    s.db.add_pose_sheet(&sheet).unwrap();
    keep(s, &sheet, PoseSlot::FIRST, "rest-1.png");
    keep(
        s,
        &sheet,
        PoseSlot::mouth(PoseKey::Rest, Mouth::Small),
        "small-1.png",
    );
    sheet
}

fn place_picture(s: &Setup, place: WorldItemId, file: &str) -> ReferencePictureId {
    let picture = ReferencePicture {
        id: ReferencePictureId::new(),
        item: place,
        look: Look::Style(VisualStyle::ClayStopMotion),
        file: file.into(),
        provenance: PictureProvenance {
            provider: Some(Provider::Gemini),
            model: "m".into(),
            prompt: "p".into(),
            generated_at: at(3),
            job: None,
            origin: PictureOrigin::World,
            confirmed_at: None,
        },
        kept: true,
    };
    s.db.save_picture(&picture).unwrap();
    picture.id
}

fn composition(sheet: PoseSheetId, backdrop: Option<ReferencePictureId>) -> Composition {
    let mut value = json!({
        "format": 2, "design": "character", "sheet": sheet.to_string(),
        "poses": [{ "pose": "rest" }], "title": "Hello",
    });
    if let Some(backdrop) = backdrop {
        value["backdrop"] = json!(backdrop.to_string());
    }
    Composition::from_value(&value).unwrap()
}

/// A video of `project` whose first scene shows `composition`.
fn video(s: &Setup, project: ProjectId, composition: Composition) -> (VideoProjectId, ScenePlan) {
    let made = scenes::video_in(s.db.clone(), s.owner, project);
    let mut plan = scenes::plan(&made);
    plan.set_scene_composed(0, Some(composition), at(9))
        .unwrap();
    s.db.save_scene_plan(&plan).unwrap();
    (made.project.id, plan)
}

/// The files the video's first scene is linked to.
fn linked(s: &Setup, video: VideoProjectId) -> Vec<String> {
    let mut files: Vec<String> =
        s.db.conn()
            .prepare(
                "SELECT p.file FROM scene_shows l JOIN shown_picture p ON p.id = l.shown_id
             JOIN scene_plan sp ON sp.id = l.plan_id WHERE sp.project_id = ?1",
            )
            .unwrap()
            .query_map([video.to_string()], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
    files.sort();
    files
}

fn links(s: &Setup, video: VideoProjectId) -> Vec<ShownLink> {
    s.db.scenes_show(video)
        .unwrap()
        .into_iter()
        .map(|(_, link)| link)
        .collect()
}

/// The records nothing shows are dropped; the files that may go.
fn sweep(s: &Setup) -> Vec<String> {
    let mut files: Vec<String> =
        s.db.unlinked_pictures(s.owner)
            .unwrap()
            .into_iter()
            .filter(|picture| s.db.forget_shown(picture).unwrap())
            .map(|picture| picture.file)
            .collect();
    files.sort();
    files
}

#[test]
fn a_scene_is_linked_when_saved_and_follows_the_sheet() {
    let s = setup();
    let sheet = fox(&s, Some(s.space));
    let (id, mut plan) = video(&s, s.space, composition(sheet.id, None));
    assert_eq!(linked(&s, id), ["rest-1.png", "small-1.png"]);
    assert_eq!(s.db.scenes_show(id).unwrap()[0].0, 0);

    // Saved again, it reads the records there are.
    s.db.save_scene(&plan, 0).unwrap();
    let count = || -> i64 {
        s.db.conn()
            .query_row("SELECT COUNT(*) FROM shown_picture", [], |row| row.get(0))
            .unwrap()
    };
    assert_eq!(count(), 2);

    // A new first pose takes the place of the old one and its mouth.
    keep(&s, &sheet, PoseSlot::FIRST, "rest-2.png");
    assert_eq!(linked(&s, id), ["rest-2.png"]);
    assert_eq!(sweep(&s), ["rest-1.png", "small-1.png"]);
    assert_eq!(count(), 1);

    // Turned to another kind it keeps its pictures, and shows none.
    plan = s.db.scene_plan(id).unwrap().unwrap();
    plan.set_scene_kind(
        0,
        bardo_domain::SceneKind::Drawn,
        None,
        &ProductPictures::default(),
        at(10),
    )
    .unwrap();
    s.db.save_scene(&plan, 0).unwrap();
    assert_eq!(linked(&s, id), ["rest-2.png"]);
    assert_eq!(s.db.scenes_show(id).unwrap(), []);
    assert!(
        s.db.videos_showing(ShownPart::Sheet(sheet.id))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn a_video_that_went_out_keeps_its_pictures_until_let_go() {
    let s = setup();
    let sheet = fox(&s, Some(s.space));
    let (id, _) = video(&s, s.space, composition(sheet.id, None));
    s.db.hold_pictures(id, &links(&s, id)).unwrap();
    keep(&s, &sheet, PoseSlot::FIRST, "rest-2.png");
    assert_eq!(linked(&s, id), ["rest-1.png", "small-1.png"]);
    assert_eq!(sweep(&s), [""; 0]);

    // The sheet goes: what it kept is still whole.
    s.db.remove_pose_sheet(sheet.id).unwrap();
    let plan = s.db.scene_plan(id).unwrap().unwrap();
    s.db.save_scene_plan(&plan).unwrap();
    assert_eq!(linked(&s, id), ["rest-1.png", "small-1.png"]);

    // Out again, it adds nothing; let go, it reads the last records.
    s.db.hold_pictures(id, &links(&s, id)).unwrap();
    assert_eq!(s.db.held_pictures(id).unwrap().len(), 2);
    s.db.let_pictures_go(id).unwrap();
    assert!(s.db.held_pictures(id).unwrap().is_empty());
    assert_eq!(linked(&s, id), ["rest-1.png", "small-1.png"]);
}

#[test]
fn a_place_keeps_the_picture_a_scene_named_when_another_is_kept_or_the_place_goes() {
    let s = setup();
    let sheet = fox(&s, Some(s.space));
    let place = item(&s, Some(s.space), WorldKind::Place, "Harbor");
    let named = place_picture(&s, place, "harbor-1.png");
    let (id, plan) = video(&s, s.space, composition(sheet.id, Some(named)));
    let all = ["harbor-1.png", "rest-1.png", "small-1.png"];
    assert_eq!(linked(&s, id), all);
    place_picture(&s, place, "harbor-2.png");
    s.db.save_scene(&plan, 0).unwrap();
    assert_eq!(linked(&s, id), all, "the picture it named");
    assert!(s.db.is_shown_file(Some(s.space), "harbor-1.png").unwrap());
    assert!(!s.db.is_shown_file(Some(s.space), "harbor-2.png").unwrap());
    assert!(!s.db.is_shown_file(None, "harbor-1.png").unwrap());
    assert_eq!(
        s.db.videos_showing(ShownPart::Item(place)).unwrap().len(),
        1
    );

    s.db.delete_character(place).unwrap();
    s.db.save_scene(&plan, 0).unwrap();
    assert_eq!(linked(&s, id), all);

    // The video goes, and its links with it.
    s.db.conn()
        .execute("DELETE FROM video_project WHERE id = ?1", [id.to_string()])
        .unwrap();
    assert_eq!(sweep(&s), ["harbor-1.png"], "the sheet's own files stay");
}

#[test]
fn a_linked_copys_scenes_follow_the_original_and_hold_its_removal() {
    let s = setup();
    let sheet = fox(&s, Some(s.space));
    let original = LibraryItem::World(sheet.character);
    s.db.set_shareable(original, true).unwrap();
    let copy =
        s.db.copy_item(original, Some(s.sea), "Fox", CopyKind::Linked, at(4))
            .unwrap();
    let LibraryItem::World(copy) = copy else {
        panic!()
    };
    let (id, _) = video(&s, s.sea, composition(only(&s, copy).id, None));
    let ours = s.db.shown_of(id);
    assert!(ours.iter().all(|picture| picture.project == Some(s.sea)));
    for part in [
        ShownPart::Sheet(sheet.id),
        ShownPart::Pose(sheet.id, PoseKey::Rest),
        ShownPart::Mouth(sheet.id, PoseKey::Rest, Mouth::Small),
    ] {
        assert_eq!(s.db.videos_showing(part).unwrap().len(), 1, "{part:?}");
    }
    for part in [
        ShownPart::Item(sheet.character),
        ShownPart::Pose(sheet.id, PoseKey::Explain),
        ShownPart::Mouth(sheet.id, PoseKey::Rest, Mouth::Wide),
    ] {
        assert!(s.db.videos_showing(part).unwrap().is_empty(), "{part:?}");
    }
    keep(&s, &sheet, PoseSlot::FIRST, "rest-2.png");
    assert_eq!(linked(&s, id), ["rest-2.png"]);

    // Made global, the copy's scene shows the original itself, and what
    // went out before keeps its file in the project it is in.
    s.db.hold_pictures(id, &links(&s, id)).unwrap();
    s.db.make_global(original, "Fox", at(6)).unwrap();
    assert_eq!(linked(&s, id), ["rest-2.png"]);
    assert_eq!(
        s.db.held_pictures(id).unwrap()[0].picture.project,
        Some(s.sea)
    );
    s.db.let_pictures_go(id).unwrap();
    let now = s.db.shown_of(id);
    assert_eq!(now.len(), 1);
    assert_eq!((now[0].project, now[0].item), (None, Some(sheet.character)));
}

/// A copy unlinked since is a character of its own: it neither holds the
/// original's removals nor follows it.
#[test]
fn a_copy_unlinked_since_holds_nothing_of_the_original() {
    let s = setup();
    let sheet = fox(&s, Some(s.space));
    let original = LibraryItem::World(sheet.character);
    s.db.set_shareable(original, true).unwrap();
    let copied =
        s.db.copy_item(original, Some(s.sea), "Fox", CopyKind::Linked, at(4))
            .unwrap();
    let LibraryItem::World(copy) = copied else {
        panic!()
    };
    let (id, _) = video(&s, s.sea, composition(only(&s, copy).id, None));
    s.db.unlink(copied).unwrap();
    let part = ShownPart::Sheet(sheet.id);
    assert!(s.db.videos_showing(part).unwrap().is_empty());
    let before = linked(&s, id);
    keep(&s, &sheet, PoseSlot::FIRST, "rest-2.png");
    assert_eq!(linked(&s, id), before);
}

#[test]
fn made_global_the_records_follow_the_files_that_moved() {
    let s = setup();
    let sheet = fox(&s, Some(s.space));
    let (id, _) = video(&s, s.space, composition(sheet.id, None));
    s.db.hold_pictures(id, &links(&s, id)).unwrap();
    keep(&s, &sheet, PoseSlot::FIRST, "rest-2.png");
    let (other, _) = video(&s, s.space, composition(sheet.id, None));
    s.db.make_global(LibraryItem::World(sheet.character), "Fox", at(6))
        .unwrap();
    assert!(
        s.db.shown_of(other)
            .iter()
            .all(|picture| picture.project.is_none())
    );
    assert!(
        s.db.shown_of(id)
            .iter()
            .all(|picture| picture.project == Some(s.space)),
        "a retired picture stays where its file is"
    );
}

#[test]
fn a_channel_leaves_the_pictures_of_the_project_it_left_behind() {
    let s = setup();
    let sheet = fox(&s, Some(s.space));
    let (id, mut plan) = video(&s, s.space, composition(sheet.id, None));
    let channel: String =
        s.db.conn()
            .query_row(
                "SELECT channel_id FROM video_project WHERE id = ?1",
                [id.to_string()],
                |row| row.get(0),
            )
            .unwrap();
    let channel = ChannelId::from(Uuid::parse_str(&channel).unwrap());
    assert!(s.db.channel_shows_items_of(channel, s.space).unwrap());
    assert!(!s.db.channel_shows_items_of(channel, s.sea).unwrap());
    s.db.hold_pictures(id, &links(&s, id)).unwrap();
    plan.set_scene_kind(
        0,
        bardo_domain::SceneKind::Drawn,
        None,
        &ProductPictures::default(),
        at(10),
    )
    .unwrap();
    s.db.save_scene(&plan, 0).unwrap();
    assert!(!s.db.channel_shows_items_of(channel, s.space).unwrap());
    s.db.move_channel(channel, s.sea).unwrap();
    assert!(s.db.held_pictures(id).unwrap().is_empty());
    s.db.save_scene(&plan, 0).unwrap();
    assert_eq!(
        linked(&s, id),
        [""; 0],
        "another project's is no picture here"
    );
    // The project left behind can go, with its pictures.
    s.db.conn()
        .execute("DELETE FROM project WHERE id = ?1", [s.space.to_string()])
        .unwrap();
}

#[test]
fn nothing_is_swept_while_a_render_may_still_link_to_it() {
    let s = setup();
    let sheet = fox(&s, Some(s.space));
    let (_, _) = video(&s, s.space, composition(sheet.id, None));
    let job = |state: &str| {
        s.db.conn()
            .execute(
                "INSERT INTO job (id, profile_id, kind, payload, state, progress, attempts)
                 VALUES ('j', ?1, 'render', '', ?2, 0, 0)
                 ON CONFLICT (id) DO UPDATE SET state = excluded.state",
                params![s.owner.to_string(), state],
            )
            .unwrap();
    };
    job("queued");
    keep(&s, &sheet, PoseSlot::FIRST, "rest-2.png");
    assert_eq!(sweep(&s), [""; 0]);
    job("done");
    assert_eq!(sweep(&s), ["rest-1.png", "small-1.png"]);
}

impl Database {
    /// The records the video's scenes are linked to.
    fn shown_of(&self, video: VideoProjectId) -> Vec<ShownPicture> {
        pictures(
            &self.conn(),
            &format!(
                "SELECT {COLUMNS} FROM shown_picture p JOIN scene_shows l ON l.shown_id = p.id
                 JOIN scene_plan sp ON sp.id = l.plan_id WHERE sp.project_id = ?1"
            ),
            [video.to_string()],
        )
        .unwrap()
    }
}
