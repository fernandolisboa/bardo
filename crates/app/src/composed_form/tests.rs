use bardo_domain::{Composition, Cue, Design, DossierEntryId, PoseKey, PoseSheetId, Stand};

use super::*;

fn cue(at: usize, word: &str) -> Option<Cue> {
    Some(Cue {
        at,
        word: word.into(),
    })
}

#[test]
fn every_design_starts_with_the_items_it_needs_and_saves_only_once_filled() {
    for design in Design::ALL {
        let draft = ComposedDraft::new(design);
        assert_eq!(draft.design, design);
        let fewest = draft.item_limits().map_or(0, |(min, _)| min);
        assert_eq!(draft.shown_items().len(), fewest, "{design:?}");
        // An empty form never saves, whatever the design.
        let errors = draft.errors();
        assert!(!errors.is_empty(), "{design:?}");
        assert!(draft.to_composition().is_err(), "{design:?}");
    }
}

#[test]
fn a_filled_form_saves_what_the_domain_reads_and_reads_back_the_same() {
    let entry = DossierEntryId::new();
    let mut draft = ComposedDraft::new(Design::Comparison).with_decimal(',');
    draft.title = "How far the probes travelled".into();
    draft.unit = "billion km".into();
    draft.items[0].label = "Probe A".into();
    draft.items[0].value = "24,9".into();
    draft.items[0].entry = Some(entry);
    draft.items[0].cue = cue(2, "first");
    draft.items[1].label = "Probe B".into();
    draft.items[1].value = "20,8".into();
    draft.footnote = "As of 2026".into();
    let composition = draft.to_composition().unwrap();
    // The decimal mark typed is kept as the plain decimal.
    assert_eq!(
        composition.to_json(),
        Composition::read(&composition.to_json()).unwrap().to_json()
    );
    assert!(composition.to_json().contains(r#""value":"24.9""#));
    assert_eq!(composition.values()[0].entry, Some(entry));
    // The form of a saved composition gives it back unchanged, its numbers
    // shown with the language's mark.
    let again = ComposedDraft::of(&composition).with_decimal(',');
    assert_eq!(again.items[0].value, "24,9");
    assert_eq!(again.to_composition().unwrap(), composition);
}

#[test]
fn a_thousands_separator_is_refused_in_either_language() {
    let mut draft = ComposedDraft::new(Design::KeyNumber);
    // English: the comma groups thousands.
    draft.value = "1,500".into();
    assert_eq!(
        draft.errors().field(DraftField::Value),
        Some(FieldProblem::NotANumber)
    );
    draft.value = "1500.5".into();
    assert_eq!(draft.errors().field(DraftField::Value), None);
    // Portuguese: the point groups thousands, the comma is the decimal.
    let mut draft = draft.with_decimal(',');
    assert_eq!(draft.value, "1500,5");
    draft.value = "1.500".into();
    assert_eq!(
        draft.errors().field(DraftField::Value),
        Some(FieldProblem::NotANumber)
    );
    draft.value = "24,9".into();
    assert_eq!(draft.errors().field(DraftField::Value), None);
}

#[test]
fn each_field_is_refused_as_the_domain_refuses_it() {
    let mut draft = ComposedDraft::new(Design::KeyNumber);
    draft.value = "1,977.5".into();
    draft.prefix = "US$ 1234".into();
    draft.caption = "Line\nbreak".into();
    draft.unit = "km ✈".into();
    let errors = draft.errors();
    assert_eq!(
        errors.field(DraftField::Value),
        Some(FieldProblem::NotANumber)
    );
    assert_eq!(
        errors.field(DraftField::Prefix),
        Some(FieldProblem::TooLong(6))
    );
    assert_eq!(
        errors.field(DraftField::Caption),
        Some(FieldProblem::NotOneLine)
    );
    assert_eq!(
        errors.field(DraftField::Unit),
        Some(FieldProblem::NotDrawable('✈'))
    );
    assert_eq!(errors.field(DraftField::Title), None, "optional here");

    // A title design needs its title; a number keeps its zeros as typed.
    let mut title = ComposedDraft::new(Design::Title);
    assert_eq!(
        title.errors().field(DraftField::Title),
        Some(FieldProblem::Required)
    );
    title.title = "Chapter two".into();
    assert!(title.errors().is_empty());
    let mut zero = ComposedDraft::new(Design::KeyNumber);
    zero.value = "007".into();
    assert_eq!(
        zero.errors().field(DraftField::Value),
        Some(FieldProblem::NotANumber)
    );
    zero.value = "24.90".into();
    assert!(zero.errors().is_empty());
}

#[test]
fn cues_never_go_back_and_the_form_offers_only_the_words_between() {
    let mut draft = ComposedDraft::new(Design::RankedList);
    draft.add_item();
    draft.add_item();
    draft.title = "Biggest moons".into();
    for (index, item) in draft.items.iter_mut().enumerate() {
        item.text = format!("Moon {index}");
    }
    assert_eq!(
        draft.cue_slots(),
        [
            CueSlot::Title,
            CueSlot::Item(0),
            CueSlot::Item(1),
            CueSlot::Item(2)
        ]
    );
    draft.set_cue(CueSlot::Item(0), cue(3, "three"));
    draft.set_cue(CueSlot::Item(2), cue(7, "seven"));
    assert_eq!(draft.cue_range(CueSlot::Title, 10), 0..4);
    assert_eq!(draft.cue_range(CueSlot::Item(1), 10), 3..8);
    assert_eq!(draft.cue_range(CueSlot::Item(2), 10), 3..10);
    assert!(draft.errors().is_empty());
    // One set going back anyway (a narration changed) is refused whole.
    draft.set_cue(CueSlot::Item(1), cue(1, "one"));
    assert_eq!(draft.errors().form, Some(FormProblem::CuesGoBack));
    // A title left empty takes no cue, and its slot goes.
    draft.set_cue(CueSlot::Item(1), None);
    draft.title_cue = cue(0, "zero");
    draft.title.clear();
    assert_eq!(draft.cue_slots()[0], CueSlot::Item(0));
    assert!(draft.to_composition().unwrap().title_cue.is_none());
}

#[test]
fn blank_items_go_where_the_new_design_takes_fewer() {
    let mut draft = ComposedDraft::new(Design::RankedList);
    while draft.can_add_item() {
        draft.add_item();
    }
    assert_eq!(draft.shown_items().len(), limits::LINES.1);
    draft.items[6].text = "The last line".into();
    let bars = draft.with_design(Design::Comparison);
    assert_eq!(bars.shown_items().len(), limits::BARS.1);
    assert_eq!(bars.shown_items()[5].text, "The last line");
}

#[test]
fn turning_to_another_design_keeps_what_was_typed() {
    let mut draft = ComposedDraft::new(Design::Timeline);
    draft.title = "Voyager".into();
    draft.items[0].when = "1977".into();
    draft.items[0].text = "Launch".into();
    draft.items[1].when = "1990".into();
    draft.items[1].text = "Pale blue dot".into();
    let timeline = draft.to_composition().unwrap();
    let list = draft.clone().with_design(Design::RankedList);
    assert_eq!(list.items.len(), 2, "nothing dropped");
    let back = list.with_design(Design::Timeline);
    assert_eq!(back.to_composition().unwrap(), timeline);
}

#[test]
fn items_are_added_and_removed_within_the_designs_limits() {
    let mut draft = ComposedDraft::new(Design::Comparison);
    assert!(!draft.can_remove_item());
    draft.remove_item(0);
    assert_eq!(draft.items.len(), 2);
    for _ in 0..10 {
        draft.add_item();
    }
    assert_eq!(draft.items.len(), 6);
    assert!(!draft.can_add_item());
    draft.remove_item(5);
    assert_eq!(draft.items.len(), 5);
    let quote = ComposedDraft::new(Design::Quote);
    assert!(!quote.can_add_item() && quote.shown_items().is_empty());
}

#[test]
fn entries_sit_on_the_values_of_each_design() {
    let entry = DossierEntryId::new();
    let mut quote = ComposedDraft::new(Design::Quote);
    quote.quotation = "We are a way for the cosmos to know itself.".into();
    quote.by = "Carl Sagan".into();
    assert_eq!(quote.entry_slots(), [EntrySlot::Main]);
    quote.set_entry(EntrySlot::Main, Some(entry));
    quote.set_cue(CueSlot::By, cue(4, "sagan"));
    let saved = quote.to_composition().unwrap();
    assert_eq!(saved.values()[0].entry, Some(entry));
    assert!(ComposedDraft::new(Design::Title).entry_slots().is_empty());
    assert_eq!(
        ComposedDraft::new(Design::Timeline).entry_slots(),
        [EntrySlot::Item(0), EntrySlot::Item(1)]
    );
}

/// A character with its title and one more pose on the fourth word.
fn posed() -> ComposedDraft {
    let mut draft = ComposedDraft::new(Design::Character);
    draft.character.sheet = Some(PoseSheetId::new());
    draft.title = "Why the signal fades".into();
    let slot = draft.add_pose(PoseKey::Point).unwrap();
    draft.set_cue(slot, cue(3, "three"));
    draft
}

#[test]
fn a_character_reads_back_as_it_was_saved_and_needs_no_text() {
    let mut draft = posed();
    draft.character.stand = Stand::Right;
    draft.character.flip = true;
    draft.character.speaks = false;
    draft.add_item();
    draft.items[0].text = "Signals weaken with distance".into();
    let composition = draft.to_composition().unwrap();
    assert_eq!(ComposedDraft::of(&composition), draft);
    let character = composition.character().unwrap();
    assert_eq!(character.poses.len(), 2);
    assert!(character.flip && !character.speaks);

    let mut alone = ComposedDraft::new(Design::Character);
    assert_eq!(alone.errors().form, Some(FormProblem::NoCharacter));
    alone.character.sheet = Some(PoseSheetId::new());
    assert!(alone.to_composition().is_ok(), "a character alone");
}

/// The lines another design asked for and nobody wrote do not follow.
#[test]
fn turning_to_a_character_brings_only_the_lines_written() {
    let mut draft = ComposedDraft::new(Design::RankedList);
    draft.items[0].text = "The far one".into();
    let draft = draft.with_design(Design::Character);
    assert_eq!(draft.items.len(), 1);
    assert_eq!(draft.items[0].text, "The far one");
}

#[test]
fn poses_go_by_each_others_words_and_texts_by_theirs() {
    let mut draft = posed();
    let last = draft.add_pose(PoseKey::Think).unwrap();
    assert_eq!(draft.cue_range(last, 10), 3..10);
    assert_eq!(draft.cue_range(CueSlot::Title, 10), 0..10, "a track apart");
    draft.set_cue(CueSlot::Title, cue(6, "six"));
    assert_eq!(draft.cue_range(CueSlot::Pose(1), 10), 0..10);
    draft.set_cue(last, cue(7, "seven"));
    assert_eq!(draft.cue_range(CueSlot::Pose(1), 10), 0..8);
    assert!(draft.errors().is_empty());
}

/// A pose just added has no word: it does not save, and the preview shows
/// the others meanwhile.
#[test]
fn a_pose_waits_for_its_word() {
    let mut draft = posed();
    draft.add_pose(PoseKey::Think).unwrap();
    assert_eq!(draft.errors().poses, vec![2]);
    assert!(draft.to_composition().is_err());
    assert_eq!(draft.preview_poses(), vec![0, 1]);
    let preview = draft.preview_composition().unwrap();
    assert_eq!(preview.character().unwrap().poses.len(), 2);

    // The first one left out hands its place to the next, from the start.
    draft.remove_pose(2);
    draft.remove_pose(0);
    assert_eq!(draft.character.poses.len(), 1);
    assert_eq!(draft.character.poses[0].pose, PoseKey::Point);
    assert!(draft.character.poses[0].cue.is_none());
    draft.remove_pose(0);
    assert_eq!(draft.character.poses.len(), 1, "one always stays");
    while draft.can_add_pose() {
        draft.add_pose(PoseKey::Think);
    }
    assert_eq!(draft.character.poses.len(), 6);
    assert_eq!(draft.add_pose(PoseKey::Rest), None);
}

/// Every field of the form, in a design that reads few of them: what
/// another design would show is kept too.
#[test]
fn a_form_not_saved_is_read_back_as_it_was() {
    for design in Design::ALL {
        let mut draft = ComposedDraft::new(design).with_decimal(',');
        draft.title = " Half a \"title\"".into();
        draft.title_cue = cue(1, "half");
        draft.subtitle = "Sub".into();
        draft.subtitle_cue = cue(2, "sub");
        draft.footnote = "Nasa".into();
        draft.value = "1,5,".into();
        draft.prefix = "~".into();
        draft.unit = "km".into();
        draft.caption = "far".into();
        draft.count = false;
        draft.grouping = false;
        draft.entry = Some(DossierEntryId::new());
        draft.cue = cue(3, "far");
        draft.items = vec![
            DraftItem {
                label: "A".into(),
                value: "2,".into(),
                text: "first".into(),
                when: "1969".into(),
                entry: Some(DossierEntryId::new()),
                cue: cue(4, "first"),
            },
            DraftItem::default(),
            DraftItem::default(),
        ];
        draft.numbered = false;
        draft.descending = true;
        draft.quotation = "Go\nthere".into();
        draft.by = "Ana".into();
        draft.role = "pilot".into();
        draft.by_cue = cue(5, "ana");
        draft.character = CharacterDraft {
            sheet: Some(PoseSheetId::new()),
            poses: vec![
                ShownPose {
                    pose: PoseKey::Think,
                    cue: None,
                },
                ShownPose {
                    pose: PoseKey::Own(2),
                    cue: cue(6, "think"),
                },
            ],
            speaks: false,
            stand: Stand::Left,
            flip: true,
            backdrop: Some(ReferencePictureId::new()),
        };
        for put_aside in [false, true] {
            let kept = KeptDraft {
                draft: draft.clone(),
                put_aside,
            };
            assert_eq!(KeptDraft::read(&kept.to_text()), Some(kept), "{design:?}");
        }
        let kept = KeptDraft {
            draft: ComposedDraft::new(design),
            put_aside: false,
        };
        assert_eq!(KeptDraft::read(&kept.to_text()), Some(kept), "{design:?}");
    }
}

/// What was typed for a design that is not the one picked is more than the
/// composition keeps; the room another design makes for its items is not.
#[test]
fn a_form_holds_what_was_typed_for_another_design() {
    let mut draft = ComposedDraft::new(Design::Title);
    draft.title = "Launch".into();
    let stored = draft.to_composition().unwrap();
    assert!(!draft.holds_more_than(&stored));
    draft = draft.with_design(Design::Comparison);
    draft = draft.with_design(Design::Title);
    assert!(!draft.holds_more_than(&stored));
    draft.quotation = "One small step".into();
    assert_eq!(draft.to_composition().as_ref(), Ok(&stored));
    assert!(draft.holds_more_than(&stored));
    let blank = ComposedDraft::new(Design::Title);
    assert_eq!(
        draft.filled_elsewhere(&blank),
        [(
            Design::Quote,
            DraftField::Quotation,
            "One small step".to_owned()
        )]
    );
}

/// A form kept by another Bardo: what it lacks is as in an empty form, and
/// one laid out in a way this one does not know is not guessed at.
#[test]
fn a_form_kept_by_another_version_is_read_or_refused() {
    let read = |text: &str| KeptDraft::read(text).map(|kept| kept.draft);
    let old = read(r#"{"layout":1,"design":"ranked_list","title":"Three","novel":4}"#);
    let mut expected = ComposedDraft::new(Design::RankedList);
    expected.title = "Three".into();
    assert_eq!(old, Some(expected));
    for unknown in [
        "",
        "[]",
        r#"{"design":"title"}"#,
        r#"{"layout":2,"design":"title"}"#,
        r#"{"layout":1,"design":"hologram"}"#,
    ] {
        assert_eq!(read(unknown), None, "{unknown}");
    }
}
