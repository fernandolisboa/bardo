use std::time::Duration;

use super::*;

fn review(subject: &str, findings: Vec<Finding>) -> ContentReview {
    ContentReview {
        thing: ReviewedThing::script(VideoProjectId::new(), CheckedScript::Current),
        subject: subject.to_owned(),
        findings,
        reviewed_at: SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000),
        model: "gpt-6.3-astra".to_owned(),
        job: None,
    }
}

fn answer(items: serde_json::Value) -> String {
    serde_json::json!({ "findings": items }).to_string()
}

fn item(sentence: i64, kind: &str, weight: &str, what: &str) -> serde_json::Value {
    serde_json::json!({
        "sentence": sentence, "kind": kind, "weight": weight,
        "what": what, "why": "Viewers leave.", "mend": "Cut it.",
    })
}

#[test]
fn every_switch_is_off_until_turned_on_and_reads_back_as_saved() {
    let off = ReviewSwitches::default();
    assert!(ReviewKind::ALL.into_iter().all(|kind| !off.is_on(kind)));
    assert_eq!(off.codes(), "");
    let some = off
        .with(ReviewKind::PostTexts, true)
        .with(ReviewKind::Script, true);
    assert_eq!(some.codes(), "script,post_texts");
    assert_eq!(ReviewSwitches::from_codes(&some.codes()), some);
    assert_eq!(
        ReviewSwitches::from_codes("hologram,script").codes(),
        "script"
    );
}

#[test]
fn a_video_follows_its_channel_in_what_it_did_not_choose() {
    let channel = ReviewSwitches::default()
        .with(ReviewKind::Script, true)
        .with(ReviewKind::Clips, true);
    assert_eq!(OwnReviewSwitches::default().over(channel), channel);
    let own = OwnReviewSwitches::default()
        .with(ReviewKind::Script, Some(false))
        .with(ReviewKind::Dossier, Some(true));
    assert_eq!(own.codes(), "script=off,dossier=on");
    assert_eq!(OwnReviewSwitches::from_codes(&own.codes()), own);
    assert_eq!(own.over(channel).codes(), "clips,dossier");
    assert_eq!(
        OwnReviewSwitches::from_codes("script=maybe,,hologram=on"),
        OwnReviewSwitches::default()
    );
}

#[test]
fn codes_name_one_thing_each() {
    for kind in ReviewKind::ALL {
        assert_eq!(ReviewKind::from_code(kind.code()), Some(kind));
    }
    for kind in FindingKind::all() {
        assert_eq!(FindingKind::from_code(kind.code()), Some(kind));
    }
    for kind in FindingKind::VERSION.into_iter().chain(FindingKind::POSTS) {
        assert!(FindingKind::all().any(|other| other == kind), "{kind:?}");
    }
    let parts = Network::ALL.map(PostPart::Network);
    for part in [PostPart::Whole, PostPart::Thumbnail, PostPart::Chapters]
        .into_iter()
        .chain(parts)
    {
        assert_eq!(PostPart::from_code(part.code()), Some(part));
    }
    for field in PostField::ALL {
        assert_eq!(PostField::at(field.place()), Some(field));
    }
    for held in ReviewHeld::ALL {
        assert_eq!(ReviewHeld::from_code(held.code()), Some(held));
    }
    for kind in FindingKind::SCRIPT {
        assert!(FindingKind::VERSION.contains(&kind), "{kind:?}");
    }
}

#[test]
fn findings_come_in_the_order_of_the_script_with_the_whole_first() {
    let findings = review_findings(
        &answer(serde_json::json!([
            item(
                3,
                "drags",
                "minor",
                "  Sentence  after\nsentence says little. "
            ),
            item(1, "opening", "serious", "It opens on a date."),
            item(
                0,
                "broken_promise",
                "serious",
                "The title is never answered."
            ),
        ])),
        3,
    )
    .unwrap();
    let places: Vec<_> = findings.iter().map(|finding| finding.place).collect();
    assert_eq!(places, [None, Some(0), Some(2)]);
    assert_eq!(findings[0].kind, Some(FindingKind::BrokenPromise));
    assert_eq!(findings[2].what, "Sentence after sentence says little.");
    assert_eq!(findings[2].weight, FindingWeight::Minor);
    assert!(!findings[2].dismissed);
}

#[test]
fn a_finding_on_a_sentence_that_does_not_exist_keeps_its_words() {
    for sentence in [4, -2, i64::MAX] {
        let findings = review_findings(
            &answer(serde_json::json!([item(
                sentence, "order", "minor", "Lost."
            )])),
            3,
        )
        .unwrap();
        assert_eq!(findings[0].place, None);
        assert_eq!(findings[0].what, "Lost.");
        assert_eq!(
            review("One. Two. Three.", vec![]).sentence_of(&findings[0]),
            None
        );
    }
}

#[test]
fn a_slip_in_kind_or_weight_loses_no_finding_and_an_empty_one_is_left_out() {
    let findings = review_findings(
        &answer(serde_json::json!([
            item(1, "vibes", "fatal", "It is odd."),
            {"sentence": 2},
        ])),
        3,
    )
    .unwrap();
    assert_eq!(findings.len(), 1);
    assert_eq!(findings[0].kind, None);
    assert_eq!(findings[0].weight, FindingWeight::Minor);
}

#[test]
fn a_flood_is_cut_and_the_serious_ones_stay() {
    let mut items: Vec<_> = (0..60)
        .map(|n| item(n % 5 + 1, "drags", "minor", &"x".repeat(2_000)))
        .collect();
    items.push(item(5, "ending", "serious", "It stops mid-thought."));
    let findings = review_findings(&answer(items.into()), 5).unwrap();
    assert_eq!(findings.len(), ContentReview::MAX_FINDINGS);
    assert!(findings.iter().any(|f| f.weight == FindingWeight::Serious));
    assert!(
        findings
            .iter()
            .all(|f| f.what.chars().count() <= Finding::MAX_TEXT_CHARS)
    );
}

#[test]
fn an_answer_in_another_shape_is_an_error_and_an_empty_list_is_not() {
    assert_eq!(
        review_findings(&answer(serde_json::json!([])), 3),
        Ok(vec![])
    );
    for bad in ["Looks good!", "{}", r#"{"findings": ["fine"]}"#] {
        assert!(review_findings(bad, 3).is_err(), "{bad}");
    }
}

#[test]
fn the_schema_asks_for_every_field_and_only_the_kinds_of_its_review() {
    let schema: serde_json::Value =
        serde_json::from_str(&findings_schema(&FindingKind::SCRIPT)).unwrap();
    let item = &schema["properties"]["findings"]["items"];
    assert_eq!(
        item["required"].as_array().unwrap().len(),
        item["properties"].as_object().unwrap().len()
    );
    let kinds = item["properties"]["kind"]["enum"].as_array().unwrap();
    assert_eq!(kinds.len(), FindingKind::SCRIPT.len());
    assert!(!kinds.contains(&"idiom".into()));
}

#[test]
fn a_review_is_of_what_it_read_and_counts_what_is_open() {
    let mut findings = review_findings(
        &answer(serde_json::json!([
            item(1, "opening", "minor", "Slow."),
            item(2, "drags", "minor", "Long."),
        ])),
        2,
    )
    .unwrap();
    findings[0].dismissed = true;
    let review = review("One. Two.", findings);
    assert!(review.reads("One. Two."));
    assert!(!review.reads("One. Two!"));
    let open: Vec<_> = review.open().map(|(index, _)| index).collect();
    assert_eq!(open, [1]);
    assert_eq!(review.sentence_of(&review.findings[1]), Some("Two."));
}

#[test]
fn a_review_of_other_things_than_a_script_names_the_place_its_own_way() {
    let schema = findings_schema_by("text", &FindingKind::POSTS);
    assert!(schema.contains("\"text\"") && !schema.contains("sentence"));
    let answer = answer(serde_json::json!([{
        "text": 2, "kind": "off_topic", "weight": "minor",
        "what": "Not about it.", "why": "", "mend": "",
    }]));
    let findings = review_findings_by("text", &answer, 2).unwrap();
    assert_eq!(findings[0].place, Some(1));
    assert_eq!(findings[0].kind, Some(FindingKind::OffTopic));
    let mut of_posts = review("One. Two.", findings.clone());
    of_posts.thing = ReviewedThing::post_part(VideoProjectId::new(), PostPart::Thumbnail);
    assert_eq!(of_posts.sentence_of(&findings[0]), None);
}

#[test]
fn the_findings_of_pictures_name_their_picture() {
    let schema: serde_json::Value =
        serde_json::from_str(&findings_schema_by("picture", &FindingKind::PICTURE)).unwrap();
    let item = &schema["properties"]["findings"]["items"];
    assert_eq!(item["required"][0], "picture");
    assert!(item["properties"].get("sentence").is_none());
    let answer = answer(serde_json::json!([
        {"picture": 2, "kind": "wrong_count", "weight": "serious",
         "what": "Six fingers.", "why": "It looks made by a machine.", "mend": "Draw it again."},
        {"picture": 9, "kind": "opening", "weight": "minor", "what": "Odd.", "why": "", "mend": ""},
    ]));
    let found = review_findings_by("picture", &answer, 2).unwrap();
    let places: Vec<_> = found.iter().map(|finding| finding.place).collect();
    // One that names no picture there is keeps its words and no place.
    assert_eq!(places, [None, Some(1)]);
    assert_eq!(found[1].kind, Some(FindingKind::WrongCount));
}

#[test]
fn a_picture_is_named_by_what_drew_it_and_has_no_sentences() {
    let project = VideoProjectId::new();
    let (first, next) = (GenerationId::new(), GenerationId::new());
    assert_ne!(
        ReviewedThing::picture(project, first),
        ReviewedThing::picture(project, next)
    );
    let mut serious = review_findings(
        &answer(serde_json::json!([item(
            1,
            "deformed",
            "serious",
            "Three hands."
        )])),
        1,
    )
    .unwrap();
    assert_eq!(serious[0].kind, Some(FindingKind::Deformed));
    let mut kept = review("a. b.", serious.clone());
    kept.thing = ReviewedThing::picture(project, first);
    assert_eq!(kept.sentence_of(&kept.findings[0]), None);
    assert!(kept.is_serious());
    serious[0].dismissed = true;
    kept.findings = serious;
    assert!(!kept.is_serious());
}
