//! A video's notices are one line whatever its width, in every style
//! (issue #899), and open whole under it without pushing the work out of
//! the window.

use bardo_app::bardo_domain::{ScenesForm, Stage, UiStyle};
use bardo_app::{Bardo, Destination, GuidePlace, ShowcasePlace};
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, size};

use crate::shell::Shell;
use crate::{appearance, kit, layout};

/// The most the line takes, in px (`check-shots` holds the walk to it).
const AT_MOST: f32 = 40.;

#[gpui_kit::test]
fn the_attention_line_in_bancada(cx: &mut TestAppContext) {
    one_line(UiStyle::Bancada, cx);
}

#[gpui_kit::test]
fn the_attention_line_in_palco(cx: &mut TestAppContext) {
    one_line(UiStyle::Palco, cx);
}

#[gpui_kit::test]
fn the_attention_line_in_caderno(cx: &mut TestAppContext) {
    one_line(UiStyle::Caderno, cx);
}

/// Issue #900: in Palco the toolbar shared the stages' row, or stood over
/// the line where it did not fit there.
#[gpui_kit::test]
fn the_bars_stand_in_one_order_in_every_style_and_width(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let scenes = ShowcasePlace::Place(GuidePlace::Stage(Stage::Scenes));
    shell.update_in(cx, |shell, window, cx| shell.show_place(scenes, window, cx));
    for style in [UiStyle::Palco, UiStyle::Bancada, UiStyle::Caderno] {
        for form in [ScenesForm::Gallery, ScenesForm::Table] {
            cx.update(|_, cx| layout::show(style, form, cx));
            for width in [640., 1000., 1260., 1900.] {
                cx.simulate_resize(size(kit::fixed(width), kit::fixed(780.)));
                cx.run_until_parked();
                let said = format!("{style:?}, {form:?} at {width}");
                let [stages, line, tools] =
                    ["stage-strip", "attention-line", "toolbar-bar"].map(|bar| {
                        cx.debug_bounds(bar)
                            .unwrap_or_else(|| panic!("{bar} {said}"))
                    });
                assert!(stages.bottom() <= line.top(), "{stages:?} {line:?} {said}");
                assert!(line.bottom() <= tools.top(), "{line:?} {tools:?} {said}");
                // Only a title the line cuts says the whole of itself.
                let cut = cx.debug_bounds("whole-when-cut").is_some();
                assert!(!cut || width < 1900., "a title cut in {said}");
                assert!(cut || width > 640., "a cut title says no more in {said}");
            }
        }
    }
}

/// The shell over the showcase's data, in Bancada.
pub(crate) fn shell_on<'a>(
    folder: &std::path::Path,
    cx: &'a mut TestAppContext,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    shell_over(crate::headless::showcase(folder), cx)
}

pub(crate) fn shell_over(
    bardo: Bardo,
    cx: &mut TestAppContext,
) -> (Entity<Shell>, &mut VisualTestContext) {
    let (shell, cx) = shell_at_first(bardo, cx);
    shell.update(cx, |shell, cx| shell.prepare_showcase(cx));
    (shell, cx)
}

/// The same with what a first run offers still over it.
pub(crate) fn shell_at_first(
    bardo: Bardo,
    cx: &mut TestAppContext,
) -> (Entity<Shell>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
        crate::editor::init(cx);
        crate::guide_screen::init(cx);
        crate::appearance_panel::init(cx);
        crate::command_palette::init(cx);
        crate::kit::init_stops(cx);
        layout::follow(&bardo, cx);
    });
    cx.add_window_view(|window, cx| Shell::new(bardo, window, cx))
}

fn one_line(style: UiStyle, cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));

    let scenes = ShowcasePlace::Place(GuidePlace::Stage(Stage::Scenes));
    shell.update_in(cx, |shell, window, cx| {
        shell.show_place(scenes, window, cx);
    });
    for (width, height) in [(1000., 700.), (640., 600.)] {
        cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
        cx.run_until_parked();
        let said = format!("{style:?} at {width} x {height}");
        let line = cx.debug_bounds("attention-line").expect("the line");
        let tall = f32::from(line.size.height);
        assert!(tall <= AT_MOST, "{line:?} in {said}");
        assert!(cx.debug_bounds("attention-all").is_none(), "folded, {said}");

        // Its button is whole inside it, and opens and folds the notices.
        let open = cx.debug_bounds("attention-see-all").expect("the button");
        assert!(
            open.left() >= line.left() && open.right() <= line.right(),
            "{open:?} out of {line:?} in {said}"
        );
        cx.simulate_click(open.center(), Modifiers::default());
        cx.run_until_parked();
        let all = cx.debug_bounds("attention-all").expect("every notice");
        assert!(
            f32::from(all.size.height) <= height * 0.5,
            "the notices take {:?} in {said}",
            all.size.height
        );
        let fold = cx.debug_bounds("attention-see-all").expect("the button");
        cx.simulate_click(fold.center(), Modifiers::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("attention-all").is_none(), "folded, {said}");
    }

    // A screen without notices has no line, and the month's budgets are
    // not said on the library's screens.
    for screen in [
        Destination::World,
        Destination::Styles,
        Destination::Narrators,
        Destination::Products,
        Destination::Themes,
    ] {
        let place = ShowcasePlace::Place(GuidePlace::Screen(screen));
        shell.update_in(cx, |shell, window, cx| shell.show_place(place, window, cx));
        cx.run_until_parked();
        assert!(
            cx.debug_bounds("attention-line").is_none(),
            "a line on {screen:?} in {style:?}"
        );
    }
}
