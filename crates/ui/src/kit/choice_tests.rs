//! One look for picking one of a few, and one for what is on or off
//! (issue #868).

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use bardo_app::bardo_domain::{InterfaceSize, ThemeMode, UiStyle, UiTheme};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::SelectState;
use gpui_kit::prelude::*;
use gpui_kit::{Context, Entity, SharedString, TestAppContext, TestDispatcher, Window, div};

use super::tests::{init, measured, read};
use super::*;
use crate::appearance;
use crate::text_roles::Watch;

/// The buttons outside the kit that show themselves pressed, by file, and
/// what each says with it. None is a choice.
const PRESSED: [(&str, usize, &str); 9] = [
    ("findings.rs", 1, "the checks it opened under it"),
    ("highlights/batch.rs", 1, "a result that plays"),
    ("highlights/finding.rs", 2, "a stretch that plays, one kept"),
    ("layout/caderno.rs", 1, "the navigation it opened"),
    ("layout/common.rs", 2, "the help it opened"),
    ("media_pool.rs", 2, "the form it opened under it"),
    (
        "projects/character_form.rs",
        2,
        "the poses it opened under it",
    ),
    (
        "projects/composed_scenes.rs",
        2,
        "the words or entries it opened under it",
    ),
    (
        "projects/three_d_scenes.rs",
        3,
        "the words or entries it opened under it, the picture that waits for a click",
    ),
];

/// Every Rust file under `folder`.
pub(crate) fn sources(folder: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, into);
        } else if path.extension().is_some_and(|kind| kind == "rs") {
            into.push(path);
        }
    }
}

/// A stock button's `selected` is gray in one look, a tint in another and
/// a wash in a third: a choice goes through the kit, which draws it one
/// way.
#[test]
fn no_screen_marks_a_choice_with_a_stock_button() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    let mut found: Vec<(String, usize)> = files
        .iter()
        .filter_map(|path| {
            let name = path
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if name == "kit.rs" || name.starts_with("kit/") {
                return None;
            }
            let source = std::fs::read_to_string(path).unwrap();
            // A screen's own handler of a select is named so too.
            let count = source.as_str().match_indices(".selected(").count()
                - source.as_str().match_indices("this.selected(cx)").count();
            (count > 0).then_some((name, count))
        })
        .collect();
    found.sort();
    let allowed: Vec<(String, usize)> = PRESSED
        .iter()
        .map(|(file, count, _)| ((*file).to_owned(), *count))
        .collect();
    assert_eq!(
        found, allowed,
        "draw one of a few with `kit::segmented`, `kit::choices`, `kit::one_of` or \
         `kit::choice_select`, and what is on or off with `kit::toggle_chip`; a button that \
         only shows what it opened or plays goes in PRESSED"
    );
}

#[derive(Clone)]
struct Voice(SharedString);

impl SearchableListItem for Voice {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.0.clone()
    }

    fn value(&self) -> &SharedString {
        &self.0
    }
}

struct OneSelect(Entity<SelectState<SearchableVec<Voice>>>);

impl Render for OneSelect {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(
            div()
                .w(scaled(200.))
                .child(crate::kit::with_label("Voice", select(&self.0))),
        )
    }
}

/// The options of an open select, and the box that searches them, are as
/// large as the field they opened from.
#[test]
fn an_open_selects_options_take_the_size_of_its_field() {
    let watch = Arc::new(Watch::default());
    let mut cx =
        TestAppContext::build_with_text_system(TestDispatcher::new(0), None, watch.clone());
    init(&mut cx);
    let (_, cx) = cx.add_window_view(|window, cx| {
        OneSelect(cx.new(|cx| {
            let voices = ["Archivist", "Lighthouse keeper"].map(|name| Voice(name.into()));
            let first = Some(IndexPath::new(0));
            SelectState::new(SearchableVec::new(voices.to_vec()), first, window, cx)
                .searchable(true)
        }))
    });
    let paper = appearance::Choices::themed(bardo_app::bardo_domain::UiThemePreference::fixed(
        UiTheme::Paper,
    ));
    cx.simulate_resize(gpui_kit::size(fixed(1260.), fixed(780.)));
    for &style in UiStyle::ALL {
        for size in InterfaceSize::ALL {
            let choices = appearance::Choices { size, ..paper };
            let body = cx.update(|window, cx| {
                appearance::restyle(style, cx);
                appearance::apply_in(choices, ThemeMode::Light, (1260., 780.), cx);
                window.set_rem_size(tokens().rem);
                window.refresh();
                tokens().body.to_pixels(tokens().rem)
            });
            cx.run_until_parked();
            watch.take();
            let field = gpui_kit::point(fixed(20.), fixed(10.));
            cx.simulate_click(field, gpui_kit::Modifiers::default());
            cx.run_until_parked();
            let texts = watch.take();
            let option = texts.iter().find(|(text, _)| text == "Lighthouse keeper");
            assert!(option.is_some(), "{style:?}, {size:?}: {texts:?}");
            for (text, drawn) in texts {
                assert!(
                    (f32::from(drawn) - f32::from(body)).abs() < 0.01,
                    "{style:?}, {size:?}: {text} at {drawn}, its field at {body}"
                );
            }
            cx.simulate_keystrokes("escape");
            cx.run_until_parked();
        }
    }
}

thread_local! {
    static PICKED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

const LONG: &str = "The lighthouse keeper who answered a radio call from a ship lost in 1911";

/// The control in each of its forms, in a column 240 px wide.
struct Forms {
    held: bool,
    on: bool,
}

impl Render for Forms {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let names =
            |names: &[&'static str]| names.iter().copied().map(Segment::from).collect::<Vec<_>>();
        let pick = |ix: &usize, _: &mut Window, _: &mut App| {
            PICKED.with_borrow_mut(|picked| picked.push(*ix));
        };
        let held = self.held;
        let two = names(&["One", "Two"])
            .into_iter()
            .map(|it| it.disabled(held));
        let none = names(&["One", "Two"]);
        v_flex()
            .w(fixed(240.))
            .items_start()
            .child(measured("two", choices("two", two, Some(0), pick, cx)))
            .child(measured("none", choices("none", none, None, pick, cx)))
            .child(div().w_full().child(measured(
                "long",
                choices("long", names(&["One", LONG]), Some(1), pick, cx).max_w(fixed(240.)),
            )))
            .child(measured(
                "grid",
                div().w(fixed(240.)).child(choices_in_columns(
                    "grid",
                    names(&["1", "2", "3", "4", "5", "6"]),
                    Some(0),
                    3,
                    pick,
                    cx,
                )),
            ))
            .child(div().w(fixed(240.)).child(choices_in_columns(
                "list",
                names(&["One", LONG, "Two"]),
                Some(2),
                1,
                pick,
                cx,
            )))
            .child(measured(
                "five",
                one_of("five", names(&["1", "2", "3", "4", "5"]), Some(0), pick, cx),
            ))
            .child(measured(
                "six",
                one_of(
                    "six",
                    names(&["1", "2", "3", "4", "5", "6"]),
                    Some(0),
                    pick,
                    cx,
                ),
            ))
            .child(measured(
                "chip",
                toggle_chip("chip", "Waiting", self.on, cx),
            ))
    }
}

/// Clicks near an edge of what was measured under `key`.
fn click(cx: &mut gpui_kit::VisualTestContext, key: &str, from_right: bool) -> Vec<usize> {
    let x = match from_right {
        true => read(&format!("{key}.right")) - 12.,
        false => read(&format!("{key}.left")) + 12.,
    };
    let at = gpui_kit::point(fixed(x), fixed(read(&format!("{key}.top")) + 14.));
    cx.simulate_click(at, gpui_kit::Modifiers::default());
    cx.run_until_parked();
    PICKED.take()
}

#[gpui_kit::test]
fn a_choice_is_picked_unless_it_is_in_force_or_held(cx: &mut TestAppContext) {
    init(cx);
    let (forms, cx) = cx.add_window_view(|_, _| Forms {
        held: false,
        on: false,
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert_eq!(click(cx, "two", true), [1]);
    assert!(click(cx, "two", false).is_empty(), "it is in force");
    assert_eq!(click(cx, "none", false), [0], "nothing is in force");
    assert_eq!(click(cx, "grid", true), [2], "three to a line");
    forms.update(cx, |forms, cx| {
        forms.held = true;
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
    assert!(click(cx, "two", true).is_empty(), "held");
}

#[gpui_kit::test]
fn the_control_keeps_to_its_room_and_marks_what_is_on(cx: &mut TestAppContext) {
    init(cx);
    let (forms, cx) = cx.add_window_view(|_, _| Forms {
        held: false,
        on: false,
    });
    let width = |key: &str| read(&format!("{key}.right")) - read(&format!("{key}.left"));
    for &style in UiStyle::ALL {
        for theme in [UiTheme::Paper, UiTheme::HighContrastDark] {
            let mut draw = |on: bool| {
                forms.update(cx, |forms, cx| {
                    forms.on = on;
                    cx.notify();
                });
                cx.update(|window, cx| {
                    appearance::restyle(style, cx);
                    let fixed_theme = bardo_app::bardo_domain::UiThemePreference::fixed(theme);
                    appearance::apply(
                        appearance::Choices::themed(fixed_theme),
                        ThemeMode::Light,
                        cx,
                    );
                    window.draw(cx).clear(cx);
                });
                width("chip")
            };
            let said = format!("{style:?}, {theme:?}");
            let off = draw(false);
            assert!(draw(true) > off, "{said}: a check when on");
            // A name longer than the room takes more lines, not more room.
            assert!(width("long") <= 240., "{said}: {}", width("long"));
            assert!(read("long") > 2. * read("two"), "{said}");
            // The names of a list start at one edge, whatever their length
            // (the chosen one after its check in high contrast).
            let mut start = |ix: usize| {
                let label = ["list-label-0", "list-label-1", "list-label-2"][ix];
                cx.debug_bounds(label).unwrap().left()
            };
            assert_eq!(start(0), start(1), "{said}: a list's names");
            if theme != UiTheme::HighContrastDark {
                assert_eq!(start(0), start(2), "{said}: a list's chosen name");
            }
            // Few are shown side by side; six are one line that opens.
            assert!(read("six") <= read("two"), "{said}");
            // High contrast says it with a check as well.
            let marked = width("two") > width("none");
            assert_eq!(marked, theme == UiTheme::HighContrastDark, "{said}");
        }
    }
}

/// The width the kit's columns get in the narrowest inspector, a
/// thumbnail's *Text position* in a window 640 px wide.
const NARROW: f32 = 267.;

/// Places in three columns, each named by one word longer than its column.
struct Columns;

impl Render for Columns {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let word = "e".repeat(80);
        div().w(fixed(NARROW)).child(choices_in_columns(
            "columns",
            [word.clone(), word.clone(), word],
            Some(0),
            3,
            |_, _, _| {},
            cx,
        ))
    }
}

/// Issue #915: a column of a narrow grid leaves its name the room of a
/// word, the chosen one in high contrast included. "esquerda" in the
/// monospaced face takes 8 times 0.6 of the text's size.
#[gpui_kit::test]
fn a_narrow_column_holds_a_word_whole(cx: &mut TestAppContext) {
    init(cx);
    let (_, cx) = cx.add_window_view(|_, _| Columns);
    for &style in UiStyle::ALL {
        for theme in [UiTheme::Paper, UiTheme::HighContrastDark] {
            let word = cx.update(|window, cx| {
                appearance::restyle(style, cx);
                let fixed_theme = bardo_app::bardo_domain::UiThemePreference::fixed(theme);
                appearance::apply(
                    appearance::Choices::themed(fixed_theme),
                    ThemeMode::Light,
                    cx,
                );
                window.draw(cx).clear(cx);
                8. * 0.6 * f32::from(tokens().body.to_pixels(tokens().rem))
            });
            for label in ["columns-label-0", "columns-label-1", "columns-label-2"] {
                let room = f32::from(cx.debug_bounds(label).unwrap().size.width);
                assert!(
                    room >= word,
                    "{style:?}, {theme:?}, {label}: {room} of {word}"
                );
            }
        }
    }
}
