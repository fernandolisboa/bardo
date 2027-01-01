//! Every control has a name a screen reader says, and one that drives the
//! window finds (issue #529).
//!
//! It draws every place with the showcase's data and reads the accessibility
//! tree Windows is given. A control with no name fails, and so does one the
//! keyboard reaches that is not in the tree at all. What the pointer alone
//! presses cannot be looked for there: Clippy refuses it without a name
//! (`clippy.toml`).

use std::collections::{BTreeMap, BTreeSet};

use bardo_app::bardo_domain::UiStyle;
use bardo_app::{Destination, GuidePlace, ShowcasePlace};
use gpui_kit::accesskit::Role;
use gpui_kit::{Bounds, Pixels, size};

use crate::shell::Shell;
use crate::tree::{Heard, Node};
use crate::{appearance, kit, layout};

// A test each, so they run side by side: each draws every place twice.

#[test]
fn every_control_has_a_name_in_bancada() {
    every_control_has_a_name(UiStyle::Bancada);
}

#[test]
fn every_control_has_a_name_in_palco() {
    every_control_has_a_name(UiStyle::Palco);
}

#[test]
fn every_control_has_a_name_in_caderno() {
    every_control_has_a_name(UiStyle::Caderno);
}

/// A new style gets its test above.
fn every_control_has_a_name(style: UiStyle) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase(folder.path());
    let mut heard = Heard::new();
    heard.app.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(style, appearance::Choices::of(&bardo), cx);
        crate::guide_screen::init(cx);
        crate::command_palette::init(cx);
        kit::init_stops(cx);
        layout::follow(&bardo, cx);
    });
    let window = |(width, height)| size(kit::fixed(width), kit::fixed(height));
    let shell = heard.open(window(appearance::OPENING_WINDOW), |window, cx| {
        gpui_kit::AppContext::new(cx, |cx| Shell::new(bardo, window, cx))
    });
    heard.update(|_, cx| shell.update(cx, |shell, cx| shell.prepare_showcase(cx)));

    let mut wrong: BTreeMap<String, String> = BTreeMap::new();
    let mut named = 0;
    for shape in [
        appearance::OPENING_WINDOW,
        (crate::MIN_WIDTH, crate::MIN_HEIGHT),
    ] {
        heard.resize(window(shape));
        for place in ShowcasePlace::all() {
            heard.update(|window, cx| {
                shell.update(cx, |shell, cx| shell.show_place(place, window, cx));
            });
            heard.settle();
            let nodes = heard.nodes();
            let controls: Vec<&Node> = nodes.iter().filter(|node| is_control(node)).collect();
            let mut say = |what: String| {
                wrong
                    .entry(what)
                    .or_insert_with(|| format!("{place:?} at {} px", shape.0));
            };
            for control in &controls {
                match control.name {
                    Some(_) => named += 1,
                    None => say(format!("no name: {:?} {}", control.role, control.made_at)),
                }
            }
            // Six ideas, each with its *Approve*: the card tells them apart.
            if place == ShowcasePlace::Place(GuidePlace::Screen(Destination::Themes)) {
                let mut told = BTreeSet::new();
                for control in controls.iter().filter(|it| it.role == Role::Button) {
                    if !told.insert((&control.within, &control.name)) {
                        say(format!("said twice: {:?}", control.name));
                    }
                }
            }
            for stop in kit::drawn_stops() {
                let there = |control: &&Node| stop.contains(&control.bounds.center());
                if in_sight(stop, shape) && !controls.iter().any(there) {
                    say(format!("not in the tree: {stop:?}"));
                }
            }
        }
    }
    assert!(named > 1_000, "the tree of {style:?} was read: {named}");
    assert!(wrong.is_empty(), "in {style:?}: {wrong:#?}");
}

/// Issue #533: the library gives the rows of an open select no name, and
/// the options of every one of them were silent.
#[test]
fn every_option_of_a_select_says_its_name() {
    fn sources(folder: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|it| it == "rs") {
                found.push(path);
            }
        }
    }
    let mut found = Vec::new();
    sources(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut found,
    );
    let mut said = 0;
    for path in &found {
        if path.to_string_lossy().ends_with("_tests.rs") {
            continue;
        }
        let code = std::fs::read_to_string(path).unwrap();
        // Tests at a file's end make options of their own.
        let code = code.split("#[cfg(test)]\nmod tests {").next().unwrap();
        for option in code.split("SearchableListItem for").skip(1) {
            let option = option.split("\n}\n").next().unwrap();
            assert!(
                option.contains("option_name("),
                "{}: an option with no name in the tree:{option}",
                path.display()
            );
            said += 1;
        }
    }
    assert!(said > 15, "the options were found: {said}");
}

/// What stays a control while it is disabled and takes neither the focus nor
/// a press.
const PRESSED_OR_TYPED: [Role; 10] = [
    Role::Button,
    Role::CheckBox,
    Role::ComboBox,
    Role::Link,
    Role::MultilineTextInput,
    Role::RadioButton,
    Role::Slider,
    Role::Switch,
    Role::Tab,
    Role::TextInput,
];

/// Something to press, to type in or to move. A popover's own surface takes
/// the focus and is none.
fn is_control(node: &Node) -> bool {
    (node.focusable || node.pressed || PRESSED_OR_TYPED.contains(&node.role))
        && !matches!(node.role, Role::Dialog | Role::Window)
}

/// Whether anything of a stop is inside the window.
fn in_sight(stop: Bounds<Pixels>, (width, height): (f32, f32)) -> bool {
    let middle = stop.center();
    let within = |at: Pixels, most: f32| (0. ..most).contains(&f32::from(at));
    within(middle.x, width) && within(middle.y, height)
}
