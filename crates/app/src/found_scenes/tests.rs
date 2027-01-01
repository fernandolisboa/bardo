//! Found scenes through the app (#444): the plan's request and answer, the
//! Scenes stage's choices, the drawn neighbours' look line, bridges from
//! found frames, the reuse share and the synthetic-content reasons.

use std::time::{Duration, SystemTime};

use bardo_domain::{
    AssetSource, BankCode, CandidateId, CandidateReview, CandidateState, CcVersion,
    DossierRepository, FoundKind, LicenceCode, LicenceRecord, LicenceRecordId, Mark, Marks,
    MediaAsset, MediaAssetId, MediaCandidate, MediaKind, MediaPoolRepository,
    MediaRightsRepository, NEIGHBOUR_LOOK_LEAD, PictureSize, ProjectFiles, SceneKind, StretchLimit,
    StyleChoice, SyntheticReason, TextFormat, VideoProject, VisualStyle, Warning,
};

use super::*;
use crate::BudgetConsent;
use crate::scenes::tests::{Harness, done};

const LOOK: &str = "grainy 1960s colour film, soft daylight";

/// Found footage of `project`, `seconds` long, approved and downloaded,
/// reviewed with `warnings` unless `reviewed` is false.
fn found_footage(
    h: &Harness,
    project: &VideoProject,
    seconds: u64,
    reviewed: bool,
    warnings: Vec<Warning>,
) -> MediaAsset {
    // Found media come from a dossier: start one when there is none.
    if h.db.dossier(project.id).unwrap().is_none() {
        let dossier =
            bardo_domain::Dossier::new(project.id, Marks::of(&[Mark::Myth]), SystemTime::now())
                .unwrap();
        h.db.save_dossier(&dossier).unwrap();
    }
    let asset = MediaAsset {
        id: MediaAssetId::new(),
        project: project.id,
        owner: project.owner,
        kind: MediaKind::Video,
        source: AssetSource::Found,
        file: format!("found-{}.mp4", MediaAssetId::new()),
        name: "launch.mp4".into(),
        duration: Duration::from_secs(seconds),
        picture: Some(PictureSize::new(1920, 1080)),
        imported_at: SystemTime::now(),
    };
    let licence = LicenceCode::CcBy(CcVersion::V4_0);
    let record = LicenceRecord {
        id: LicenceRecordId::new(),
        project: project.id,
        asset: asset.id,
        bank: "openverse".into(),
        result_id: "1".into(),
        page: "https://example.org/launch".into(),
        raw_licence: "{}".into(),
        title: "Launch".into(),
        author: "Someone".into(),
        author_page: None,
        licence,
        stated: vec![licence],
        mapping: None,
        credit_line: "Launch, Someone".into(),
        conditions: licence.conditions(),
        found_at: SystemTime::now(),
        downloaded_at: SystemTime::now(),
        size: 10,
        checksum: "c".repeat(64),
    };
    h.db.save_found_asset(&asset, &record).unwrap();
    let candidate = MediaCandidate {
        id: CandidateId::new(),
        project: project.id,
        bank: BankCode::Openverse,
        result_id: "1".into(),
        kind: FoundKind::Footage,
        page: "https://example.org/launch".into(),
        file: "https://example.org/launch.mp4".into(),
        thumbnail: "https://example.org/launch.jpg".into(),
        preview: None,
        title: "Launch of the probe".into(),
        author: "Someone".into(),
        author_page: None,
        width: Some(1920),
        height: Some(1080),
        seconds: Some(seconds as f64),
        licence,
        stated: vec![licence],
        raw_licence: "cc-by".into(),
        restrictions: Vec::new(),
        term: "probe launch".into(),
        state: CandidateState::Approved,
        found_at: SystemTime::now(),
        asset: Some(asset.id),
        review: None,
    };
    h.db.add_candidates(std::slice::from_ref(&candidate))
        .unwrap();
    h.db.update_candidate(&candidate).unwrap();
    if reviewed {
        let review = CandidateReview {
            summary: "The probe lifting off its pad".into(),
            look: LOOK.into(),
            fit: 90,
            reason: "It shows the launch.".into(),
            illustrates: Vec::new(),
            warnings,
            reviewed_at: SystemTime::now(),
            model: "quick".into(),
        };
        h.db.save_review(project.id, candidate.id, &review).unwrap();
    }
    asset
}

/// A narrated project of *Real facts* with found footage, planned from
/// `answer`.
fn planned_with_found(
    h: &Harness,
    app: &Bardo,
    answer: serde_json::Value,
) -> (VideoProject, MediaAsset) {
    let project = h.narrated_project(app);
    app.start_dossier(project.id, Marks::of(&[Mark::Fact]))
        .unwrap();
    // A confirmed fact: the plan is asked to mark reconstructions.
    app.add_dossier_entry(
        project.id,
        &bardo_domain::EntryDraft {
            mark: Mark::Fact,
            kind: bardo_domain::EntryKind::Point,
            name: String::new(),
            when: String::new(),
            text: "The probe launched in 1969.".to_owned(),
            address: String::new(),
        },
    )
    .unwrap();
    let footage = found_footage(h, &project, 12, true, Vec::new());
    h.answer(answer.to_string());
    done(
        app,
        app.plan_scenes(project.id, false, BudgetConsent::Ask)
            .unwrap(),
    );
    (project, footage)
}

fn answer(found: [i64; 3], reconstruction: [bool; 3]) -> serde_json::Value {
    serde_json::json!({"scenes": [
        {"first_sentence": 0, "prompt": "A probe on the launch pad", "found": found[0], "reconstruction": reconstruction[0]},
        {"first_sentence": 1, "prompt": "The probe drifting away from Earth", "found": found[1], "reconstruction": reconstruction[1]},
        {"first_sentence": 2, "prompt": "A control room after the signal is lost", "found": found[2], "reconstruction": reconstruction[2]},
    ]})
}

#[test]
fn the_plan_lists_the_found_media_and_a_scene_shows_the_number_it_gives() {
    let h = Harness::new();
    let app = h.start();
    let (project, footage) = planned_with_found(&h, &app, answer([1, 0, 7], [false, true, true]));

    let request = h
        .text
        .requests()
        .into_iter()
        .rev()
        .find(|request| request.prompt.contains("<found_media>"))
        .expect("the plan's request lists the found media");
    assert!(
        request
            .prompt
            .contains("1. footage, 12.0 seconds, 1920 × 1080: The probe lifting off its pad"),
        "{}",
        request.prompt
    );
    assert!(request.prompt.ends_with(RECONSTRUCTION_RULE));
    let TextFormat::Json { schema } = &request.format else {
        panic!("the plan is asked for as JSON");
    };
    assert!(schema.contains("\"found\"") && schema.contains("\"reconstruction\""));

    let plan = app.scenes(project.id).unwrap().plan.unwrap();
    let first = &plan.scenes()[0];
    assert_eq!(first.kind(), SceneKind::Found);
    let shot = first.found().unwrap();
    assert_eq!(shot.asset, footage.id);
    assert_eq!(shot.footage, Some(Duration::from_secs(12)));
    assert_eq!(
        shot.stretch,
        Some(StretchLimit::DEFAULT),
        "the channel stretches"
    );
    assert!(!first.can_animate());
    assert!(!plan.scenes()[1].is_found());
    assert!(plan.scenes()[1].is_reconstruction());
    assert!(
        !plan.scenes()[2].is_found(),
        "a number the list does not hold draws the scene"
    );
    // A found scene is never drawn: only the other two are missing.
    assert_eq!(plan.missing_images(), vec![1, 2]);
}

#[test]
fn a_video_without_found_media_or_real_facts_is_planned_as_before() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.planned_project(&app);
    let request = h.text.requests().pop().unwrap();
    assert!(!request.prompt.contains("found_media"));
    assert!(!request.prompt.contains(RECONSTRUCTION_RULE));
    let TextFormat::Json { schema } = &request.format else {
        panic!("the plan is asked for as JSON");
    };
    assert_eq!(schema, crate::scenes::PLAN_SCHEMA);
    let job = app.latest_scene_job(project.id).unwrap();
    assert!(!job.payload().contains("found"), "{}", job.payload());
}

#[test]
fn a_drawn_neighbour_takes_the_footages_look_and_the_found_scene_is_not_drawn() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = planned_with_found(&h, &app, answer([1, 0, 0], [false; 3]));
    let drawn = h.images.prompts().len();
    done(
        &app,
        app.generate_scene_images(project.id, BudgetConsent::Ask)
            .unwrap(),
    );
    let prompts: Vec<String> = h.images.prompts().split_off(drawn);
    let scenes: Vec<&String> = prompts
        .iter()
        .filter(|prompt| prompt.contains("drifting") || prompt.contains("control room"))
        .collect();
    assert_eq!(scenes.len(), 2, "{prompts:?}");
    assert!(!prompts.iter().any(|prompt| prompt.contains("launch pad")));
    let neighbour = scenes
        .iter()
        .find(|prompt| prompt.contains("drifting"))
        .unwrap();
    assert!(
        neighbour.contains(&format!("{NEIGHBOUR_LOOK_LEAD} {LOOK}")),
        "{neighbour}"
    );
    let far = scenes
        .iter()
        .find(|prompt| prompt.contains("control room"))
        .unwrap();
    assert!(
        !far.contains(NEIGHBOUR_LOOK_LEAD),
        "only the scene next to it"
    );

    // Turned off on the scene, the next drawing goes without it.
    app.set_matches_neighbour(project.id, 1, false).unwrap();
    done(
        &app,
        app.regenerate_scene_image(project.id, 1, BudgetConsent::Ask)
            .unwrap(),
    );
    assert!(
        !h.images
            .prompts()
            .last()
            .unwrap()
            .contains(NEIGHBOUR_LOOK_LEAD)
    );
}

#[test]
fn a_scene_turns_found_and_drawn_again_from_the_stage() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let footage = found_footage(&h, &project, 4, true, Vec::new());
    let listed = app.found_media(project.id).unwrap();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].look.as_deref(), Some(LOOK));

    assert!(matches!(
        app.set_scene_found(project.id, 0, MediaAssetId::new()),
        Err(SceneError::NotInPool)
    ));
    let plan = app.set_scene_found(project.id, 0, footage.id).unwrap();
    assert!(plan.scenes()[0].is_found());
    let plan = app
        .set_found_in_point(project.id, 0, Duration::from_secs(2))
        .unwrap();
    assert_eq!(
        plan.scenes()[0].found().unwrap().in_point,
        Duration::from_secs(2)
    );
    // The stage counts it as done: nothing is drawn for it.
    let saved = app.scenes(project.id).unwrap().plan.unwrap();
    assert!(saved.scenes()[0].is_found());
    assert!(saved.missing_images().is_empty());

    let plan = app.set_scene_drawn(project.id, 0).unwrap();
    assert!(!plan.scenes()[0].is_found());
    assert!(
        plan.scenes()[0].image().is_some(),
        "its drawing shows again"
    );
    let plan = app.set_reconstruction(project.id, 0, true).unwrap();
    assert!(plan.scenes()[0].is_reconstruction());
}

#[test]
fn the_reuse_share_and_the_synthetic_reasons_follow_the_cut() {
    let h = Harness::new();
    let mut app = h.start();
    let (project, plan) = h.drawn_project(&app);
    let footage = found_footage(&h, &project, 30, true, Vec::new());
    let view = app.editor_view(project.id).unwrap();
    assert_eq!(view.reuse, None, "nothing reused yet");

    app.set_scene_found(project.id, 0, footage.id).unwrap();
    let view = app.editor_view(project.id).unwrap();
    let reuse = view.reuse.expect("a found scene is reused material");
    let first = plan.scenes()[0].duration().as_secs_f64();
    let total = view.timeline.as_ref().unwrap().duration().as_secs_f64();
    assert_eq!(
        u32::from(reuse.percent()),
        (first * 100.0 / total).round() as u32
    );
    assert_eq!(reuse.threshold.percent(), 40);
    app.set_reuse_threshold(10).unwrap();
    let reuse = app.editor_view(project.id).unwrap().reuse.unwrap();
    assert!(reuse.over(), "above 10%");

    // No dossier of real facts: no synthetic reason.
    let timeline = view.timeline.clone().unwrap();
    let video = app.themes.project(project.id).unwrap().unwrap();
    let saved = app.scenes(project.id).unwrap().plan.unwrap();
    assert!(
        app.synthetic_reasons_of(&video, &timeline, Some(&saved))
            .unwrap()
            .is_empty()
    );
    app.set_dossier_marks(project.id, Marks::of(&[Mark::Fact]))
        .unwrap();
    app.set_reconstruction(project.id, 1, true).unwrap();
    let saved = app.scenes(project.id).unwrap().plan.unwrap();
    let reasons = app
        .synthetic_reasons_of(&video, &timeline, Some(&saved))
        .unwrap();
    assert!(
        reasons.contains(&SyntheticReason::Reconstruction),
        "{reasons:?}"
    );
}

#[test]
fn a_found_frame_reaches_a_bridge_only_reviewed_and_not_warned() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let unreviewed = found_footage(&h, &project, 30, false, Vec::new());
    let minor = found_footage(&h, &project, 30, true, vec![Warning::Minor]);
    let fine = found_footage(&h, &project, 30, true, vec![Warning::Text]);
    let (assets, rights, candidates) = app.frame_rights(project.id).unwrap();
    let frames = bardo_domain::FrameRights {
        assets: &assets,
        rights: &rights,
        candidates: &candidates,
    };
    assert_eq!(
        frames.refusal(&unreviewed.file),
        Some(bardo_domain::FrameRefusal::NotReviewed)
    );
    assert_eq!(
        frames.refusal(&minor.file),
        Some(bardo_domain::FrameRefusal::PersonOrMinor)
    );
    assert_eq!(frames.refusal(&fine.file), None);
    assert_eq!(frames.records_of(&fine.file).len(), 1);
    // A found picture or frame never goes to the scene chat's model.
    app.set_scene_found(project.id, 0, fine.id).unwrap();
    let plan = app.scenes(project.id).unwrap().plan.unwrap();
    assert!(
        plan.reference_shots(1, &app.video_look(&project).unwrap())
            .iter()
            .all(|(other, _)| *other != 0)
    );
}

#[test]
fn a_photographic_look_in_a_real_facts_video_is_flagged_and_a_drawn_one_is_not() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let photo = Some(StyleChoice::Catalog(VisualStyle::Photorealistic));
    let drawn = Some(StyleChoice::Catalog(VisualStyle::Watercolor));
    app.set_project_style(project.id, photo).unwrap();
    app.start_dossier(project.id, Marks::of(&[Mark::Myth]))
        .unwrap();
    assert!(
        !app.dossier_view(project.id).unwrap().suggests_drawn_look,
        "no real facts, no suggestion"
    );
    app.set_dossier_marks(project.id, Marks::of(&[Mark::Fact, Mark::Myth]))
        .unwrap();
    assert!(app.dossier_view(project.id).unwrap().suggests_drawn_look);
    let video = app.themes.project(project.id).unwrap().unwrap();
    let timeline = app.editor_view(project.id).unwrap().timeline.unwrap();
    let plan = app.scenes(project.id).unwrap().plan;
    let reasons = app
        .synthetic_reasons_of(&video, &timeline, plan.as_ref())
        .unwrap();
    assert!(
        reasons.contains(&SyntheticReason::PhotographicLook),
        "{reasons:?}"
    );

    app.set_project_style(project.id, drawn).unwrap();
    assert!(!app.dossier_view(project.id).unwrap().suggests_drawn_look);
    let video = app.themes.project(project.id).unwrap().unwrap();
    let reasons = app
        .synthetic_reasons_of(&video, &timeline, plan.as_ref())
        .unwrap();
    assert!(
        !reasons.contains(&SyntheticReason::PhotographicLook),
        "{reasons:?}"
    );
}

#[test]
fn the_bridge_panel_says_why_a_found_frame_may_not_go_and_offers_no_model() {
    let h = Harness::new();
    *h.speech.length.lock().unwrap() = Duration::from_secs(30);
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let minor = found_footage(&h, &project, 30, true, vec![Warning::Minor]);
    let editor = app.open_editor(project.id).unwrap();
    assert_eq!(app.bridge_options(&editor, 1).unwrap().found_frame, None);

    app.set_scene_found(project.id, 0, minor.id).unwrap();
    let editor = app.open_editor(project.id).unwrap();
    let options = app.bridge_options(&editor, 1).unwrap();
    assert_eq!(
        options.found_frame,
        Some(bardo_domain::FrameRefusal::PersonOrMinor)
    );
    assert!(options.models.is_empty(), "nothing is offered");
}

#[test]
fn a_plan_with_found_scenes_suggests_the_documentary_finish_until_the_cut_has_one() {
    use bardo_domain::Finish;
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let footage = found_footage(&h, &project, 4, true, Vec::new());
    let suggested = |app: &Bardo| app.dossier_view(project.id).unwrap().suggests_finish;
    assert_eq!(suggested(&app), None, "no found scene yet");

    app.set_scene_found(project.id, 0, footage.id).unwrap();
    assert_eq!(suggested(&app), Some(Finish::Documentary));

    app.apply_finish(project.id, Finish::Documentary).unwrap();
    let cut = app.editor_view(project.id).unwrap().timeline.unwrap();
    assert_eq!(cut.finish(), Finish::Documentary, "saved with the cut");
    let view = app.editor_view(project.id).unwrap();
    assert!(
        view.scenes[0].found && view.clips[0].found,
        "the editor says it is found media, not a picture that is missing"
    );
    assert!(!view.scenes[1].found && !view.clips[1].found);
    assert_eq!(suggested(&app), None, "the cut has a finish now");
    // Applying it again changes nothing and is no error.
    app.apply_finish(project.id, Finish::Documentary).unwrap();
}

#[test]
fn a_follow_on_after_found_footage_is_a_derived_clip_credited_to_it() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let footage = found_footage(&h, &project, 30, true, Vec::new());
    app.set_scene_found(project.id, 0, footage.id).unwrap();
    app.set_scene_follow_on(project.id, 1, true).unwrap();
    let view = app.scenes(project.id).unwrap().clips;
    assert!(view.scenes[1].follow_on.offered);
    assert_eq!(view.scenes[1].follow_on.refused, None);
    done(
        &app,
        app.generate_scene_clip(project.id, 1, BudgetConsent::Ask)
            .unwrap(),
    );

    let frames = h.media.bridge_frames.lock().unwrap().clone();
    assert_eq!(frames[0].0, h.files.path(project.id, &footage.file));
    let plan = app.scenes(project.id).unwrap().plan.unwrap();
    let clip = plan.scenes()[1].pending_clip().unwrap();
    let rights = h.db.media_rights(project.id).unwrap();
    assert!(
        rights.derived.iter().any(|link| link.file == clip.file),
        "{:?}",
        rights.derived
    );
}

#[test]
fn a_follow_on_after_footage_whose_frame_may_not_go_is_refused_with_why() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let minor = found_footage(&h, &project, 30, true, vec![Warning::Minor]);
    app.set_scene_follow_on(project.id, 1, true).unwrap();
    app.set_scene_found(project.id, 0, minor.id).unwrap();
    let view = app.scenes(project.id).unwrap().clips;
    let follow = &view.scenes[1].follow_on;
    assert!(!follow.offered);
    assert_eq!(
        follow.refused,
        Some(bardo_domain::FrameRefusal::PersonOrMinor)
    );
    assert!(matches!(
        app.generate_scene_clip(project.id, 1, BudgetConsent::Ask),
        Err(crate::SceneError::FoundFrame(
            bardo_domain::FrameRefusal::PersonOrMinor
        ))
    ));
    assert!(h.clips.submissions().is_empty());
}
