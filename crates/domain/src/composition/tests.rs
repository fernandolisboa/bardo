use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use serde_json::json;

use super::*;
use crate::{
    AspectRatio, ContentLanguage, Dossier, DossierEntry, EntryFields, EntryKind, EntryState,
    Graphics, Mark, Marks, STARTING_GRAPHICS, VideoProjectId, WordTiming, WordTimings,
};

fn read(value: serde_json::Value) -> Result<Composition, CompositionError> {
    Composition::read(&value.to_string())
}

fn comparison() -> serde_json::Value {
    json!({
        "format": 1,
        "design": "comparison",
        "title": "How far the probes travelled",
        "unit": "billion km",
        "items": [
            { "label": "Probe A", "value": "24.9", "cue": { "at": 6, "word": "first" } },
            { "label": "Probe B", "value": "20.8", "cue": { "at": 11, "word": "second" } }
        ],
        "footnote": "As of 2026"
    })
}

fn with(mut value: serde_json::Value, key: &str, field: serde_json::Value) -> serde_json::Value {
    value[key] = field;
    value
}

fn ms(millis: u64) -> Duration {
    Duration::from_millis(millis)
}

/// One composition of each of the first six designs.
fn six() -> [serde_json::Value; 6] {
    [
        json!({ "format": 1, "design": "title", "title": "Chapter two",
                "subtitle": "The long way home", "subtitle_cue": { "at": 2, "word": "home" } }),
        json!({ "format": 1, "design": "key_number", "value": "1977", "grouping": false,
                "count": false, "prefix": "US$", "unit": "launches", "caption": "In one year",
                "entry": "0b8f6a52-3c1e-4d7a-9f20-5e6b1c2d3a41" }),
        comparison(),
        json!({ "format": 1, "design": "ranked_list", "title": "Top three",
                "descending": true, "numbered": false,
                "items": [{ "text": "Jupiter" }, { "text": "Saturn" }, { "text": "Uranus" }] }),
        json!({ "format": 1, "design": "timeline",
                "items": [{ "when": "1977", "text": "Launch" },
                          { "when": "Late Cretaceous", "text": "Before people" }] }),
        json!({ "format": 1, "design": "quote", "text": "Look again at that dot.",
                "by": "A writer", "role": "Astronomer", "by_cue": { "at": 4, "word": "said" } }),
    ]
}

#[test]
fn every_design_reads_and_writes_back_the_same() {
    let compositions = six();
    for (value, design) in compositions.into_iter().zip(Design::PLAIN) {
        let composition = read(value.clone()).unwrap();
        assert_eq!(composition.design(), design);
        assert_eq!(Design::from_code(design.code()), Some(design));
        let written = composition.to_json();
        assert_eq!(Composition::read(&written).unwrap(), composition);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&written).unwrap(),
            value,
            "{design:?} keeps every field as given, defaults left out"
        );
    }
}

#[test]
fn the_format_rule_keeps_a_newer_composition_as_stored() {
    let newer = r#"{"format":3,"design":"map","whatever":[1,2]}"#;
    assert_eq!(Composition::read(newer), Err(CompositionError::Newer(3)));
    let stored = StoredComposition::read(newer.to_owned());
    assert!(stored.is_newer());
    assert_eq!(stored.text(), newer, "never rewritten");
    assert_eq!(stored.composition(), None);
    let copied = stored.clone().with_entries(&HashMap::new());
    assert_eq!(copied, stored, "copied untouched");

    let broken = r#"{"format":1,"design":"title"}"#;
    let stored = StoredComposition::read(broken.to_owned());
    assert_eq!(
        stored,
        StoredComposition::Unreadable {
            text: broken.into()
        }
    );

    assert_eq!(
        read(json!({ "design": "title", "title": "A" })),
        Err(CompositionError::Missing("format".into()))
    );
    for format in [json!(0), json!("1"), json!(1.5), json!(-1)] {
        assert_eq!(
            read(json!({ "format": format, "design": "title", "title": "A" })),
            Err(CompositionError::BadFormat),
            "{format}"
        );
    }
}

#[test]
fn unknown_and_reserved_designs_are_refused() {
    assert_eq!(
        read(with(comparison(), "design", json!("pie"))),
        Err(CompositionError::UnknownDesign("pie".into()))
    );
    for reserved in RESERVED_DESIGNS {
        assert_eq!(
            read(with(comparison(), "design", json!(reserved))),
            Err(CompositionError::ReservedDesign(reserved.into()))
        );
    }
}

#[test]
fn an_unknown_key_anywhere_refuses_the_whole_composition() {
    assert_eq!(
        read(with(comparison(), "colour", json!("red"))),
        Err(CompositionError::UnknownKey("colour".into()))
    );
    let mut value = comparison();
    value["items"][1]["note"] = json!("x");
    assert_eq!(
        read(value),
        Err(CompositionError::UnknownKey("items[1].note".into()))
    );
    let mut value = comparison();
    value["items"][0]["cue"]["time"] = json!(3);
    assert_eq!(
        read(value),
        Err(CompositionError::UnknownKey("items[0].cue.time".into()))
    );
    assert_eq!(
        read(json!({ "format": 1, "design": "quote", "title": "No", "text": "A", "by": "B" })),
        Err(CompositionError::UnknownKey("title".into())),
        "a quote has no title"
    );
    assert_eq!(
        read(json!({ "format": 1, "design": "title", "title": "A", "value": "3" })),
        Err(CompositionError::UnknownKey("value".into())),
        "a field of another design"
    );
}

#[test]
fn a_comparison_has_one_unit_for_every_bar() {
    let mut value = comparison();
    value["items"][0]["unit"] = json!("km");
    assert_eq!(read(value), Err(CompositionError::UnitPerBar));
}

#[test]
fn missing_fields_wrong_types_and_counts_are_refused() {
    assert_eq!(
        read(json!({ "format": 1, "design": "title" })),
        Err(CompositionError::Missing("title".into()))
    );
    assert_eq!(
        read(with(comparison(), "title", json!(3))),
        Err(CompositionError::WrongType("title".into()))
    );
    assert_eq!(
        read(with(comparison(), "grouping", json!("no"))),
        Err(CompositionError::WrongType("grouping".into()))
    );
    let mut value = comparison();
    value["items"][0]["value"] = json!(24.9);
    assert_eq!(
        read(value),
        Err(CompositionError::WrongType("items[0].value".into())),
        "a number is text, so no float ever changes it"
    );
    let mut value = comparison();
    value["items"][0]["entry"] = json!("not-a-uuid");
    assert_eq!(
        read(value),
        Err(CompositionError::WrongType("items[0].entry".into()))
    );
    let bars = |count: usize| {
        json!(
            (0..count)
                .map(|i| json!({ "label": format!("Bar {i}"), "value": "1" }))
                .collect::<Vec<_>>()
        )
    };
    for count in [1, 7] {
        assert_eq!(
            read(with(comparison(), "items", bars(count))),
            Err(CompositionError::Count {
                field: "items".into(),
                min: 2,
                max: 6
            })
        );
    }
    assert!(read(with(comparison(), "items", bars(6))).is_ok());
    assert_eq!(
        read(json!({ "format": 1, "design": "ranked_list", "items": [] })),
        Err(CompositionError::Count {
            field: "items".into(),
            min: 1,
            max: 7
        })
    );
    assert_eq!(
        read(json!({ "format": 1, "design": "timeline", "items": [{ "when": "1", "text": "a" }] })),
        Err(CompositionError::Count {
            field: "items".into(),
            min: 2,
            max: 8
        })
    );
    assert_eq!(
        Composition::read("[1, 2]"),
        Err(CompositionError::NotAnObject)
    );
    assert_eq!(Composition::read("{"), Err(CompositionError::NotAnObject));
}

#[test]
fn every_limit_is_held_and_nothing_is_cut() {
    let cases: [(serde_json::Value, &str, usize); 6] = [
        (comparison(), "title", limits::TITLE),
        (comparison(), "footnote", limits::FOOTNOTE),
        (comparison(), "unit", limits::COMPARISON_UNIT),
        (
            json!({ "format": 1, "design": "key_number", "value": "1" }),
            "caption",
            limits::CAPTION,
        ),
        (
            json!({ "format": 1, "design": "key_number", "value": "1" }),
            "prefix",
            limits::PREFIX,
        ),
        (
            json!({ "format": 1, "design": "quote", "text": "a", "by": "b" }),
            "role",
            limits::ROLE,
        ),
    ];
    for (value, key, max) in cases {
        // Accented letters count once.
        let fits = "é".repeat(max);
        let composition = read(with(value.clone(), key, json!(fits))).unwrap();
        assert!(composition.to_json().contains(&fits), "{key} kept whole");
        assert_eq!(
            read(with(value, key, json!("é".repeat(max + 1)))),
            Err(CompositionError::Text {
                field: key.into(),
                refusal: TextRefusal::TooLong
            }),
            "{key}"
        );
    }
    let mut value = comparison();
    value["items"][0]["label"] = json!("x".repeat(limits::LABEL + 1));
    assert!(
        matches!(read(value), Err(CompositionError::Text { field, .. }) if field == "items[0].label")
    );
}

#[test]
fn text_is_nfc_one_line_visible_and_drawable() {
    let title = |text: &str| read(with(comparison(), "title", json!(text)));
    // Decomposed é (e + U+0301) is composed, and the text trimmed.
    let composed = title("  Cafe\u{301} da manhã ").unwrap();
    assert_eq!(composed.title.as_deref(), Some("Café da manhã"));
    let refusal = |text: &str| match title(text) {
        Err(CompositionError::Text { refusal, .. }) => Some(refusal),
        _ => None,
    };
    assert_eq!(refusal("   "), Some(TextRefusal::Empty));
    assert_eq!(refusal("two\nlines"), Some(TextRefusal::LineBreak));
    assert_eq!(refusal("two\u{2028}lines"), Some(TextRefusal::LineBreak));
    for invisible in [
        '\u{200b}', '\u{200d}', '\u{200f}', '\u{202e}', '\u{2066}', '\u{feff}', '\u{ad}', '\u{7}',
    ] {
        assert_eq!(
            refusal(&format!("a{invisible}b")),
            Some(TextRefusal::Invisible),
            "U+{:04X}",
            u32::from(invisible)
        );
    }
    assert_eq!(
        refusal("e\u{301}\u{302}\u{303}\u{304}"),
        Some(TextRefusal::TooManyMarks)
    );
    assert_eq!(
        refusal("q\u{301}"),
        Some(TextRefusal::NotDrawable('\u{301}'))
    );
    assert_eq!(refusal("日本"), Some(TextRefusal::NotDrawable('日')));
    assert_eq!(refusal("a 🚀"), Some(TextRefusal::NotDrawable('🚀')));
    assert_eq!(refusal("ŝ"), Some(TextRefusal::NotDrawable('ŝ')));
    assert_eq!(refusal("1′"), Some(TextRefusal::NotDrawable('′')));
    for fine in [
        "Łódź – „Ü“ … €5 • 10° ± 2 × 3",
        "São Paulo — “quoted”",
        "Œuvre ŠÉĆ ő ű",
    ] {
        assert!(title(fine).is_ok(), "{fine}");
    }
}

#[test]
fn the_drawable_set_is_an_explicit_list() {
    let set: Vec<char> = drawable_set().collect();
    assert!(set.iter().all(|c| is_drawable(*c)));
    assert_eq!(set.first(), Some(&' '));
    assert!(set.contains(&'ã') && set.contains(&'ő') && set.contains(&'€'));
    assert!(!set.contains(&'\u{ad}') && !set.contains(&'ĉ') && !set.contains(&'′'));
    // Basic Latin 95, Latin-1 95, Latin Extended-A 107, 11 signs.
    assert_eq!(set.len(), 95 + 95 + 107 + DRAWABLE_SIGNS.chars().count());
}

#[test]
fn numbers_are_plain_decimals_kept_as_written() {
    for fine in ["24.9", "1977", "0.75", "24.90", "0", "999999999999999"] {
        assert_eq!(Decimal::parse(fine).unwrap().as_str(), fine);
    }
    for wrong in [
        "",
        "000123",
        "-3",
        "+3",
        "1e5",
        "1.2.3",
        ".5",
        "5.",
        "1,5",
        "1 000",
        "12.3456",
        "1234567890123456",
        "٣",
    ] {
        assert_eq!(Decimal::parse(wrong), Err(NotDecimal), "{wrong:?}");
    }
    let mut value = comparison();
    value["items"][1]["value"] = json!("1e3");
    assert_eq!(
        read(value),
        Err(CompositionError::NotDecimal("items[1].value".into()))
    );
}

#[test]
fn numbers_are_written_as_the_videos_language_writes_them() {
    let number = |text: &str| Decimal::parse(text).unwrap();
    use ContentLanguage::*;
    assert_eq!(number("24.9").written(English, true), "24.9");
    assert_eq!(number("24.9").written(Portuguese, true), "24,9");
    assert_eq!(
        number("24.90").written(Portuguese, true),
        "24,90",
        "never padded or cut"
    );
    assert_eq!(number("1250000").written(English, true), "1,250,000");
    assert_eq!(number("1250000.5").written(Portuguese, true), "1.250.000,5");
    assert_eq!(number("12500").written(French, true), "12\u{a0}500");
    assert_eq!(
        number("1977").written(Portuguese, true),
        "1977",
        "four digits stay together"
    );
    assert_eq!(number("19770").written(English, false), "19770");
}

#[test]
fn number_tokens_are_whole_numbers_never_parts_of_one() {
    use ContentLanguage::*;
    let value = |text: &str| Decimal::parse(text).unwrap().value();
    let tokens = number_tokens(
        "Launched in 1977, it is 24,9 bilhões de km away.",
        Portuguese,
    );
    assert_eq!(tokens, [value("1977"), value("24.9")]);
    assert!(!tokens.contains(&value("9")), "9 is not read inside 1977");
    assert!(!tokens.contains(&value("249")));
    assert_eq!(
        number_tokens("It travelled 24.9 billion km, 1,250 days.", English),
        [value("24.9"), value("1250")]
    );
    assert_eq!(
        number_tokens("1.250 dias; 2.490 km.", Portuguese),
        [value("1250"), value("2490")]
    );
    assert!(!number_tokens("2.490 km", Portuguese).contains(&value("24.9")));
    assert_eq!(number_tokens("twenty-five probes", English), []);
    assert_eq!(
        number_tokens("an A320 and Mark2", English),
        [],
        "names are not numbers"
    );
    assert_eq!(
        number_tokens("24.9km in the 1970s", English),
        [value("24.9"), value("1970")],
        "a unit glued after a number leaves it one"
    );
    assert_eq!(
        number_tokens("24\u{202f}900 km", ContentLanguage::French),
        [value("24900")]
    );
    assert_eq!(
        number_tokens("1,2,3", Portuguese),
        [],
        "two decimal marks read as none"
    );
    assert_eq!(value("24.90"), value("24.9"));
    // The value check still reads a fraction's digits: *5½* is not *3*.
    assert_eq!(
        number_tokens("5½ hours, 10² km", English),
        [value("5"), value("10")]
    );
    assert_eq!(
        number_tokens("007", English),
        [value("7")],
        "a token's zeros"
    );
}

fn words(list: &[(&str, u64)]) -> SceneWords {
    SceneWords::new(
        list.iter()
            .map(|(word, start)| SceneWord {
                word: fold_word(word),
                start: ms(*start),
            })
            .collect(),
    )
}

#[test]
fn a_cue_holds_while_its_word_is_there() {
    let scene = words(&[
        ("The", 0),
        ("first", 400),
        ("Probe,", 800),
        ("Ünïque", 1_200),
    ]);
    let cue = Cue::on(&scene, 1).unwrap();
    assert_eq!(
        cue,
        Cue {
            at: 1,
            word: "first".into()
        }
    );
    assert!(cue.holds(&scene));
    assert_eq!(cue.time(&scene), Some(ms(400)));
    assert_eq!(Cue::on(&scene, 3).unwrap().word, "unique");
    assert_eq!(Cue::on(&scene, 4), None);

    let changed = words(&[("The", 0), ("second", 400)]);
    assert!(!cue.holds(&changed), "another word at its index");
    assert_eq!(cue.time(&changed), None, "acts as none, never moves");
    let past = Cue {
        at: 9,
        word: "first".into(),
    };
    assert!(!past.holds(&scene));
    assert_eq!(fold_word(&"á".repeat(60)), "a".repeat(MAX_CUE_WORD));
}

#[test]
fn scene_words_are_the_narrations_words_starting_in_the_scene() {
    let text = "One two three four";
    let timing = |range: std::ops::Range<usize>, start: u64| WordTiming {
        text: range,
        start: ms(start),
        end: ms(start + 300),
    };
    let timings = WordTimings::restore(
        text,
        vec![
            timing(0..3, 0),
            timing(4..7, 1_000),
            timing(8..13, 2_000),
            timing(14..18, 3_000),
        ],
    )
    .unwrap();
    let scene = SceneWords::of(text, &timings, ms(1_000), ms(3_000));
    assert_eq!(
        scene.words(),
        [
            SceneWord {
                word: "two".into(),
                start: ms(0)
            },
            SceneWord {
                word: "three".into(),
                start: ms(1_000)
            },
        ]
    );
}

#[test]
fn cues_never_go_back_and_must_be_folded() {
    let mut value = comparison();
    value["items"][1]["cue"]["at"] = json!(2);
    assert_eq!(
        read(value),
        Err(CompositionError::CuesGoBack("element 2".into()))
    );
    let mut value = comparison();
    value["title_cue"] = json!({ "at": 9, "word": "how" });
    assert_eq!(
        read(value),
        Err(CompositionError::CuesGoBack("element 1".into())),
        "the title comes first"
    );
    let same = with(
        comparison(),
        "title_cue",
        json!({ "at": 6, "word": "first" }),
    );
    assert!(read(same).is_ok(), "two elements on one word");
    let quote = json!({ "format": 1, "design": "quote", "text": "A", "by": "B",
                        "cue": { "at": 5, "word": "a" }, "by_cue": { "at": 4, "word": "b" } });
    assert!(
        matches!(read(quote), Err(CompositionError::CuesGoBack(_))),
        "attribution after"
    );
    for cue in [
        json!({ "at": 1, "word": "First" }),
        json!({ "at": 1, "word": "" }),
        json!({ "at": 1, "word": "first," }),
        json!({ "at": 1, "word": "a".repeat(41) }),
    ] {
        assert_eq!(
            read(with(comparison(), "title_cue", cue.clone())),
            Err(CompositionError::BadCue("title_cue".into())),
            "{cue}"
        );
    }
    assert_eq!(
        read(with(
            comparison(),
            "title_cue",
            json!({ "at": -1, "word": "a" })
        )),
        Err(CompositionError::WrongType("title_cue.at".into()))
    );
    assert_eq!(
        read(with(comparison(), "title_cue", json!({ "word": "a" }))),
        Err(CompositionError::Missing("title_cue.at".into()))
    );
}

#[test]
fn elements_enter_on_their_words_and_the_rest_with_the_scene() {
    let composition = read(comparison()).unwrap();
    let mut scene: Vec<(&str, u64)> = (0..12).map(|i| ("w", i * 250)).collect();
    scene[6] = ("first", 1_500);
    scene[11] = ("second", 2_750);
    let scene = words(&scene);
    let elements = composition.elements();
    assert_eq!(elements.len(), 3, "title and two bars");
    assert_eq!(
        entrances(&elements, &scene, ms(6_000)),
        [
            Entrance::At {
                time: ms(0),
                motion: ElementMotion::Entrance
            },
            Entrance::At {
                time: ms(1_500),
                motion: ElementMotion::Count
            },
            Entrance::At {
                time: ms(2_750),
                motion: ElementMotion::Count
            },
        ]
    );
    // A list with no cues enters 0.15 s apart, in order.
    let list = read(json!({ "format": 1, "design": "ranked_list",
        "items": [{ "text": "a" }, { "text": "b" }, { "text": "c" }] }))
    .unwrap();
    assert_eq!(
        entrances(&list.elements(), &scene, ms(6_000)),
        [ms(0), ms(150), ms(300)].map(|time| Entrance::At {
            time,
            motion: ElementMotion::Entrance
        })
    );
}

#[test]
fn late_cues_settle_before_the_end_and_a_short_scene_shows_them_settled() {
    let composition = read(comparison()).unwrap();
    let mut scene: Vec<(&str, u64)> = (0..12).map(|i| ("w", i * 250)).collect();
    scene[6] = ("first", 1_500);
    scene[11] = ("second", 2_750);
    let scene = words(&scene);
    // 3 s: a count must start by 3 - 0.8 - 0.3 = 1.9 s.
    assert_eq!(
        entrances(&composition.elements(), &scene, ms(3_000)),
        [
            Entrance::At {
                time: ms(0),
                motion: ElementMotion::Entrance
            },
            Entrance::At {
                time: ms(1_500),
                motion: ElementMotion::Count
            },
            Entrance::At {
                time: ms(1_900),
                motion: ElementMotion::Count
            },
        ]
    );
    // 1 s: a count (1.1 s) cannot settle, an entrance (0.75 s) can.
    assert_eq!(
        entrances(&composition.elements(), &scene, ms(1_000)),
        [
            Entrance::At {
                time: ms(0),
                motion: ElementMotion::Entrance
            },
            Entrance::Settled,
            Entrance::Settled,
        ]
    );
    let stop = |entrance: Entrance| match entrance {
        Entrance::At { time, motion } => time + motion.length() + SETTLE,
        Entrance::Settled => Duration::ZERO,
    };
    for length in (0..60).map(|tenth| ms(tenth * 100)) {
        for entrance in entrances(&composition.elements(), &scene, length) {
            assert!(stop(entrance) <= length, "nothing moves at {length:?}");
        }
    }
}

#[test]
fn a_cue_moves_to_the_proportional_word_of_a_version() {
    let version = words(&[("a", 0), ("b", 1), ("c", 2), ("d", 3), ("e", 4)]);
    let cue = |at: usize| Cue {
        at,
        word: "x".into(),
    };
    // Word k of 10 becomes word round(k·5/10) of 5.
    assert_eq!(cue(0).moved(10, &version).unwrap().at, 0);
    assert_eq!(cue(3).moved(10, &version).unwrap().at, 2);
    assert_eq!(
        cue(4).moved(10, &version).unwrap(),
        Cue {
            at: 2,
            word: "c".into()
        }
    );
    assert_eq!(
        cue(9).moved(10, &version).unwrap().at,
        4,
        "the last word at most"
    );
    assert_eq!(cue(1).moved(10, &SceneWords::default()), None);
    let moved = read(comparison()).unwrap().with_cues_moved(12, &version);
    assert!(moved.check_cue_order().is_ok());
    let Body::Comparison { items, .. } = &moved.body else {
        unreachable!()
    };
    assert_eq!(
        items[0].cue,
        Some(Cue {
            at: 3,
            word: "d".into()
        })
    );
    assert_eq!(
        items[1].cue,
        Some(Cue {
            at: 4,
            word: "e".into()
        })
    );
}

#[test]
fn the_fingerprint_moves_with_each_input_and_nothing_else() {
    let composition = read(comparison()).unwrap();
    let text = composition.to_json();
    let graphics = Graphics::default();
    let timing = [Entrance::At {
        time: ms(1_500),
        motion: ElementMotion::Count,
    }];
    let base = composed_fingerprint(
        &text,
        &graphics,
        AspectRatio::Vertical,
        ContentLanguage::English,
        &timing,
        ms(5_000),
        None,
    );
    assert_eq!(
        base,
        composed_fingerprint(
            &text,
            &graphics,
            AspectRatio::Vertical,
            ContentLanguage::English,
            &timing,
            ms(5_000),
            None,
        )
    );
    let moved = [
        composed_fingerprint(
            &text.replace("24.9", "24.8"),
            &graphics,
            AspectRatio::Vertical,
            ContentLanguage::English,
            &timing,
            ms(5_000),
            None,
        ),
        composed_fingerprint(
            &text,
            &STARTING_GRAPHICS[1].graphics,
            AspectRatio::Vertical,
            ContentLanguage::English,
            &timing,
            ms(5_000),
            None,
        ),
        composed_fingerprint(
            &text,
            &graphics,
            AspectRatio::Landscape,
            ContentLanguage::English,
            &timing,
            ms(5_000),
            None,
        ),
        composed_fingerprint(
            &text,
            &graphics,
            AspectRatio::Vertical,
            ContentLanguage::Portuguese,
            &timing,
            ms(5_000),
            None,
        ),
        composed_fingerprint(
            &text,
            &graphics,
            AspectRatio::Vertical,
            ContentLanguage::English,
            &[Entrance::At {
                time: ms(1_501),
                motion: ElementMotion::Count,
            }],
            ms(5_000),
            None,
        ),
        composed_fingerprint(
            &text,
            &graphics,
            AspectRatio::Vertical,
            ContentLanguage::English,
            &[Entrance::Settled],
            ms(5_000),
            None,
        ),
        composed_fingerprint(
            &text,
            &graphics,
            AspectRatio::Vertical,
            ContentLanguage::English,
            &timing,
            ms(5_001),
            None,
        ),
    ];
    for (index, other) in moved.iter().enumerate() {
        assert_ne!(*other, base, "input {index}");
    }
}

#[test]
fn entries_are_renamed_and_one_not_copied_backs_nothing() {
    let old = DossierEntryId::new();
    let gone = DossierEntryId::new();
    let new = DossierEntryId::new();
    let mut value = comparison();
    value["items"][0]["entry"] = json!(old.to_string());
    value["items"][1]["entry"] = json!(gone.to_string());
    let stored = StoredComposition::of(read(value).unwrap());
    let renamed = stored.with_entries(&HashMap::from([(old, new)]));
    let values = renamed.composition().unwrap().values();
    assert_eq!(values[0].entry, Some(new));
    assert_eq!(values[1].entry, None);
    assert!(renamed.text().contains(&new.to_string()));
}

#[test]
fn a_package_renames_a_compositions_entries_as_it_renames_every_id() {
    // A project package brings every id in with a new one wherever it
    // appears whole in a text (ADR-0048): a composition's `entry` too.
    let old = DossierEntryId::new();
    let new = DossierEntryId::new();
    let mut value = comparison();
    value["items"][0]["entry"] = json!(old.to_string());
    let text = read(value).unwrap().to_json();
    let brought =
        crate::rewrite_ids(&text, &|id| (id == old.as_uuid()).then_some(new.as_uuid())).unwrap();
    let stored = StoredComposition::read(brought);
    assert_eq!(stored.composition().unwrap().values()[0].entry, Some(new));
}

#[test]
fn values_are_the_fields_that_state_something() {
    let values = |value: serde_json::Value| -> Vec<String> {
        read(value)
            .unwrap()
            .values()
            .iter()
            .map(|value| format!("{:?}", value.field))
            .collect()
    };
    assert_eq!(
        values(json!({ "format": 1, "design": "title", "title": "In 1977" })),
        Vec::<String>::new()
    );
    assert_eq!(values(comparison()).len(), 2);
    assert_eq!(
        values(json!({ "format": 1, "design": "ranked_list",
            "items": [{ "text": "Jupiter, 79 moons" }, { "text": "Saturn" }] })),
        ["Text(\"Jupiter, 79 moons\")"]
    );
    assert_eq!(
        values(json!({ "format": 1, "design": "timeline",
            "items": [{ "when": "1977", "text": "Launch" }, { "when": "1990", "text": "6 billion km" }] })),
        ["When(\"1977\")", "When(\"1990\")", "Text(\"6 billion km\")"]
    );
}

#[test]
fn each_value_names_the_item_it_belongs_to() {
    let items = |value: serde_json::Value| read(value).unwrap().value_items();
    assert_eq!(
        items(json!({ "format": 1, "design": "title", "title": "In 1977" })),
        Vec::<Option<usize>>::new()
    );
    assert_eq!(items(comparison()), [Some(0), Some(1)]);
    assert_eq!(
        items(json!({ "format": 1, "design": "ranked_list",
            "items": [{ "text": "Saturn" }, { "text": "Jupiter, 79 moons" }] })),
        [Some(1)]
    );
    assert_eq!(
        items(json!({ "format": 1, "design": "timeline",
            "items": [{ "when": "1977", "text": "Launch" }, { "when": "1990", "text": "6 billion km" }] })),
        [Some(0), Some(1), Some(1)]
    );
    assert_eq!(
        items(json!({ "format": 1, "design": "key_number", "value": "3" })),
        [None]
    );
}

#[test]
fn the_last_element_settles_after_its_motion() {
    use std::time::Duration;
    let ms = Duration::from_millis;
    assert_eq!(crate::settled_at(&[]), Duration::ZERO);
    assert_eq!(
        crate::settled_at(&[
            crate::Entrance::At {
                time: ms(500),
                motion: crate::ElementMotion::Count
            },
            crate::Entrance::At {
                time: ms(900),
                motion: crate::ElementMotion::Entrance
            },
            crate::Entrance::Settled,
        ]),
        ms(1_350)
    );
}

fn entry(mark: Mark, text: &str, when: Option<&str>) -> DossierEntry {
    DossierEntry::typed(
        EntryFields {
            mark,
            kind: EntryKind::Point,
            name: None,
            when: when.map(str::to_owned),
            text: text.into(),
            address: None,
        },
        SystemTime::UNIX_EPOCH,
    )
}

fn dossier(marks: &[Mark], entries: Vec<DossierEntry>) -> Dossier {
    Dossier::restore(
        VideoProjectId::new(),
        Marks::of(marks),
        entries,
        SystemTime::UNIX_EPOCH,
    )
}

#[test]
fn the_value_check_flags_unbacked_myths_and_numbers_not_in_their_entry() {
    let fact = entry(
        Mark::Fact,
        "The first probe is 24,9 bilhões de km away, launched in 1977.",
        None,
    );
    let myth = entry(
        Mark::Myth,
        "The probe carries a map to Earth worth 20,8 milhões.",
        None,
    );
    let mut waiting = entry(Mark::Fact, "20,8", None);
    waiting.state = EntryState::Suggested;
    let ids = [fact.id, myth.id, waiting.id];
    let dossier = dossier(&[Mark::Fact, Mark::Myth], vec![fact, myth, waiting]);
    let bars = |entries: [(Option<DossierEntryId>, &str); 2]| {
        let mut value = comparison();
        for (index, (entry, number)) in entries.into_iter().enumerate() {
            value["items"][index]["value"] = json!(number);
            if let Some(entry) = entry {
                value["items"][index]["entry"] = json!(entry.to_string());
            }
        }
        read(value).unwrap()
    };
    let flags = |composition: &Composition| {
        check_values(composition, &dossier, ContentLanguage::Portuguese)
            .into_iter()
            .map(|flagged| (flagged.value, flagged.flag))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        flags(&bars([(Some(ids[0]), "24.9"), (Some(ids[0]), "1977")])),
        []
    );
    assert_eq!(
        flags(&bars([(None, "24.9"), (Some(ids[2]), "20.8")])),
        [(0, ValueFlag::Unbacked), (1, ValueFlag::Unbacked)],
        "no entry, or one not confirmed"
    );
    assert_eq!(
        flags(&bars([
            (Some(DossierEntryId::new()), "1"),
            (Some(ids[1]), "20.8")
        ])),
        [(0, ValueFlag::Unbacked), (1, ValueFlag::MythShownAsFact)]
    );
    assert_eq!(
        flags(&bars([(Some(ids[0]), "9"), (Some(ids[0]), "249")])),
        [(0, ValueFlag::NotInEntry), (1, ValueFlag::NotInEntry)],
        "never part of a number"
    );
}

#[test]
fn the_value_check_reads_quotations_dates_and_texts() {
    let speech = entry(
        Mark::Fact,
        "She said: “Look again at that dot. That's here.”",
        Some("1990"),
    );
    let era = entry(Mark::Fact, "Dinosaurs ruled in the Late Cretaceous.", None);
    let invented = entry(Mark::Fiction, "Nothing", None);
    let ids = [speech.id, era.id, invented.id];
    let dossier = dossier(&[Mark::Fact, Mark::Fiction], vec![speech, era, invented]);
    let check = |value: serde_json::Value| {
        check_values(&read(value).unwrap(), &dossier, ContentLanguage::English)
            .into_iter()
            .map(|flagged| (flagged.value, flagged.flag))
            .collect::<Vec<_>>()
    };
    let quote = |text: &str, entry: DossierEntryId| json!({ "format": 1, "design": "quote", "text": text, "by": "A writer", "entry": entry.to_string() });
    assert_eq!(check(quote("look again at THAT dot", ids[0])), []);
    assert_eq!(
        check(quote("Look again at the dot", ids[0])),
        [(0, ValueFlag::NotInEntry)]
    );
    assert_eq!(
        check(quote("Anything", ids[2])),
        [],
        "fiction flags nothing"
    );
    assert_eq!(
        check(json!({ "format": 1, "design": "timeline", "items": [
            { "when": "1990", "text": "A photo", "entry": ids[0].to_string() },
            { "when": "Late Cretaceous", "text": "Dinosaurs", "entry": ids[1].to_string() },
            { "when": "Early Jurassic", "text": "In 3 places", "entry": ids[1].to_string() }
        ] })),
        [(2, ValueFlag::NotInEntry), (3, ValueFlag::NotInEntry)]
    );
    // No check without Real facts, or without a confirmed entry.
    let fiction = self::dossier(&[Mark::Fiction], vec![entry(Mark::Fiction, "x", None)]);
    let composition = read(comparison()).unwrap();
    assert_eq!(
        check_values(&composition, &fiction, ContentLanguage::English),
        []
    );
    let empty = self::dossier(&[Mark::Fact], vec![]);
    assert_eq!(
        check_values(&composition, &empty, ContentLanguage::English),
        []
    );
}

#[test]
fn a_composition_over_its_size_is_refused() {
    let padding = " ".repeat(MAX_COMPOSITION_BYTES);
    let text = format!("{}{padding}", comparison());
    assert_eq!(Composition::read(&text), Err(CompositionError::TooLarge));
}

#[test]
fn a_cue_with_nothing_to_enter_a_number_with_leading_zeros_or_an_odd_id_is_refused() {
    assert_eq!(
        read(json!({ "format": 1, "design": "key_number", "value": "1",
                     "title_cue": { "at": 0, "word": "one" } })),
        Err(CompositionError::Missing("title".into()))
    );
    assert_eq!(
        read(json!({ "format": 1, "design": "title", "title": "Far",
                     "subtitle_cue": { "at": 0, "word": "far" } })),
        Err(CompositionError::Missing("subtitle".into()))
    );
    assert_eq!(
        read(json!({ "format": 1, "design": "key_number", "value": "007" })),
        Err(CompositionError::NotDecimal("value".into()))
    );
    assert!(read(json!({ "format": 1, "design": "key_number", "value": "0.75" })).is_ok());
    let id = DossierEntryId::new().to_string();
    for odd in [id.to_uppercase(), id.replace('-', ""), format!("{{{id}}}")] {
        assert_eq!(
            read(json!({ "format": 1, "design": "key_number", "value": "1", "entry": odd })),
            Err(CompositionError::WrongType("entry".into()))
        );
    }
    assert!(
        read(json!({ "format": 1, "design": "key_number", "value": "1", "entry": id })).is_ok()
    );
}

/// The spec's example (docs/spec/posed-characters.md § *In the
/// composition*).
fn character() -> serde_json::Value {
    json!({
        "format": 2,
        "design": "character",
        "sheet": "5a1c0c0e-7b2f-4a55-9a5e-0f6d2f0a7c11",
        "poses": [
            { "pose": "rest" },
            { "pose": "explain", "cue": { "at": 5, "word": "three" } },
            { "pose": "point", "cue": { "at": 14, "word": "first" } }
        ],
        "title": "Why the signal fades",
        "lines": [
            { "text": "Distance", "cue": { "at": 14, "word": "first" } },
            { "text": "24.9 billion km", "entry": "0b8f6a52-3c1e-4d7a-9f20-5e6b1c2d3a41",
              "cue": { "at": 19, "word": "second" } }
        ]
    })
}

fn posed(value: serde_json::Value) -> PosedCharacter {
    read(value).unwrap().character().unwrap().clone()
}

#[test]
fn a_posed_character_reads_and_writes_back_the_same() {
    let whole = with(
        with(
            with(
                with(character(), "stand", json!("right")),
                "flip",
                json!(true),
            ),
            "speaks",
            json!(false),
        ),
        "backdrop",
        json!("7d0c2a4e-1111-4222-8333-444455556666"),
    );
    for value in [character(), whole.clone()] {
        let composition = read(value.clone()).unwrap();
        assert_eq!(composition.design(), Design::Character);
        let written = composition.to_json();
        assert_eq!(Composition::read(&written).unwrap(), composition);
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&written).unwrap(),
            value
        );
    }
    let plain = posed(character());
    assert_eq!(
        (plain.speaks, plain.stand, plain.flip, plain.backdrop),
        (true, Stand::Left, false, None),
        "what is left out"
    );
    // Every default written out is dropped again.
    let spelled = with(
        with(
            with(character(), "stand", json!("left")),
            "speaks",
            json!(true),
        ),
        "flip",
        json!(false),
    );
    assert_eq!(
        read(spelled).unwrap().to_json(),
        read(character()).unwrap().to_json()
    );
}

#[test]
fn format_2_is_the_characters_alone() {
    assert_eq!(
        read(with(character(), "format", json!(1))),
        Err(CompositionError::ReservedDesign("character".into()))
    );
    assert_eq!(
        read(with(comparison(), "format", json!(2))),
        Err(CompositionError::ReservedDesign("comparison".into()))
    );
    assert_eq!(
        read(with(character(), "design", json!("free"))),
        Err(CompositionError::ReservedDesign("free".into()))
    );
    for design in Design::PLAIN {
        assert_eq!(design.format(), 1, "an older Bardo goes on reading it");
    }
    assert!(
        read(comparison())
            .unwrap()
            .to_json()
            .contains("\"format\":1")
    );
}

#[test]
fn a_broken_character_is_refused_whole() {
    let cue = |at: usize| json!({ "at": at, "word": "x" });
    let mut without = character();
    without.as_object_mut().unwrap().remove("sheet");
    let refused = [
        (without, CompositionError::Missing("sheet".into())),
        (
            with(character(), "sheet", json!("Voyager")),
            CompositionError::WrongType("sheet".into()),
        ),
        (
            with(character(), "poses", json!([])),
            CompositionError::Count {
                field: "poses".into(),
                min: 1,
                max: 6,
            },
        ),
        (
            with(character(), "poses", json!([{ "pose": "dance" }])),
            CompositionError::BadPose("poses[0].pose".into()),
        ),
        (
            with(
                character(),
                "poses",
                json!([{ "pose": "rest", "cue": cue(0) }]),
            ),
            CompositionError::FirstPoseCue,
        ),
        (
            with(
                character(),
                "poses",
                json!([{ "pose": "rest" }, { "pose": "own-2" }]),
            ),
            CompositionError::Missing("poses[1].cue".into()),
        ),
        (
            with(
                character(),
                "poses",
                json!([{ "pose": "rest" }, { "pose": "own-2", "cue": cue(4) },
                       { "pose": "point", "cue": cue(3) }]),
            ),
            CompositionError::CuesGoBack("pose 2".into()),
        ),
        (
            with(character(), "stand", json!("middle")),
            CompositionError::WrongType("stand".into()),
        ),
        (
            with(
                character(),
                "lines",
                json!([{ "text": "a" }, { "text": "b" }, { "text": "c" }, { "text": "d" }]),
            ),
            CompositionError::Count {
                field: "lines".into(),
                min: 0,
                max: 3,
            },
        ),
        (
            with(character(), "file", json!("pose.png")),
            CompositionError::UnknownKey("file".into()),
        ),
    ];
    for (value, error) in refused {
        assert_eq!(read(value), Err(error));
    }
    // The texts and the poses are two orders: a pose may change on a word
    // before the title's.
    assert!(
        read(with(
            character(),
            "title_cue",
            json!({ "at": 9, "word": "why" })
        ))
        .is_ok()
    );
}

#[test]
fn a_characters_lines_are_values_as_a_lists() {
    let composition = read(character()).unwrap();
    let values = composition.values();
    assert_eq!(values.len(), 1);
    assert_eq!(values[0].field, ValueField::Text("24.9 billion km"));
    assert!(values[0].entry.is_some());
    assert_eq!(composition.value_items(), [Some(1)]);
    let renamed = composition.with_entries(&HashMap::new());
    assert_eq!(renamed.values()[0].entry, None);
}

#[test]
fn a_pose_waits_for_the_one_before_it_and_for_time_to_be_seen() {
    let words = words(&[("one", 0), ("two", 1_000), ("three", 1_200), ("end", 4_600)]);
    let poses = |cues: &[(&str, usize)]| {
        let mut list = vec![json!({ "pose": "rest" })];
        list.extend(cues.iter().map(|(pose, at)| {
            let word = words
                .words()
                .get(*at)
                .map_or("gone", |word| word.word.as_str());
            json!({ "pose": pose, "cue": { "at": at, "word": word } })
        }));
        let character = posed(with(character(), "poses", json!(list)));
        poses_on_screen(&character, &words, ms(5_000))
            .into_iter()
            .map(|shown| (shown.pose.code(), shown.at.as_millis()))
            .collect::<Vec<_>>()
    };
    let shown = |list: &[(&str, u128)]| {
        list.iter()
            .map(|(pose, at)| ((*pose).to_owned(), *at))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        poses(&[("explain", 1), ("point", 2)]),
        shown(&[("rest", 0), ("explain", 1_000), ("point", 1_500)]),
        "the second waits half a second"
    );
    assert_eq!(
        poses(&[("explain", 3)]),
        shown(&[("rest", 0)]),
        "no time left"
    );
    let left_out = |list: serde_json::Value| {
        let character = posed(with(character(), "poses", list));
        poses_left_out(&character, &words, ms(5_000))
    };
    let on = |pose: &str, at: usize, word: &str| json!({ "pose": pose, "cue": { "at": at, "word": word } });
    let rest = json!({ "pose": "rest" });
    assert_eq!(left_out(json!([rest, on("explain", 3, "end")])), [1]);
    assert_eq!(
        left_out(json!([
            rest,
            on("rest", 1, "two"),
            on("explain", 2, "three")
        ])),
        [0_usize; 0],
        "the same pose again is not left out"
    );
    assert_eq!(
        left_out(json!([rest, on("explain", 3, "gone")])),
        [0_usize; 0],
        "a word that is gone is picked again"
    );
    assert_eq!(
        poses(&[("explain", 9)]),
        shown(&[("rest", 0)]),
        "its word is gone"
    );
    assert_eq!(
        poses(&[("rest", 1), ("point", 2)]),
        shown(&[("rest", 0), ("point", 1_200)]),
        "the same pose is no change"
    );
}

#[test]
fn in_a_version_two_poses_on_one_word_keep_the_later_and_one_with_no_word_goes() {
    let version = words(&[("a", 0), ("b", 1)]);
    let moved = |value: serde_json::Value, from, to: &SceneWords| {
        read(value)
            .unwrap()
            .with_cues_moved(from, to)
            .character()
            .unwrap()
            .poses
            .iter()
            .map(|shown| (shown.pose.code(), shown.cue.as_ref().map(|cue| cue.at)))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        moved(character(), 20, &version),
        [("rest".to_owned(), None), ("point".to_owned(), Some(1))],
        "word 5 and word 14 of 20 both land on word 1 of 2"
    );
    assert_eq!(
        moved(character(), 20, &SceneWords::default()),
        [("rest".to_owned(), None)]
    );
    let left = posed(character()).without_pose(0);
    assert_eq!(left.poses[0].pose, crate::PoseKey::Explain);
    assert_eq!(left.poses[0].cue, None, "the next takes the first's place");
    assert_eq!(left.poses.len(), 2);
}

fn spoken(text: &str, start: i64, end: i64) -> SpokenWord {
    SpokenWord {
        text: text.into(),
        start,
        end,
    }
}

#[test]
fn a_word_opens_the_mouth_once_per_group_of_vowels() {
    assert_eq!(syllables("banana"), [Mouth::Wide; 3]);
    assert_eq!(syllables("Rome"), [Mouth::Round, Mouth::Small]);
    assert_eq!(syllables("queen"), [Mouth::Round]);
    assert_eq!(syllables("hmm"), [Mouth::Small]);
    assert_eq!(syllables("1977"), [Mouth::Small]);
    assert_eq!(syllables("Ätna"), [Mouth::Wide, Mouth::Wide]);
    assert_eq!(syllables("cœur"), [Mouth::Round]);
    assert_eq!(syllables("für"), [Mouth::Round]);
    assert_eq!(syllables("très"), [Mouth::Small]);
}

use crate::Mouth;

fn mouth_at(track: &[MouthStep], at: u64) -> Option<Mouth> {
    track
        .iter()
        .rev()
        .find(|step| step.at <= ms(at))
        .and_then(|step| step.mouth)
}

#[test]
fn the_mouth_follows_the_words_and_closes_between_them() {
    let loud = vec![1.0; 120];
    let words = [spoken("map", 0, 500), spoken("of", 1_000, 1_250)];
    let track = mouth_steps(Some(&words), &loud, ms(2_000));
    assert_eq!(
        track[0],
        MouthStep {
            at: ms(0),
            mouth: Some(Mouth::Wide)
        }
    );
    assert_eq!(
        mouth_at(&track, 400),
        Some(Mouth::Small),
        "on the way to the next"
    );
    assert_eq!(mouth_at(&track, 700), None);
    assert_eq!(mouth_at(&track, 1_050), Some(Mouth::Round));
    assert_eq!(mouth_at(&track, 1_900), None);
    assert!(
        track.windows(2).all(|two| two[0].mouth != two[1].mouth),
        "a step only where it changes"
    );
    // A word that began before the scene goes on where it was.
    let track = mouth_steps(Some(&[spoken("banana", -400, 200)]), &loud, ms(500));
    assert_eq!(track[0].mouth, Some(Mouth::Wide));
}

#[test]
fn a_quiet_stretch_closes_the_mouth_and_the_wide_shape_is_for_the_loud() {
    let words = [spoken("aaa", 0, 1_000)];
    let mut levels = vec![0.05; 15];
    levels.extend(vec![0.3; 45]);
    let track = mouth_steps(Some(&words), &levels, ms(1_000));
    assert_eq!(track[0].mouth, None);
    assert_eq!(mouth_at(&track, 400), Some(Mouth::Small));
    // With no word timings the loudness opens it alone.
    let mut levels = vec![0.0; 30];
    levels.extend(vec![0.3; 30]);
    levels.extend(vec![0.9; 30]);
    let track = mouth_steps(None, &levels, ms(2_000));
    assert_eq!(
        track
            .iter()
            .map(|step| (step.at.as_millis(), step.mouth))
            .collect::<Vec<_>>(),
        [
            (0, None),
            (500, Some(Mouth::Small)),
            (1_000, Some(Mouth::Wide)),
            (1_500, None)
        ]
    );
}

#[test]
fn a_shape_a_pose_lacks_shows_the_nearest_it_has() {
    let small = |mouth| mouth == Mouth::Small;
    assert_eq!(nearest_mouth(Mouth::Round, small), Some(Mouth::Small));
    assert_eq!(nearest_mouth(Mouth::Wide, |_| true), Some(Mouth::Wide));
    assert_eq!(
        nearest_mouth(Mouth::Small, |mouth| mouth == Mouth::Wide),
        None
    );
}

/// What Bardo wrote and compared before format 2: a clip made then for one
/// of the first six designs is still the clip its scene wants (#825).
#[test]
fn the_first_six_designs_keep_their_bytes_and_their_fingerprints() {
    let made = six().map(|value| {
        composed_fingerprint(
            &read(value).unwrap().to_json(),
            &Graphics::default(),
            AspectRatio::Vertical,
            ContentLanguage::English,
            &[Entrance::At {
                time: ms(1_500),
                motion: ElementMotion::Count,
            }],
            ms(5_000),
            None,
        )
    });
    assert_eq!(
        made,
        [
            "2bf3ac40535156c5",
            "afb238a05bed0816",
            "4665e3f2a21be1dc",
            "cbb012c653920ba6",
            "f5bfa312de316ec1",
            "3000ed13eec8a4f8",
        ]
    );
}

#[test]
fn a_mouth_is_apart_when_its_words_are_heard_at_another_time() {
    // Words of a narration, and a scene from 10 s to 14 s of it.
    let words = [
        (ms(9_000), ms(9_800)),
        (ms(10_200), ms(10_600)),
        (ms(13_000), ms(13_900)),
        (ms(14_100), ms(14_500)),
    ];
    let whole = [(ms(0), ms(0), ms(60_000))];
    let scene = (ms(10_000), ms(0));
    let on_cut = (ms(10_000), ms(4_000));
    let both = |scene, on_cut, played: &[_]| {
        [Some(&words[..]), None].map(|words| mouth_is_apart(scene, on_cut, played, words))
    };
    assert_eq!(both(scene, on_cut, &whole), [false, false], "as built");
    // The clip moved, or the narration did.
    assert_eq!(both(scene, (ms(11_000), ms(4_000)), &whole), [true, true]);
    let later = [(ms(500), ms(0), ms(60_000))];
    assert_eq!(both(scene, on_cut, &later), [true, true]);
    // Less than a step of the mouth is not seen.
    let hair = [(ms(40), ms(0), ms(60_000))];
    assert_eq!(both(scene, on_cut, &hair), [false, false]);
    // Trimmed at its start, it still plays each word on time.
    assert_eq!(
        both((ms(10_000), ms(800)), (ms(10_800), ms(3_200)), &whole),
        [false, false]
    );
    // The narration is off there: the mouth speaks in silence.
    assert_eq!(both(scene, on_cut, &[]), [true, true]);
    // Both moved together, in pieces cut between words.
    let pieces = [
        (ms(2_000), ms(10_000), ms(1_500)),
        (ms(3_500), ms(11_500), ms(8_000)),
    ];
    assert_eq!(both(scene, (ms(2_000), ms(4_000)), &pieces), [false, false]);
}

/// A clip that runs past the end of the narration follows it up to there.
#[test]
fn a_clip_longer_than_the_narration_is_not_apart() {
    let words = [(ms(200), ms(900))];
    let played = [(ms(0), ms(0), ms(1_000))];
    for words in [Some(&words[..]), None] {
        assert!(!mouth_is_apart(
            (ms(0), ms(0)),
            (ms(0), ms(3_000)),
            &played,
            words
        ));
    }
}
