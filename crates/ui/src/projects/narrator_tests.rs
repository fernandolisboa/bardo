//! A video nobody narrates: its Narration stage leads to choosing who
//! does (issue #940).

use bardo_app::bardo_domain::ScenesForm;
use bardo_app::{GuidePlace, ShowcasePlace};
use gpui_kit::{Modifiers, TestAppContext, size};

use super::publish_tests::{STYLES, render_ready};
use super::{ProjectsScreen, Stage};
use crate::attention_tests::shell_over;
use crate::{kit, layout};

/// The open video with a script and nobody to read it, not even the
/// channel's narrator.
fn without_a_narrator(
    screen: &mut ProjectsScreen,
    window: &mut gpui_kit::Window,
    cx: &mut gpui_kit::Context<ProjectsScreen>,
) {
    screen.load(window, cx);
    let view = screen.narration.as_mut().unwrap();
    assert!(view.script.is_some());
    view.persona = None;
    view.narration = None;
    cx.notify();
}

#[gpui_kit::test]
fn with_no_narrator_the_stage_leads_to_the_choice(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase(folder.path());
    let video = render_ready(&bardo).id;
    let (shell, cx) = shell_over(bardo, cx);
    let screen = shell.read_with(cx, |shell, _| shell.projects_for_tests());
    shell.update_in(cx, |shell, window, cx| {
        let stage = ShowcasePlace::Place(GuidePlace::Stage(Stage::Narration));
        shell.show_place(stage, window, cx);
        screen.update(cx, |screen, cx| {
            screen.show_project(video, window, cx);
            screen.show_stage(Stage::Narration, window, cx);
        });
    });
    cx.run_until_parked();
    assert!(cx.debug_bounds("choose-narrator").is_none(), "it has one");
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for (width, height) in [(640., 1600.), (1260., 1600.)] {
            let said = format!("{style:?} at {width}");
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
            screen.update_in(cx, without_a_narrator);
            cx.run_until_parked();
            assert_eq!(
                kit::lead::on_screen(),
                // And no button not shown asked for it first.
                (Some(kit::Lead::NextStep), 0),
                "{said}"
            );
            let button = cx.debug_bounds("choose-narrator").expect("the button");
            assert!(button.right() <= kit::fixed(width), "{said}: {button:?}");
            cx.simulate_click(button.center(), Modifiers::none());
            cx.run_until_parked();
            screen.update_in(cx, |screen, window, cx| {
                assert!(
                    screen.bardo.read(cx).video_settings_open(screen.project),
                    "{said}"
                );
                assert!(
                    kit::holds_focus(&screen.narrator_select, window, cx),
                    "the keyboard is not on the narrator: {said}"
                );
                screen.close_settings(window, cx);
            });
        }
    }
}
