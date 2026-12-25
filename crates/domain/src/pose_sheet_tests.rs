use std::time::UNIX_EPOCH;

use super::*;
use crate::{ChannelId, LearnedLook};

const MEASURE: FigureMeasure = FigureMeasure {
    width: 864,
    height: 1_152,
    head_top: 60,
    head_middle: 432,
    head_width: 240,
    bottom: 1_152,
};

fn sheet() -> PoseSheet {
    PoseSheet::new(
        WorldItemId::new(),
        1,
        Look::Style(VisualStyle::FlatVector),
        UNIX_EPOCH,
    )
}

fn drawing(sheet: &PoseSheet, slot: PoseSlot) -> PoseDrawing {
    PoseDrawing {
        file: format!("{slot:?}.png"),
        provider: Provider::Gemini,
        model: "gemini-nano-banana-3".into(),
        prompt: sheet.prompt(slot, "a red fox in a coat", false).unwrap(),
        from: sheet
            .source(slot)
            .ok()
            .flatten()
            .map(|source| source.number),
        measure: MEASURE,
        mouth: None,
    }
}

fn add(sheet: &mut PoseSheet, slot: PoseSlot, state: PoseState) -> PosePictureId {
    let picture = PosePicture {
        id: PosePictureId::new(),
        number: sheet.next_number(),
        slot,
        state,
        at: UNIX_EPOCH,
        job: None,
    };
    let id = picture.id;
    sheet.pictures.push(picture);
    id
}

fn keep(sheet: &mut PoseSheet, slot: PoseSlot) -> PosePictureId {
    let drawing = drawing(sheet, slot);
    add(sheet, slot, PoseState::Kept(drawing))
}

fn wait(sheet: &mut PoseSheet, slot: PoseSlot) -> PosePictureId {
    let drawing = drawing(sheet, slot);
    add(sheet, slot, PoseState::Waiting(drawing))
}

#[test]
fn every_key_and_mouth_reads_back_from_its_code() {
    for key in PoseKey::LISTED
        .into_iter()
        .chain([PoseKey::Own(1), PoseKey::Own(12)])
    {
        assert_eq!(PoseKey::from_code(&key.code()), Some(key));
    }
    for bad in ["", "own-0", "own-01", "own-+1", "own-", "Rest", "wave"] {
        assert_eq!(PoseKey::from_code(bad), None, "{bad}");
    }
    for mouth in Mouth::ALL {
        assert_eq!(Mouth::from_code(mouth.code()), Some(mouth));
    }
}

#[test]
fn the_steps_are_three_poses_then_two_mouths_on_the_first_three() {
    assert_eq!(PoseSlot::second_step().len(), 3);
    let third = PoseSlot::third_step();
    assert_eq!(third.len(), 6);
    assert!(!third.iter().any(|slot| slot.pose.turns_away()));
}

#[test]
fn no_step_is_drawn_without_the_one_before_kept() {
    let mut sheet = sheet();
    let explain = PoseSlot::pose(PoseKey::Explain);
    let mouth = PoseSlot::mouth(PoseKey::Explain, Mouth::Wide);
    assert_eq!(sheet.can_draw(&[PoseSlot::FIRST]), Ok(()));
    assert_eq!(sheet.can_draw(&[explain]), Err(PoseSheetError::NoFirstPose));
    // Waiting is not kept.
    wait(&mut sheet, PoseSlot::FIRST);
    assert_eq!(sheet.can_draw(&[explain]), Err(PoseSheetError::NoFirstPose));
    assert_eq!(
        sheet.can_draw(&[PoseSlot::mouth(PoseKey::Rest, Mouth::Small)]),
        Err(PoseSheetError::NoFirstPose)
    );
    keep(&mut sheet, PoseSlot::FIRST);
    assert_eq!(sheet.can_draw(&PoseSlot::second_step()), Ok(()));
    assert_eq!(
        sheet.can_draw(&[explain, mouth]),
        Err(PoseSheetError::PoseNotKept(PoseKey::Explain))
    );
    keep(&mut sheet, explain);
    assert_eq!(sheet.can_draw(&[mouth]), Ok(()));
}

#[test]
fn a_step_started_again_draws_only_what_is_not_there() {
    let mut sheet = sheet();
    keep(&mut sheet, PoseSlot::FIRST);
    wait(&mut sheet, PoseSlot::pose(PoseKey::Explain));
    add(
        &mut sheet,
        PoseSlot::pose(PoseKey::Point),
        PoseState::Refused("prohibited".into()),
    );
    assert_eq!(
        sheet.not_there(&PoseSlot::second_step()),
        [
            PoseSlot::pose(PoseKey::Point),
            PoseSlot::pose(PoseKey::Think)
        ]
    );
}

#[test]
fn a_kept_pose_drops_the_old_one_with_its_mouths_and_nothing_else() {
    let mut sheet = sheet();
    let first = keep(&mut sheet, PoseSlot::FIRST);
    let first_mouth = keep(&mut sheet, PoseSlot::mouth(PoseKey::Rest, Mouth::Small));
    let explain = PoseSlot::pose(PoseKey::Explain);
    let old = keep(&mut sheet, explain);
    let old_mouth = keep(&mut sheet, PoseSlot::mouth(PoseKey::Explain, Mouth::Wide));
    let waiting_mouth = wait(&mut sheet, PoseSlot::mouth(PoseKey::Explain, Mouth::Small));
    let new = wait(&mut sheet, explain);
    let dropped: Vec<_> = sheet
        .dropped_by_keeping(new)
        .unwrap()
        .iter()
        .map(|picture| picture.id)
        .collect();
    assert_eq!(dropped, [old, old_mouth, waiting_mouth]);
    assert!(sheet.dropped_by_keeping(old).is_none(), "kept already");

    // A mouth drops only the mouth it replaces.
    let again = wait(&mut sheet, PoseSlot::mouth(PoseKey::Rest, Mouth::Small));
    let dropped = sheet.dropped_by_keeping(again).unwrap();
    assert_eq!(dropped.len(), 1);
    assert_eq!(dropped[0].id, first_mouth);
    assert_ne!(dropped[0].id, first);
}

#[test]
fn a_new_first_pose_leaves_the_others_marked_as_older() {
    let mut sheet = sheet();
    let first = keep(&mut sheet, PoseSlot::FIRST);
    let explain = keep(&mut sheet, PoseSlot::pose(PoseKey::Explain));
    let mouth = keep(&mut sheet, PoseSlot::mouth(PoseKey::Explain, Mouth::Small));
    let older = |sheet: &PoseSheet, id| sheet.older_first_pose(sheet.picture(id).unwrap());
    assert!(!older(&sheet, explain));
    sheet.pictures.retain(|picture| picture.id != first);
    let new = keep(&mut sheet, PoseSlot::FIRST);
    assert!(older(&sheet, explain));
    assert!(!older(&sheet, mouth), "a mouth follows its pose");
    assert!(!older(&sheet, new));
}

#[test]
fn a_number_is_above_every_one_there() {
    let mut sheet = sheet();
    assert_eq!(sheet.next_number(), 1);
    let first = keep(&mut sheet, PoseSlot::FIRST);
    keep(&mut sheet, PoseSlot::pose(PoseKey::Explain));
    sheet.pictures.retain(|picture| picture.id != first);
    assert_eq!(sheet.next_number(), 3);
}

#[test]
fn an_own_pose_is_named_described_and_never_reuses_a_key() {
    let mut sheet = sheet();
    let wave = sheet
        .describe_pose(" Waving ", "One hand\nraised high")
        .unwrap();
    assert_eq!(wave, PoseKey::Own(1));
    assert_eq!(sheet.gesture(wave), Some("One hand raised high"));
    sheet.own.clear();
    assert_eq!(sheet.describe_pose("Bow", "Bowing"), Ok(PoseKey::Own(2)));
    assert_eq!(
        sheet.source(PoseSlot::pose(wave)),
        Err(PoseSheetError::UnknownPose(wave))
    );
    let refused = |name: &str, gesture: &str| OwnPose::new(1, name, gesture).unwrap_err();
    assert_eq!(refused(" ", "x"), OwnPoseError::NameRequired);
    assert_eq!(refused(&"a".repeat(41), "x"), OwnPoseError::NameTooLong);
    assert_eq!(refused("a", ""), OwnPoseError::GestureRequired);
    assert_eq!(refused("a", &"a".repeat(301)), OwnPoseError::GestureTooLong);
    let floor = crate::NAME_FLOOR[0];
    assert_eq!(
        refused("a", &format!("standing as in {floor}")),
        OwnPoseError::HoldsName(floor)
    );
}

#[test]
fn a_sheet_holds_twelve_poses() {
    let mut sheet = sheet();
    for number in 1..MAX_POSES {
        sheet
            .describe_pose(&format!("Pose {number}"), "Bowing")
            .unwrap();
    }
    assert_eq!(
        sheet.describe_pose("One more", "Bowing"),
        Err(PoseSheetError::TooManyPoses)
    );
    keep(&mut sheet, PoseSlot::FIRST);
    assert_eq!(
        sheet.can_draw(&[PoseSlot::pose(PoseKey::Doubt)]),
        Err(PoseSheetError::TooManyPoses)
    );
    assert_eq!(sheet.can_draw(&[PoseSlot::pose(PoseKey::Own(1))]), Ok(()));
}

#[test]
fn a_pose_past_two_percent_is_marked_and_a_smaller_shift_is_set_right() {
    let near = FigureMeasure {
        head_top: 63,
        head_middle: 427,
        ..MEASURE
    };
    assert!(near.matches(&MEASURE));
    assert_eq!(near.shift_to(&MEASURE), PoseShift { right: 5, down: -3 });
    for far in [
        FigureMeasure {
            head_top: 84,
            ..MEASURE
        },
        FigureMeasure {
            bottom: 1_128,
            ..MEASURE
        },
        FigureMeasure {
            head_width: 258,
            ..MEASURE
        },
        FigureMeasure {
            head_middle: 450,
            ..MEASURE
        },
        FigureMeasure {
            width: 860,
            ..MEASURE
        },
    ] {
        assert!(!far.matches(&MEASURE), "{far:?}");
    }
    // Two percent itself still matches.
    assert!(
        FigureMeasure {
            head_top: 83,
            ..MEASURE
        }
        .matches(&MEASURE)
    );
    assert!(
        FigureMeasure {
            head_width: 257,
            ..MEASURE
        }
        .matches(&MEASURE)
    );
}

#[test]
fn a_new_description_marks_the_sheet_and_keeps_it() {
    let mut sheet = sheet();
    assert!(!sheet.older_description("anything"), "nothing drawn yet");
    keep(&mut sheet, PoseSlot::FIRST);
    assert!(!sheet.older_description("a red fox in a coat"));
    assert!(sheet.older_description("a grey fox in a coat"));
    assert!(sheet.older_description("a red fox"), "less of it, too");
}

#[test]
fn the_model_is_the_kept_first_poses() {
    let mut sheet = sheet();
    wait(&mut sheet, PoseSlot::FIRST);
    assert_eq!(sheet.model(), None);
    keep(&mut sheet, PoseSlot::FIRST);
    assert_eq!(sheet.model().unwrap().model(), "gemini-nano-banana-3");
}

#[test]
fn clauses_that_name_a_ground_are_left_out() {
    assert_eq!(
        figure_words("Clean line art, detailed painted backgrounds, vivid colors."),
        "Clean line art, vivid colors."
    );
    assert_eq!(
        figure_words("Soft light, on a white background."),
        "Soft light."
    );
    assert_eq!(figure_words("Traço fino, fundo liso"), "Traço fino");
    // What stands before it stays.
    assert_eq!(
        figure_words("A tall man with a red scarf, on a blue background; kind eyes"),
        "A tall man with a red scarf, kind eyes"
    );
    assert_eq!(
        figure_words("A fox with a hat against a white background."),
        "A fox with a hat."
    );
    assert_eq!(figure_words("Plain white background."), "");
    assert_eq!(figure_words("Against a background of high mountains"), "");
    // And only the ground goes, not what else the clause says.
    for (text, left) in [
        (
            "A farmer in a checkered shirt, straw hat",
            "A farmer in a checkered shirt, straw hat",
        ),
        (
            "A woman with a red scarf and a white background",
            "A woman with a red scarf",
        ),
        (
            "White background portrait of a woman with white hair",
            "portrait of a woman with white hair",
        ),
        (
            "A boy on a grey background holding a lamp.",
            "A boy holding a lamp.",
        ),
    ] {
        assert_eq!(figure_words(text), left);
    }
    assert_eq!(
        figure_words("No scene here, at all "),
        "No scene here, at all "
    );
}

/// Google's page: a mention of what is behind the figure leaves fringes.
#[test]
fn no_prompt_says_what_is_behind_the_figure() {
    let notes = Look::Notes {
        channel: Some(ChannelId::new()),
        notes: "Pastel colors, a plain white background, thick lines.".into(),
    };
    let learned = LearnedLook::new("Ink washes on a checkerboard backdrop, soft light.").unwrap();
    let looks = VisualStyle::ALL
        .into_iter()
        .map(Look::Style)
        .chain([notes, Look::Learned(learned)]);
    for look in looks {
        let mut sheet = sheet();
        sheet.look = look;
        let own = sheet
            .describe_pose("Leaning", "Leaning back, against a grey background")
            .unwrap();
        for slot in PoseKey::LISTED
            .into_iter()
            .chain([own])
            .map(PoseSlot::pose)
            .chain(Mouth::ALL.map(|mouth| PoseSlot::mouth(PoseKey::Rest, mouth)))
        {
            for portrait in [false, true] {
                let prompt = sheet
                    .prompt(slot, "a fox, in front of a blue background", portrait)
                    .unwrap()
                    .to_lowercase();
                let words: Vec<&str> = prompt.split(|c: char| !c.is_alphanumeric()).collect();
                let named = GROUND_WORDS
                    .into_iter()
                    .chain(["transparent", "slate"])
                    .find(|word| words.contains(word));
                let phrase = ["white ground", "on white", "full-frame", "whole frame"]
                    .into_iter()
                    .find(|phrase| prompt.contains(phrase));
                assert_eq!(
                    named.or(phrase),
                    None,
                    "{:?} {slot:?}: {prompt}",
                    sheet.look
                );
            }
        }
    }
}

#[test]
fn a_pose_is_asked_from_the_first_and_a_mouth_changes_nothing_else() {
    let sheet = sheet();
    let first = sheet.prompt(PoseSlot::FIRST, "a red fox", false).unwrap();
    assert!(first.starts_with("Standing relaxed"));
    assert!(first.contains("a red fox") && first.contains("Flat vector illustration"));
    assert!(first.contains("from the knees up"));
    let portrait = sheet.prompt(PoseSlot::FIRST, "a red fox", true).unwrap();
    assert!(portrait.contains("The attached picture shows the character's face"));
    let pose = sheet
        .prompt(PoseSlot::pose(PoseKey::Think), "a red fox", false)
        .unwrap();
    assert!(pose.contains("Draw the same character again") && pose.contains("Thinking"));
    let mouth = sheet
        .prompt(
            PoseSlot::mouth(PoseKey::Rest, Mouth::Wide),
            "a red fox",
            false,
        )
        .unwrap();
    assert!(mouth.starts_with("This exact picture again") && mouth.contains("wide open"));
    assert_eq!(
        sheet.prompt(PoseSlot::pose(PoseKey::Own(9)), "a red fox", false),
        None
    );
}

#[test]
fn a_picture_taken_into_use_takes_the_place_and_the_mouths_of_the_one_before() {
    let mut sheet = sheet();
    keep(&mut sheet, PoseSlot::FIRST);
    let mouth = PoseSlot::mouth(PoseKey::Rest, Mouth::Wide);
    keep(&mut sheet, mouth);
    let new = wait(&mut sheet, PoseSlot::FIRST);
    let new = sheet.picture(new).unwrap().clone();
    let after = sheet.clone().with_in_use(&new);
    assert_eq!(after.kept(PoseSlot::FIRST).unwrap().id, new.id);
    assert!(after.kept(mouth).is_none(), "a patch of the old picture");

    let new = wait(&mut sheet, mouth);
    let new = sheet.picture(new).unwrap().clone();
    let first = sheet.kept(PoseSlot::FIRST).unwrap().id;
    let after = sheet.with_in_use(&new);
    assert_eq!(after.kept(mouth).unwrap().id, new.id);
    assert_eq!(after.kept(PoseSlot::FIRST).unwrap().id, first);
}
