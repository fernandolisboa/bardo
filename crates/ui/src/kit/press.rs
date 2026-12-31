//! A control drawn by hand that the keyboard reaches like any button
//! (issue #1016): a Tab stop with its ring, pressed with Enter or Space, its
//! name beside the ring where it shows only an icon.
//!
//! [`Press`] takes what a `div` takes, so a button drawn by its screen
//! becomes one by its first line. Several that stand together go in
//! [`grouped`]: one stop for Tab, with the arrows inside.
//!
//! A key is the control's while the ring is on it. After a click there is no
//! ring, and the keys are the screen's again: Space plays in the editor.

use std::path::PathBuf;
use std::rc::Rc;

use bardo_app::Side;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, AnyView, App, ClickEvent, Div, ElementId, FocusHandle, Hsla, Interactivity,
    KeyDownEvent, KeyUpEvent, MouseButton, ObjectFit, Pixels, SharedString, Stateful,
    StyleRefinement, Window, canvas, div, img,
};

use super::families::{RING_OUT, ring_while};
use super::reach::{self, Around};
use super::stops::{self, Kind};
use super::{fixed, name_by_key, tip, tokens};
use crate::parts::OnClick;

/// Which arrows move inside a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ways {
    /// ← and →. ↑ and ↓ stay the screen's.
    Row,
    /// ↑ and ↓.
    Column,
    /// All four, in reading order: choices that wrap, rows of buttons.
    Both,
}

impl Ways {
    /// Where `key` goes, if it is one of the group's.
    pub(super) fn step(self, key: &str) -> Option<Step> {
        let (row, column) = (self != Ways::Column, self != Ways::Row);
        match key {
            "right" if row => Some(Step::Next),
            "left" if row => Some(Step::Previous),
            "down" if column => Some(Step::Next),
            "up" if column => Some(Step::Previous),
            "home" => Some(Step::First),
            "end" => Some(Step::Last),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Next,
    Previous,
    First,
    Last,
}

/// `items` as one Tab stop: the chosen one of them, else the first. Every
/// [`Press`] laid out inside is one of the group; any other control in it
/// keeps a stop of its own.
pub fn grouped(ways: Ways, items: impl IntoElement) -> AnyElement {
    Around::group(items.into_any_element(), ways).into_any_element()
}

/// A control drawn over an empty box, called `name`: what it shows, or what it
/// does where that is an icon ([`Press::tipped`]).
pub fn press(id: impl Into<ElementId>, name: impl Into<SharedString>) -> Press {
    press_on(div(), id, name)
}

/// A control drawn over `base`: a row, a column.
pub fn press_on(base: Div, id: impl Into<ElementId>, name: impl Into<SharedString>) -> Press {
    let id = id.into();
    let base = base.id(id.clone());
    #[cfg(test)]
    let base = {
        let name = id.to_string();
        base.debug_selector(move || name)
    };
    press_over(base, id, name)
}

/// A control drawn over a row of the kit, which has its `id` already.
pub fn press_over(
    base: Stateful<Div>,
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
) -> Press {
    Press {
        base: base.relative(),
        children: Vec::new(),
        id: id.into(),
        on_click: None,
        name: name.into(),
        tipped: false,
        side: Side::Below,
        chosen: None,
        switched: None,
        place: None,
        ring: None,
        corner: None,
        clear: false,
    }
}

/// One picture of some to choose from, whole in its frame: the frame is the
/// primary color's on the chosen one, with a tick, and the ring stands clear of it, so a
/// picture the keyboard is on does not look chosen. It needs 4 px around it.
pub fn picture_choice(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    path: PathBuf,
    (width, height): (Pixels, Pixels),
    chosen: bool,
    cx: &App,
) -> Press {
    let theme = cx.theme();
    press(id, name).chosen(chosen).clear_ring().child(
        div()
            .w(width)
            .h(height)
            .rounded_sm()
            .overflow_hidden()
            .border_2()
            .border_color(if chosen { theme.primary } else { theme.border })
            .child(img(path).size_full().object_fit(ObjectFit::Cover))
            .when(chosen, |frame| {
                frame.relative().child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .p(super::scaled(2.))
                        .bg(theme.primary)
                        .text_color(theme.primary_foreground)
                        .child(Icon::new(IconName::Check).size(super::scaled(12.))),
                )
            }),
    )
}

/// See [`press`].
#[derive(IntoElement)]
pub struct Press {
    base: Stateful<Div>,
    children: Vec<AnyElement>,
    id: ElementId,
    /// Without one it takes no focus, unless it is what is chosen.
    on_click: Option<OnClick>,
    name: SharedString,
    /// Shows no name: it says it as it is pointed at or reached.
    tipped: bool,
    side: Side,
    chosen: Option<bool>,
    switched: Option<bool>,
    place: Option<FocusHandle>,
    ring: Option<Hsla>,
    corner: Option<Pixels>,
    clear: bool,
}

impl Press {
    pub fn on_click(
        mut self,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(on_click));
        self
    }

    /// Says its name, which it does not show, in its tooltip and beside the
    /// ring.
    pub fn tipped(mut self) -> Self {
        self.base = self.base.tooltip(tip(self.name.clone()));
        self.tipped = true;
        self
    }

    /// Where [`Press::tipped`] says it to the keyboard: under it, unless told.
    pub fn named_at(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Fn(&mut Window, &mut App) -> AnyView + 'static) -> Self {
        self.base = self.base.tooltip(tooltip);
        self
    }

    /// One of some choices, and whether it is the one: Tab enters the group
    /// there, even where there is nothing to press.
    pub fn chosen(mut self, chosen: bool) -> Self {
        self.chosen = Some(chosen);
        self
    }

    /// Something that is on or off.
    pub fn switched(mut self, on: bool) -> Self {
        self.switched = Some(on);
        self
    }

    /// Something whose keys the screen reads, with the screen's own `focus`:
    /// a stop with nothing to press.
    pub fn place(mut self, focus: &FocusHandle) -> Self {
        self.place = Some(focus.clone());
        self
    }

    /// In `ink`, on a ground that is not the theme's, and at its `corner`.
    pub fn ringed(mut self, ink: Hsla, corner: Pixels) -> Self {
        self.ring = Some(ink);
        self.corner = Some(corner);
        self
    }

    /// With the ring clear of its edge: on a ground the ring would not show
    /// on. It needs 4 px around it.
    pub fn clear_ring(mut self) -> Self {
        self.clear = true;
        self
    }
}

/// For what answers a key as it goes down: GPUI's own click, as the key
/// comes up, would be a second one.
pub(super) fn own_keys(event: &KeyUpEvent, window: &mut Window, _: &mut App) {
    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
        window.prevent_default();
    }
}

impl Styled for Press {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl ParentElement for Press {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl InteractiveElement for Press {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl StatefulInteractiveElement for Press {}

impl RenderOnce for Press {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let place = self.place.is_some();
        let focus = self.place.unwrap_or_else(|| {
            window
                .use_keyed_state((self.id, "press"), cx, |_, cx| cx.focus_handle())
                .read(cx)
                .clone()
        });
        let chosen = self.chosen == Some(true);
        let stops = self.on_click.is_some() || chosen || place;
        // Its own ring, just inside, keeps clear of what stands beside it.
        let ink = self.ring.unwrap_or_else(|| tokens().focus);
        let corner = self.corner.unwrap_or_else(|| tokens().radius);
        let (out, corner) = match self.clear {
            true => {
                let out = fixed(RING_OUT);
                (-out, corner + out)
            }
            false => (fixed(0.), corner),
        };
        let item = focus.clone();
        // Before its children: a row comes before the buttons in it.
        let noted = canvas(
            move |_, _, _| stops::note_item(&item, stops, chosen),
            |_, (), _, _| {},
        );
        let reached = focus.clone();
        let ring = ring_while(focus.clone(), ink, out, corner, move |bounds, window| {
            reach::ask_for(&reached, bounds, bounds, Kind::Button, window);
        });
        let by_key = self.on_click.clone();
        let held = focus.clone();
        self.base
            // Kept while it cannot be pressed: the keyboard does not lose
            // its place on a − that came to the least.
            .track_focus(&focus.clone().tab_index(0).tab_stop(stops))
            .role(match self.chosen {
                Some(_) => gpui_kit::Role::RadioButton,
                None if place => gpui_kit::Role::Group,
                None => gpui_kit::Role::Button,
            })
            .when_some(self.switched, |press, on| press.aria_toggled(on.into()))
            .when_some(self.chosen, |press, chosen| {
                // Windows reads a radio button's state from the second.
                press.aria_selected(chosen).aria_toggled(chosen.into())
            })
            .aria_label(self.name.clone())
            // A click leaves the keyboard with the screen.
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .capture_key_up({
                let held = focus.clone();
                move |event: &KeyUpEvent, window, cx| {
                    if held.is_focused(window) {
                        own_keys(event, window, cx);
                    }
                }
            })
            .on_key_down(move |event: &KeyDownEvent, window, cx| {
                // What is inside it may have the focus instead.
                if !held.is_focused(window) || event.keystroke.modifiers.modified() {
                    return;
                }
                let key = event.keystroke.key.as_str();
                let presses = matches!(key, "enter" | "space");
                // Left there by a click, out of sight: the key is the screen's.
                if !reach::ring_shows() {
                    return;
                }
                if presses && !place {
                    cx.stop_propagation();
                    if !event.is_held
                        && let Some(on_click) = &by_key
                    {
                        on_click(&ClickEvent::default(), window, cx);
                    }
                } else if stops::step(&held, key, window, cx) {
                    cx.stop_propagation();
                }
            })
            .when_some(self.on_click, |press, on_click| {
                super::spoken::pressed(press, move |event, window, cx| {
                    on_click(event, window, cx);
                })
            })
            .child(noted.absolute().size_0())
            .children(self.children)
            .children(
                (self.tipped).then(|| name_by_key(&focus, self.name, self.side).into_any_element()),
            )
            .child(ring)
    }
}
