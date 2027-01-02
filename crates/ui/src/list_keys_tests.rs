//! Every list of records with the keyboard alone (issue #988): one Tab
//! stop, on the open record, and the arrows, Home and End open another.

use bardo_app::bardo_domain::{
    LearnedStyleDraft, PersonaDraft, ProductDraft, Stage, UiStyle, WorldItemDraft, WorldKind,
};
use bardo_app::{Bardo, Destination, GuidePlace};
use gpui_kit::{FocusHandle, TestAppContext};

use crate::attention_tests::shell_over;
use crate::covered_tests::Screen;
use crate::layout::{self, Listed};
use crate::{headless, kit};

// A test each, so they run side by side.

#[gpui_kit::test]
fn every_list_opens_its_records_by_key_in_bancada(cx: &mut TestAppContext) {
    every_list_opens_its_records(UiStyle::Bancada, cx);
}

#[gpui_kit::test]
fn every_list_opens_its_records_by_key_in_palco(cx: &mut TestAppContext) {
    every_list_opens_its_records(UiStyle::Palco, cx);
}

#[gpui_kit::test]
fn every_list_opens_its_records_by_key_in_caderno(cx: &mut TestAppContext) {
    every_list_opens_its_records(UiStyle::Caderno, cx);
}

/// Where each list is, and whether it is the learned styles'.
fn lists() -> Vec<(&'static str, GuidePlace, bool)> {
    let screen = GuidePlace::Screen;
    vec![
        ("performance-posts", screen(Destination::Performance), false),
        ("channel-list", screen(Destination::Channels), false),
        ("accounts-channels", screen(Destination::Accounts), false),
        ("character-list", screen(Destination::World), false),
        ("persona-list", screen(Destination::Narrators), false),
        ("product-list", screen(Destination::Products), false),
        ("visual-style-list", screen(Destination::Styles), false),
        ("learned-style-list", screen(Destination::Styles), true),
        ("template-kinds", screen(Destination::Templates), false),
        ("source-list", screen(Destination::Highlights), false),
        ("render-targets", GuidePlace::Stage(Stage::Render), false),
        ("export-targets", GuidePlace::Stage(Stage::Publish), false),
    ]
}

/// Enough of each kind to step through, and for the list to scroll.
pub(crate) fn more_records(bardo: &Bardo) {
    let project = bardo.open_project().unwrap().map(|project| project.id);
    let narrator = bardo.personas().unwrap()[0].details.clone();
    for ix in 0..5 {
        let name = format!("Watcher {ix}");
        let draft = WorldItemDraft {
            name: name.clone(),
            appearance: "tall, grey coat".into(),
            ..WorldItemDraft::default()
        };
        bardo
            .create_world_item(project, WorldKind::Character, draft)
            .unwrap();
        let draft = ProductDraft {
            name: name.clone(),
            description: "a lamp".into(),
            ..ProductDraft::default()
        };
        bardo.create_product_in(project, draft).unwrap();
        let draft = PersonaDraft {
            name: name.clone(),
            ..PersonaDraft::from(&narrator)
        };
        bardo.create_persona_in(project, draft).unwrap();
        let draft = LearnedStyleDraft {
            name,
            render_line: "soft pencil on rough paper".into(),
            ..LearnedStyleDraft::default()
        };
        bardo.create_learned_style(project, draft).unwrap();
    }
}

pub(crate) fn listed() -> Listed {
    layout::listed().expect("a list was drawn")
}

/// Presses `key` and says what has the focus then.
fn press(screen: &mut Screen, key: &str) -> FocusHandle {
    screen.cx.simulate_keystrokes(key);
    let focused = screen.cx.update(|window, cx| window.focused(cx));
    focused.expect("something has the focus")
}

/// The list on screen with the keyboard given to it.
pub(crate) fn focus_list(screen: &mut Screen) -> FocusHandle {
    let list = listed().focus.expect("the list takes the keyboard");
    screen.cx.update(|window, cx| window.focus(&list, cx));
    list
}

/// Tab stops on the list once in a whole round, and Shift+Tab comes back to
/// it.
fn is_one_stop(screen: &mut Screen, said: &str) {
    let list = listed().focus.expect("the list takes the keyboard");
    let mut tabs = 0;
    while press(screen, "tab") != list {
        tabs += 1;
        assert!(tabs < 200, "{said}: Tab never reached it");
    }
    let after = press(screen, "tab");
    assert_ne!(after, list, "{said}: Tab leaves");
    assert_eq!(press(screen, "shift-tab"), list, "{said}");
    let mut round = 0;
    loop {
        round += 1;
        assert!(round < 200, "{said}: Tab never came back round");
        if press(screen, "tab") == list {
            break;
        }
    }
    assert!(round > 1, "{said}: Tab stays on it");
}

fn every_list_opens_its_records(style: UiStyle, cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    more_records(&bardo);
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    for (id, place, learned) in lists() {
        if id == "export-targets" {
            // Publish opens once a file is rendered.
            screen.open(style, GuidePlace::Stage(Stage::Render), 1260., 780.);
            let videos = (screen.shell).read_with(screen.cx, |shell, _| shell.projects_for_tests());
            videos.update(screen.cx, |videos, cx| videos.all_rendered_for_tests(cx));
            // It looks at the files again as it opens.
            crate::projects::rendered(folder.path(), &videos, screen.cx);
        }
        let styles = (screen.shell).read_with(screen.cx, |shell, _| shell.styles_for_tests());
        styles.update(screen.cx, |styles, cx| {
            styles.show_learned_for_tests(learned, cx)
        });
        for (width, height) in [(1260., 780.), (crate::MIN_WIDTH, crate::MIN_HEIGHT)] {
            let said = format!("{style:?}, {id} at {width}");
            screen.open(style, place, width, height);
            assert_eq!(listed().id, id, "{said}");
            if width > crate::MIN_WIDTH {
                is_one_stop(&mut screen, &said);
            }
            steps_through(&mut screen, &said);
        }
    }
    // The two lists that are not records, with groups too.
    for destination in [Destination::Settings, Destination::Guide] {
        let said = format!("{style:?}, {destination:?}");
        screen.open(style, GuidePlace::Screen(destination), 1260., 780.);
        focus_list(&mut screen);
        names_the_group_on_the_way_up(&mut screen, &said);
    }
    // As cards, two across: in reading order.
    let said = format!("{style:?}, cards");
    let world = GuidePlace::Screen(Destination::World);
    screen.open(style, world, 1920., 1040.);
    steps_through(&mut screen, &said);
    what_is_typed_stays_at_an_end(&mut screen, style);
    a_new_record_leaves_the_ring_on_the_first(&mut screen, style);
}

/// The open record is not opened again: what was typed in it would go.
fn what_is_typed_stays_at_an_end(screen: &mut Screen, style: UiStyle) {
    let said = format!("{style:?}, typed");
    let narrators = GuidePlace::Screen(Destination::Narrators);
    screen.open(style, narrators, 1260., 780.);
    let list = focus_list(screen);
    screen.key("end", &said);
    let title = |screen: &mut Screen| {
        kit::tests::take_titles();
        screen.cx.update(|window, _| window.refresh());
        screen.cx.run_until_parked();
        kit::tests::take_titles().pop().expect("a title")
    };
    let saved = title(screen);
    // The name is the first field that takes what is typed.
    for _ in 0..40 {
        screen.key("tab", &said);
        screen.cx.simulate_input("q");
        if title(screen) != saved {
            break;
        }
    }
    let typed = title(screen);
    assert_ne!(typed, saved, "{said}");
    screen.cx.update(|window, cx| window.focus(&list, cx));
    for key in ["down", "end", "enter"] {
        screen.key(key, &said);
        assert_eq!(title(screen), typed, "{said}, {key}");
    }
    // Another one asks first, by key and by click alike.
    screen.cx.simulate_keystrokes("up");
    assert_eq!(title(screen), typed, "{said}: it asks");
    assert!(asks(screen), "{said}");
    screen.key("escape", &said);
    assert!(!asks(screen), "{said}: Escape keeps editing");
    assert_eq!(title(screen), typed, "{said}");
    let focused = screen.cx.update(|window, cx| window.focused(cx));
    assert_eq!(focused, Some(list), "{said}: back on the list");
    screen.cx.simulate_keystrokes("up");
    click(screen, "leaving-stay");
    assert_eq!(title(screen), typed, "{said}: kept");
    screen.cx.simulate_keystrokes("up");
    click(screen, "leaving-drop");
    assert!(!asks(screen), "{said}");
    assert_ne!(title(screen), typed, "{said}: dropped");
    screen.key("end", &said);
    assert_eq!(title(screen), saved, "{said}: nothing of it was saved");
}

pub(crate) fn asks(screen: &mut Screen) -> bool {
    screen.cx.update(|window, _| window.refresh());
    screen.cx.run_until_parked();
    screen.cx.debug_bounds("leaving-card").is_some()
}

pub(crate) fn click(screen: &mut Screen, id: &'static str) {
    assert!(asks(screen), "no question to answer with {id}");
    let button = screen.cx.debug_bounds(id).expect("the button");
    screen
        .cx
        .simulate_click(button.center(), gpui_kit::Modifiers::none());
    screen.cx.run_until_parked();
}

/// With no record open the first wears the ring, and Enter opens it.
fn a_new_record_leaves_the_ring_on_the_first(screen: &mut Screen, style: UiStyle) {
    let said = format!("{style:?}, new");
    let channels = GuidePlace::Screen(Destination::Channels);
    screen.open(style, channels, 1260., 780.);
    let list = focus_list(screen);
    let new = screen.cx.debug_bounds("new-channel").expect("the button");
    screen
        .cx
        .simulate_click(new.center(), gpui_kit::Modifiers::none());
    screen.cx.run_until_parked();
    let now = listed();
    assert_eq!((now.open, now.ringed), (None, Some(0)), "{said}");
    screen.cx.update(|window, cx| window.focus(&list, cx));
    screen.enter();
    assert_eq!(listed().open, Some(0), "{said}");
}

fn steps_through(screen: &mut Screen, said: &str) {
    let list = focus_list(screen);
    let items = listed().items;
    assert!(items > 1, "{said}: nothing to step to");
    // The keyboard stays on the list, and the ring follows what opens.
    let mut step = |key: &str| {
        let (focus, seen) = screen.key(key, said);
        assert_eq!(focus, list, "{said}, {key}");
        assert!(seen.in_sight(), "{said}, {key}: {seen:?}");
        let now = listed();
        assert_eq!(now.ringed, now.open, "{said}, {key}");
        now.open
    };
    assert_eq!(step("home"), Some(0), "{said}");
    for ix in 1..items {
        assert_eq!(step("down"), Some(ix), "{said}");
    }
    assert_eq!(step("down"), Some(items - 1), "{said}: the last");
    assert_eq!(step("up"), Some(items - 2), "{said}");
    assert_eq!(step("end"), Some(items - 1), "{said}");
    names_the_group_on_the_way_up(screen, said);
}

/// Up to the first of a group, the group's name shows too; up to the first
/// of the list, all that is over it.
fn names_the_group_on_the_way_up(screen: &mut Screen, said: &str) {
    let mut named = 0;
    let mut up = |screen: &mut Screen, key: &str| {
        let (_, seen) = screen.key(key, said);
        // The frame after the one that scrolled, which the app draws itself.
        screen.cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        let at = listed().ringed.expect("something wears the ring");
        let group: &'static str = format!("list-group-{at}").leak();
        if let Some(heading) = screen.cx.debug_bounds(group) {
            named += 1;
            assert!(
                heading.top() >= seen.mask().top(),
                "{said}, {key}: the name over {at} is at {heading:?}, {seen:?}"
            );
        }
        at
    };
    screen.key("end", said);
    while up(screen, "up") > 0 {}
    screen.key("end", said);
    assert_eq!(up(screen, "home"), 0, "{said}");
    if ["template-kinds", "settings-places", "guide-contents"].contains(&&*listed().id) {
        assert!(named > 1, "{said}: no group was named");
    }
}

/// Every form over a list asks before another record takes its place, and
/// *Save and open* saves what was typed.
#[gpui_kit::test]
fn every_form_asks_before_what_was_typed_goes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = headless::showcase(folder.path());
    more_records(&bardo);
    let (shell, cx) = shell_over(bardo, cx);
    let mut screen = Screen { shell, cx };
    let forms = [
        "channel-list",
        "character-list",
        "persona-list",
        "product-list",
        "learned-style-list",
        "template-kinds",
        "source-list",
    ];
    for (id, place, learned) in lists() {
        if !forms.contains(&id) {
            continue;
        }
        let styles = (screen.shell).read_with(screen.cx, |shell, _| shell.styles_for_tests());
        styles.update(screen.cx, |styles, cx| {
            styles.show_learned_for_tests(learned, cx)
        });
        screen.open(UiStyle::Bancada, place, 1260., 780.);
        let list = focus_list(&mut screen);
        // The last: the first ones are used, and saving those asks more.
        screen.key("end", id);
        let last = listed().items - 1;
        type_until_it_asks(&mut screen, &list, id);
        assert_eq!(listed().open, Some(last), "{id}: still there");
        click(&mut screen, "leaving-save");
        assert!(!asks(&mut screen), "{id}");
        if id == "template-kinds" {
            // Projects use it: the save asks about them, over the same text.
            assert_eq!(listed().open, Some(last), "{id}: its own question first");
            continue;
        }
        // The list may be in another order after a save.
        assert_ne!(listed().open, Some(last), "{id}: the other one opened");
        screen.cx.update(|window, cx| window.focus(&list, cx));
        screen.key("end", id);
        screen.key("up", id);
        assert!(!asks(&mut screen), "{id}: nothing is left to save");
    }
}

/// Types in the first field after the list that takes words, and steps to
/// another record: the question is up.
fn type_until_it_asks(screen: &mut Screen, list: &FocusHandle, said: &str) {
    for stop in 1..30 {
        screen.cx.update(|window, cx| window.focus(list, cx));
        for _ in 0..stop {
            screen.cx.simulate_keystrokes("tab");
        }
        screen.cx.simulate_input("q");
        screen.cx.update(|window, cx| window.focus(list, cx));
        screen.cx.simulate_keystrokes("up");
        if asks(screen) {
            return;
        }
        screen.key("end", said);
    }
    panic!("{said}: it never asked");
}
