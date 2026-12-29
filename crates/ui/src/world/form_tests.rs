//! *Save* on a character's form (issue #871).

use bardo_app::SaveBar;
use bardo_app::bardo_domain::{ProjectDraft, WorldItemFieldError};
use gpui_kit::{TestAppContext, size};

use super::*;
use crate::form_tests::{check, check_measures, press, screen, type_at_once};
use crate::headless;

const SAVE: &str = "save-character";

#[gpui_kit::test]
fn save_follows_the_form(cx: &mut TestAppContext) {
    let bardo = headless::bardo();
    bardo
        .create_project(ProjectDraft {
            name: "Deep sea".into(),
            ..ProjectDraft::default()
        })
        .unwrap();
    let make = |bardo, window: &mut Window, cx: &mut Context<WorldScreen>| {
        let mut screen = WorldScreen::new(bardo, WorldScope::Project, window, cx);
        screen.reload(window, cx);
        screen.start_new(window, cx);
        screen
    };
    let (screen, cx) = screen(bardo, make, cx);
    let missing = |error| SaveBar::Missing(Text::WorldItemFieldError(error));
    let bar = |cx: &mut gpui_kit::VisualTestContext| screen.read_with(cx, |s, cx| s.bar(cx));
    let set = |name: &str, look: &str, cx: &mut gpui_kit::VisualTestContext| {
        screen.update_in(cx, |screen, window, cx| {
            let (name, look) = (name.to_owned(), look.to_owned());
            screen
                .name
                .update(cx, |input, cx| input.set_value(name, window, cx));
            screen
                .appearance
                .update(cx, |input, cx| input.set_value(look, window, cx));
            cx.notify();
        });
    };

    let nameless = missing(WorldItemFieldError::NameRequired);
    check(SAVE, bar(cx), nameless, true, cx);
    // Off, it does nothing.
    press(SAVE, cx);
    screen.read_with(cx, |screen, _| assert_eq!(screen.editing, None));
    set("Ana", " ", cx);
    let faceless = missing(WorldItemFieldError::AppearanceRequired);
    check(SAVE, bar(cx), faceless, true, cx);
    set("Ana", "Short gray hair, a yellow raincoat", cx);
    check(SAVE, bar(cx), SaveBar::Changed, true, cx);

    press(SAVE, cx);
    screen.read_with(cx, |screen, _| assert!(screen.editing.is_some()));
    assert_eq!(bar(cx), SaveBar::Unchanged);
    let id = screen.read_with(cx, |screen, _| screen.editing.unwrap());
    screen.update_in(cx, |screen, window, cx| screen.edit(id, window, cx));
    check(SAVE, bar(cx), SaveBar::Unchanged, false, cx);
    set("Ana", "Short gray hair", cx);
    check(SAVE, bar(cx), SaveBar::Changed, false, cx);
    set("", "Short gray hair", cx);
    check(SAVE, bar(cx), nameless, false, cx);
}

#[gpui_kit::test]
fn a_frame_of_a_saved_character_measures_each_part_a_few_times(cx: &mut TestAppContext) {
    let bardo = headless::bardo();
    bardo
        .create_project(ProjectDraft {
            name: "Deep sea".into(),
            ..ProjectDraft::default()
        })
        .unwrap();
    let make = |bardo, window: &mut Window, cx: &mut Context<WorldScreen>| {
        let mut screen = WorldScreen::new(bardo, WorldScope::Project, window, cx);
        screen.reload(window, cx);
        screen.start_new(window, cx);
        screen
    };
    let (screen, cx) = screen(bardo, make, cx);
    screen.update_in(cx, |screen, window, cx| {
        screen
            .name
            .update(cx, |input, cx| input.set_value("Ana", window, cx));
        screen
            .appearance
            .update(cx, |input, cx| input.set_value("Gray hair", window, cx));
        cx.notify();
    });
    press(SAVE, cx);
    screen.read_with(cx, |screen, _| assert!(screen.editing.is_some()));
    check_measures(cx);
}

/// The letters typed right after *New* went nowhere (issue #947).
#[gpui_kit::test]
fn new_puts_the_keyboard_in_the_name_of_every_kind(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    let make = |bardo, window: &mut Window, cx: &mut Context<WorldScreen>| {
        WorldScreen::new(bardo, WorldScope::Project, window, cx)
    };
    let (screen, cx) = screen(bardo, make, cx);
    // A new item's form is longer than this window, so it can stay scrolled.
    cx.simulate_resize(size(kit::fixed(640.), kit::fixed(600.)));
    for kind in WorldKind::ALL {
        screen.update_in(cx, |screen, window, cx| {
            screen.switch_kind(kind, window, cx);
            // Far down an item's form, the name is out of sight.
            screen
                .form_scroll
                .set_offset(gpui_kit::point(kit::fixed(0.), kit::fixed(-300.)));
        });
        press("new-character", cx);
        type_at_once("Rex", cx);
        screen.read_with(cx, |screen, cx| {
            assert_eq!(screen.editing, None, "{kind:?}");
            assert_eq!(screen.name.read(cx).value(), "Rex", "{kind:?}");
            assert_eq!(screen.form_scroll.offset().y, kit::fixed(0.), "{kind:?}");
        });
    }
}

#[test]
fn a_picture_that_waits_shows_past_the_first_line() {
    assert_eq!(first_line([true, true, true], 2), [true, true, false]);
    assert_eq!(
        first_line([false, true, true, false], 1),
        [true, true, false, true]
    );
}

/// The showcase's character with `more` looks than its own, open.
fn with_looks<'a>(
    more: usize,
    folder: &std::path::Path,
    cx: &'a mut TestAppContext,
) -> (Entity<WorldScreen>, &'a mut gpui_kit::VisualTestContext) {
    let bardo = headless::showcase(folder);
    let world = headless::repositories_in(folder).world;
    let owner = bardo.open_project().unwrap().map(|project| project.id);
    let cards = bardo.world(owner, false).unwrap();
    let card = cards.iter().find(|card| !card.pictures.is_empty()).unwrap();
    for style in bardo_app::bardo_domain::VisualStyle::ALL
        .into_iter()
        .take(more)
    {
        let mut picture = card.pictures[0].picture.clone();
        picture.id = ReferencePictureId::new();
        picture.look = Look::Style(style);
        world.save_picture(&picture).unwrap();
    }
    let id = card.character.id;
    let make = |bardo, window: &mut Window, cx: &mut Context<WorldScreen>| {
        let mut screen = WorldScreen::new(bardo, WorldScope::Project, window, cx);
        screen.reload(window, cx);
        screen.edit(id, window, cx);
        screen
    };
    screen(bardo, make, cx)
}

/// The fields stay near however many looks the item has (issue #971).
#[gpui_kit::test]
fn many_looks_take_one_line_over_the_fields(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = with_looks(5, folder.path(), cx);
    let shown = |cx: &mut gpui_kit::VisualTestContext| {
        cx.run_until_parked();
        (0..6)
            .filter(|ix| {
                let name = format!("world-picture-{ix}");
                cx.debug_bounds(name.leak()).is_some()
            })
            .count()
    };
    // The shell says how large the window is, and there is none here.
    let widen = |width: f32, cx: &mut gpui_kit::VisualTestContext| {
        cx.update(|_, cx| {
            let room = layout::Room {
                window: width,
                height: 1000.,
                ..layout::Room::default()
            };
            layout::set_room(room, cx);
        });
        cx.simulate_resize(size(kit::fixed(width), kit::fixed(1000.)));
        cx.update(|window, _| window.refresh());
    };
    for (width, line) in [(640., 1), (1260., 3)] {
        widen(width, cx);
        assert_eq!(shown(cx), line, "at {width}");
        let first = cx.debug_bounds("world-picture-0").unwrap();
        let last = format!("world-picture-{}", line - 1);
        let last = cx.debug_bounds(last.leak()).unwrap();
        assert_eq!(first.top(), last.top(), "at {width}");
        press("world-pictures-all", cx);
        assert_eq!(shown(cx), 6, "at {width}");
        // *Show fewer* is under them all, and brings the first ones back.
        let button = cx.debug_bounds("world-pictures-all").unwrap();
        let down = kit::fixed((f32::from(button.top()) - 400.).max(0.));
        screen.update(cx, |screen, cx| {
            let to = gpui_kit::point(kit::fixed(0.), -down);
            screen.form_scroll.set_offset(to);
            cx.notify();
        });
        press("world-pictures-all", cx);
        assert_eq!(shown(cx), line, "at {width}");
        let top = screen.read_with(cx, |screen, _| screen.form_scroll.offset().y);
        assert_eq!(top, kit::fixed(0.), "at {width}");
    }
    // Beside the fields they push nothing down.
    widen(1920., cx);
    assert_eq!(shown(cx), 6);
    assert!(cx.debug_bounds("world-pictures-all").is_none());

    // A new appearance drops them, and the form is at its top.
    widen(640., cx);
    screen.update_in(cx, |screen, window, cx| {
        screen.appearance.update(cx, |input, cx| {
            input.set_value("Short gray hair", window, cx);
        });
        let down = gpui_kit::point(kit::fixed(0.), kit::fixed(-300.));
        screen.form_scroll.set_offset(down);
        assert!(!screen.save(false, window, cx), "it asks first");
        assert_eq!(screen.form_scroll.offset(), down);
        assert!(screen.save(true, window, cx));
        assert_eq!(screen.form_scroll.offset().y, kit::fixed(0.));
    });
}
