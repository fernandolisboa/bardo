use std::time::{Duration, SystemTime};

use bardo_domain::{
    CopyKind, LibraryItem, ProfileId, ProfileRepository, ProjectId, SharingRepository, UiLanguage,
    UserProfile, VisualStyle, WorldItem, WorldItemDetails, WorldItemDraft, WorldKind,
    WorldRepository,
};

use super::*;

struct Setup {
    db: Database,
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
        db,
        owner: profile.id,
        space,
        sea,
    }
}

fn at(seconds: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(seconds)
}

fn fox(s: &Setup) -> WorldItemId {
    let details = WorldItemDetails::validate(WorldItemDraft {
        name: "Fox".into(),
        appearance: "A red fox in a coat.".into(),
        ..WorldItemDraft::default()
    })
    .unwrap();
    let fox = WorldItem::new(s.owner, Some(s.space), WorldKind::Character, details, at(1));
    s.db.save_character(&fox).unwrap();
    fox.id
}

fn drawing(slot: PoseSlot, from: Option<u32>) -> PoseDrawing {
    PoseDrawing {
        file: format!("pose-{}.png", Uuid::new_v4()),
        provider: Provider::Gemini,
        model: "gemini-nano-banana-3".into(),
        prompt: "A red fox in a coat.".into(),
        from,
        measure: FigureMeasure {
            width: 864,
            height: 1_152,
            head_top: 60,
            head_middle: 430,
            head_width: 240,
            bottom: 1_150,
        },
        mouth: slot.mouth.map(|mouth| MouthFound {
            patch: (mouth != Mouth::Round).then_some(MouthPatch {
                x: 380,
                y: 300,
                width: 90,
                height: 70,
            }),
            doubtful: mouth == Mouth::Round,
        }),
    }
}

/// Draws `slot`, and keeps it when `kept`; the sheet as it reads then.
fn draw(s: &Setup, sheet: &PoseSheet, slot: PoseSlot, kept: bool) -> (PoseSheet, PosePictureId) {
    let from = sheet
        .source(slot)
        .ok()
        .flatten()
        .map(|source| source.number);
    let picture = PosePicture {
        id: PosePictureId::new(),
        number: sheet.next_number(),
        slot,
        state: PoseState::Waiting(drawing(slot, from)),
        at: at(5),
        job: Some(JobId::new()),
    };
    s.db.save_pose_picture(sheet, &picture).unwrap();
    let now = only(s, sheet.character);
    if !kept {
        return (now, picture.id);
    }
    let dropped: Vec<_> = now
        .dropped_by_keeping(picture.id)
        .unwrap()
        .iter()
        .map(|picture| picture.id)
        .collect();
    s.db.keep_pose_picture(picture.id, &dropped).unwrap();
    (only(s, sheet.character), picture.id)
}

fn only(s: &Setup, character: WorldItemId) -> PoseSheet {
    let mut sheets = s.db.pose_sheets(character).unwrap();
    assert_eq!(sheets.len(), 1);
    sheets.remove(0)
}

fn new_sheet(s: &Setup, character: WorldItemId) -> PoseSheet {
    let look = Look::Style(VisualStyle::Storybook);
    let sheet = PoseSheet::new(character, 1, look, at(2));
    s.db.add_pose_sheet(&sheet).unwrap();
    sheet
}

/// What a copy holds, but for what is its own.
fn held(sheet: &PoseSheet) -> Vec<(u32, PoseSlot, PoseState)> {
    sheet
        .pictures
        .iter()
        .filter(|picture| picture.is_kept())
        .map(|picture| (picture.number, picture.slot, picture.state.clone()))
        .collect()
}

#[test]
fn a_sheet_reads_back_whole() {
    let s = setup();
    let mut sheet = PoseSheet::new(
        fox(&s),
        1,
        Look::Notes {
            channel: Some(ChannelId::new()),
            notes: "Thick lines.".into(),
        },
        at(2),
    );
    let own = sheet.describe_pose("Waving", "One hand raised").unwrap();
    sheet.pictures = [
        (PoseSlot::FIRST, true),
        (PoseSlot::mouth(PoseKey::Rest, Mouth::Wide), true),
        (PoseSlot::mouth(PoseKey::Rest, Mouth::Round), false),
        (PoseSlot::pose(own), false),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (slot, kept))| {
        let drawing = drawing(slot, (index > 0).then_some(1));
        PosePicture {
            id: PosePictureId::new(),
            number: index as u32 + 1,
            slot,
            state: match kept {
                true => PoseState::Kept(drawing),
                false => PoseState::Waiting(drawing),
            },
            at: at(3),
            job: Some(JobId::new()),
        }
    })
    .collect();
    for (number, state) in [
        (5, PoseState::Refused("prohibited".into())),
        (6, PoseState::Lost("timeout".into())),
    ] {
        let pose = if number == 5 {
            PoseKey::Point
        } else {
            PoseKey::Think
        };
        sheet.pictures.push(PosePicture {
            id: PosePictureId::new(),
            number,
            slot: PoseSlot::pose(pose),
            state,
            at: at(4),
            job: None,
        });
    }
    s.db.add_pose_sheet(&sheet).unwrap();
    assert_eq!(s.db.pose_sheets(sheet.character).unwrap(), [sheet.clone()]);

    sheet.own.clear();
    s.db.save_own_poses(&sheet).unwrap();
    assert_eq!(only(&s, sheet.character).own_ever, 1);
    sheet.describe_pose("Bowing", "Bowing low").unwrap();
    s.db.save_own_poses(&sheet).unwrap();
    assert_eq!(only(&s, sheet.character).own, sheet.own);
}

#[test]
fn a_look_has_one_sheet() {
    let s = setup();
    let character = fox(&s);
    new_sheet(&s, character);
    let again = PoseSheet::new(character, 2, Look::Style(VisualStyle::Storybook), at(3));
    assert!(s.db.add_pose_sheet(&again).is_err());
}

#[test]
fn keeping_a_pose_drops_the_old_one_with_its_mouths_or_nothing_at_all() {
    let s = setup();
    let sheet = new_sheet(&s, fox(&s));
    let (sheet, first) = draw(&s, &sheet, PoseSlot::FIRST, true);
    let (sheet, _) = draw(
        &s,
        &sheet,
        PoseSlot::mouth(PoseKey::Rest, Mouth::Wide),
        true,
    );
    let (sheet, waiting) = draw(&s, &sheet, PoseSlot::FIRST, false);
    assert_eq!(sheet.pictures.len(), 3, "the old one stays in use");

    // Nothing goes when there is nothing to keep.
    let ids: Vec<_> = sheet.pictures.iter().map(|picture| picture.id).collect();
    assert!(s.db.keep_pose_picture(PosePictureId::new(), &ids).is_err());
    assert_eq!(only(&s, sheet.character), sheet);

    let dropped: Vec<_> = sheet
        .dropped_by_keeping(waiting)
        .unwrap()
        .iter()
        .map(|picture| picture.id)
        .collect();
    assert!(dropped.contains(&first));
    s.db.keep_pose_picture(waiting, &dropped).unwrap();
    let sheet = only(&s, sheet.character);
    assert_eq!(sheet.pictures.len(), 1);
    assert_eq!(sheet.first().unwrap().id, waiting);
}

#[test]
fn a_linked_copy_follows_what_is_kept_and_nothing_else() {
    let s = setup();
    let character = fox(&s);
    let sheet = new_sheet(&s, character);
    let (mut sheet, _) = draw(&s, &sheet, PoseSlot::FIRST, true);
    s.db.set_shareable(LibraryItem::World(character), true)
        .unwrap();
    let LibraryItem::World(copy) =
        s.db.copy_item(
            LibraryItem::World(character),
            Some(s.sea),
            "Fox",
            CopyKind::Linked,
            at(6),
        )
        .unwrap()
    else {
        panic!("a world item");
    };
    let followed = |sheet: &PoseSheet| {
        let of_copy = only(&s, copy);
        assert_eq!(held(&of_copy), held(sheet));
        assert_eq!(
            of_copy.pictures.len(),
            held(sheet).len(),
            "only what is kept"
        );
        assert_eq!(of_copy.own, sheet.own);
        assert_ne!(of_copy.id, sheet.id);
    };
    followed(&sheet);

    // A new pose arrives once kept; an own one is described there too.
    let own = sheet.describe_pose("Waving", "One hand raised").unwrap();
    s.db.save_own_poses(&sheet).unwrap();
    let (sheet, _) = draw(&s, &sheet, PoseSlot::pose(own), false);
    followed(&sheet);
    let (sheet, _) = draw(&s, &sheet, PoseSlot::pose(PoseKey::Explain), true);
    let (sheet, _) = draw(
        &s,
        &sheet,
        PoseSlot::mouth(PoseKey::Explain, Mouth::Small),
        true,
    );
    followed(&sheet);

    // One drawn again takes the old one's place there, its mouths gone.
    let (sheet, _) = draw(&s, &sheet, PoseSlot::pose(PoseKey::Explain), true);
    assert_eq!(held(&sheet).len(), 2);
    followed(&sheet);

    // Another sheet, then its removal.
    let anime = PoseSheet::new(character, 2, Look::Style(VisualStyle::Anime), at(7));
    s.db.add_pose_sheet(&anime).unwrap();
    assert_eq!(s.db.pose_sheets(copy).unwrap().len(), 2);
    s.db.remove_pose_sheet(sheet.id).unwrap();
    assert_eq!(only(&s, copy).number, 2);
}

#[test]
fn an_independent_copy_keeps_the_sheet_and_a_deleted_character_takes_its_own() {
    let s = setup();
    let character = fox(&s);
    let sheet = new_sheet(&s, character);
    let (sheet, _) = draw(&s, &sheet, PoseSlot::FIRST, true);
    s.db.set_shareable(LibraryItem::World(character), true)
        .unwrap();
    let mut copies = Vec::new();
    for (into, kind) in [
        (None, CopyKind::Independent),
        (Some(s.sea), CopyKind::Linked),
    ] {
        let LibraryItem::World(copy) =
            s.db.copy_item(LibraryItem::World(character), into, "Fox", kind, at(6))
                .unwrap()
        else {
            panic!("a world item");
        };
        copies.push(copy);
    }
    s.db.delete_character(character).unwrap();
    assert!(s.db.pose_sheets(character).unwrap().is_empty());
    for copy in copies {
        assert_eq!(held(&only(&s, copy)), held(&sheet));
    }
}

/// The user kept what waited after the job read the sheet: the new picture
/// waits beside it, and it stays.
#[test]
fn a_new_picture_never_takes_the_place_of_one_kept_meanwhile() {
    let s = setup();
    let sheet = new_sheet(&s, fox(&s));
    let (stale, waiting) = draw(&s, &sheet, PoseSlot::FIRST, false);
    s.db.keep_pose_picture(waiting, &[]).unwrap();
    let (now, _) = draw(&s, &stale, PoseSlot::FIRST, false);
    assert_eq!(now.first().map(|first| first.id), Some(waiting));
    assert_eq!(now.pictures.len(), 2);
}

#[test]
fn what_arrives_takes_the_place_of_what_was_missing_and_a_refusal_leaves_what_waits() {
    let s = setup();
    let sheet = new_sheet(&s, fox(&s));
    let missing = |state: PoseState| {
        let sheet = only(&s, sheet.character);
        let picture = PosePicture {
            id: PosePictureId::new(),
            number: sheet.next_number(),
            slot: PoseSlot::FIRST,
            state,
            at: at(6),
            job: None,
        };
        s.db.save_pose_picture(&sheet, &picture).unwrap()
    };
    let (_, kept) = draw(&s, &sheet, PoseSlot::FIRST, true);
    let (_, waiting) = draw(&s, &only(&s, sheet.character), PoseSlot::FIRST, false);
    assert!(missing(PoseState::Refused("no".into())).is_empty());
    assert!(missing(PoseState::Lost("gone".into())).is_empty());
    let now = only(&s, sheet.character);
    assert_eq!(now.pictures.len(), 3, "the lost one replaced the refused");
    assert!(now.picture(kept).is_some() && now.picture(waiting).is_some());
    let (now, arrived) = draw(&s, &now, PoseSlot::FIRST, false);
    let ids: Vec<_> = now.pictures.iter().map(|picture| picture.id).collect();
    assert_eq!(ids, [kept, arrived]);
}
