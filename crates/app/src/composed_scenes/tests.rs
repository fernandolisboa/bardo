use std::collections::HashMap;
use std::time::SystemTime;

use bardo_domain::{
    ComposedClip, Composition, DossierEntryId, STARTING_GRAPHICS, SceneKind, ScenePlan,
    ScenePlanRepository, VideoProject,
};

use crate::scenes::tests::{Harness, done};
use crate::stages::{SceneState, Stage, scene_states};
use crate::{Bardo, BudgetConsent};

/// A title card: no cue, no value.
fn title() -> Composition {
    Composition::read(r#"{"format": 1, "design": "title", "title": "Voyager"}"#).unwrap()
}

/// A key number that names a dossier entry.
fn key_number(entry: DossierEntryId) -> Composition {
    Composition::read(&format!(
        r#"{{"format": 1, "design": "key_number", "value": "1977", "entry": "{entry}"}}"#
    ))
    .unwrap()
}

/// Makes scene `index` of `project`'s plan composed, as the form will.
fn compose(app: &Bardo, project: &VideoProject, index: usize, composition: Composition) {
    let mut plan = plan(app, project);
    assert!(
        plan.set_scene_composed(index, Some(composition), SystemTime::now())
            .unwrap()
    );
    app.scene_plans.save_scene_plan(&plan).unwrap();
}

fn plan(app: &Bardo, project: &VideoProject) -> ScenePlan {
    app.scene_plans.scene_plan(project.id).unwrap().unwrap()
}

/// Gives scene `index` a clip made for `fingerprint`, as the scene images
/// job will (#503).
fn add_clip(app: &Bardo, project: &VideoProject, index: usize, fingerprint: String) {
    let mut plan = plan(app, project);
    let scene = &plan.scenes()[index];
    let clip = ComposedClip {
        file: format!("composed-{index}.mp4"),
        fingerprint,
        aspect: app.video_format(project).unwrap().aspect(),
        length: scene.end.saturating_sub(scene.start),
    };
    assert_eq!(
        plan.add_composed_clip(index, clip, SystemTime::now())
            .unwrap(),
        None
    );
    app.scene_plans.save_scene_plan(&plan).unwrap();
}

#[test]
fn a_composed_scene_is_never_drawn_and_costs_nothing_in_the_estimate() {
    let h = Harness::new();
    let app = h.start();
    let (project, before) = h.planned_project(&app);
    let amount = |app: &Bardo| {
        let estimate = app.scenes(project.id).unwrap().images_estimate.unwrap();
        estimate.providers[0].amount.unwrap()
    };
    let all = amount(&app);
    compose(&app, &project, 0, title());
    let composed = amount(&app);
    assert!(
        composed < all,
        "one picture fewer is paid for: {composed:?} vs {all:?}"
    );

    done(
        &app,
        app.generate_scene_images(project.id, BudgetConsent::Ask)
            .unwrap(),
    );
    let after = plan(&app, &project);
    assert_eq!(
        h.images.requests.lock().unwrap().len(),
        before.scenes().len() - 1,
        "every scene but the composed one is drawn"
    );
    assert!(after.scenes()[0].image().is_none());
    assert!(
        after.scenes()[1..]
            .iter()
            .all(|scene| scene.image().is_some())
    );
    assert!(!after.scenes()[0].can_animate());
}

#[test]
fn a_composed_scene_waits_to_compose_until_its_clip_is_made_for_what_it_holds() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    compose(&app, &project, 1, title());

    let view = app.scenes(project.id).unwrap();
    assert_eq!(view.to_compose, vec![1]);
    assert_eq!(scene_states(&view, Stage::Scenes)[1], SceneState::ToDraw);
    assert!(
        app.scenes_wait_to_compose(project.id).unwrap(),
        "the render waits"
    );
    let review = app.render_review(project.id).unwrap();
    assert!(review.scenes_to_compose);
    assert!(review.renderable().is_empty(), "no target can be picked");

    let wanted = app
        .wanted_fingerprints(&project, &plan(&app, &project))
        .unwrap();
    assert_eq!(wanted[0], None, "a drawn scene wants no composed clip");
    add_clip(&app, &project, 1, wanted[1].clone().unwrap());
    let view = app.scenes(project.id).unwrap();
    assert!(view.to_compose.is_empty());
    assert_eq!(scene_states(&view, Stage::Scenes)[1], SceneState::Done);
    assert!(!app.scenes_wait_to_compose(project.id).unwrap());
    assert!(!app.render_review(project.id).unwrap().scenes_to_compose);

    // Another composition wants another clip.
    compose(
        &app,
        &project,
        1,
        Composition::read(r#"{"format": 1, "design": "title", "title": "Pioneer"}"#).unwrap(),
    );
    assert_eq!(app.scenes(project.id).unwrap().to_compose, vec![1]);
}

#[test]
fn turning_a_scene_composed_and_back_keeps_its_drawing_and_its_composition() {
    let h = Harness::new();
    let app = h.start();
    let (project, drawn) = h.drawn_project(&app);
    let image = drawn.scenes()[2].image().unwrap().clone();
    compose(&app, &project, 2, title());
    let composed = plan(&app, &project);
    assert!(composed.scenes()[2].is_composed_scene());
    assert!(composed.scenes()[2].is_undrawn());
    assert_eq!(composed.scenes()[2].picture(), None, "no still is shown");

    let mut back = composed.clone();
    back.set_scene_kind(
        2,
        SceneKind::Drawn,
        None,
        &bardo_domain::ProductPictures::default(),
        SystemTime::now(),
    )
    .unwrap();
    app.scene_plans.save_scene_plan(&back).unwrap();
    let back = plan(&app, &project);
    assert_eq!(back.scenes()[2].kind(), SceneKind::Drawn);
    assert_eq!(back.scenes()[2].image(), Some(&image));
    assert_eq!(
        back.scenes()[2]
            .composition()
            .and_then(|stored| stored.composition()),
        Some(&title()),
        "kept for when it turns composed again"
    );
    assert!(!app.scenes_wait_to_compose(project.id).unwrap());
}

#[test]
fn a_composed_scene_offers_no_scene_chat() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    compose(&app, &project, 0, title());
    assert_eq!(
        app.chat_availability(&plan(&app, &project), 0),
        crate::ChatAvailability::Composed
    );
}

#[test]
fn a_new_channel_and_a_video_read_the_starting_graphics_until_one_is_pinned() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.planned_project(&app);
    let graphics = app.video_graphics(&project).unwrap();
    assert_eq!(
        graphics, STARTING_GRAPHICS[0].graphics,
        "the first channel's"
    );
    let pinned = STARTING_GRAPHICS[6].graphics;
    app.themes.pin_graphics(project.id, &pinned).unwrap();
    assert_eq!(app.video_graphics(&project).unwrap(), pinned);
}

#[test]
fn a_version_keeps_the_composition_with_its_entries_renamed_and_composes_again() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let entry = DossierEntryId::new();
    compose(&app, &project, 1, key_number(entry));
    let wanted = app
        .wanted_fingerprints(&project, &plan(&app, &project))
        .unwrap();
    add_clip(&app, &project, 1, wanted[1].clone().unwrap());
    let copy = DossierEntryId::new();
    let version = crate::localization::copy_plan(
        &plan(&app, &project),
        bardo_domain::VideoProjectId::new(),
        &HashMap::new(),
        &HashMap::new(),
        &HashMap::from([(entry, copy)]),
        SystemTime::now(),
    );
    let scene = &version.scenes()[1];
    assert!(scene.is_composed_scene());
    assert_eq!(scene.composed_clip(), None, "composed again in the version");
    assert_eq!(
        scene.composition().and_then(|stored| stored.composition()),
        Some(&key_number(copy))
    );
}
