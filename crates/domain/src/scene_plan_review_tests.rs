use std::time::{Duration, SystemTime};

use super::*;
use crate::{
    Alignment, CameraField, CastDraft, CharTiming, Generation, GenerationId, JobId, Narration,
    NarrationId, NarrationSource, PlaceDraft, PlanDraft, ProfileId, Provider, SceneDraft,
    ScenePrompt, ScriptText, TemplateUsed, TemplateVersionId, TokenUsage, VideoProjectId,
    WordTimings,
};

const STORY: &str = "The sea was flat. The keeper lit the lamp. A ship went by. Nobody saw it.";

fn narration() -> Narration {
    let at = |n: usize| Duration::from_millis(n as u64 * 100);
    let alignment = Alignment {
        chars: STORY
            .chars()
            .enumerate()
            .map(|(n, c)| CharTiming {
                text: c.to_string(),
                start: at(n),
                end: at(n + 1),
            })
            .collect(),
    };
    Narration {
        id: NarrationId::new(),
        project: VideoProjectId::new(),
        owner: ProfileId::new(),
        text: ScriptText::new(STORY).unwrap(),
        source: NarrationSource::Imported {
            file_name: "take.wav".into(),
            aligner: Provider::ElevenLabs,
            model: "forced_alignment".into(),
        },
        audio_file: "narration.wav".into(),
        duration: alignment.end(),
        words: WordTimings::from_alignment(STORY, &alignment),
        generated_at: SystemTime::UNIX_EPOCH,
        job: None,
    }
}

fn scene(first_sentence: usize, prompt: &str) -> SceneDraft {
    SceneDraft {
        first_sentence,
        prompt: prompt.into(),
        ..SceneDraft::default()
    }
}

/// Four scenes: the sea, the keeper in the lamp room, a ship, the keeper
/// again.
fn plan() -> ScenePlan {
    let narration = narration();
    ScenePlan::from_draft(
        Generation {
            id: GenerationId::new(),
            owner: narration.owner,
            project: narration.project,
            provider: Provider::Claude,
            model: "model".into(),
            template: TemplateUsed {
                id: TemplateVersionId::new(),
                number: 1,
            },
            instructions: String::new(),
            prompt: "Plan.".into(),
            output: "{}".into(),
            usage: TokenUsage::default(),
            generated_at: SystemTime::UNIX_EPOCH,
            job: None,
        },
        &narration,
        PlanDraft {
            cast: vec![CastDraft {
                name: "the keeper".into(),
                description: "A man of sixty in a red coat.".into(),
                ..CastDraft::default()
            }],
            places: vec![PlaceDraft {
                name: "the lamp room".into(),
                description: "Round, all glass.".into(),
                ..PlaceDraft::default()
            }],
            scenes: vec![
                scene(0, "A flat grey sea."),
                SceneDraft {
                    cast: vec![0],
                    place: Some(0),
                    ..scene(1, "The keeper lights the lamp.")
                },
                scene(2, "A ship on a flat grey sea."),
                SceneDraft {
                    cast: vec![0],
                    ..scene(3, "The keeper asleep.")
                },
            ],
            ..PlanDraft::default()
        },
        SystemTime::UNIX_EPOCH,
    )
    .unwrap()
}

fn found(scene: i64, other: i64, kind: &str, weight: &str) -> serde_json::Value {
    serde_json::json!({
        "scene": scene, "other": other, "kind": kind, "weight": weight,
        "what": "Same frame.", "why": "It looks stuck.", "mend": "Come closer.",
    })
}

fn answer(findings: &[serde_json::Value]) -> String {
    serde_json::json!({ "findings": findings }).to_string()
}

/// The reviews an answer about every scene of `plan` leaves.
fn reviewed(plan: &ScenePlan, findings: &[serde_json::Value]) -> Vec<ContentReview> {
    let read: Vec<ReadScene> = (0..plan.scenes().len())
        .filter_map(|index| plan.read_scene(index))
        .collect();
    let numbers: Vec<usize> = read.iter().map(|scene| scene.index).collect();
    let found = read_plan_review(&answer(findings), &numbers, &[]).unwrap();
    plan_reviews(
        &found,
        &read,
        &[],
        plan.id,
        &ContentReview {
            thing: ReviewedThing::scene(plan.project, plan.id, 0),
            subject: String::new(),
            findings: Vec::new(),
            reviewed_at: SystemTime::UNIX_EPOCH,
            model: "gpt-6.3-astra".to_owned(),
            job: Some(JobId::new()),
        },
    )
}

/// How many findings stand on each scene; `None` for one with no review.
fn standing(plan: &ScenePlan, reviews: &[ContentReview]) -> Vec<Option<usize>> {
    let mut said = vec![None; plan.scenes().len()];
    for review in reviews {
        if let Some(standing) = plan.standing_review(review) {
            said[standing.scene] = Some(
                review
                    .findings
                    .iter()
                    .filter(|finding| standing.holds(finding))
                    .count(),
            );
        }
    }
    said
}

#[test]
fn an_answer_names_scenes_by_their_number_in_the_plan() {
    let found = read_plan_review(
        &answer(&[
            found(41, 0, "not_the_scene", "serious"),
            found(42, 41, "looks_alike", "minor"),
            // The same two, from the other side.
            found(41, 42, "looks_alike", "minor"),
            // They are told apart by kind.
            found(41, 42, "two_ways", "minor"),
            // On the one that is there to compare with.
            found(40, 41, "looks_alike", "minor"),
            found(40, 0, "hard_to_draw", "minor"),
            // Only what holds two scenes against each other has another.
            found(42, 41, "long_still", "minor"),
            found(42, 42, "looks_alike", "minor"),
            found(42, 7, "two_ways", "minor"),
            found(0, 0, "not_the_scene", "minor"),
            found(7, 0, "not_the_scene", "minor"),
        ]),
        &[40, 41],
        &[39],
    )
    .unwrap();
    let at: Vec<_> = found
        .iter()
        .map(|found| (found.scene, found.other))
        .collect();
    assert_eq!(
        at,
        [
            (40, None),
            (41, Some(40)),
            (40, Some(41)),
            (40, Some(39)),
            (41, None),
            (41, None),
            (41, None),
        ]
    );
}

#[test]
fn an_answer_in_another_shape_is_an_error_and_an_empty_list_is_not() {
    assert_eq!(read_plan_review(&answer(&[]), &[0], &[]), Ok(Vec::new()));
    for bad in ["All fine.", "{}", r#"{"findings":[1]}"#] {
        assert!(read_plan_review(bad, &[0], &[]).is_err(), "{bad}");
    }
}

#[test]
fn the_schema_asks_for_every_field_and_the_plans_kinds() {
    let schema: serde_json::Value = serde_json::from_str(&plan_review_schema()).unwrap();
    let item = &schema["properties"]["findings"]["items"];
    assert_eq!(
        item["required"].as_array().unwrap().len(),
        item["properties"].as_object().unwrap().len()
    );
    assert_eq!(
        item["properties"]["kind"]["enum"].as_array().unwrap().len(),
        FindingKind::PLAN.len()
    );
}

#[test]
fn every_scene_that_was_read_has_a_review_the_serious_findings_first() {
    let plan = plan();
    let reviews = reviewed(
        &plan,
        &[
            found(2, 0, "hard_to_draw", "minor"),
            found(2, 0, "not_the_scene", "serious"),
        ],
    );
    assert_eq!(
        standing(&plan, &reviews),
        [Some(0), Some(2), Some(0), Some(0)]
    );
    assert_eq!(reviews[1].findings[0].kind, Some(FindingKind::NotTheScene));
}

#[test]
fn an_edited_scene_loses_its_findings_and_no_others() {
    let mut plan = plan();
    let reviews = reviewed(
        &plan,
        &[
            found(1, 0, "not_the_scene", "serious"),
            found(2, 0, "hard_to_draw", "minor"),
            found(3, 1, "looks_alike", "minor"),
            found(3, 0, "hard_to_draw", "minor"),
        ],
    );
    assert_eq!(
        standing(&plan, &reviews),
        [Some(1), Some(1), Some(2), Some(0)]
    );
    let now = SystemTime::now();
    plan.scene_mut(1, now)
        .unwrap()
        .edit_prompt(ScenePrompt::new("The lamp, close.").unwrap());
    assert_eq!(standing(&plan, &reviews), [Some(1), None, Some(2), Some(0)]);
    // What was said of the two of them goes with either.
    plan.scene_mut(0, now)
        .unwrap()
        .edit_prompt(ScenePrompt::new("A gull over the sea.").unwrap());
    assert_eq!(standing(&plan, &reviews), [None, None, Some(1), Some(0)]);
    // Back as it was, it is what was read.
    plan.scene_mut(0, now)
        .unwrap()
        .edit_prompt(ScenePrompt::new("A flat grey sea.").unwrap());
    assert_eq!(standing(&plan, &reviews), [Some(1), None, Some(2), Some(0)]);
}

#[test]
fn a_scene_is_read_with_who_and_where_and_how_it_is_shot() {
    let mut plan = plan();
    let reviews = reviewed(&plan, &[]);
    let line = plan.check_line(1).unwrap();
    for part in [
        "The keeper lit the lamp.",
        "The keeper lights the lamp.",
        "Round, all glass.",
        "the keeper: A man of sixty in a red coat.",
    ] {
        assert!(line.contains(part), "{part} is not in {line}");
    }
    let now = SystemTime::now();
    // The place is only the second scene's, the keeper two scenes'.
    plan.place_mut(0, now)
        .unwrap()
        .edit_description(ScenePrompt::new("Square, of brick.").unwrap());
    assert_eq!(standing(&plan, &reviews)[1], None);
    plan.cast_mut(0, now)
        .unwrap()
        .edit_description(ScenePrompt::new("A man in a blue coat.").unwrap());
    assert_eq!(standing(&plan, &reviews), [Some(0), None, Some(0), None]);
    plan.scene_mut(0, now)
        .unwrap()
        .set_camera(CameraField::Lens, "85 mm");
    assert_eq!(standing(&plan, &reviews), [None, None, Some(0), None]);
}

#[test]
fn a_new_plan_starts_with_no_review_and_one_fitted_again_keeps_it() {
    let plan = plan();
    let reviews = reviewed(&plan, &[found(1, 0, "long_still", "minor")]);
    let mut another = plan.clone();
    another.id = crate::ScenePlanId::new();
    assert!(standing(&another, &reviews).iter().all(Option::is_none));
    assert!(!another.holds_scene(&reviews[0].thing));

    // Another take of the same words moves the scenes and changes none.
    let mut take = narration();
    take.project = plan.project;
    let fitted = plan.fitted_to(&take, SystemTime::now()).unwrap();
    assert_eq!(standing(&fitted, &reviews)[0], Some(1));
    assert!(fitted.holds_scene(&reviews[0].thing));
}

#[test]
fn a_review_that_does_not_read_is_no_review() {
    let plan = plan();
    let good = reviewed(&plan, &[]).remove(0);
    let named = |name: String| ContentReview {
        thing: ReviewedThing {
            name,
            ..good.thing.clone()
        },
        ..good.clone()
    };
    let id = plan.id;
    for bad in [
        named(id.to_string()),
        named(format!("{id}:one")),
        named(format!("{id}:9")),
        ContentReview {
            subject: "{}".to_owned(),
            ..good.clone()
        },
    ] {
        assert_eq!(plan.standing_review(&bad), None);
    }
    assert!(plan.standing_review(&good).is_some());
}
