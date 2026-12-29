//! A narrow window keeps the title (issue #970): what stands beside it
//! gives up its words first, a button that is off among them.

use bardo_app::bardo_domain::{ScenesForm, Stage, UiLanguage, UiStyle, UiTheme};
use bardo_app::{Destination, GuidePlace, REM, ShowcasePlace, title_floor};
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, TestAppContext, VisualTestContext, Window, size};

use crate::attention_tests::shell_over;
use crate::parts::FormHeading;
use crate::projects::publish_tests::render_ready;
use crate::shell::Shell;
use crate::{appearance, headless, kit, layout};

/// The windows a title is short of room in.
const NARROW: [f32; 3] = [640., 700., 800.];

// A test each, so they run side by side.

#[gpui_kit::test]
fn a_narrow_window_keeps_the_title_in_bancada(cx: &mut TestAppContext) {
    keeps_the_title(UiStyle::Bancada, cx);
}

#[gpui_kit::test]
fn a_narrow_window_keeps_the_title_in_palco(cx: &mut TestAppContext) {
    keeps_the_title(UiStyle::Palco, cx);
}

#[gpui_kit::test]
fn a_narrow_window_keeps_the_title_in_caderno(cx: &mut TestAppContext) {
    keeps_the_title(UiStyle::Caderno, cx);
}

fn show(place: ShowcasePlace, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |shell, window, cx| {
        shell.show_place(place, window, cx);
    });
    cx.run_until_parked();
}

fn keeps_the_title(style: UiStyle, cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut bardo = headless::showcase(folder.path());
    // The longer names, and a video that cannot run ahead.
    bardo.set_ui_language(UiLanguage::PtBr).unwrap();
    let video = render_ready(&bardo).id;
    assert!(bardo.run_ahead_offered(video));
    assert!(bardo.run_ahead_refusal(video).unwrap().is_some());
    let (shell, cx) = shell_over(bardo, cx);
    let control = kit::fixed(48.);
    cx.update(|_, cx| {
        layout::show(style, ScenesForm::Table, cx);
        // Its font is the widest, and its bars the tightest.
        appearance::show(UiTheme::HighContrastDark, cx);
    });
    // *Run ahead…* is off, on every stage.
    for width in NARROW {
        cx.simulate_resize(size(kit::fixed(width), kit::fixed(600.)));
        let stage = ShowcasePlace::Place(GuidePlace::Stage(Stage::Scenes));
        show(stage, &shell, cx);
        assert_eq!(short(), None, "{style:?} at {width}");
        let open = shell.read_with(cx, |shell, _| shell.projects_for_tests());
        assert_eq!(open.read_with(cx, |open, _| open.open_video()), Some(video));
        let button = cx.debug_bounds("run-ahead").expect("the button");
        assert!(button.size.width < control, "{button:?} has its words");
    }

    // The least a title keeps is the same in every place.
    cx.simulate_resize(size(kit::fixed(640.), kit::fixed(600.)));
    for place in ShowcasePlace::all() {
        show(place, &shell, cx);
        assert_eq!(short(), None, "{place:?}, {style:?}");
        // Settings, opened over its list, goes back by an arrow alone.
        if let ShowcasePlace::Place(GuidePlace::Settings(_)) = place {
            let (shown, needs) = kit::title_on_screen();
            assert!(shown + 0.5 >= needs, "{place:?}: {shown} of {needs}");
        }
    }

    // A *Save* that is off takes one line: what it says is beside it or,
    // with no room for that, in its tooltip.
    for (place, save, note) in [
        (Destination::Narrators, "save-persona", "save-persona-note"),
        (Destination::Products, "save-product", "save-product-note"),
    ] {
        for (width, beside) in [(640., false), (1400., true)] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(600.)));
            show(ShowcasePlace::Place(GuidePlace::Screen(place)), &shell, cx);
            let button = cx.debug_bounds(save).unwrap_or_else(|| panic!("{save}"));
            let note = cx.debug_bounds(note);
            assert_eq!(note.is_some(), beside, "{note:?}, {style:?} at {width}");
            assert!(note.is_none_or(|note| note.left() > button.right()));
        }
    }
}

/// A form in a column as narrow as beside a list at 640 px.
struct Named(&'static str);

impl Render for Named {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let heading = kit::form_heading(FormHeading::new(self.0), None, cx);
        gpui_kit::div().w(kit::fixed(200.)).child(heading)
    }
}

#[gpui_kit::test]
fn the_name_over_a_form_takes_a_second_line_before_it_is_cut(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let bardo = headless::bardo();
        gpui_kit::init(cx);
        appearance::init(UiStyle::Palco, appearance::Choices::of(&bardo), cx);
    });
    let mut tall = |name| {
        let (_, cx) = cx.add_window_view(|_, _| Named(name));
        let title = cx.debug_bounds("form-title").unwrap();
        assert!(title.size.width <= kit::fixed(200.));
        f32::from(title.size.height)
    };
    let one = tall("Mars");
    assert!((tall("Deep-space documentary") - 2. * one).abs() < 1.);
    // Never a third.
    let long = tall("Deep-space documentary with a very long name of its own");
    assert!((long - 2. * one).abs() < 1.);
}

/// The title on screen and its least, when it has less than that and is
/// not whole.
fn short() -> Option<(f32, f32)> {
    let (shown, needs) = kit::title_on_screen();
    let least = title_floor(appearance::tokens().title.0 * REM).min(needs);
    (shown + 0.5 < least).then_some((shown, least))
}
