//! What an action said, and the next one (issue #1078); and a linked copy,
//! which nothing typed changes.

use bardo_app::bardo_domain::{CopyKind, ProductKind, ProductOwnership, ProjectDraft};
use bardo_app::{Bardo, Destination, GuidePlace};
use gpui_kit::{TestAppContext, VisualTestContext};

use super::*;
use crate::attention_tests::shell_over;
use crate::leading_tests::open;

fn draft(name: &str) -> ProductDraft {
    ProductDraft {
        name: name.into(),
        kind: ProductKind::Physical,
        description: "A folding lamp.".into(),
        audience: "Campers.".into(),
        facts: "Folds flat".into(),
        link: "https://example.com/lamp".into(),
        call_to_action: "Get yours".into(),
        ownership: ProductOwnership::Mine,
        ..ProductDraft::default()
    }
}

/// Products open on *Lamp*, with a *Tent* that another project shares.
fn products(
    bardo: Bardo,
    cx: &mut TestAppContext,
) -> (Entity<ProductsScreen>, &mut VisualTestContext) {
    let here = bardo.open_project().unwrap().unwrap().id;
    let there = bardo
        .create_project(ProjectDraft {
            name: "Camping".into(),
            ..ProjectDraft::default()
        })
        .unwrap();
    let tent = bardo
        .create_product_in(Some(there.id), draft("Tent"))
        .unwrap();
    bardo
        .set_item_shareable(LibraryItem::Product(tent.id), true)
        .unwrap();
    let lamp = bardo.create_product_in(Some(here), draft("Lamp")).unwrap();
    let (shell, cx) = shell_over(bardo, cx);
    shell
        .read_with(cx, |shell, _| shell.bardo())
        .update(cx, |bardo, cx| {
            bardo.switch_project(here).unwrap();
            cx.notify();
        });
    open(&shell, GuidePlace::Screen(Destination::Products), cx);
    let screen = shell.read_with(cx, |shell, _| shell.products_for_tests());
    screen.update_in(cx, |screen, window, cx| {
        screen.reload_list(cx);
        screen.edit(lamp.id, window, cx);
    });
    cx.run_until_parked();
    (screen, cx)
}

/// What is said on the screen now: by the screen, the sharing panel and
/// the import panel.
fn said(screen: &Entity<ProductsScreen>, cx: &mut VisualTestContext) -> [bool; 3] {
    cx.run_until_parked();
    screen.read_with(cx, |screen, cx| {
        [
            screen.notice.is_some(),
            screen.sharing.read(cx).on_top(),
            screen.import.read(cx).has_content(),
        ]
    })
}

#[gpui_kit::test]
fn what_an_action_said_goes_with_the_next_one(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = products(crate::headless::showcase(folder.path()), cx);
    assert_eq!(said(&screen, cx), [false; 3]);
    // An item brought in is said on that item, as it opens.
    let import = screen.read_with(cx, |screen, _| screen.import.clone());
    import.update_in(cx, |import, window, cx| {
        import.import_for_tests(CopyKind::Independent, window, cx);
    });
    assert_eq!(said(&screen, cx), [false, false, true]);
    // The screen's own action.
    screen.update_in(cx, |screen, window, cx| screen.duplicate(window, cx));
    assert_eq!(said(&screen, cx), [true, false, false]);
    // One of the sharing panel's.
    let sharing = screen.read_with(cx, |screen, _| screen.sharing.clone());
    sharing.update(cx, |sharing, cx| sharing.share_for_tests(true, cx));
    assert_eq!(said(&screen, cx), [false; 3]);
    // One of the import panel's, and then another item is opened.
    screen.update_in(cx, |screen, window, cx| screen.duplicate(window, cx));
    import.update_in(cx, |import, window, cx| {
        import.import_for_tests(CopyKind::Linked, window, cx);
    });
    let taken = import.read_with(cx, |import, _| import.has_content());
    assert!(taken);
    assert!(!said(&screen, cx)[0]);
    screen.update_in(cx, |screen, window, cx| {
        let first = screen.first_listed().unwrap();
        screen.edit(first, window, cx);
    });
}

/// Brings *Tent* in while *Lamp* holds a word not saved: what opens it once
/// the question is answered.
fn tent_over_words(
    screen: &Entity<ProductsScreen>,
    cx: &mut VisualTestContext,
) -> Rc<dyn Fn(&mut ProductsScreen, &mut Window, &mut Context<ProductsScreen>)> {
    screen.update_in(cx, |screen, window, cx| {
        (screen.audience).update(cx, |audience, cx| audience.focus(window, cx));
    });
    cx.run_until_parked();
    cx.simulate_input("s");
    let import = screen.read_with(cx, |screen, _| screen.import.clone());
    import.update_in(cx, |import, window, cx| {
        import.import_for_tests(CopyKind::Independent, window, cx);
    });
    cx.run_until_parked();
    screen.update(cx, |screen, _| screen.leaving.answer_for_tests())
}

#[gpui_kit::test]
fn what_an_import_said_goes_with_a_save_after_keep_editing(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = products(crate::headless::showcase(folder.path()), cx);
    tent_over_words(&screen, cx);
    assert_eq!(said(&screen, cx), [false, false, true]);
    screen.update_in(cx, |screen, window, cx| screen.save_form(window, cx));
    assert_eq!(said(&screen, cx), [true, false, false]);
}

#[gpui_kit::test]
fn what_an_import_said_is_there_after_save_and_open(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = products(crate::headless::showcase(folder.path()), cx);
    let open = tent_over_words(&screen, cx);
    screen.update_in(cx, |screen, window, cx| {
        screen.save_form(window, cx);
        open(screen, window, cx);
    });
    assert_eq!(said(&screen, cx), [false, false, true]);
    let name = screen.read_with(cx, |screen, cx| screen.name.read(cx).value().to_string());
    assert_eq!(name, "Tent");
}

#[gpui_kit::test]
fn a_linked_copys_fields_take_no_text(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = products(crate::headless::showcase(folder.path()), cx);
    let import = screen.read_with(cx, |screen, _| screen.import.clone());
    let typed = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        screen.update_in(cx, |screen, window, cx| {
            screen.name.update(cx, |name, cx| name.focus(window, cx));
        });
        cx.run_until_parked();
        cx.simulate_input("s");
        screen.update_in(cx, |screen, window, cx| {
            (screen.audience).update(cx, |audience, cx| audience.focus(window, cx));
        });
        cx.run_until_parked();
        cx.simulate_input("s");
        screen.read_with(cx, |screen, cx| {
            (
                screen.name.read(cx).value().to_string(),
                screen.audience.read(cx).value().to_string(),
                screen.changed(cx),
            )
        })
    };
    import.update_in(cx, |import, window, cx| {
        import.import_for_tests(CopyKind::Linked, window, cx);
    });
    let (name, audience, changed) = typed(cx);
    assert_eq!((name.as_str(), audience.as_str()), ("Tent", "Campers."));
    assert!(!changed);
    // Made independent, it takes them.
    let sharing = screen.read_with(cx, |screen, _| screen.sharing.clone());
    sharing.update(cx, |sharing, cx| sharing.unlink_for_tests(cx));
    let (name, audience, changed) = typed(cx);
    assert!(name.len() > 4 && audience.len() > 8, "{name}, {audience}");
    assert!(changed);
}
