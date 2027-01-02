//! Small defects seen while the journeys of the World, the narrators, the
//! script and the narration were recorded (issue #1078).

use bardo_app::bardo_domain::{ScenesForm, UiLanguage, UiStyle};
use bardo_app::{Destination, GuidePlace, TestJob};
use gpui_kit::prelude::*;
use gpui_kit::{Context, TestAppContext, VisualTestContext, Window, size};

use crate::attention_tests::shell_on;
use crate::kit::Tone;
use crate::leading_tests::open;
use crate::parts::InspectorSection;
use crate::{headless, kit, layout};

/// Shift+Tab in the switcher's search took the keyboard to the page the
/// list still lay over.
#[gpui_kit::test]
fn tab_stays_in_the_open_project_switcher(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::Overview), cx);
    let switcher = shell.read_with(cx, |shell, _| shell.switcher_for_tests());
    switcher.update_in(cx, |switcher, window, cx| switcher.show(window, cx));
    cx.run_until_parked();
    let inside = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        switcher.update_in(cx, |switcher, window, cx| {
            (switcher.is_open(), switcher.has_keyboard(window, cx))
        })
    };
    assert_eq!(inside(cx), (true, true), "as it opens");
    for key in ["shift-tab", "tab"] {
        for press in 0..9 {
            cx.simulate_keystrokes(key);
            assert_eq!(inside(cx), (true, true), "{key}, press {press}");
        }
    }
    cx.simulate_keystrokes("escape");
    assert_eq!(inside(cx), (false, false), "Esc closes it");
}

/// The screen beside the jobs said that a cancelled one was at work until
/// it read the queue again.
#[gpui_kit::test]
fn a_cancelled_job_is_over_everywhere_at_once(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::Videos), cx);
    let (bardo, jobs, projects) = shell.read_with(cx, |shell, _| {
        (
            shell.bardo(),
            shell.jobs_for_tests(),
            shell.projects_for_tests(),
        )
    });
    let job = bardo.read_with(cx, |bardo, _| {
        bardo.start_test_job(TestJob::succeeding()).unwrap()
    });
    jobs.update(cx, |jobs, cx| jobs.cancel_for_tests(job, cx));
    // No time has passed for the screen to look at the queue by itself.
    let (read, now) = projects.read_with(cx, |projects, cx| {
        (
            projects.revision_for_tests(),
            bardo.read(cx).jobs_revision(),
        )
    });
    assert_eq!(read, now);
}

/// The places the journeys found cut at 640 x 600: what a *Save* that is off
/// waits for and the age of a version in Templates, and the kinds of a
/// product, whose last one stood alone on a line.
#[gpui_kit::test]
fn a_narrow_window_cuts_no_word_of_these_forms(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let bardo = shell.read_with(cx, |shell, _| shell.bardo());
    for language in [UiLanguage::EnUs, UiLanguage::PtBr] {
        bardo.update(cx, |bardo, cx| {
            bardo.set_ui_language(language).unwrap();
            cx.notify();
        });
        for style in UiStyle::ALL {
            let at = format!("{language:?}, {style:?}");
            cx.update(|_, cx| layout::show(*style, ScenesForm::Table, cx));
            open(&shell, GuidePlace::Screen(Destination::Templates), cx);
            let mut wide = |width: f32, name: &'static str| {
                cx.simulate_resize(size(kit::fixed(width), kit::fixed(600.)));
                cx.run_until_parked();
                cx.debug_bounds(name)
                    .unwrap_or_else(|| panic!("no {name} at {width}, {at}"))
            };
            for name in ["template-age-0", "save-template-note"] {
                let (whole, narrow) = (wide(1400., name), wide(640., name));
                assert_eq!(narrow.size, whole.size, "{name}, {at}");
                assert!(narrow.right() <= kit::fixed(640.), "{name}, {at}");
            }
            open(&shell, GuidePlace::Screen(Destination::Products), cx);
            for width in [1260., 640.] {
                cx.simulate_resize(size(kit::fixed(width), kit::fixed(600.)));
                cx.run_until_parked();
                let at = format!("{at}, {width}");
                let kinds = [0, 1, 2, 3].map(|ix| {
                    cx.debug_bounds(format!("product-kind-label-{ix}").leak())
                        .unwrap_or_else(|| panic!("no kind {ix}, {at}"))
                });
                // On one line all four, or one under the other.
                let listed = kinds[0].top() != kinds[1].top();
                assert!(listed || width > 640., "{at}");
                for pair in kinds.windows(2) {
                    assert_eq!(pair[0].size.height, pair[1].size.height, "{at}");
                    if listed {
                        assert_eq!(pair[0].left(), pair[1].left(), "{at}");
                        assert!(pair[0].bottom() <= pair[1].top(), "{at}");
                    } else {
                        assert_eq!(pair[0].top(), pair[1].top(), "{at}");
                    }
                }
            }
        }
    }
}

/// A scene's place in an inspector this wide.
struct Place(f32);

impl Render for Place {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = InspectorSection::new("Place")
            .value("The bridge")
            .beside(kit::chip(Tone::Neutral, "From the world", cx))
            .action(kit::button("edit", "Edit description", kit::Rank::Quiet));
        gpui_kit::div()
            .w(kit::fixed(self.0))
            .child(kit::inspector_section(section, 0, None, cx))
    }
}

/// A place's name gave way to the chips and the action beside it, down to
/// "The bri…".
#[gpui_kit::test]
fn a_places_name_is_whole_in_a_narrow_inspector(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let bardo = headless::bardo();
        gpui_kit::init(cx);
        crate::appearance::init(UiStyle::Bancada, crate::appearance::Choices::of(&bardo), cx);
    });
    let (place, cx) = cx.add_window_view(|_, _| Place(900.));
    let whole = cx.debug_bounds("section-value").unwrap();
    place.update(cx, |place, cx| {
        place.0 = 260.;
        cx.notify();
    });
    cx.run_until_parked();
    let narrow = cx.debug_bounds("section-value").unwrap();
    assert_eq!(narrow.size, whole.size);
}
