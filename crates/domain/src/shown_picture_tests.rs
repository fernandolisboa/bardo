use std::time::SystemTime;

use serde_json::json;

use super::*;
use crate::{
    Composition, FigureMeasure, MouthFound, PoseDrawing, PosePicture, PoseState, Provider,
    VisualStyle,
};

const PATCH: MouthPatch = MouthPatch {
    x: 380,
    y: 210,
    width: 90,
    height: 60,
};

fn measure(head_top: u32, head_middle: u32) -> FigureMeasure {
    FigureMeasure {
        width: 864,
        height: 1_152,
        head_top,
        head_middle,
        head_width: 200,
        bottom: 1_152,
    }
}

fn picture(sheet: &mut PoseSheet, slot: PoseSlot, measure: FigureMeasure) -> PosePictureId {
    let number = sheet.next_number();
    let id = PosePictureId::new();
    sheet.pictures.retain(|picture| picture.slot != slot);
    sheet.pictures.push(PosePicture {
        id,
        number,
        slot,
        state: PoseState::Kept(PoseDrawing {
            file: format!("{}-{number}.png", slot.pose),
            provider: Provider::Gemini,
            model: "m".into(),
            prompt: "p".into(),
            from: None,
            measure,
            mouth: slot.mouth.map(|_| MouthFound {
                patch: Some(PATCH),
                doubtful: false,
            }),
        }),
        at: SystemTime::UNIX_EPOCH,
        job: None,
    });
    id
}

/// A sheet with the first pose, two mouths of it and *explain*.
fn sheet() -> PoseSheet {
    let mut sheet = PoseSheet::new(
        WorldItemId::new(),
        1,
        Look::Style(VisualStyle::ClayStopMotion),
        SystemTime::UNIX_EPOCH,
    );
    let first = measure(60, 432);
    picture(&mut sheet, PoseSlot::FIRST, first);
    picture(
        &mut sheet,
        PoseSlot::mouth(PoseKey::Rest, Mouth::Small),
        first,
    );
    picture(
        &mut sheet,
        PoseSlot::mouth(PoseKey::Rest, Mouth::Wide),
        first,
    );
    picture(
        &mut sheet,
        PoseSlot::pose(PoseKey::Explain),
        measure(70, 600),
    );
    sheet
}

fn scene(sheet: &PoseSheet, more: serde_json::Value) -> PosedCharacter {
    let mut value = json!({
        "format": 2, "design": "character", "sheet": sheet.id.to_string(),
        "poses": [{ "pose": "rest" }, { "pose": "explain", "cue": { "at": 1, "word": "b" } }],
    });
    for (key, field) in more.as_object().unwrap() {
        value[key] = field.clone();
    }
    Composition::from_value(&value)
        .unwrap()
        .character()
        .unwrap()
        .clone()
}

fn now<'a>(sheet: &'a PoseSheet, owner: ProfileId) -> SheetNow<'a> {
    SheetNow {
        sheet,
        owner,
        project: None,
    }
}

fn files(shown: &[PictureShown]) -> Vec<&str> {
    shown
        .iter()
        .map(|shown| shown.picture.file.as_str())
        .collect()
}

#[test]
fn a_scene_shows_its_poses_as_the_sheet_has_them_and_mouths_only_when_it_speaks() {
    let (sheet, owner) = (sheet(), ProfileId::new());
    let speaking = scene(&sheet, json!({}));
    let shown = pictures_shown(&speaking, Some(&now(&sheet, owner)), None, &[], &[]);
    assert_eq!(
        files(&shown),
        ["rest-1.png", "rest-2.png", "rest-3.png", "explain-4.png"]
    );
    let pictures = CharacterPictures::of(&speaking, &shown).unwrap();
    assert_eq!(pictures.pose(PoseKey::Rest).unwrap().mouths.len(), 2);
    // The head drifted ten pixels down and stands where the first one's
    // does; to the side it is the gesture's own place.
    assert_eq!(
        pictures.pose(PoseKey::Explain).unwrap().stand,
        PoseStand {
            head_top: 70,
            head_middle: 432,
            bottom: 1_162
        }
    );
    let silent = scene(&sheet, json!({ "speaks": false }));
    let shown = pictures_shown(&silent, Some(&now(&sheet, owner)), None, &[], &[]);
    assert_eq!(files(&shown), ["rest-1.png", "explain-4.png"]);
    assert!(shown.iter().all(|shown| !shown.speaking));
}

#[test]
fn a_pose_that_came_back_in_another_size_stands_as_the_first_one_does() {
    let mut sheet = sheet();
    let first = measure(60, 432);
    let twice = FigureMeasure {
        width: first.width * 2,
        height: first.height * 2,
        head_top: 124,
        head_middle: 1_200,
        head_width: first.head_width * 2,
        bottom: first.bottom * 2,
    };
    picture(&mut sheet, PoseSlot::pose(PoseKey::Explain), twice);
    let character = scene(&sheet, json!({}));
    let shown = pictures_shown(
        &character,
        Some(&now(&sheet, ProfileId::new())),
        None,
        &[],
        &[],
    );
    let pictures = CharacterPictures::of(&character, &shown).unwrap();
    assert_eq!(
        pictures.pose(PoseKey::Explain).unwrap().stand,
        PoseStand {
            head_top: 124,
            head_middle: 864,
            bottom: 124 + 2 * (1_152 - 60)
        }
    );
}

#[test]
fn a_pose_that_is_gone_shows_the_first_one_and_no_sheet_at_all_is_said() {
    let mut sheet = sheet();
    let owner = ProfileId::new();
    sheet
        .pictures
        .retain(|picture| picture.slot.pose == PoseKey::Rest);
    let character = scene(
        &sheet,
        json!({ "backdrop": ReferencePictureId::new().to_string() }),
    );
    let shown = pictures_shown(&character, Some(&now(&sheet, owner)), None, &[], &[]);
    assert_eq!(files(&shown), ["rest-1.png", "rest-2.png", "rest-3.png"]);
    assert_eq!(
        CharacterPictures::of(&character, &shown),
        Err(MissingPicture::Backdrop)
    );
    assert_eq!(
        CharacterPictures::of(&character, &[]),
        Err(MissingPicture::Sheet)
    );
}

#[test]
fn what_went_out_keeps_its_picture_and_its_mouths_when_the_sheet_changes() {
    let mut sheet = sheet();
    let owner = ProfileId::new();
    let character = scene(&sheet, json!({}));
    let out = pictures_shown(&character, Some(&now(&sheet, owner)), None, &[], &[]);
    let held = newly_held(&[], &out);
    assert_eq!(held.len(), 4);

    // The first pose is drawn again, and *explain* gets a mouth.
    picture(&mut sheet, PoseSlot::FIRST, measure(60, 432));
    sheet
        .pictures
        .retain(|picture| picture.slot.pose != PoseKey::Rest || picture.slot.mouth.is_none());
    picture(
        &mut sheet,
        PoseSlot::mouth(PoseKey::Explain, Mouth::Small),
        measure(70, 600),
    );
    let after = pictures_shown(&character, Some(&now(&sheet, owner)), None, &held, &[]);
    assert_eq!(
        files(&after),
        files(&out),
        "a mouth drawn later changes nothing"
    );
    let fresh = pictures_shown(&character, Some(&now(&sheet, owner)), None, &[], &[]);
    assert_eq!(
        files(&fresh),
        ["rest-5.png", "explain-4.png", "explain-6.png"]
    );

    // Out again with the new ones: nothing held is replaced.
    assert_eq!(newly_held(&held, &fresh), []);
    // A pose the video does not hold is added.
    let one: Vec<PictureShown> = held
        .iter()
        .filter(|held| held.picture.file.starts_with("rest"))
        .cloned()
        .collect();
    assert_eq!(
        files(&newly_held(&one, &fresh)),
        ["explain-4.png", "explain-6.png"]
    );
}

#[test]
fn a_video_that_went_out_silent_may_speak_with_the_same_picture_later() {
    let (sheet, owner) = (sheet(), ProfileId::new());
    let silent = scene(&sheet, json!({ "speaks": false }));
    let held = newly_held(
        &[],
        &pictures_shown(&silent, Some(&now(&sheet, owner)), None, &[], &[]),
    );
    let speaking = scene(&sheet, json!({}));
    let shown = pictures_shown(&speaking, Some(&now(&sheet, owner)), None, &held, &[]);
    assert_eq!(
        files(&shown),
        ["rest-1.png", "rest-2.png", "rest-3.png", "explain-4.png"]
    );
    let added = newly_held(&held, &shown);
    assert!(added.iter().all(|added| added.speaking));
    assert_eq!(
        files(&added),
        ["rest-1.png", "explain-4.png", "rest-2.png", "rest-3.png"]
    );
}

#[test]
fn a_sheet_that_is_gone_is_read_from_the_last_records_of_it() {
    let (sheet, owner) = (sheet(), ProfileId::new());
    let character = scene(&sheet, json!({}));
    let known: Vec<ShownPicture> =
        pictures_shown(&character, Some(&now(&sheet, owner)), None, &[], &[])
            .into_iter()
            .map(|shown| shown.picture)
            .collect();
    let shown = pictures_shown(&character, None, None, &[], &known);
    assert_eq!(
        shown
            .iter()
            .map(|shown| shown.picture.id)
            .collect::<Vec<_>>(),
        known.iter().map(|picture| picture.id).collect::<Vec<_>>()
    );
}

#[test]
fn the_clips_track_moves_with_its_pictures_and_with_the_voice_only_when_a_mouth_moves() {
    let (sheet, owner) = (sheet(), ProfileId::new());
    let voice = |file: &str| {
        Some(SceneVoice {
            file: file.into(),
            start: Duration::ZERO,
            words: Some(vec![SpokenWord {
                text: "a".into(),
                start: 0,
                end: 200,
            }]),
        })
    };
    let track = |character: &PosedCharacter, shown: &[PoseKey], voice| {
        let pictures = pictures_shown(character, Some(&now(&sheet, owner)), None, &[], &[]);
        SceneTrack::new(
            shown
                .iter()
                .enumerate()
                .map(|(index, pose)| PoseAt {
                    at: Duration::from_secs(index as u64),
                    pose: *pose,
                })
                .collect(),
            CharacterPictures::of(character, &pictures).unwrap(),
            voice,
        )
    };
    let speaking = scene(&sheet, json!({}));
    let both = [PoseKey::Rest, PoseKey::Explain];
    let base = track(&speaking, &both, voice("a.mp3"));
    assert_eq!(base.files().count(), 4);
    assert_ne!(base.code(), track(&speaking, &both, voice("b.mp3")).code());
    assert_ne!(
        base.code(),
        track(&speaking, &both[..1], voice("a.mp3")).code()
    );
    let silent = scene(&sheet, json!({ "speaks": false }));
    assert_eq!(
        track(&silent, &both, voice("a.mp3")).code(),
        track(&silent, &both, voice("b.mp3")).code(),
        "a new narration does not touch a mouth that stays closed"
    );
    // Only *explain* on screen, which has no mouth.
    let alone = track(&speaking, &both[1..], voice("a.mp3"));
    assert_eq!(alone.voice, None);
    assert_eq!(alone.files().count(), 1);
}
