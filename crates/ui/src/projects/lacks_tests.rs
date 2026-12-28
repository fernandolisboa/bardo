//! What a video still lacks is said where it is decided, and each notice
//! leads to the card that makes it (issue #856).

use bardo_app::bardo_domain::{AudioLane, ItemRef, Network, ScenesForm, UiStyle, VideoFormat};
use bardo_app::{Bardo, EditAction, GuidePlace, PostLack, ShowcasePlace};
use gpui_kit::{Modifiers, TestAppContext, VisualTestContext, px, size};

use super::publish_tests::{STYLES, on_stage, render_ready, shows};
use super::{ProjectsScreen, Stage};
use crate::attention_tests::shell_over;
use crate::{kit, layout};

/// Whether the top of `card` is in a window `height` high.
fn in_view(card: &'static str, height: f32, cx: &mut VisualTestContext) -> bool {
    cx.run_until_parked();
    // What scrolls as it is drawn asks for the frame after.
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let card = cx.debug_bounds(card).unwrap_or_else(|| panic!("no {card}"));
    card.top() >= px(0.) && card.top() < kit::fixed(height)
}

fn lacks(screen: &ProjectsScreen) -> Vec<PostLack> {
    let view = screen.export_view.as_ref().unwrap();
    view.lacks_to_say().to_vec()
}

#[gpui_kit::test]
fn what_the_youtube_post_lacks_leads_to_its_card(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Publish, cx);
    screen.update_in(cx, |screen, window, cx| {
        // A Short's post takes neither, and says nothing.
        assert!(lacks(screen).is_empty());
        let id = screen.project.unwrap();
        screen.bardo.update(cx, |bardo, _| {
            bardo
                .set_project_format(id, Some(VideoFormat::Long))
                .unwrap();
        });
        screen.load(window, cx);
        assert_eq!(lacks(screen), [PostLack::Thumbnail, PostLack::Chapters]);
        let notices = screen.lacks_notices("publish", &lacks(screen), cx);
        assert!(notices.iter().all(|notice| notice.actions.len() == 1));
    });
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for width in [640., 1400.] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(700.)));
            for (lack, card) in [
                (PostLack::Chapters, "chapters-card"),
                (PostLack::Thumbnail, "thumbnail-card"),
            ] {
                screen.update_in(cx, |screen, window, cx| {
                    screen.export_summary.as_mut().unwrap().rendered = 1;
                    // From another network's post, too.
                    screen.pick_network(Network::TikTok, window, cx);
                    layout::toggle_attention("notices".into(), cx);
                    screen.show_lacking(lack, window, cx);
                    assert!(!layout::attention_open(&"notices".into(), cx));
                });
                assert!(in_view(card, 700., cx), "{card}, {style:?} at {width}");
                screen.update(cx, |screen, _| assert!(!screen.led_to.of(lack).get()));
            }
        }
    }
}

/// Issue #934: past the video's cap, the question opened far from the
/// button that asked, out of sight in a narrow window.
#[gpui_kit::test]
fn a_question_past_the_cap_opens_under_its_button_and_in_view(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Publish, cx);
    screen.update_in(cx, |screen, window, cx| {
        let id = screen.project.unwrap();
        screen.bardo.update(cx, |bardo, _| {
            let long = Some(VideoFormat::Long);
            bardo.set_project_format(id, long).unwrap();
            bardo.set_spend_cap(id, "0.01").unwrap();
        });
        screen.load(window, cx);
        screen.pick_network(Network::YouTube, window, cx);
    });
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for width in [640., 1400.] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(700.)));
            for (button, pair) in [
                ("priced-write-chapters", "chapters-ask"),
                ("priced-write-thumbnail", "thumbnail-write-ask"),
                ("priced-draw-thumbnail-background", "thumbnail-draw-ask"),
            ] {
                let said = format!("{pair}, {style:?} at {width}");
                assert!(!shows(pair, cx), "{said} before it was asked");
                // The button stands on the last line in view, where a
                // question under it would be out of sight.
                let edge = |cx: &mut VisualTestContext| {
                    let view = screen.update(cx, |screen, _| screen.publish_scroll.bounds());
                    let at = cx
                        .debug_bounds(button)
                        .unwrap_or_else(|| panic!("no {button}"));
                    (view, at)
                };
                let (view, at) = edge(cx);
                screen.update(cx, |screen, cx| {
                    let scroll = &screen.publish_scroll;
                    let mut offset = scroll.offset();
                    offset.y += view.bottom() - at.bottom();
                    scroll.set_offset(offset);
                    cx.notify();
                });
                cx.run_until_parked();
                let (_, at) = edge(cx);
                cx.simulate_click(at.center(), Modifiers::default());
                assert!(shows(pair, cx), "no {said}");
                cx.update(|window, _| window.refresh());
                cx.run_until_parked();
                let (view, at) = edge(cx);
                let pair_at = cx.debug_bounds(pair).unwrap();
                assert!(
                    pair_at.top() >= view.top() && pair_at.bottom() <= view.bottom(),
                    "{pair_at:?} out of {view:?}: {said}"
                );
                assert!(
                    at.top() >= pair_at.top() && at.bottom() < pair_at.bottom(),
                    "{at:?} not over its question in {pair_at:?}: {said}"
                );
                screen.update(cx, |screen, cx| {
                    assert!(!screen.ask_opened.get(), "{said}");
                    screen.chapters_ask = None;
                    screen.thumbnail_ask = None;
                    cx.notify();
                });
            }
        }
    }
}

/// The showcase's video with nothing on its music track.
fn without_music(folder: &std::path::Path) -> Bardo {
    let bardo = crate::headless::showcase(folder);
    let project = render_ready(&bardo).id;
    assert!(!bardo.offers_music(project).unwrap(), "it has some");
    let mut editor = bardo.open_editor(project).unwrap();
    while let Some(timeline) = &editor.view().timeline
        && !timeline.music().is_empty()
    {
        editor.select(Some(ItemRef::audio(AudioLane::Music, 0)));
        bardo
            .edit(&mut editor, EditAction::DeleteSelection)
            .unwrap();
    }
    assert!(bardo.offers_music(project).unwrap());
    bardo
}

#[gpui_kit::test]
fn the_editors_empty_music_track_leads_to_the_music(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_over(without_music(folder.path()), cx);
    let edit = ShowcasePlace::Place(GuidePlace::Stage(Stage::Edit));
    for (style, width) in [(UiStyle::Bancada, 1400.), (UiStyle::Palco, 640.)] {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        cx.simulate_resize(size(kit::fixed(width), kit::fixed(780.)));
        shell.update_in(cx, |shell, window, cx| shell.show_place(edit, window, cx));
        assert!(shows("editor-go-to-music", cx), "{style:?}");
        let link = cx.debug_bounds("editor-go-to-music").unwrap();
        cx.simulate_click(link.center(), Modifiers::default());
        assert!(in_view("music-card", 780., cx), "{style:?}");
        assert!(!shows("editor-go-to-music", cx), "the editor closed");
    }
}

#[gpui_kit::test]
fn the_narration_offers_the_music_until_there_is_some(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_over(without_music(folder.path()), cx);
    let narration = ShowcasePlace::Place(GuidePlace::Stage(Stage::Narration));
    cx.simulate_resize(size(kit::fixed(1400.), kit::fixed(780.)));
    shell.update_in(cx, |shell, window, cx| {
        shell.show_place(narration, window, cx)
    });
    assert!(shows("attention-line", cx));
    // Said in one line, with its own way there.
    if !shows("narration-music", cx) {
        let open = cx.debug_bounds("attention-see-all").unwrap();
        cx.simulate_click(open.center(), Modifiers::default());
    }
    assert!(shows("narration-music", cx));
    let link = cx.debug_bounds("narration-music").unwrap();
    cx.simulate_click(link.center(), Modifiers::default());
    assert!(in_view("music-card", 780., cx));
}
