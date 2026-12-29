//! What a video still lacks is said where it is decided, and each notice
//! leads to the card that makes it (issue #856).

use bardo_app::bardo_domain::{
    AudioLane, ItemRef, Network, Provider, ScenesForm, UiStyle, VideoFormat,
};
use bardo_app::{
    Bardo, BudgetConsent, EditAction, GuidePlace, PostLack, ShowcasePlace, Text, ThumbnailEdit,
};
use gpui_kit::{
    Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, point, px, size,
};

use super::publish_tests::{STYLES, on_stage, render_ready, shows};
use super::youtube::{ThumbnailButton, ThumbnailCall};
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
        // As with its file rendered.
        screen.export_summary.as_mut().unwrap().rendered = 1;
        screen.pick_network(Network::YouTube, window, cx);
    });
    // One line says so, with no card of either (#975).
    assert!(shows("post-short-note", cx));
    assert!(!shows("chapters-card", cx) && !shows("thumbnail-card", cx));
    screen.update_in(cx, |screen, window, cx| {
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
        // As with its file rendered.
        screen.export_summary.as_mut().unwrap().rendered = 1;
        screen.pick_network(Network::YouTube, window, cx);
    });
    assert!(!shows("post-short-note", cx));
    assert!(shows("chapters-card", cx) && shows("thumbnail-card", cx));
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

/// Where the stage's scroll is, and the button that has one of `names`:
/// the amount is in its label or under it, by the room.
fn edge(
    screen: &Entity<ProjectsScreen>,
    names: &[&'static str],
    said: &str,
    cx: &mut VisualTestContext,
) -> (Bounds<Pixels>, Bounds<Pixels>) {
    let view = screen.update(cx, |screen, _| screen.publish_scroll.bounds());
    let at = names.iter().find_map(|name| cx.debug_bounds(name));
    (view, at.unwrap_or_else(|| panic!("no button: {said}")))
}

/// Presses the button while it stands on the last line in view, where what
/// opens under it would be out of sight.
fn press_at_the_end(
    screen: &Entity<ProjectsScreen>,
    names: &[&'static str],
    said: &str,
    cx: &mut VisualTestContext,
) {
    let (view, at) = edge(screen, names, said, cx);
    screen.update(cx, |screen, cx| {
        let scroll = &screen.publish_scroll;
        let mut offset = scroll.offset();
        offset.y += view.bottom() - at.bottom();
        scroll.set_offset(offset);
        cx.notify();
    });
    cx.run_until_parked();
    let (_, at) = edge(screen, names, said, cx);
    // Its price stands under it where the card is narrow.
    let press = at.origin + point(kit::fixed(40.), kit::fixed(12.));
    cx.simulate_click(press, Modifiers::default());
}

/// The button and what its press opened, `pair`, are in view together.
fn under_and_in_view(
    screen: &Entity<ProjectsScreen>,
    names: &[&'static str],
    pair: &'static str,
    said: &str,
    cx: &mut VisualTestContext,
) {
    cx.update(|window, _| window.refresh());
    cx.run_until_parked();
    let (view, at) = edge(screen, names, said, cx);
    let pair_at = cx.debug_bounds(pair).unwrap();
    assert!(
        pair_at.top() >= view.top() && pair_at.bottom() <= view.bottom(),
        "{pair_at:?} out of {view:?}: {said}"
    );
    assert!(
        at.top() >= pair_at.top() && at.bottom() < pair_at.bottom(),
        "{at:?} not over its question in {pair_at:?}: {said}"
    );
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
            // Made up: the question comes before anything is sent.
            let keys = [
                (Provider::Claude, "sk-ant-api03-headless"),
                (Provider::Gemini, "AIzaHeadless-0001"),
            ];
            for (provider, key) in keys {
                bardo.save_provider_key(provider, key).unwrap();
            }
            let mut edit = ThumbnailEdit::of(&bardo.thumbnail(id).unwrap().thumbnail);
            edit.prompt = "A probe over Saturn".to_owned();
            bardo.edit_thumbnail(id, edit).unwrap();
        });
        screen.load(window, cx);
    });
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for width in [640., 1400.] {
            // Each question takes seconds to open: one style has them all.
            let all = style == UiStyle::Bancada;
            if width > 640. && !all {
                continue;
            }
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(700.)));
            screen.update_in(cx, |screen, window, cx| {
                screen.export_summary.as_mut().unwrap().rendered = 1;
                screen.chapters_ask = None;
                screen.pick_network(Network::TikTok, window, cx);
                screen.pick_network(Network::YouTube, window, cx);
            });
            for (names, pair) in [
                (["priced-write-chapters", "write-chapters"], "chapters-ask"),
                (
                    ["priced-write-thumbnail", "write-thumbnail"],
                    "thumbnail-write-ask",
                ),
                (
                    [
                        "priced-draw-thumbnail-background",
                        "draw-thumbnail-background",
                    ],
                    "thumbnail-draw-ask",
                ),
            ] {
                if pair != "chapters-ask" && !(all && width == 640.) {
                    continue;
                }
                let said = format!("{pair}, {style:?} at {width}");
                assert!(!shows(pair, cx), "{said} before it was asked");
                press_at_the_end(&screen, &names, &said, cx);
                screen.update(cx, |screen, cx| {
                    assert_eq!(screen.chapters_error, None, "{said}");
                    assert_eq!(screen.thumbnail_error, None, "{said}");
                    // Asking reads the video again, which has no file.
                    screen.export_summary.as_mut().unwrap().rendered = 1;
                    cx.notify();
                });
                assert!(shows(pair, cx), "no {said}");
                under_and_in_view(&screen, &names, pair, &said, cx);
                screen.update(cx, |screen, cx| {
                    assert!(!screen.chapters_asked.get(), "{said}");
                    assert!(!screen.thumbnail_asked.get(), "{said}");
                    // The chapters' stays open: it is above, and would take
                    // the scroll meant for the thumbnail's.
                    screen.thumbnail_ask = None;
                    cx.notify();
                });
            }
        }
    }
}

/// Issue #871: a press that was refused said why at the top of its card,
/// out of sight of the button in a narrow window.
#[gpui_kit::test]
fn a_refusal_opens_under_its_button_and_in_view(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    // No key is saved, and the background has no prompt.
    let (screen, cx) = on_stage(folder.path(), Stage::Publish, cx);
    screen.update_in(cx, |screen, window, cx| {
        let id = screen.project.unwrap();
        screen.bardo.update(cx, |bardo, _| {
            let long = Some(VideoFormat::Long);
            bardo.set_project_format(id, long).unwrap();
            let mut edit = ThumbnailEdit::of(&bardo.thumbnail(id).unwrap().thumbnail);
            edit.prompt = String::new();
            bardo.edit_thumbnail(id, edit).unwrap();
        });
        screen.load(window, cx);
    });
    let write = ThumbnailButton::Call(ThumbnailCall::Write);
    let draw = ThumbnailButton::Call(ThumbnailCall::Draw);
    let refusals = [
        (
            ["priced-write-chapters", "write-chapters"],
            "chapters-ask",
            None,
            Text::ChaptersMissingKey,
        ),
        (
            ["priced-write-thumbnail", "write-thumbnail"],
            "thumbnail-write-ask",
            Some(write),
            Text::ThumbnailWriteMissingKey,
        ),
        (
            [
                "priced-draw-thumbnail-background",
                "draw-thumbnail-background",
            ],
            "thumbnail-draw-ask",
            Some(draw),
            Text::ThumbnailNoPrompt,
        ),
    ];
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        cx.simulate_resize(size(kit::fixed(640.), kit::fixed(700.)));
        for (names, pair, button, why) in refusals {
            screen.update_in(cx, |screen, window, cx| {
                screen.export_summary.as_mut().unwrap().rendered = 1;
                screen.chapters_refused = None;
                screen.thumbnail_refused = None;
                screen.pick_network(Network::TikTok, window, cx);
                screen.pick_network(Network::YouTube, window, cx);
            });
            let said = format!("{pair}, {style:?}");
            assert!(!shows(pair, cx), "{said} before the press");
            press_at_the_end(&screen, &names, &said, cx);
            screen.update(cx, |screen, cx| {
                match button {
                    Some(_) => assert_eq!(screen.thumbnail_refused, button.map(|b| (b, why))),
                    None => assert_eq!(screen.chapters_refused, Some(why)),
                }
                assert_eq!(screen.chapters_error, None, "{said}");
                assert_eq!(screen.thumbnail_error, None, "{said}");
                screen.export_summary.as_mut().unwrap().rendered = 1;
                cx.notify();
            });
            assert!(shows(pair, cx), "no {said}");
            under_and_in_view(&screen, &names, pair, &said, cx);
            screen.update(cx, |screen, _| {
                assert!(!screen.chapters_asked.get(), "{said}");
                assert!(!screen.thumbnail_asked.get(), "{said}");
            });
        }
    }
}

/// Issue #871: a prompt typed and not applied was refused as no prompt.
#[gpui_kit::test]
fn drawing_a_background_takes_the_prompt_as_typed(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Publish, cx);
    screen.update_in(cx, |screen, window, cx| {
        let id = screen.project.unwrap();
        let before = screen.bardo.read(cx).thumbnail(id).unwrap().thumbnail;
        screen.thumbnail_prompt.update(cx, |input, cx| {
            input.set_value(" A probe over Saturn ", window, cx)
        });
        screen
            .thumbnail_text
            .update(cx, |input, cx| input.set_value("Not yet", window, cx));
        screen.thumbnail_call(ThumbnailCall::Draw, BudgetConsent::Ask, window, cx);

        // Only the key is missing now.
        let refused = screen.thumbnail_refused.unwrap().1;
        assert_eq!(refused, Text::ThumbnailDrawMissingKey);
        let stored = screen.bardo.read(cx).thumbnail(id).unwrap().thumbnail;
        assert_eq!(stored.prompt, "A probe over Saturn");
        // The text changes the picture, so it waits for *Apply*.
        assert_eq!(stored.design.text, before.design.text);
        assert_eq!(screen.thumbnail_text.read(cx).value(), "Not yet");
        assert!(screen.thumbnail_dirty(cx));
    });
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
