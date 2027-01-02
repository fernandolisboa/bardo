//! *Save* on a product's form, and what its kind says (issue #871).

use bardo_app::SaveBar;
use gpui_kit::{TestAppContext, VisualTestContext, size};

use super::*;
use crate::form_tests::{check, press, screen, type_at_once};
use crate::headless;

const SAVE: &str = "save-product";

#[gpui_kit::test]
fn save_follows_the_form(cx: &mut TestAppContext) {
    let make = |bardo, window: &mut Window, cx: &mut Context<ProductsScreen>| {
        let mut screen = ProductsScreen::new(bardo, LibraryScope::Global, window, cx);
        screen.start_new(window, cx);
        screen
    };
    let (screen, cx) = screen(headless::bardo(), make, cx);
    let missing = |error| SaveBar::Missing(Text::ProductFieldError(error));
    let bar = |cx: &mut VisualTestContext| screen.read_with(cx, |screen, cx| screen.bar(cx));
    let set = |name: &str, about: &str, cx: &mut VisualTestContext| {
        screen.update_in(cx, |screen, window, cx| {
            let (name, about) = (name.to_owned(), about.to_owned());
            screen
                .name
                .update(cx, |input, cx| input.set_value(name, window, cx));
            screen
                .description
                .update(cx, |input, cx| input.set_value(about, window, cx));
            cx.notify();
        });
    };

    let nameless = missing(ProductFieldError::NameRequired);
    check(SAVE, bar(cx), nameless, true, cx);
    press(SAVE, cx);
    screen.read_with(cx, |screen, _| assert_eq!(screen.editing, None));
    set("Star map", "", cx);
    let undescribed = missing(ProductFieldError::DescriptionRequired);
    check(SAVE, bar(cx), undescribed, true, cx);
    set("Star map", "A printed map of the sky", cx);
    check(SAVE, bar(cx), SaveBar::Changed, true, cx);

    press(SAVE, cx);
    let id = screen.read_with(cx, |screen, _| screen.editing.expect("it was saved"));
    assert_eq!(bar(cx), SaveBar::Unchanged);
    screen.update_in(cx, |screen, window, cx| screen.edit(id, window, cx));
    check(SAVE, bar(cx), SaveBar::Unchanged, false, cx);
    set("Star chart", "A printed map of the sky", cx);
    check(SAVE, bar(cx), SaveBar::Changed, false, cx);
    set(" ", "A printed map of the sky", cx);
    check(SAVE, bar(cx), nameless, false, cx);
}

/// The letters typed right after *New* went nowhere (issue #947).
#[gpui_kit::test]
fn new_puts_the_keyboard_in_the_name(cx: &mut TestAppContext) {
    let make = |bardo, window: &mut Window, cx: &mut Context<ProductsScreen>| {
        ProductsScreen::new(bardo, LibraryScope::Global, window, cx)
    };
    let (screen, cx) = screen(headless::bardo(), make, cx);
    // A new one's form is longer than this window, so it can stay scrolled.
    cx.simulate_resize(size(kit::fixed(640.), kit::fixed(600.)));
    screen.update_in(cx, |screen, _, _| {
        screen
            .form_scroll
            .set_offset(gpui_kit::point(kit::fixed(0.), kit::fixed(-300.)));
    });
    press("new-product", cx);
    type_at_once("Rex", cx);
    screen.read_with(cx, |screen, cx| {
        assert_eq!(screen.name.read(cx).value(), "Rex");
        assert_eq!(screen.form_scroll.offset().y, kit::fixed(0.));
    });
}

/// *A concept image is already being drawn* stayed after the drawing
/// ended (issue #1037).
#[gpui_kit::test]
fn a_refused_deletion_goes_with_the_drawing(cx: &mut TestAppContext) {
    let make = |bardo, window: &mut Window, cx: &mut Context<ProductsScreen>| {
        ProductsScreen::new(bardo, LibraryScope::Global, window, cx)
    };
    let (screen, cx) = screen(headless::bardo(), make, cx);
    let said = |notice, cx: &mut VisualTestContext| {
        screen.update(cx, |screen, cx| {
            screen.notice = Some(Notice::Error(notice));
            screen.concept.update(cx, |_, cx| cx.notify());
        });
        cx.run_until_parked();
        screen.read_with(cx, |screen, _| screen.notice.is_some())
    };
    assert!(!said(Text::ConceptBusy, cx), "nothing is being drawn");
    assert!(
        said(Text::ProductNameTaken, cx),
        "the drawing says nothing of it"
    );
}
