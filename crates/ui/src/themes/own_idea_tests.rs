//! What the panel says once an idea of one's own is added (issue #940).

use bardo_app::bardo_domain::{ScenesForm, ThemeId, UiLanguage, UiStyle};
use gpui_kit::{AppContext as _, TestAppContext, size};

use super::ThemesScreen;
use crate::{appearance, kit, layout};

/// It ran past the panel's edge on one line.
#[gpui_kit::test]
fn the_added_idea_is_said_whole_in_the_panel(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut bardo = crate::headless::showcase(folder.path());
    bardo.set_ui_language(UiLanguage::PtBr).unwrap();
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
        layout::follow(&bardo, cx);
    });
    let bardo = cx.new(|_| bardo);
    let (screen, cx) = cx.add_window_view(|window, cx| ThemesScreen::new(bardo, window, cx));
    screen.update(cx, |screen, cx| {
        screen.own_saved = Some(ThemeId::new());
        cx.notify();
    });
    for style in UiStyle::ALL {
        cx.update(|_, cx| layout::show(*style, ScenesForm::Table, cx));
        cx.simulate_resize(size(kit::fixed(1260.), kit::fixed(4000.)));
        cx.run_until_parked();
        let said = cx.debug_bounds("own-idea-saved").expect("the notice");
        assert!(
            said.right() < kit::fixed(1260.),
            "{style:?}: {said:?} past the window"
        );
        assert!(
            said.size.height > kit::fixed(30.),
            "{style:?}: one line, {said:?}"
        );
    }
}
