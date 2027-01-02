//! A click lands on what the pointer was pressed on (issue #1085): what a
//! field shows while it has the keyboard stays until the release.

use bardo_app::bardo_domain::{ScenesForm, UiStyle};
use bardo_app::{Destination, GuidePlace, ShowcasePlace, Stage};
use gpui_kit::accesskit::Role;
use gpui_kit::{
    Entity, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    PlatformInput, Point, size,
};

use crate::projects::publish_tests::render_ready;
use crate::shell::Shell;
use crate::tree::{Heard, Node};
use crate::{appearance, kit, layout};

fn shell(style: UiStyle, folder: &std::path::Path) -> (Heard, Entity<Shell>) {
    let bardo = crate::headless::showcase(folder);
    let video = render_ready(&bardo).id;
    let mut heard = Heard::new();
    heard.app.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(style, appearance::Choices::of(&bardo), cx);
        crate::guide_screen::init(cx);
        crate::command_palette::init(cx);
        kit::init_stops(cx);
        layout::follow(&bardo, cx);
        layout::show(style, ScenesForm::Table, cx);
    });
    let (width, height) = appearance::OPENING_WINDOW;
    let shell = heard.open(size(kit::fixed(width), kit::fixed(height)), |window, cx| {
        gpui_kit::AppContext::new(cx, |cx| Shell::new(bardo, window, cx))
    });
    heard.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.prepare_showcase(cx);
            shell.projects_for_tests().update(cx, |screen, cx| {
                screen.show_project(video, window, cx);
            });
        })
    });
    (heard, shell)
}

fn show(place: ShowcasePlace, heard: &Heard, shell: &Entity<Shell>) {
    heard.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.show_place(place, window, cx));
    });
    heard.settle();
}

fn find(name: &str, role: Role, heard: &Heard) -> Node {
    let nodes = heard.nodes();
    let found = nodes
        .iter()
        .find(|node| node.role == role && node.name.as_deref() == Some(name));
    found
        .unwrap_or_else(|| panic!("no {role:?} {name} in {nodes:#?}"))
        .clone()
}

fn send(event: PlatformInput, heard: &Heard) {
    heard.update(|window, cx| window.dispatch_event(event, cx));
    heard.settle();
}

fn press(at: Point<Pixels>, heard: &Heard) {
    send(
        PlatformInput::MouseMove(MouseMoveEvent {
            position: at,
            pressed_button: None,
            modifiers: Modifiers::none(),
        }),
        heard,
    );
    send(
        PlatformInput::MouseDown(MouseDownEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: 1,
            first_mouse: false,
        }),
        heard,
    );
}

fn release(at: Point<Pixels>, heard: &Heard) {
    send(
        PlatformInput::MouseUp(MouseUpEvent {
            button: MouseButton::Left,
            position: at,
            modifiers: Modifiers::none(),
            click_count: 1,
        }),
        heard,
    );
}

fn click(at: Point<Pixels>, heard: &Heard) {
    press(at, heard);
    release(at, heard);
}

/// As wide as the window opens and as narrow as it goes, and tall enough for
/// a whole form: what is pressed is in sight.
const SHAPES: [(f32, f32); 2] = [(1260., 3200.), (640., 4400.)];

fn resize((width, height): (f32, f32), heard: &Heard) {
    heard.resize(size(kit::fixed(width), kit::fixed(height)));
    heard.settle();
}

/// Opens the list of `from`, or puts the caret in it, then clicks the list
/// `to` under it, once: it opens.
fn one_click_opens(from: (&str, Role), to: &str, said: &str, heard: &Heard) {
    let field = find(from.0, from.1, heard);
    click(field.bounds.center(), heard);
    if from.1 == Role::ComboBox {
        keys("escape", heard);
    }
    let options = |heard: &Heard| {
        let nodes = heard.nodes();
        // The library names no row of an open list.
        let row = |it: &&Node| it.role == Role::ListItem && it.name.is_none();
        nodes.iter().filter(row).count()
    };
    let before = find(to, Role::ComboBox, heard).bounds;
    assert_eq!(options(heard), 0, "{said}");
    press(before.center(), heard);
    let held = find(to, Role::ComboBox, heard).bounds;
    assert_eq!(held, before, "{said}: {to} stays under the pointer");
    release(before.center(), heard);
    assert!(options(heard) > 0, "{said}: one click opens {to}");
    let after = find(to, Role::ComboBox, heard).bounds;
    assert!(
        after.top() < before.top(),
        "{said}: the note of {from:?} goes"
    );
    keys("escape", heard);
}

fn keys(key: &str, heard: &Heard) {
    let keystroke = gpui_kit::Keystroke::parse(key).unwrap();
    heard.update(|window, cx| window.dispatch_keystroke(keystroke, cx));
    heard.settle();
}

fn one_click_below_a_field(style: UiStyle) {
    let folder = tempfile::tempdir().unwrap();
    let (heard, shell) = shell(style, folder.path());
    for shape in SHAPES {
        resize(shape, &heard);
        let said = format!("{style:?} at {} px", shape.0);
        open_new_source(&heard, &shell);
        let link = ("Link to the original (optional)", Role::TextInput);
        one_click_opens(link, "Channel", &said, &heard);
        open_video_settings(&heard, &shell);
        one_click_opens(("Format", Role::ComboBox), "Mode", &said, &heard);
        keys("escape", &heard);
        open_screen(Destination::World, &heard, &shell);
        click(
            find("Objects", Role::Button, &heard).bounds.center(),
            &heard,
        );
        let always = ("Always", Role::MultilineTextInput);
        one_click_opens(always, "Belongs to", &said, &heard);
    }
}

fn open_screen(screen: Destination, heard: &Heard, shell: &Entity<Shell>) {
    show(
        ShowcasePlace::Place(GuidePlace::Screen(screen)),
        heard,
        shell,
    );
}

fn open_new_source(heard: &Heard, shell: &Entity<Shell>) {
    open_screen(Destination::Highlights, heard, shell);
    let new = find("New source video\u{2026}", Role::Button, heard);
    click(new.bounds.center(), heard);
}

fn open_video_settings(heard: &Heard, shell: &Entity<Shell>) {
    let stage = GuidePlace::Stage(Stage::Script);
    show(ShowcasePlace::Place(stage), heard, shell);
    heard.update(|window, cx| {
        let screen = shell.read(cx).projects_for_tests();
        screen.update(cx, |screen, cx| screen.open_settings(window, cx));
    });
    heard.settle();
}

#[test]
fn one_click_below_a_field_in_bancada() {
    one_click_below_a_field(UiStyle::Bancada);
}

#[test]
fn one_click_below_a_field_in_palco() {
    one_click_below_a_field(UiStyle::Palco);
}

#[test]
fn one_click_below_a_field_in_caderno() {
    one_click_below_a_field(UiStyle::Caderno);
}
