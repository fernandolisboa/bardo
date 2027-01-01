//! What a control says it is, to a screen reader and to whatever drives the
//! window from outside (issue #529). Neither sees what is drawn: a control is
//! there for them only with a role and a name.
//!
//! - The kit's own controls take their name as they are made.
//! - What a screen draws by hand and the pointer presses goes through
//!   [`Spoken::on_press`], in place of GPUI's `on_click`, which Clippy refuses
//!   everywhere else (`clippy.toml`). One the keyboard reaches too is a
//!   [`super::press`].
//! - A field, a select or an info mark says the label over it, which
//!   [`with_label`] tells it: the form's own fields do.

use std::cell::RefCell;

use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Div, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, Role, SharedString, Stateful, Window, div,
};

/// What something the pointer presses is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum As {
    /// Something that does one thing.
    Button,
    /// One of a list of records, and whether it is the one on screen.
    Row { chosen: bool },
    /// One of the places in a bar, and whether it is the one on screen.
    Tab { chosen: bool },
}

/// Something a screen draws by hand, given a role and a name.
pub trait Spoken: Sized {
    /// Says that it is `what`, called `name`.
    fn spoken(self, what: As, name: impl Into<SharedString>) -> Self;

    /// [`Spoken::spoken`], and pressed by the pointer. What the keyboard
    /// focuses is pressed by Enter and Space too.
    fn on_press(
        self,
        what: As,
        name: impl Into<SharedString>,
        on_press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self;

    /// Keeps a press inside it from what it stands in: a menu in a row.
    fn keeps_presses(self) -> Self;
}

impl Spoken for Stateful<Div> {
    fn spoken(self, what: As, name: impl Into<SharedString>) -> Self {
        let it = self.aria_label(name);
        match what {
            As::Button => it.role(Role::Button),
            As::Row { chosen } => it.role(Role::ListItem).aria_selected(chosen),
            As::Tab { chosen } => it.role(Role::Tab).aria_selected(chosen),
        }
    }

    fn on_press(
        self,
        what: As,
        name: impl Into<SharedString>,
        on_press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        pressed(self.spoken(what, name), on_press)
    }

    fn keeps_presses(self) -> Self {
        pressed(self, |_, _, cx| cx.stop_propagation())
    }
}

/// The one place that attaches a click to what has its role and its name.
#[expect(clippy::disallowed_methods, reason = "what calls it names it first")]
pub(super) fn pressed(
    named: Stateful<Div>,
    on_press: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    named.on_click(on_press)
}

/// `child` in a box called `name`, for a control of the library's that takes
/// no name (a slider) and for several that are one thing together.
pub fn called(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    child: impl IntoElement,
) -> Stateful<Div> {
    about(div().w_full().min_w_0().child(child), id, name)
}

/// `held`, a card, a row or a section, as a group called `name`: what tells
/// its *Edit* from the next one's.
pub fn about(held: Div, id: impl Into<ElementId>, name: impl Into<SharedString>) -> Stateful<Div> {
    held.id(id).role(Role::Group).aria_label(name)
}

/// `words` as a text that is in the tree by itself, for what the library
/// gives a role and no name (a row of the search, of a menu).
pub fn row_name(words: Div, text: SharedString) -> Stateful<Div> {
    words.id(text.clone()).role(Role::Label).aria_value(text)
}

/// An option of an open select: the library's row has no name of its own,
/// so what it says has to be in the tree.
pub fn option_name(text: SharedString) -> Stateful<Div> {
    row_name(div().truncate().child(text.clone()), text)
}

/// Choices drawn in `well`, which are one thing under the label over them.
#[derive(IntoElement)]
pub(super) struct Choices {
    pub(super) id: SharedString,
    pub(super) well: Div,
}

impl RenderOnce for Choices {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        self.well
            .id((ElementId::Name(self.id), "choices"))
            .when_some(label(), |well, label| {
                well.role(Role::RadioGroup).aria_label(label)
            })
    }
}

thread_local! {
    /// The labels over what is laid out now, the nearest last.
    static LABELS: RefCell<Vec<SharedString>> = const { RefCell::new(Vec::new()) };
}

/// The label over what is laid out now.
pub(super) fn label() -> Option<SharedString> {
    LABELS.with_borrow(|labels| labels.last().cloned())
}

/// Stops a test that draws a field or a select with no name, in whatever
/// state of a screen it is: the walk of the tree sees only the showcase's.
#[cfg(test)]
#[track_caller]
pub(super) fn must_be_called(named: bool) {
    assert!(
        named,
        "a field or a select has no name: put it under its label (`kit::with_label`, a \
         `FormField`) or name it (`.called(..)`)"
    );
}

/// `child` as it is, under a label that says `name`: a field, a select or an
/// info mark in it is called by it.
pub fn with_label(name: impl Into<SharedString>, child: impl IntoElement) -> Labelled {
    Labelled {
        name: name.into(),
        child: child.into_any_element(),
    }
}

/// See [`with_label`].
pub struct Labelled {
    name: SharedString,
    child: AnyElement,
}

impl Labelled {
    fn under<R>(&mut self, inside: impl FnOnce(&mut AnyElement) -> R) -> R {
        LABELS.with_borrow_mut(|labels| labels.push(self.name.clone()));
        let laid_out = inside(&mut self.child);
        LABELS.with_borrow_mut(|labels| labels.pop());
        laid_out
    }
}

impl IntoElement for Labelled {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Labelled {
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
        (self.under(|child| child.request_layout(window, cx)), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.under(|child| child.prepaint(window, cx));
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.child.paint(window, cx);
    }
}
