//! control-sizes-probe: draws the component library's button, input and
//! select at two interface styles' sizes by each candidate (wrappers that
//! set height and text through `Styled`, a rem per style, both, and a rem
//! per interface size), then tabular figures in the styles' families and
//! box shadows, and writes what it measured (issue #394).
//!
//!     python tools/fonts.py fonts
//!     cargo run -- <out-folder> fonts [menus]
//!
//! For each step it writes `<step>.json` (the bounds and the text style
//! every control resolved to) and waits for `<step>.png` beside it, as the
//! showcase walk does; `walk.ps1` and `walk.sh` photograph the window.
//! After the last it writes `finished.json` and quits. With `menus`, five
//! more steps show one control each, whose menu the script opens with a
//! click on the bounds of `menu.target` before it photographs;
//! `<step>.after.json` then holds what the menu's rows measured.
//!
//! A measurement probe, not interface code.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::component::button::{Button, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::component::select::{Select, SelectState};
use gpui_kit::component::{IconName, IndexPath, Sizable as _, Size, Theme, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AbsoluteLength, AnyElement, App, AsyncWindowContext, Bounds, BoxShadow, Context, Div, Element,
    ElementId, Entity, FontFeatures, FontWeight, GlobalElementId, Hsla, InspectorElementId,
    LayoutId, Pixels, SharedString, TextRun, TitlebarOptions, Window, WindowBounds, WindowOptions,
    canvas, div, font, hsla, point, px, relative, rems, rgb, size,
};

const SETTLE: Duration = Duration::from_millis(900);
const SCREENSHOT_AT_MOST: Duration = Duration::from_secs(20);
const POLL_EVERY: Duration = Duration::from_millis(100);

/// What each control measured, by name.
#[derive(Clone, Default)]
struct Sheet(Rc<RefCell<BTreeMap<String, BTreeMap<String, f32>>>>);

impl Sheet {
    fn put(&self, key: &str, values: &[(&str, f32)]) {
        let mut sheet = self.0.borrow_mut();
        let entry = sheet.entry(key.to_owned()).or_default();
        for (name, value) in values {
            entry.insert((*name).to_owned(), *value);
        }
    }

    fn clear(&self) {
        self.0.borrow_mut().clear();
    }

    fn has(&self, key: &str) -> bool {
        self.0.borrow().contains_key(key)
    }

    fn json(&self) -> String {
        let sheet = self.0.borrow();
        let rows: Vec<String> = sheet
            .iter()
            .map(|(key, values)| {
                let fields: Vec<String> = values
                    .iter()
                    .map(|(name, value)| match value.is_finite() {
                        true => format!("\"{name}\": {value:.3}"),
                        false => format!("\"{name}\": null"),
                    })
                    .collect();
                format!("    \"{key}\": {{{}}}", fields.join(", "))
            })
            .collect();
        format!("{{\n{}\n  }}", rows.join(",\n"))
    }
}

/// `element`, with its drawn bounds written to `sheet` under `key`.
fn measured(sheet: &Sheet, key: impl Into<String>, element: impl IntoElement) -> Div {
    let sheet = sheet.clone();
    let key = key.into();
    div().flex_none().relative().child(element).child(
        canvas(
            move |bounds: Bounds<Pixels>, _, _| {
                sheet.put(
                    &key,
                    &[
                        ("x", bounds.origin.x.as_f32()),
                        ("y", bounds.origin.y.as_f32()),
                        ("w", bounds.size.width.as_f32()),
                        ("h", bounds.size.height.as_f32()),
                    ],
                );
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full(),
    )
}

/// An element that takes no room and writes the text style it inherits:
/// placed where a control draws its label, it tells the label's size.
fn text_probe(sheet: &Sheet, key: impl Into<String>) -> impl IntoElement {
    let sheet = sheet.clone();
    let key = key.into();
    canvas(
        move |_, window: &mut Window, _| {
            let style = window.text_style();
            let rem = window.rem_size();
            sheet.put(
                &key,
                &[
                    ("text", style.font_size.to_pixels(rem).as_f32()),
                    ("line", style.line_height_in_pixels(rem).as_f32()),
                ],
            );
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_0()
}

/// `child` drawn with `rem` as its rem, whatever the window's is: what is
/// written in rem units under it (the library's own sizes too) resolves
/// against `rem`.
struct RemScope {
    rem: Pixels,
    child: AnyElement,
}

fn rem_scope(rem: f32, child: impl IntoElement) -> RemScope {
    RemScope {
        rem: px(rem),
        child: child.into_any_element(),
    }
}

impl IntoElement for RemScope {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for RemScope {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let layout = window.with_rem_size(Some(self.rem), |window| {
            self.child.request_layout(window, cx)
        });
        (layout, ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_rem_size(Some(self.rem), |window| self.child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_rem_size(Some(self.rem), |window| self.child.paint(window, cx));
    }
}

/// A select's choice that carries a text probe in the trigger.
#[derive(Clone)]
struct Choice {
    title: SharedString,
    probe: Option<(Sheet, String)>,
    /// The text size its menu row is drawn at, when the wrapper sets one.
    row_text: Option<Pixels>,
    /// Where an open menu's row writes the text style it drew with.
    row_probe: Option<(Sheet, String)>,
}

impl SearchableListItem for Choice {
    type Value = SharedString;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn display_title(&self) -> Option<AnyElement> {
        let (sheet, key) = self.probe.clone()?;
        Some(
            div()
                .child(self.title.clone())
                .child(text_probe(&sheet, key))
                .into_any_element(),
        )
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .relative()
            .when_some(self.row_text, |row, text| row.text_size(text))
            .child(self.title.clone())
            .when_some(self.row_probe.clone(), |row, (sheet, key)| {
                row.child(text_probe(&sheet, key))
            })
    }

    fn value(&self) -> &SharedString {
        &self.title
    }
}

type Picker = Entity<SelectState<SearchableVec<Choice>>>;

/// An interface style's sizes, from the spec's table (px at 100 %).
#[derive(Clone, Copy, PartialEq)]
struct Style {
    name: &'static str,
    family: &'static str,
    /// Control heights: compact, comfortable, spacious.
    heights: [f32; 3],
    caption: f32,
    body: f32,
    heading: f32,
    radius: f32,
    round_buttons: bool,
    /// The library's size class the wrappers start from (its gaps and
    /// icon).
    class: Size,
}

const BANCADA: Style = Style {
    name: "bancada",
    family: "Geist",
    heights: [24., 28., 32.],
    caption: 11.,
    body: 13.,
    heading: 15.,
    radius: 5.,
    round_buttons: false,
    class: Size::Small,
};

const PALCO: Style = Style {
    name: "palco",
    family: "Barlow",
    heights: [36., 40., 44.],
    caption: 12.,
    body: 14.,
    heading: 22.,
    radius: 10.,
    round_buttons: true,
    class: Size::Medium,
};

const DENSITIES: [&str; 3] = ["compact", "comfortable", "spacious"];
const CLASSES: [(Size, &str); 4] = [
    (Size::XSmall, "xsmall"),
    (Size::Small, "small"),
    (Size::Medium, "medium"),
    (Size::Large, "large"),
];

#[derive(Clone, Copy, PartialEq)]
enum Candidate {
    /// The library as it comes, at its own rem of 16.
    Stock,
    /// Rem 16; wrappers set height, padding and text in px.
    Wrappers,
    /// The style's rem, fit to its body text; the library's size classes.
    RemForText,
    /// The style's rem, fit to its control height; the size classes.
    RemForHeight,
    /// The style's rem for text, and wrappers for the heights.
    Both,
    /// Rem 16 × the interface size; wrappers set height, side padding
    /// and text in rem units, so the rem is what multiplies them.
    Size(f32),
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Controls(Style, Candidate),
    /// The library's controls at the window's rem of 20, and the same
    /// inside a scope that holds the rem at 16.
    Scope,
    /// One control whose menu the script opens with a click.
    Menu(MenuCase),
    Figures,
    Shadows {
        dark: bool,
    },
}

#[derive(Clone, Copy, PartialEq)]
enum MenuCase {
    /// A select at Bancada's sizes; its rows as the library draws them.
    SelectStock,
    /// Its rows drawn by the choice, at the body role's size.
    SelectKit,
    /// The library's rows, inside a rem fit to the body role.
    SelectScoped,
    /// The library's popup menu.
    PopupStock,
    /// The popup menu, inside a rem fit to the body role.
    PopupScoped,
}

#[derive(Clone)]
struct Step {
    name: String,
    page: Page,
}

/// The steps; `menus` adds the ones a script has to click on.
fn steps(menus: bool) -> Vec<Step> {
    let mut steps = vec![Step {
        name: "stock".into(),
        page: Page::Controls(BANCADA, Candidate::Stock),
    }];
    for style in [BANCADA, PALCO] {
        for (candidate, label) in [
            (Candidate::Wrappers, "wrappers"),
            (Candidate::RemForText, "rem-for-text"),
            (Candidate::RemForHeight, "rem-for-height"),
            (Candidate::Both, "both"),
            (Candidate::Size(0.9), "size-090"),
            (Candidate::Size(1.1), "size-110"),
            (Candidate::Size(1.25), "size-125"),
        ] {
            steps.push(Step {
                name: format!("{}-{label}", style.name),
                page: Page::Controls(style, candidate),
            });
        }
    }
    steps.push(Step {
        name: "scope".into(),
        page: Page::Scope,
    });
    if menus {
        for (case, name) in [
            (MenuCase::SelectStock, "menu-select-stock"),
            (MenuCase::SelectKit, "menu-select-kit"),
            (MenuCase::SelectScoped, "menu-select-scoped"),
            (MenuCase::PopupStock, "menu-popup-stock"),
            (MenuCase::PopupScoped, "menu-popup-scoped"),
        ] {
            steps.push(Step {
                name: name.into(),
                page: Page::Menu(case),
            });
        }
    }
    steps.push(Step {
        name: "figures".into(),
        page: Page::Figures,
    });
    steps.push(Step {
        name: "shadows-light".into(),
        page: Page::Shadows { dark: false },
    });
    steps.push(Step {
        name: "shadows-dark".into(),
        page: Page::Shadows { dark: true },
    });
    steps
}

impl Page {
    /// The window's rem on this page.
    fn rem(self) -> f32 {
        match self {
            Page::Controls(style, candidate) => match candidate {
                Candidate::Stock | Candidate::Wrappers => 16.,
                // The library's "small" text is 0.875 rem.
                Candidate::RemForText | Candidate::Both => style.body / 0.875,
                // Its medium control is 2 rem high.
                Candidate::RemForHeight => style.heights[1] / 2.,
                Candidate::Size(factor) => 16. * factor,
            },
            Page::Scope => 20.,
            Page::Menu(_) | Page::Figures | Page::Shadows { .. } => 16.,
        }
    }
}

/// The sizes a wrapper gives one control.
#[derive(Clone, Copy)]
struct Given {
    height: AbsoluteLength,
    pad: AbsoluteLength,
    text: AbsoluteLength,
    /// What the row says it was given.
    title: (f32, f32),
    /// The height in px, for a round button's corners.
    round: Pixels,
    radius: Pixels,
    round_buttons: bool,
    class: Size,
}

struct Probe {
    steps: Vec<Step>,
    at: usize,
    sheet: Sheet,
    inputs: Vec<Entity<InputState>>,
    pickers: Vec<Picker>,
    /// The selects of the menu steps: stock rows, the kit's rows.
    menu_pickers: [Picker; 2],
}

impl Probe {
    fn new(menus: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let sheet = Sheet::default();
        let inputs = (0..6)
            .map(|_| {
                cx.new(|cx| {
                    InputState::new(window, cx).default_value("The probe that never came back")
                })
            })
            .collect();
        let pickers = (0..6)
            .map(|row| {
                let choices: Vec<Choice> =
                    ["Portuguese (Brazil)", "English (United States)", "Spanish"]
                        .into_iter()
                        .map(|title| Choice {
                            title: title.into(),
                            probe: Some((sheet.clone(), format!("row{row}.select.label"))),
                            row_text: None,
                            row_probe: None,
                        })
                        .collect();
                cx.new(|cx| {
                    SelectState::new(
                        SearchableVec::new(choices),
                        Some(IndexPath::new(0)),
                        window,
                        cx,
                    )
                })
            })
            .collect();
        let menu_pickers = [None, Some(px(BANCADA.body))].map(|row_text| {
            let choices: Vec<Choice> =
                ["Portuguese (Brazil)", "English (United States)", "Spanish"]
                    .into_iter()
                    .map(|title| Choice {
                        title: title.into(),
                        probe: Some((sheet.clone(), "menu.target.label".into())),
                        row_text,
                        row_probe: Some((sheet.clone(), "menu.row".into())),
                    })
                    .collect();
            cx.new(|cx| {
                SelectState::new(
                    SearchableVec::new(choices),
                    Some(IndexPath::new(0)),
                    window,
                    cx,
                )
            })
        });
        Self {
            steps: steps(menus),
            at: 0,
            sheet,
            inputs,
            pickers,
            menu_pickers,
        }
    }

    fn step(&self) -> &Step {
        &self.steps[self.at]
    }

    /// Shows step `at`: its rem, family and radius go to the library's
    /// theme, which the window's root reads the rem from every frame.
    fn show(&mut self, at: usize, cx: &mut Context<Self>) {
        self.at = at;
        self.sheet.clear();
        let page = self.step().page;
        let rem = page.rem();
        // The library's sizes do not depend on the family, so the stock
        // page is drawn in the first style's.
        let (family, radius) = match page {
            Page::Controls(style, Candidate::Stock) => (style.family, 6.),
            Page::Controls(style, _) => (style.family, style.radius),
            Page::Menu(_) => (BANCADA.family, BANCADA.radius),
            Page::Scope | Page::Figures | Page::Shadows { .. } => ("Geist", 6.),
        };
        Theme::update(cx, |theme| {
            theme.font_size = px(rem);
            theme.font_family = family.into();
            theme.radius = px(radius);
            // The controls' own shadows off: the shadows page draws its
            // own, and a control's bounds are its frame.
            theme.shadow = false;
        });
        cx.notify();
    }

    fn button(&self, key: &str, primary: bool, given: Option<Given>, class: Size) -> Div {
        let label = if primary {
            "Draw the scenes"
        } else {
            "New video"
        };
        let id = SharedString::from(key.to_owned());
        let mut button = Button::new(id).with_size(class);
        button = if primary {
            button.primary()
        } else {
            button.icon(IconName::Plus)
        };
        let probe = text_probe(&self.sheet, format!("{key}.label"));
        let button = match given {
            // The library's own label, whose size its size class picks.
            None => button.label(label).child(probe),
            // The label as a child that carries the role's size: `Styled`
            // on the button reaches its frame, not its label.
            Some(given) => button
                .h(given.height)
                .px(given.pad)
                .rounded(if given.round_buttons {
                    ButtonRounded::Size(given.round / 2.)
                } else {
                    ButtonRounded::Size(given.radius)
                })
                .accessibility_label(label)
                .child(
                    div()
                        .relative()
                        .min_w_0()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_size(given.text)
                        .child(label)
                        .child(probe),
                ),
        };
        measured(&self.sheet, key, button)
    }

    fn input(&self, row: usize, key: &str, given: Option<Given>, class: Size) -> Div {
        let probe = text_probe(&self.sheet, format!("{key}.label"));
        let mut input = Input::new(&self.inputs[row]).with_size(class).prefix(probe);
        if let Some(given) = given {
            // `Input::h` is its own method, for a text area's height: on
            // a one-line input it does nothing, so the height goes through
            // `Styled`, named in full.
            input = Styled::h(input, given.height)
                .px(given.pad)
                .text_size(given.text)
                .rounded(given.radius);
        }
        measured(&self.sheet, key, div().w(px(250.)).child(input))
    }

    fn select(&self, row: usize, key: &str, given: Option<Given>, class: Size) -> Div {
        let mut select = Select::new(&self.pickers[row]).with_size(class);
        if let Some(given) = given {
            select = select
                .h(given.height)
                .px(given.pad)
                .text_size(given.text)
                .rounded(given.radius);
        }
        measured(&self.sheet, key, div().w(px(210.)).child(select))
    }

    /// One row of the three controls.
    fn row(&self, row: usize, title: String, given: Option<Given>, class: Size) -> Div {
        h_flex()
            .gap(px(12.))
            .items_center()
            .child(
                div()
                    .w(px(150.))
                    .flex_none()
                    .text_size(px(12.))
                    .text_color(rgb(0x6b7280))
                    .child(title),
            )
            .child(self.button(&format!("row{row}.primary"), true, given, class))
            .child(self.button(&format!("row{row}.button"), false, given, class))
            .child(self.input(row, &format!("row{row}.input"), given, class))
            .child(self.select(row, &format!("row{row}.select"), given, class))
    }

    fn controls(&self, style: Style, candidate: Candidate) -> Div {
        let rem = Page::Controls(style, candidate).rem();
        let mut page = v_flex().gap(px(14.));
        // Heights, paddings and text as the wrappers hand them over. In
        // px for the candidates that keep to one size; in rem units
        // (px at 100 % ÷ 16) for an interface size, so the window's rem
        // is the one place the size is multiplied in. (The spec's floor
        // of 11 px for text is not drawn: no body size here reaches it.)
        let wrapped = |factor: f32, in_rems: bool| {
            move |density: usize| {
                let height = style.heights[density];
                let pad = if style.round_buttons { 16. } else { 10. };
                let text = style.body;
                let length = |value: f32| -> AbsoluteLength {
                    if in_rems {
                        rems(value / 16.).into()
                    } else {
                        px(value).into()
                    }
                };
                Given {
                    height: length(height),
                    pad: length(pad),
                    text: length(text),
                    title: (height, text),
                    round: px(height * factor),
                    radius: px(style.radius),
                    round_buttons: style.round_buttons,
                    class: style.class,
                }
            }
        };
        match candidate {
            Candidate::Stock | Candidate::RemForText | Candidate::RemForHeight => {
                for (row, (class, name)) in CLASSES.into_iter().enumerate() {
                    page = page.child(self.row(row, format!("class {name}"), None, class));
                }
            }
            Candidate::Wrappers | Candidate::Both | Candidate::Size(_) => {
                let factor = match candidate {
                    Candidate::Size(factor) => factor,
                    _ => 1.,
                };
                let given = wrapped(factor, matches!(candidate, Candidate::Size(_)));
                for (row, density) in DENSITIES.into_iter().enumerate() {
                    let given = given(row);
                    page = page.child(self.row(
                        row,
                        format!("{density}: {} / {}", given.title.0, given.title.1),
                        Some(given),
                        given.class,
                    ));
                }
                // `Styled` alone on the library's button: the frame takes
                // the height, the label keeps its size class's text.
                let given = given(1);
                let key = "styled-alone.button";
                page = page.child(
                    h_flex()
                        .gap(px(12.))
                        .child(
                            div()
                                .w(px(150.))
                                .flex_none()
                                .text_size(px(12.))
                                .text_color(rgb(0x6b7280))
                                .child("Styled alone, .label()"),
                        )
                        .child(measured(
                            &self.sheet,
                            key,
                            Button::new("styled-alone")
                                .with_size(given.class)
                                .primary()
                                .h(given.height)
                                .text_size(given.text)
                                .label("Draw the scenes")
                                .child(text_probe(&self.sheet, format!("{key}.label"))),
                        ))
                        .child(
                            Checkbox::new("check")
                                .label("A stock checkbox")
                                .checked(true),
                        ),
                );
            }
        }
        page.child(self.ruler(style, rem))
    }

    /// What the rem does to everything written in rem units: the seven
    /// steps of the spacing scale as the rem helpers draw them, and the
    /// library's text sizes.
    fn ruler(&self, style: Style, rem: f32) -> Div {
        let block = |key: &str, element: Div| {
            measured(&self.sheet, key, element.h(px(18.)).bg(rgb(0x94a3b8)))
        };
        let text = |key: &str, element: Div, label: &str| {
            element
                .relative()
                .child(SharedString::from(label.to_owned()))
                .child(text_probe(&self.sheet, key.to_owned()))
        };
        v_flex()
            .gap(px(8.))
            .pt(px(8.))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(0x6b7280))
                    .child(format!(
                        "rem {rem:.3}. Spacing steps drawn with rem helpers (4 8 12 16 20 24 32 at rem 16), \
                         then the library's text sizes; {} wants caption {} / body {} / heading {}.",
                        style.name, style.caption, style.body, style.heading
                    )),
            )
            .child(
                h_flex()
                    .gap(px(6.))
                    .items_end()
                    .child(block("space.1", div().w_1()))
                    .child(block("space.2", div().w_2()))
                    .child(block("space.3", div().w_3()))
                    .child(block("space.4", div().w_4()))
                    .child(block("space.5", div().w_5()))
                    .child(block("space.6", div().w_6()))
                    .child(block("space.8", div().w_8())),
            )
            .child(
                h_flex()
                    .gap(px(16.))
                    .items_baseline()
                    .child(text("text.xs", div().text_xs(), "text_xs 1,234.50"))
                    .child(text("text.sm", div().text_sm(), "text_sm 1,234.50"))
                    .child(text("text.base", div().text_base(), "text_base 1,234.50"))
                    .child(text("text.lg", div().text_lg(), "text_lg 1,234.50")),
            )
    }

    /// The library's medium controls and a 1 rem block, at the window's
    /// rem and inside a scope that holds the rem at 16: what a part that
    /// keeps its own zoom (the editor) would do under an interface size.
    fn scope(&self) -> Div {
        let block = |key: &str| measured(&self.sheet, key, div().w_4().h_4().bg(rgb(0x94a3b8)));
        v_flex()
            .gap(px(14.))
            .child(
                h_flex()
                    .gap(px(12.))
                    .child(block("scope.out.rem-block"))
                    .child(self.row(4, "window rem 20".into(), None, Size::Medium)),
            )
            .child(rem_scope(
                16.,
                h_flex()
                    .gap(px(12.))
                    .child(block("scope.in.rem-block"))
                    .child(self.row(5, "in a scope of 16".into(), None, Size::Medium)),
            ))
    }

    /// One control at Bancada's sizes whose menu the script opens: do the
    /// rows of a menu take the body role's size?
    fn menu(&self, case: MenuCase) -> Div {
        let style = BANCADA;
        let body_rem = style.body / 0.875;
        let select = |picker: &Picker| {
            div().w(px(240.)).child(
                Select::new(picker)
                    .with_size(style.class)
                    .h(px(style.heights[1]))
                    .px(px(10.))
                    .text_size(px(style.body)),
            )
        };
        let popup = || {
            let sheet = self.sheet.clone();
            Button::new("more")
                .with_size(style.class)
                .h(px(style.heights[1]))
                .label("More")
                .dropdown_caret(true)
                .dropdown_menu(move |menu, _, _| {
                    let sheet = sheet.clone();
                    menu.item(PopupMenuItem::new("Import from another project"))
                        .item(PopupMenuItem::new("Open the item file"))
                        .item(PopupMenuItem::element(move |_, _| {
                            div()
                                .relative()
                                .child("Export (a row that tells its size)")
                                .child(text_probe(&sheet, "menu.row"))
                        }))
                })
        };
        let (title, target): (&str, AnyElement) = match case {
            MenuCase::SelectStock => (
                "Select at 28 / 13; the library draws its rows",
                select(&self.menu_pickers[0]).into_any_element(),
            ),
            MenuCase::SelectKit => (
                "Select at 28 / 13; each choice draws its row at the body role",
                select(&self.menu_pickers[1]).into_any_element(),
            ),
            MenuCase::SelectScoped => (
                "Select at 28 / 13; the library's rows, in a rem scope of 14.857",
                rem_scope(body_rem, select(&self.menu_pickers[0])).into_any_element(),
            ),
            MenuCase::PopupStock => (
                "The library's popup menu, at the window's rem of 16",
                popup().into_any_element(),
            ),
            MenuCase::PopupScoped => (
                "The library's popup menu, in a rem scope of 14.857",
                rem_scope(body_rem, popup()).into_any_element(),
            ),
        };
        v_flex()
            .gap(px(12.))
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(rgb(0x6b7280))
                    .child(title),
            )
            .child(h_flex().child(measured(&self.sheet, "menu.target", target)))
    }

    /// Prices in a column, in each family, as the family draws figures by
    /// default and with tabular figures asked for; the widths of ten ones
    /// and ten zeros go to the sheet, shaped by the platform's text system.
    fn figures(&self, window: &mut Window) -> Div {
        let families = [
            "Geist",
            "Geist Mono",
            "Barlow",
            "Barlow Condensed",
            "Instrument Sans",
            "JetBrains Mono",
            "Barlow Titling",
            "Barlow Titling W5",
            "Geist Static",
        ];
        let tabular = FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]));
        let width = |window: &mut Window,
                     family: &str,
                     features: &FontFeatures,
                     weight: FontWeight,
                     text: &str| {
            let mut face = font(SharedString::from(family.to_owned()));
            face.features = features.clone();
            face.weight = weight;
            let run = TextRun {
                len: text.len(),
                font: face,
                color: hsla(0., 0., 0., 1.),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            window
                .text_system()
                .shape_line(SharedString::from(text.to_owned()), px(100.), &[run], None)
                .width
                .as_f32()
        };
        let found = |window: &mut Window, family: &str, weight: FontWeight| {
            let mut face = font(SharedString::from(family.to_owned()));
            face.weight = weight;
            // A family the text system does not have resolves to the
            // fallback, as a family nobody has does.
            let mut nobody = font("No Such Family 394");
            nobody.weight = weight;
            let system = window.text_system();
            match system.resolve_font(&face) == system.resolve_font(&nobody) {
                true => 0.,
                false => 1.,
            }
        };
        let mut page = h_flex().gap(px(28.)).items_start().flex_wrap();
        for family in families {
            let key = family.replace(' ', "-").to_lowercase();
            let plain = FontFeatures::default();
            let (regular, semibold) = (FontWeight::NORMAL, FontWeight::SEMIBOLD);
            self.sheet.put(
                &format!("figures.{key}"),
                &[
                    ("ones", width(window, family, &plain, regular, "1111111111")),
                    (
                        "zeros",
                        width(window, family, &plain, regular, "0000000000"),
                    ),
                    (
                        "ones_tnum",
                        width(window, family, &tabular, regular, "1111111111"),
                    ),
                    (
                        "zeros_tnum",
                        width(window, family, &tabular, regular, "0000000000"),
                    ),
                    (
                        "ones_tnum_600",
                        width(window, family, &tabular, semibold, "1111111111"),
                    ),
                    (
                        "zeros_tnum_600",
                        width(window, family, &tabular, semibold, "0000000000"),
                    ),
                    (
                        "word_400",
                        width(window, family, &plain, regular, "Hamburgefonstiv"),
                    ),
                    (
                        "word_600",
                        width(window, family, &plain, semibold, "Hamburgefonstiv"),
                    ),
                    // 0 when the text system has no such family, and the
                    // widths above are a fallback's.
                    ("found", found(window, family, regular)),
                    ("found_600", found(window, family, semibold)),
                ],
            );
            let column = |features: Option<FontFeatures>, title: &str| {
                let mut column = v_flex()
                    .items_end()
                    .font_family(SharedString::from(family.to_owned()))
                    .text_size(px(15.));
                if let Some(features) = features {
                    column = column.font_features(features);
                }
                column
                    .child(
                        div()
                            .text_size(px(11.))
                            .text_color(rgb(0x6b7280))
                            .child(SharedString::from(title.to_owned())),
                    )
                    .child("1,111.11")
                    .child("9,090.90")
                    .child("4,817.25")
                    .child("00:11:41")
            };
            page = page.child(
                v_flex()
                    .gap(px(6.))
                    .child(
                        div()
                            .font_family(SharedString::from(family.to_owned()))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(15.))
                            .child(SharedString::from(family.to_owned())),
                    )
                    .child(
                        h_flex()
                            .gap(px(18.))
                            .items_start()
                            .child(column(None, "default"))
                            .child(column(Some(tabular.clone()), "tnum")),
                    )
                    .child(
                        div()
                            .font_family(SharedString::from(family.to_owned()))
                            .text_size(px(13.))
                            .child("Regular 400 "),
                    )
                    .child(
                        div()
                            .font_family(SharedString::from(family.to_owned()))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(13.))
                            .child("Semibold 600"),
                    ),
            );
        }
        page
    }

    /// Cards with box shadows of chosen colors and offsets, their bounds
    /// in the sheet so a script can read the pixels around each.
    fn shadows(&self, dark: bool) -> Div {
        let card = if dark { rgb(0x2a2d33) } else { rgb(0xffffff) };
        let ink: Hsla = if dark {
            rgb(0xe5e7eb).into()
        } else {
            rgb(0x111827).into()
        };
        let red = hsla(0., 1., 0.5, 1.);
        let blue = hsla(0.6, 1., 0.5, 1.);
        let black = |alpha: f32| hsla(0., 0., 0., alpha);
        let amber = |alpha: f32| hsla(38. / 360., 0.85, 0.52, alpha);
        let shadow = |color: Hsla, x: f32, y: f32, blur: f32, spread: f32| BoxShadow {
            color,
            offset: point(px(x), px(y)),
            blur_radius: px(blur),
            spread_radius: px(spread),
            inset: false,
        };
        let cases: Vec<(&str, &str, Vec<BoxShadow>)> = vec![
            (
                "hard-down",
                "red, 0 8, blur 0",
                vec![shadow(red, 0., 8., 0., 0.)],
            ),
            (
                "hard-diagonal",
                "red, 8 8, blur 0",
                vec![shadow(red, 8., 8., 0., 0.)],
            ),
            (
                "spread",
                "blue, 0 0, spread 4",
                vec![shadow(blue, 0., 0., 0., 4.)],
            ),
            (
                "soft-red",
                "red, 0 8, blur 16",
                vec![shadow(red, 0., 8., 16., 0.)],
            ),
            (
                "hairline",
                "black 18%, 0 1, blur 3",
                vec![shadow(black(0.18), 0., 1., 3., 0.)],
            ),
            (
                "overlay",
                "black 24%, 0 8, blur 24",
                vec![shadow(black(0.24), 0., 8., 24., 0.)],
            ),
            (
                "accent",
                "amber 45%, 0 6, blur 16",
                vec![shadow(amber(0.45), 0., 6., 16., 0.)],
            ),
            (
                "layered",
                "black 10% 0 1 2 + 16% 0 12 32 -4",
                vec![
                    shadow(black(0.10), 0., 1., 2., 0.),
                    shadow(black(0.16), 0., 12., 32., -4.),
                ],
            ),
        ];
        let mut page = h_flex().gap(px(56.)).flex_wrap().p(px(24.));
        for (key, title, shadows) in cases {
            page = page.child(
                v_flex()
                    .gap(px(40.))
                    .items_center()
                    .child(measured(
                        &self.sheet,
                        format!("shadow.{key}"),
                        div()
                            .w(px(150.))
                            .h(px(90.))
                            .rounded(px(10.))
                            .bg(card)
                            .shadow(shadows),
                    ))
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(ink)
                            .child(SharedString::from(title.to_owned())),
                    ),
            );
        }
        page
    }
}

impl Render for Probe {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let step = self.step().clone();
        let (body, ground, ink): (Div, Hsla, Hsla) = match step.page {
            Page::Controls(style, candidate) => (
                self.controls(style, candidate),
                rgb(0xf6f7f9).into(),
                rgb(0x111827).into(),
            ),
            Page::Scope => (self.scope(), rgb(0xf6f7f9).into(), rgb(0x111827).into()),
            Page::Menu(case) => (self.menu(case), rgb(0xf6f7f9).into(), rgb(0x111827).into()),
            Page::Figures => (
                self.figures(window),
                rgb(0xf6f7f9).into(),
                rgb(0x111827).into(),
            ),
            Page::Shadows { dark } => (
                self.shadows(dark),
                if dark { rgb(0x1b1d21) } else { rgb(0xeef0f3) }.into(),
                if dark { rgb(0xe5e7eb) } else { rgb(0x111827) }.into(),
            ),
        };
        self.sheet.put(
            "window",
            &[
                ("rem", window.rem_size().as_f32()),
                ("scale", window.scale_factor()),
            ],
        );
        v_flex()
            .size_full()
            .bg(ground)
            .text_color(ink)
            .p(px(20.))
            .gap(px(16.))
            .child(
                div()
                    .text_size(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(relative(1.2))
                    .child(format!(
                        "{}  ·  rem {:.3}",
                        step.name,
                        window.rem_size().as_f32()
                    )),
            )
            .child(body)
    }
}

/// Writes `body` to `path` whole: a script that sees the file reads all
/// of it.
fn write_whole(path: &Path, body: &str) -> Result<(), String> {
    let partial = path.with_extension("partial");
    std::fs::write(&partial, body).map_err(|error| error.to_string())?;
    std::fs::rename(&partial, path).map_err(|error| error.to_string())
}

async fn walk(
    folder: &Path,
    probe: &Entity<Probe>,
    cx: &mut AsyncWindowContext,
) -> Result<(), String> {
    let names: Vec<String> = probe.read_with(cx, |probe, _| {
        probe.steps.iter().map(|step| step.name.clone()).collect()
    });
    // An earlier run's pictures would pass for this one's.
    for name in &names {
        for ending in ["json", "after.json", "png"] {
            let _ = std::fs::remove_file(folder.join(format!("{name}.{ending}")));
        }
    }
    for (at, name) in names.iter().enumerate() {
        probe.update(cx, |probe, cx| probe.show(at, cx));
        cx.background_executor().timer(SETTLE).await;
        let (drawn, sheet) = probe.read_with(cx, |probe, _| {
            (probe.sheet.has("window"), probe.sheet.json())
        });
        if !drawn {
            return Err(format!("{name} was not drawn"));
        }
        let body = format!("{{\n  \"name\": \"{name}\",\n  \"measures\": {sheet}\n}}\n");
        write_whole(&folder.join(format!("{name}.json")), &body)?;
        let png = folder.join(format!("{name}.png"));
        let started = Instant::now();
        while !png.exists() {
            if started.elapsed() > SCREENSHOT_AT_MOST {
                return Err(format!("no screenshot of {name}"));
            }
            cx.background_executor().timer(POLL_EVERY).await;
        }
        cx.background_executor().timer(POLL_EVERY * 3).await;
        // What an opened menu's rows measured, after the script's click.
        let sheet = probe.read_with(cx, |probe, _| probe.sheet.json());
        let body = format!("{{\n  \"name\": \"{name}\",\n  \"measures\": {sheet}\n}}\n");
        write_whole(&folder.join(format!("{name}.after.json")), &body)?;
    }
    Ok(())
}

/// `text` as the inside of a JSON string.
fn escaped(text: &str) -> String {
    text.chars()
        .flat_map(|letter| match letter {
            '"' | '\\' => vec!['\\', letter],
            letter if letter.is_control() => vec![' '],
            letter => vec![letter],
        })
        .collect()
}

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let usage =
        || anyhow::anyhow!("usage: control-sizes-probe <out-folder> <fonts-folder> [menus]");
    let folder = PathBuf::from(args.next().ok_or_else(usage)?);
    let fonts = PathBuf::from(args.next().ok_or_else(usage)?);
    let menus = match args.next().as_deref() {
        None => false,
        Some("menus") => true,
        Some(_) => return Err(usage()),
    };
    std::fs::create_dir_all(&folder)?;
    for file in ["finished.json", "stopped.json"] {
        let _ = std::fs::remove_file(folder.join(file));
    }
    let ended = folder.join("finished.json");
    let mut faces = Vec::new();
    for entry in std::fs::read_dir(&fonts)? {
        let path = entry?.path();
        if path.extension().is_some_and(|extension| extension == "ttf") {
            faces.push(std::borrow::Cow::Owned(std::fs::read(&path)?));
        }
    }

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            cx.text_system()
                .add_fonts(faces)
                .expect("the probe's fonts load");
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1000.), px(700.)),
                    cx,
                ))),
                // A script finds the window by its title.
                titlebar: Some(TitlebarOptions {
                    title: Some("Control sizes probe".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                let probe = cx.new(|cx| Probe::new(menus, window, cx));
                let walked = probe.clone();
                window
                    .spawn(cx, async move |cx| {
                        let outcome = walk(&folder, &walked, cx).await;
                        // The families the text system lists, of those
                        // the probe asks for.
                        let listed = cx
                            .update(|_, cx| cx.text_system().all_font_names())
                            .unwrap_or_default()
                            .into_iter()
                            .filter(|name| {
                                ["Barlow", "Geist", "Instrument", "JetBrains"]
                                    .iter()
                                    .any(|start| name.starts_with(start))
                            })
                            .map(|name| format!("\"{}\"", escaped(&name)))
                            .collect::<Vec<_>>()
                            .join(", ");
                        let (file, body) = match outcome {
                            Ok(()) => ("finished.json", format!("{{\"families\": [{listed}]}}\n")),
                            Err(error) => (
                                "stopped.json",
                                format!("{{\"error\": \"{}\"}}\n", escaped(&error)),
                            ),
                        };
                        let _ = write_whole(&folder.join(file), &body);
                        let _ = cx.update(|_, cx| cx.quit());
                    })
                    .detach();
                probe
            })
            .expect("the probe's window opens");
            cx.activate(true);
        });
    anyhow::ensure!(ended.exists(), "the probe stopped before its last step");
    Ok(())
}
