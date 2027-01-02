//! What a video's header says of it, and in which order it gives way
//! (issue #900).

use bardo_app::bardo_domain::UiStyle;
use bardo_app::{Stage, Text, bardo_domain::VideoProjectId};
use gpui_kit::{AppContext as _, TestAppContext};

use super::ProjectsScreen;
use crate::{appearance, layout};

#[gpui_kit::test]
fn a_videos_channel_leads_and_its_cost_outlasts_its_length_and_look(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase(folder.path());
    let videos: Vec<(VideoProjectId, String)> = bardo
        .channels()
        .unwrap()
        .into_iter()
        .flat_map(|channel| {
            let name = channel.details.name().to_owned();
            let videos = bardo.video_projects(channel.id).unwrap();
            videos
                .into_iter()
                .map(move |video| (video.id, name.clone()))
        })
        .collect();
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
        layout::follow(&bardo, cx);
    });
    let bardo = cx.new(|_| bardo);
    let held = bardo.clone();
    let (screen, cx) =
        cx.add_window_view(|window, cx| ProjectsScreen::new(held.clone(), window, cx));
    let mut capped = 0;
    for (video, channel) in videos {
        screen.update_in(cx, |screen, window, cx| {
            screen.show_project(video, window, cx);
            let header = screen.header(cx);
            assert_eq!(header.facts[0].value.as_ref(), channel);
            // The way back to the list, and nothing that takes the title's
            // room.
            assert!(header.back.is_some() && header.trail.is_empty());

            let bardo = bardo.read(cx);
            let at = |text: Text| {
                let tip = bardo.text(text).into_owned();
                (header.facts.iter()).position(|fact| fact.tip.as_deref() == Some(tip.as_str()))
            };
            let Some(cost) = at(Text::SpendCap) else {
                return;
            };
            capped += 1;
            assert!(at(Text::WhoAppearsTitle).unwrap() < cost);
            assert!(cost < at(Text::ProjectMode).unwrap());
            assert!(cost < at(Text::ProjectLength).unwrap());
            assert!(cost < at(Text::ProjectStyle).unwrap());
        });
    }
    // With no video open, as in a channel that has none, the header still
    // says whose videos these are.
    screen.update(cx, |screen, cx| {
        screen.view = None;
        let header = screen.header(cx);
        assert_eq!(header.facts.len(), 1);
        assert_eq!(Some(&header.facts[0].value), screen.channel_name().as_ref());
    });
    assert!(capped > 0, "no video of the showcase says what it costs");
}

/// Issue #880: *Unarchive* on the notice left the video for the list of
/// the archived ones, empty by then.
#[gpui_kit::test]
fn an_unarchived_video_stays_open(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase(folder.path());
    let video = (bardo.channels().unwrap().iter())
        .flat_map(|channel| bardo.video_projects(channel.id).unwrap())
        .find(|video| bardo.archive_video(video.id).is_ok())
        .expect("a video with nothing pending")
        .id;
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
        layout::follow(&bardo, cx);
    });
    let bardo = cx.new(|_| bardo);
    let (screen, cx) = cx.add_window_view(|window, cx| ProjectsScreen::new(bardo, window, cx));
    screen.update_in(cx, |screen, window, cx| {
        screen.show_project(video, window, cx);
        assert!(screen.archived.contains(&video));
        screen.unarchive(window, cx);
        assert_eq!(screen.project, Some(video));
        assert!(!screen.archived.contains(&video) && !screen.show_archived);
    });
}

/// Issue #534: the key Scenes asked for was still asked for on Clips, over
/// work that lacks nothing.
#[gpui_kit::test]
fn a_key_asked_for_on_scenes_is_not_asked_for_on_clips(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase(folder.path());
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
        layout::follow(&bardo, cx);
    });
    let bardo = cx.new(|_| bardo);
    let (screen, cx) = cx.add_window_view(|window, cx| ProjectsScreen::new(bardo, window, cx));
    screen.update_in(cx, |screen, window, cx| {
        screen.show_stage(Stage::Scenes, window, cx);
        screen.scenes_error = Some(Text::ScenesMissingClaudeKey);
        screen.show_stage(Stage::Scenes, window, cx);
        assert_eq!(screen.scenes_error, Some(Text::ScenesMissingClaudeKey));
        screen.show_stage(Stage::Clips, window, cx);
        assert_eq!(screen.scenes_error, None);
    });
}
