//! The *Video settings* dialog, which no place draws (issue #947).

use bardo_app::bardo_domain::ScenesForm;
use bardo_app::{GuidePlace, ShowcasePlace, Text};
use gpui_kit::{TestAppContext, size};

use super::publish_tests::{STYLES, render_ready};
use super::{Stage, followed};
use crate::attention_tests::shell_over;
use crate::form_tests::MEASURES;
use crate::{kit, layout};

#[gpui_kit::test]
fn a_frame_of_the_video_settings_measures_each_part_a_few_times(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase(folder.path());
    let video = render_ready(&bardo).id;
    let (shell, cx) = shell_over(bardo, cx);
    let screen = shell.read_with(cx, |shell, _| shell.projects_for_tests());
    shell.update_in(cx, |shell, window, cx| {
        let stage = ShowcasePlace::Place(GuidePlace::Stage(Stage::Script));
        shell.show_place(stage, window, cx);
        screen.update(cx, |screen, cx| {
            screen.show_project(video, window, cx);
            screen.open_settings(window, cx);
        });
    });
    cx.run_until_parked();
    screen.read_with(cx, |screen, cx| {
        assert!(screen.bardo.read(cx).video_settings_open(screen.project));
    });
    let mut slow = Vec::new();
    for style_open in [false, true] {
        if style_open {
            let panel = screen.read_with(cx, |screen, _| screen.learned_style.clone());
            panel.update(cx, |panel, cx| panel.open_for_tests(cx));
        }
        for style in STYLES {
            cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
            for (width, height) in [(1260., 780.), (640., 600.)] {
                cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
                cx.run_until_parked();
                kit::gauge::take_most();
                cx.update(|window, _| window.refresh());
                cx.run_until_parked();
                let measured = kit::gauge::take_most();
                assert!(measured > 0, "no frame was drawn");
                if measured > MEASURES {
                    slow.push(format!(
                        "{style:?}, {width} px wide, style open: {style_open}: {measured} times"
                    ));
                }
            }
        }
    }
    assert!(slow.is_empty(), "{}: {slow:#?}", kit::gauge::ADVICE);
}

#[test]
fn a_loose_video_names_no_channel_in_what_it_follows() {
    let bardo = crate::headless::bardo();
    for (channel, key) in [
        (Text::ProjectNarratorChannel, "name"),
        (Text::ProjectFormatChannel, "format"),
    ] {
        let says = |loose| followed(&bardo, loose, channel, key, "Archivist");
        assert!(says(false).contains("hannel"), "{}", says(false));
        assert_eq!(says(true), "Default: Archivist");
    }
    for text in [
        Text::ProjectLooseDefaultNotes,
        Text::ProjectLooseDefaultNone,
    ] {
        assert!(!bardo.text(text).contains("hannel"), "{}", bardo.text(text));
    }
}
