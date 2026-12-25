use std::collections::HashMap;
use std::time::SystemTime;

use bardo_domain::{Composition, Network, STARTING_GRAPHICS, ScenePlan, ScenePlanRepository};

use super::*;
use crate::LooseVideoDraft;
use crate::composed_scenes::tests::settle;
use crate::scenes::tests::{Harness, done};

/// Other graphics than a first channel's.
fn other() -> Graphics {
    STARTING_GRAPHICS[4].graphics
}

fn plan(app: &Bardo, video: VideoProjectId) -> ScenePlan {
    app.scene_plans.scene_plan(video).unwrap().unwrap()
}

/// Makes the scenes `indexes` of `video` composed.
fn compose(app: &Bardo, video: VideoProjectId, indexes: &[usize]) {
    let mut plan = plan(app, video);
    for index in indexes {
        let composition =
            Composition::read(r#"{"format": 1, "design": "title", "title": "Voyager"}"#).unwrap();
        plan.set_scene_composed(*index, Some(composition), SystemTime::now())
            .unwrap();
    }
    app.scene_plans.save_scene_plan(&plan).unwrap();
}

fn composed(app: &Bardo, video: VideoProjectId) {
    done(app, app.compose_waiting(video).unwrap().unwrap());
}

/// The fingerprint of each composed scene's clip.
fn clips(app: &Bardo, video: VideoProjectId) -> Vec<String> {
    plan(app, video)
        .scenes()
        .iter()
        .filter_map(|scene| Some(scene.composed_clip()?.fingerprint.clone()))
        .collect()
}

fn waits(app: &Bardo, video: VideoProjectId) -> usize {
    app.scenes(video).unwrap().to_compose.len()
}

/// Saves `graphics` on `video`'s channel, as its form does.
fn change_channel(app: &Bardo, video: &VideoProject, graphics: Graphics) {
    let id = video.channel.unwrap();
    let channel = app.channels.get(id).unwrap().unwrap();
    let mut draft = ChannelDraft::from(&channel.details);
    draft.graphics = Some(graphics);
    app.update_channel(id, draft).unwrap();
}

/// Keeps the graphics `video` reads now, as when a file made now goes out.
fn keep(app: &Bardo, video: &VideoProject) {
    app.keep_graphics(video.id, app.composed_graphics(video).unwrap(), &[]);
}

/// A loose video with the scenes of `from`.
fn loose(app: &Bardo, from: &VideoProject) -> VideoProject {
    let video = app
        .start_loose_video(LooseVideoDraft {
            title: "Lighthouses of the north".into(),
            angle: String::new(),
            copy_from: from.channel,
        })
        .unwrap();
    let copy = crate::localization::copy_plan(
        &plan(app, from.id),
        video.id,
        &HashMap::new(),
        &HashMap::new(),
        &HashMap::new(),
        false,
        SystemTime::now(),
    );
    app.scene_plans.save_scene_plan(&copy).unwrap();
    video
}

#[test]
fn a_channels_new_graphics_compose_its_videos_again_after_saying_how_many() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    let channel = video.channel.unwrap();
    assert_eq!(app.scenes_following_graphics(channel).unwrap(), 0);
    compose(&app, video.id, &[0, 1]);
    composed(&app, video.id);
    let before = clips(&app, video.id);
    assert_eq!(app.scenes_following_graphics(channel).unwrap(), 2);

    change_channel(&app, &video, other());
    settle(&app);
    let after = clips(&app, video.id);
    assert_eq!(after.len(), 2);
    assert!(before.iter().zip(&after).all(|(old, new)| old != new));
    assert_eq!(waits(&app, video.id), 0);

    // Anything else on the channel composes nothing.
    let made = h.media.composed.lock().unwrap().len();
    change_channel(&app, &video, other());
    settle(&app);
    assert_eq!(h.media.composed.lock().unwrap().len(), made);
}

#[test]
fn a_draft_that_says_no_graphics_keeps_the_channels() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.planned_project(&app);
    let id = video.channel.unwrap();
    change_channel(&app, &video, other());
    let channel = app.channels.get(id).unwrap().unwrap();
    let mut draft = ChannelDraft::from(&channel.details);
    draft.graphics = None;
    draft.propose_composed = Some(false);
    let saved = app.update_channel(id, draft.clone()).unwrap();
    assert_eq!(saved.details.graphics(), other());
    draft.propose_composed = None;
    let saved = app.update_channel(id, draft).unwrap();
    assert!(!saved.details.propose_composed(), "kept off");
}

#[test]
fn a_pinned_video_and_a_loose_one_are_not_touched_by_the_channel() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    let own = loose(&app, &video);
    for id in [video.id, own.id] {
        compose(&app, id, &[0]);
        composed(&app, id);
    }
    keep(&app, &video);
    let before = [clips(&app, video.id), clips(&app, own.id)];
    let channel = video.channel.unwrap();
    assert_eq!(app.scenes_following_graphics(channel).unwrap(), 0);

    change_channel(&app, &video, other());
    settle(&app);
    assert_eq!([clips(&app, video.id), clips(&app, own.id)], before);
    assert_eq!([waits(&app, video.id), waits(&app, own.id)], [0, 0]);
}

#[test]
fn an_archived_video_is_not_counted() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    compose(&app, video.id, &[0]);
    composed(&app, video.id);
    let channel = video.channel.unwrap();
    assert_eq!(app.scenes_following_graphics(channel).unwrap(), 1);
    app.archive_video(video.id).unwrap();
    assert_eq!(app.scenes_following_graphics(channel).unwrap(), 0);
}

#[test]
fn following_the_channel_again_says_how_many_and_composes_them() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    compose(&app, video.id, &[0, 1]);
    composed(&app, video.id);
    keep(&app, &video);
    let kept = app.video_graphics_view(video.id).unwrap();
    assert!(kept.pinned && kept.own.is_none());
    assert_eq!(kept.composed_again, 0, "the channel's are the same");

    change_channel(&app, &video, other());
    let view = app.video_graphics_view(video.id).unwrap();
    assert_eq!(view.now, kept.now);
    assert_eq!(view.composed_again, 2);
    let before = clips(&app, video.id);
    app.follow_graphics_again(video.id).unwrap();
    settle(&app);
    let view = app.video_graphics_view(video.id).unwrap();
    assert!(!view.pinned);
    assert_eq!((view.now, view.composed_again), (other(), 0));
    assert!(
        clips(&app, video.id)
            .iter()
            .zip(&before)
            .all(|(new, old)| new != old)
    );
}

#[test]
fn a_video_keeps_the_first_graphics_it_went_out_with_and_none_without_a_composed_scene() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    keep(&app, &video);
    assert_eq!(app.themes.pinned_graphics(video.id).unwrap(), None);
    assert_eq!(app.composed_graphics(&video).unwrap(), None);

    compose(&app, video.id, &[0]);
    let first = app.composed_graphics(&video).unwrap();
    assert!(first.is_some());
    keep(&app, &video);
    app.keep_graphics(video.id, Some(other()), &[]);
    assert_eq!(app.themes.pinned_graphics(video.id).unwrap(), first);
}

#[test]
fn a_loose_video_saves_its_own_and_a_channels_video_is_refused() {
    let h = Harness::new();
    let app = h.start();
    let (video, _) = h.drawn_project(&app);
    let own = OwnGraphics {
        graphics: other(),
        propose_composed: true,
        propose_custom: false,
    };
    assert!(matches!(
        app.save_video_graphics(video.id, own),
        Err(GraphicsError::FollowsChannel)
    ));

    let loose = loose(&app, &video);
    compose(&app, loose.id, &[1]);
    composed(&app, loose.id);
    let before = clips(&app, loose.id);
    let view = app.video_graphics_view(loose.id).unwrap();
    // As its channel had it.
    assert!(view.own.is_some_and(|own| !own.propose_composed));
    app.save_video_graphics(loose.id, own).unwrap();
    settle(&app);
    let view = app.video_graphics_view(loose.id).unwrap();
    assert_eq!((view.now, view.own), (other(), Some(own)));
    assert_ne!(clips(&app, loose.id), before);

    // Pinned: its settings change, its scenes do not.
    keep(&app, &loose);
    let before = clips(&app, loose.id);
    let next = OwnGraphics {
        graphics: STARTING_GRAPHICS[1].graphics,
        ..own
    };
    app.save_video_graphics(loose.id, next).unwrap();
    settle(&app);
    assert_eq!(clips(&app, loose.id), before);
    let view = app.video_graphics_view(loose.id).unwrap();
    assert_eq!((view.now, view.composed_again), (other(), 1));
}

#[test]
fn exporting_and_linking_a_post_keep_the_graphics() {
    let s = crate::export::tests::rendered();
    compose(&s.app, s.project.id, &[0]);
    composed(&s.app, s.project.id);
    crate::render::tests::render_all(&s.app, s.project.id);
    let made = s.app.video_graphics(&s.project).unwrap();
    let view = crate::export::tests::generated(&s);
    let pinned = || s.app.themes.pinned_graphics(s.project.id).unwrap();
    assert_eq!(pinned(), None);
    let export = |view: &crate::ExportView| {
        done(
            &s.app,
            s.app.start_export(view, &[Network::YouTube]).unwrap(),
        );
    };
    export(&view);
    assert_eq!(pinned(), Some(made));

    s.app.follow_graphics_again(s.project.id).unwrap();
    assert_eq!(pinned(), None);
    let link = |url: &str| {
        s.app
            .mark_posted(s.project.id, Network::YouTube, url, false)
            .unwrap()
    };
    link("https://youtube.com/shorts/dQw4w9WgXcQ");
    assert_eq!(pinned(), Some(made));
    // The same post linked again is no news.
    s.app.follow_graphics_again(s.project.id).unwrap();
    link("https://youtube.com/shorts/dQw4w9WgXcQ");
    assert_eq!(pinned(), None);
}

#[test]
fn queuing_an_upload_keeps_the_graphics() {
    let s = crate::uploads::tests::ready();
    compose(&s.app, s.project.id, &[0]);
    composed(&s.app, s.project.id);
    crate::render::tests::render_all(&s.app, s.project.id);
    crate::uploads::tests::write_render_file(&s);
    let made = s.app.video_graphics(&s.project).unwrap();
    assert_eq!(s.app.themes.pinned_graphics(s.project.id).unwrap(), None);
    let choices = crate::uploads::tests::review(&s).choices();
    done(&s.app, crate::uploads::tests::start(&s, choices));
    assert_eq!(
        s.app.themes.pinned_graphics(s.project.id).unwrap(),
        Some(made)
    );
}

/// Every way out keeps the graphics of the file that goes, not those the
/// video reads by then, and brings its scenes back to them.
#[test]
fn an_older_file_going_out_keeps_the_graphics_it_was_made_in() {
    let s = crate::export::tests::rendered();
    let (app, video) = (&s.app, s.project.id);
    compose(app, video, &[0]);
    composed(app, video);
    crate::render::tests::render_all(app, video);
    let made = app.video_graphics(&s.project).unwrap();
    let before = clips(app, video);
    change_channel(app, &s.project, other());
    settle(app);
    assert_ne!(clips(app, video), before);

    let view = crate::export::tests::generated(&s);
    let export = || app.start_export(&view, &[Network::YouTube]).unwrap();
    done(app, export());
    settle(app);
    let pinned = || app.themes.pinned_graphics(video).unwrap();
    assert_eq!(pinned(), Some(made));
    assert_eq!(clips(app, video), before, "composed again as they went out");

    app.follow_graphics_again(video).unwrap();
    settle(app);
    app.mark_posted(
        video,
        Network::YouTube,
        "https://youtube.com/shorts/dQw4w9WgXcQ",
        false,
    )
    .unwrap();
    settle(app);
    assert_eq!(pinned(), Some(made));
}

/// Graphics changed while pictures are drawn reach the composed scenes,
/// whether the pictures come or a failure stops them all.
#[test]
fn a_change_during_a_picture_job_composes_the_scenes_at_its_end() {
    use bardo_domain::{ProviderFailure, ProviderFailureKind};
    let key = ProviderFailure::new(ProviderFailureKind::Rejected, "no such key");
    for failure in [None, Some(key)] {
        let h = Harness::new();
        let app = h.start();
        let (video, _) = h.planned_project(&app);
        compose(&app, video.id, &[0]);
        composed(&app, video.id);
        let before = clips(&app, video.id);
        let fails = failure.is_some();
        *h.images.failure.lock().unwrap() = failure;
        *h.images.delay.lock().unwrap() = std::time::Duration::from_millis(400);
        let job = app
            .generate_scene_images(video.id, crate::BudgetConsent::Ask)
            .unwrap();
        let start = std::time::Instant::now();
        while h.images.keys.lock().unwrap().is_empty() {
            assert!(start.elapsed() < std::time::Duration::from_secs(20));
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        change_channel(&app, &video, other());
        assert_eq!(clips(&app, video.id), before);
        *h.images.delay.lock().unwrap() = std::time::Duration::ZERO;
        let state = crate::scenes::tests::wait_done(&app, job).state();
        assert_eq!(state == bardo_domain::JobState::Failed, fails);
        settle(&app);
        assert_ne!(clips(&app, video.id), before);
        assert_eq!(waits(&app, video.id), 0);
    }
}

#[test]
fn an_upload_of_an_older_file_keeps_the_graphics_it_was_made_in() {
    let s = crate::uploads::tests::ready();
    let (app, video) = (&s.app, s.project.id);
    compose(app, video, &[0]);
    composed(app, video);
    crate::render::tests::render_all(app, video);
    crate::uploads::tests::write_render_file(&s);
    let made = app.video_graphics(&s.project).unwrap();
    app.archive_video(video).unwrap();
    change_channel(app, &s.project, other());
    app.unarchive_video(video).unwrap();
    assert_eq!(waits(app, video), 1);
    let choices = crate::uploads::tests::review(&s).choices();
    done(app, crate::uploads::tests::start(&s, choices));
    settle(app);
    assert_eq!(app.themes.pinned_graphics(video).unwrap(), Some(made));
    assert_eq!(waits(app, video), 0);
}

#[test]
fn the_sample_is_drawn_in_every_type_pair_language_and_shape() {
    for pair in bardo_domain::TypePair::ALL {
        for language in ContentLanguage::ALL {
            for aspect in [AspectRatio::Vertical, AspectRatio::Landscape] {
                let graphics = Graphics {
                    type_pair: pair,
                    ..other()
                };
                let frame = graphics_sample(graphics, language, aspect)
                    .draw(160)
                    .unwrap();
                assert_eq!(frame.width.max(frame.height), 160);
                assert_eq!(aspect == AspectRatio::Vertical, frame.height > frame.width);
            }
        }
    }
}
