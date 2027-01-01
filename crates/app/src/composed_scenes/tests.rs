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
    assert!(
        app.jobs().iter().all(|job| !job.state().is_active()),
        "reading starts nothing"
    );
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
        true,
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

/// Waits until no job of `app` runs and returns the ones that ran.
pub(crate) fn settle(app: &Bardo) -> Vec<bardo_domain::Job> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let jobs = app.jobs();
        if jobs.iter().all(|job| !job.state().is_active()) {
            return jobs;
        }
        assert!(std::time::Instant::now() < deadline, "a job never finished");
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

#[test]
fn the_scene_images_job_composes_a_composed_scene_for_free() {
    let h = Harness::new();
    let app = h.start();
    let (project, before) = h.planned_project(&app);
    compose(&app, &project, 0, title());
    let wanted = app
        .wanted_fingerprints(&project, &plan(&app, &project))
        .unwrap();

    done(
        &app,
        app.generate_scene_images(project.id, BudgetConsent::Ask)
            .unwrap(),
    );
    let after = plan(&app, &project);
    let clip = after.scenes()[0].composed_clip().cloned().unwrap();
    assert_eq!(Some(clip.fingerprint.clone()), wanted[0]);
    let aspect = app.video_format(&project).unwrap().aspect();
    assert_eq!(clip.aspect, aspect);
    assert_eq!(clip.length, after.scenes()[0].duration());
    assert!(app.scenes(project.id).unwrap().to_compose.is_empty());

    let calls = h.media.composed.lock().unwrap().clone();
    assert_eq!(calls.len(), 1, "one clip, for the one composed scene");
    let call = &calls[0];
    assert_eq!(
        call.encoder,
        bardo_media::ffmpeg::VideoEncoder::OpenH264,
        "software H.264, the same clip on every machine"
    );
    assert_eq!(call.size, bardo_domain::FrameShape::from(aspect).size());
    assert_eq!(
        call.frames,
        bardo_media::composed::frame_count(clip.length),
        "a frame for every 1/30 s of the scene"
    );
    assert!(call.destination.ends_with(&clip.file));
    assert_eq!(
        h.images.requests.lock().unwrap().len(),
        before.scenes().len() - 1,
        "no picture is paid for the composed scene"
    );

    // Nothing waits now: composing again has nothing to do.
    assert_eq!(app.compose_waiting(project.id).unwrap(), None);
}

#[test]
fn a_new_clip_replaces_the_old_and_a_fitted_plan_composes_again_by_itself() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    compose(&app, &project, 1, title());
    let paid = h.images.requests.lock().unwrap().len();
    done(&app, app.compose_waiting(project.id).unwrap().unwrap());
    let first = plan(&app, &project).scenes()[1]
        .composed_clip()
        .cloned()
        .unwrap();
    assert!(app.scenes(project.id).unwrap().to_compose.is_empty());
    assert!(!app.render_review(project.id).unwrap().scenes_to_compose);

    // Another composition: composed again, the old clip goes.
    compose(
        &app,
        &project,
        1,
        Composition::read(r#"{"format": 1, "design": "title", "title": "Pioneer"}"#).unwrap(),
    );
    done(&app, app.compose_waiting(project.id).unwrap().unwrap());
    let second = plan(&app, &project).scenes()[1]
        .composed_clip()
        .cloned()
        .unwrap();
    assert_ne!(second.file, first.file);
    assert_ne!(second.fingerprint, first.fingerprint);

    // A new narration of the same text, fitted: the scene's length moves,
    // and the scene is composed again with no user action.
    crate::scenes::tests::narrate_again(&h, &app, &project, std::time::Duration::from_secs(4));
    app.fit_scenes(project.id).unwrap();
    settle(&app);
    let third = plan(&app, &project).scenes()[1]
        .composed_clip()
        .cloned()
        .unwrap();
    assert_ne!(third.fingerprint, second.fingerprint);
    assert_eq!(third.length, plan(&app, &project).scenes()[1].duration());
    assert!(app.scenes(project.id).unwrap().to_compose.is_empty());
    assert_eq!(h.media.composed.lock().unwrap().len(), 3);
    assert_eq!(
        h.images.requests.lock().unwrap().len(),
        paid,
        "composing pays for nothing"
    );
}

/// With one clip of three made, the job is a third of the way: it once
/// counted each clip as it came to it, and read almost done all along.
#[test]
fn the_clips_that_wait_all_count_in_the_progress() {
    use std::sync::atomic::Ordering;
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    for index in 0..3 {
        compose(&app, &project, index, title());
    }
    h.media.composed_stops_after.store(1, Ordering::SeqCst);
    let id = app.compose_waiting(project.id).unwrap().unwrap();
    let start = std::time::Instant::now();
    while h.media.composed.lock().unwrap().is_empty() {
        assert!(start.elapsed() < std::time::Duration::from_secs(20));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let says =
        |job: &bardo_domain::Job| job.id() == id && job.checkpoint() == Some("1 of 3 images");
    while !app.jobs().iter().any(says) {
        assert!(start.elapsed() < std::time::Duration::from_secs(20));
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    h.media.composed_stops_after.store(0, Ordering::SeqCst);
    crate::scenes::tests::wait_done(&app, id);
    assert_eq!(
        app.scenes(project.id).unwrap().to_compose,
        Vec::<usize>::new()
    );
}

#[test]
fn a_cancelled_compose_leaves_the_scene_to_compose() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    compose(&app, &project, 1, title());
    h.media
        .composed_hold
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let id = app.compose_waiting(project.id).unwrap().unwrap();
    assert!(app.scenes(project.id).unwrap().is_busy());
    assert_eq!(
        app.compose_waiting(project.id).unwrap(),
        None,
        "the running job composes it"
    );
    app.cancel_job(id).unwrap();
    h.media
        .composed_hold
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let job = crate::scenes::tests::wait_done(&app, id);
    assert_ne!(job.state(), bardo_domain::JobState::Done);

    let after = plan(&app, &project);
    assert_eq!(after.scenes()[1].composed_clip(), None);
    assert_eq!(after.scenes()[1].failure(), None);
    assert_eq!(app.scenes(project.id).unwrap().to_compose, vec![1]);
    assert!(
        h.media.composed.lock().unwrap().is_empty(),
        "no clip was finished"
    );
}

#[test]
fn a_clip_that_fails_fails_the_scene_and_keeps_the_clip_it_had() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    compose(&app, &project, 1, title());
    done(&app, app.compose_waiting(project.id).unwrap().unwrap());
    let kept = plan(&app, &project).scenes()[1]
        .composed_clip()
        .cloned()
        .unwrap();

    compose(
        &app,
        &project,
        1,
        Composition::read(r#"{"format": 1, "design": "title", "title": "Pioneer"}"#).unwrap(),
    );
    h.media
        .composed_failing
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let id = app.compose_waiting(project.id).unwrap().unwrap();
    let job = crate::scenes::tests::wait_done(&app, id);
    assert_eq!(job.state(), bardo_domain::JobState::Failed);
    let failure = job.failure().unwrap();
    assert_eq!(failure.kind, bardo_domain::JobFailureKind::Media);
    assert!(failure.detail.contains("scene 2"), "{}", failure.detail);

    let after = plan(&app, &project);
    assert_eq!(after.scenes()[1].composed_clip(), Some(&kept));
    assert_eq!(
        after.scenes()[1].failure(),
        Some(bardo_domain::JobFailureKind::Media)
    );
    assert_eq!(app.scenes(project.id).unwrap().to_compose, vec![1]);

    // Nothing tries again by itself: the user does, from Scenes.
    let jobs = app.jobs().len();
    assert!(app.render_review(project.id).unwrap().scenes_to_compose);
    assert_eq!(app.jobs().len(), jobs);
    h.media
        .composed_failing
        .store(false, std::sync::atomic::Ordering::SeqCst);
    done(
        &app,
        app.generate_scene_images(project.id, BudgetConsent::Ask)
            .unwrap(),
    );
    let after = plan(&app, &project);
    assert_ne!(after.scenes()[1].composed_clip(), Some(&kept));
    assert_eq!(after.scenes()[1].failure(), None);
}

/// A fact typed into `project`'s dossier, which uses *Real facts*.
fn fact(h: &crate::scenes::tests::Harness, project: &VideoProject, text: &str) -> DossierEntryId {
    use bardo_domain::{
        Dossier, DossierEntry, DossierRepository, EntryFields, EntryKind, Mark, Marks,
    };
    let entry = DossierEntry::typed(
        EntryFields {
            mark: Mark::Fact,
            kind: EntryKind::Point,
            name: None,
            when: None,
            text: text.into(),
            address: None,
        },
        SystemTime::now(),
    );
    let id = entry.id;
    let mut entries =
        h.db.dossier(project.id)
            .unwrap()
            .map(|dossier| dossier.entries().to_vec())
            .unwrap_or_default();
    entries.push(entry);
    let dossier = Dossier::restore(
        project.id,
        Marks::of(&[Mark::Fact]),
        entries,
        SystemTime::now(),
    );
    h.db.save_dossier(&dossier).unwrap();
    id
}

#[test]
fn saving_a_form_turns_a_scene_composed_and_back_for_nothing() {
    let h = Harness::new();
    let app = h.start();
    let (project, drawn) = h.drawn_project(&app);
    let image = drawn.scenes()[2].image().unwrap().clone();
    let paid = h.images.requests.lock().unwrap().len();
    assert!(matches!(
        app.turn_composed(project.id, 2),
        Err(crate::SceneError::NoComposition)
    ));

    // Saved from the form: composed, and its clip made by itself.
    let saved = app.save_composition(project.id, 2, title()).unwrap();
    assert!(saved.scenes()[2].is_composed_scene());
    settle(&app);
    let clip = plan(&app, &project).scenes()[2]
        .composed_clip()
        .cloned()
        .expect("composed by itself, for free");
    assert!(app.scenes(project.id).unwrap().to_compose.is_empty());
    assert_eq!(h.images.requests.lock().unwrap().len(), paid);

    // Back to its drawing, then composed again: nothing made, nothing lost.
    app.set_scene_drawn(project.id, 2).unwrap();
    assert_eq!(plan(&app, &project).scenes()[2].image(), Some(&image));
    let again = app.turn_composed(project.id, 2).unwrap();
    assert_eq!(again.scenes()[2].composed_clip(), Some(&clip));
    assert!(app.scenes(project.id).unwrap().to_compose.is_empty());
    settle(&app);
    assert_eq!(h.media.composed.lock().unwrap().len(), 1, "made once");
    assert_eq!(h.images.requests.lock().unwrap().len(), paid);
}

#[test]
fn a_version_asks_for_its_texts_and_the_form_clears_the_mark() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    compose(&app, &project, 1, title());
    let version = crate::localization::copy_plan(
        &plan(&app, &project),
        bardo_domain::VideoProjectId::new(),
        &HashMap::new(),
        &HashMap::new(),
        &HashMap::new(),
        true,
        SystemTime::now(),
    );
    assert!(version.scenes()[1].composed_marks().source_text);
    // A version in the same language, for another country, keeps its
    // texts as they are: nothing to translate.
    let same = crate::localization::copy_plan(
        &plan(&app, &project),
        bardo_domain::VideoProjectId::new(),
        &HashMap::new(),
        &HashMap::new(),
        &HashMap::new(),
        false,
        SystemTime::now(),
    );
    assert!(!same.scenes()[1].composed_marks().any());
    assert!(
        !version.scenes()[0].composed_marks().any(),
        "nothing composed"
    );
}

#[test]
fn the_value_check_flags_on_the_stage_and_in_the_render_and_locks_nothing() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let backing = fact(&h, &project, "Voyager 1 was launched in 1977.");
    let other = fact(&h, &project, "It carries a golden record.");
    compose(&app, &project, 1, key_number(backing));
    compose(&app, &project, 2, key_number(other));
    let view = app.scenes(project.id).unwrap();
    assert!(view.composed.flags[1].is_empty(), "its entry says 1977");
    assert_eq!(
        view.composed.flags[2],
        [bardo_domain::ValueFlagged {
            value: 0,
            flag: bardo_domain::ValueFlag::NotInEntry
        }]
    );
    assert_eq!(view.composed.flagged(), 1);
    // The entries a value may name, those holding a digit first.
    let entries: Vec<_> = view.composed.entries.iter().map(|e| e.id).collect();
    assert_eq!(entries, [backing, other]);
    // The cue picker's words, as said.
    let narration = view.composed.words[1].join(" ");
    assert!(!narration.is_empty());

    let review = app.render_review(project.id).unwrap();
    assert_eq!(review.values_flagged, 1);
    assert!(review.gates.contains(&bardo_domain::Gate::ValuesFlagged(1)));
    assert!(
        !bardo_domain::Gate::ValuesFlagged(1).blocks(),
        "a warning, never a lock"
    );
}

#[test]
fn the_preview_draws_the_settled_frame_small() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let preview = app.composed_preview(project.id, 0, title()).unwrap();
    let frame = preview.draw(240).unwrap();
    assert!(frame.width.max(frame.height) <= 240);
    assert_eq!(frame.rgba.len(), (frame.width * frame.height * 4) as usize);
    // Something is drawn on the ground: not every pixel alike.
    let first = &frame.rgba[..4];
    assert!(
        frame
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|pixel| pixel[..] != *first)
    );
}

#[test]
fn the_cut_says_when_it_ends_a_composed_scene_before_it_settles() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    compose(&app, &project, 0, title());
    let scene = plan(&app, &project).scenes()[0].clone();
    let ms = std::time::Duration::from_millis;
    // The scene is too short for the title to move and settle in time:
    // it is in place from the first frame, so it never moves at a cut.
    assert!(scene.duration() < ms(1000));
    assert!(!crate::editor::composed_moving_at(&scene, None, ms(1)));
    let view = app.editor_view(project.id).unwrap();
    let clip = view
        .clips
        .iter()
        .find(|clip| clip.shows.scene() == Some(0))
        .unwrap();
    assert_eq!(
        clip.composed_scene,
        Some(crate::ComposedInCut {
            custom: false,
            three_d: false,
            scene: 0,
            character: false,
            moving_at_cut: false,
            mouth_apart: false,
        })
    );
}

#[test]
fn a_cue_picked_on_a_word_holds_until_the_word_moves() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let view = app.scenes(project.id).unwrap();
    let words = &view.composed.words[0];
    assert!(!words.is_empty());
    let cue = view.composed.cue_on(0, 0).unwrap();
    assert_eq!(cue.at, 0);
    assert!(view.composed.holds(0, &cue));
    // Past the scene's words there is no word to enter on.
    assert!(view.composed.cue_on(0, words.len()).is_none());
    // A cue whose word is no longer there asks to be picked again.
    let moved = bardo_domain::Cue {
        at: 0,
        word: "nowhere".into(),
    };
    assert!(!view.composed.holds(0, &moved));
}

#[test]
fn a_composed_scene_stands_still_only_once_its_elements_are_in() {
    let h = Harness::new();
    *h.speech.length.lock().unwrap() = std::time::Duration::from_secs(20);
    let mut app = h.start();
    let (project, _) = h.drawn_project(&app);
    app.set_still_limit(bardo_domain::VideoFormat::Long, 2)
        .unwrap();
    compose(&app, &project, 1, title());
    add_clip(&app, &project, 1, "made".into());
    let mut editor = app.open_editor(project.id).unwrap();
    app.edit(&mut editor, crate::EditAction::MotionEverywhere(None))
        .unwrap();
    let view = app.editor_view(project.id).unwrap();
    let pacing = view.pacing.unwrap();
    let clip = &view.clips[1];
    let end = clip.at + clip.duration;
    let within = |at: std::time::Duration| at >= clip.at && at < end;
    let own: Vec<_> = (pacing.stretches.iter())
        .filter(|stretch| within(stretch.at))
        .collect();
    // Its title comes in with the scene, then nothing moves to its end.
    let entrance = bardo_domain::ElementMotion::Entrance.length();
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].at, clip.at + entrance);
    assert_eq!(own[0].end(), end);
}

/// Issue #877: what the editor's bin says of a scene with no picture.
#[test]
fn the_editor_says_what_a_scene_with_nothing_to_show_waits_for() {
    use crate::SceneWaits;

    let h = Harness::new();
    let app = h.start();
    let waits = |project: &VideoProject| -> Vec<Option<SceneWaits>> {
        let editor = app.open_editor(project.id).unwrap();
        (editor.view().scenes.iter())
            .map(|scene| scene.waits)
            .collect()
    };
    let (project, _) = h.planned_project(&app);
    assert!(waits(&project).iter().all(|w| *w == Some(SceneWaits::Clip)));

    let (project, _) = h.drawn_project(&app);
    assert!(waits(&project).iter().all(Option::is_none));
    compose(&app, &project, 1, title());
    let wanted = waits(&project);
    assert_eq!(wanted[0], None);
    assert_eq!(wanted[1], Some(SceneWaits::Composing));
}

/// Issue #967: a composed scene is listed with a frame of its clip, and
/// stands for its video as any other scene does.
#[test]
fn a_composed_scene_is_listed_with_the_last_frame_of_its_clip() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.planned_project(&app);
    compose(&app, &project, 0, title());
    let listed = |app: &Bardo| {
        let plan = plan(app, &project);
        app.scene_miniature(project.id, &plan.scenes()[0])
    };
    let in_editor = |app: &Bardo| {
        let view = app.editor_view(project.id).unwrap();
        (view.scenes[0].thumbnail.clone(), view.scenes[0].waits)
    };
    assert_eq!(listed(&app), None, "to compose: nothing made yet");
    assert_eq!(app.video_picture(project.id), None);
    assert_eq!(
        in_editor(&app),
        (None, Some(crate::SceneWaits::Composing)),
        "the editor says what it waits for"
    );
    let bin = app.editor_view(project.id).unwrap().scenes;
    assert!(
        bin[0].design.is_some(),
        "said by its design, not its prompt"
    );
    assert_eq!(bin[1].design, None);

    add_clip(&app, &project, 0, "made".into());
    let made = listed(&app).expect("its clip was made");
    assert_eq!(made.0, app.files.path(project.id, "composed-0.mp4"));
    let length = plan(&app, &project).scenes()[0]
        .composed_clip()
        .unwrap()
        .length;
    let left = length - made.1.expect("a moment of the clip");
    assert!(left > bardo_domain::frame_time(1) && left < bardo_domain::frame_time(2));
    assert_eq!(app.video_picture(project.id), Some(made.clone()));
    assert_eq!(in_editor(&app), (Some(made), None));
}

/// A scene composed again keeps nothing of the clip before: another file,
/// so another miniature.
#[test]
fn a_scene_composed_again_is_listed_with_its_new_clip() {
    let h = Harness::new();
    let app = h.start();
    let (project, _) = h.drawn_project(&app);
    let listed = || {
        let plan = plan(&app, &project);
        let scene = &plan.scenes()[2];
        let (file, at) = app.scene_miniature(project.id, scene).unwrap();
        assert!(at.is_some(), "a moment of a clip, never the drawing");
        file
    };
    app.save_composition(project.id, 2, title()).unwrap();
    settle(&app);
    let first = listed();
    let again = Composition::read(r#"{"format": 1, "design": "title", "title": "Pioneer"}"#);
    app.save_composition(project.id, 2, again.unwrap()).unwrap();
    settle(&app);
    assert_ne!(listed(), first);
}
