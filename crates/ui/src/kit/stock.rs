//! The stock parts of the component library that size themselves by a
//! size class or by the window's rem (issue #397, what the spike #394 left
//! open): the checkbox, the tooltip, a menu's rows and the
//! progress bar, each built here at the interface style's sizes, and the
//! rem scope.
//!
//! What stays with the library, and why:
//!
//! - **Tabs** (`TabBar`) move with the tab row of #399.
//! - **Switch and slider** take no text and are sized in rem units, so
//!   they follow the interface size as they are; the theme gives them the
//!   accent.
//! - **A menu** keeps the library's own frame and shadow; only its rows
//!   are drawn here. A rem scope around a menu's trigger would shrink the
//!   trigger with it, so the kit draws the rows instead ([`menu_item`]).

use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::progress::Progress;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, AnyView, App, Bounds, Context, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Pixels, SharedString, Stateful, Window, div,
};

use super::{Checkbox, TextRoles as _, Tone, control_class, reach};
use crate::appearance::look;

/// A stock checkbox with `label`, its text at the body role.
pub fn checkbox(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
) -> Checkbox {
    Checkbox::new(id)
        .with_size(control_class())
        .with(|checkbox| checkbox.label(label.into()).checked(checked))
        .text_body()
}

/// A stock checkbox that stands by itself, called `name`: its label is drawn
/// elsewhere.
pub fn checkbox_alone(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    checked: bool,
) -> Checkbox {
    Checkbox::new(id)
        .accessibility_label(name)
        .with_size(control_class())
        .with(|checkbox| checkbox.checked(checked))
        .text_body()
}

/// The widest a tooltip's text gets, in px at 100% interface size: about
/// 70 letters a line at the caption role.
pub(super) const TIP_WIDEST: f32 = 420.;

/// What the library's frame puts on each side of a tooltip's text, in px
/// at 100%: its margin, its padding and its outline, rounded up.
const TIP_AROUND: f32 = 22.;

/// A line that says how long ago something was: the pointer on it reads
/// the exact day and time (#879).
pub fn dated(
    id: impl Into<gpui_kit::ElementId>,
    line: gpui_kit::Div,
    bardo: &bardo_app::Bardo,
    at: std::time::SystemTime,
) -> gpui_kit::Stateful<gpui_kit::Div> {
    line.id(id).tooltip(tip(bardo.exact_time(at)))
}

/// What draws a tooltip saying `text`, at the caption role: for GPUI's
/// `.tooltip(..)` on any element with an id. A tooltip is drawn at the
/// window's root, and the library's own (a stock button's `.tooltip`)
/// cannot be given a size, so every tooltip is attached through here.
/// A long one wraps between words, narrower than the window (#779).
pub fn tip(text: impl Into<SharedString>) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |window, cx| {
        #[cfg(test)]
        super::tests::note_tip(&text);
        let text = text.clone();
        let said = Tooltip::element(move |window, _| {
            // The frame's margin and padding, on both sides, stay in the
            // window with the text.
            let room = window.viewport_size().width - super::scaled_px(2. * TIP_AROUND);
            let words = div()
                .max_w(super::scaled_px(TIP_WIDEST).min(room))
                .child(text.clone());
            // The kit's test reads the room the words took.
            #[cfg(test)]
            let words = super::tests::measured("tip", words);
            words
        })
        .text_caption()
        .build(window, cx);
        let tip = cx.new(|cx| {
            let id = cx.entity_id();
            reach::tip_opened(id);
            Tip(said)
        });
        tip.into()
    }
}

/// A tooltip, until the keyboard moves to something else (#937).
struct Tip(AnyView);

impl Render for Tip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let id = cx.entity_id();
        // Laid out in the frame that closes it too, but placed in none.
        let drawn = gpui_kit::canvas(move |_, _, _| reach::tip_drawn(id), |_, (), _, _| ());
        div()
            .children(reach::tip_shows(id).then(|| self.0.clone()))
            .child(drawn.absolute())
    }
}

/// Attaches tooltips to elements that cannot carry one of the kit's (a
/// stock button): the element goes in a box that shows it.
pub trait Tipped: IntoElement + Sized {
    /// `self` with a tooltip saying `text`. The box takes its id from the
    /// text; give rows that repeat a tooltip an id each with
    /// [`Tipped::tip_as`].
    fn tip(self, text: impl Into<SharedString>) -> Stateful<gpui_kit::Div> {
        let text = text.into();
        self.tip_as(ElementId::Name(format!("tip:{text}").into()), text)
    }

    /// [`Tipped::tip`] with an id of its own.
    fn tip_as(
        self,
        id: impl Into<ElementId>,
        text: impl Into<SharedString>,
    ) -> Stateful<gpui_kit::Div> {
        div().id(id).flex_none().child(self).tooltip(tip(text))
    }

    /// A tooltip under `id` (the element's own id will do: the box
    /// derives its own from it) when there is something to say; the same
    /// box without one otherwise, so both arms are one type. For a button
    /// that says why it is held back.
    fn tip_if(
        self,
        id: impl Into<ElementId>,
        text: Option<SharedString>,
    ) -> Stateful<gpui_kit::Div> {
        let boxed = div().id((id.into(), "tip")).flex_none().child(self);
        match text {
            Some(text) => boxed.tooltip(tip(text)),
            None => boxed,
        }
    }
}

impl<E: IntoElement> Tipped for E {}

/// A row of a popup menu saying `label`, at the body role. The library
/// sizes its own label rows at 0.875 rem whatever the style, so the kit
/// draws the row; an icon, a check, what a click runs and whether it is
/// disabled are set on it as on any item.
pub fn menu_item(label: impl Into<SharedString>) -> PopupMenuItem {
    let label = label.into();
    #[cfg(feature = "qa-plant")]
    if super::plant::menu_row_gone(&label) {
        return PopupMenuItem::separator();
    }
    PopupMenuItem::element(move |window, cx| menu_label(&label, window, cx))
}

/// The widest a menu goes, in px at 100% interface size.
pub(super) const MENU_WIDEST: f32 = 600.;

/// The widest a menu's row goes: what the widest menu leaves beside its
/// padding and the check.
const MENU_ROW: f32 = MENU_WIDEST - 56.;

/// What a menu keeps of the window beside its rows' text, in px at 100%
/// interface size: its padding, the check and the window's edges.
const MENU_AROUND: f32 = 80.;

/// A menu row's text: one longer than the widest menu, or the window,
/// holds wraps rather than run past its edge. It is the theme's body text
/// whatever the menu opens from (a title's face is not its rows').
fn menu_label(label: &SharedString, window: &Window, cx: &App) -> Stateful<gpui_kit::Div> {
    let room = window.viewport_size().width - super::scaled_px(MENU_AROUND);
    let words = div()
        .max_w(super::scaled_px(MENU_ROW).min(room))
        .whitespace_normal()
        .font_family(cx.theme().font_family.clone())
        .font_weight(gpui_kit::FontWeight::NORMAL)
        .text_body()
        .child(label.clone());
    // A row the kit draws has no name of its own: it takes this one's.
    super::spoken::row_name(words, label.clone())
}

/// [`menu_item`] for a row that cannot run now: disabled, with `reason`
/// under its label at the caption's role.
pub fn menu_item_held(
    label: impl Into<SharedString>,
    reason: impl Into<SharedString>,
) -> PopupMenuItem {
    let (label, reason) = (label.into(), reason.into());
    PopupMenuItem::element(move |window, cx| {
        gpui_kit::component::v_flex()
            .child(menu_label(&label, window, cx))
            .child(menu_label(&reason, window, cx).text_caption())
    })
    .disabled(true)
}

/// A progress bar at `percent`. It shows a reached value, so it takes the
/// accent; a bar that warns (a budget nearly spent) or fails takes its
/// tone.
pub fn progress(id: impl Into<ElementId>, percent: f32, tone: Option<Tone>, cx: &App) -> Progress {
    #[cfg(feature = "qa-plant")]
    let percent = super::plant::progress(percent);
    let t = &look(cx).tokens;
    let color = match tone {
        Some(Tone::Warning) => t.warning_fill,
        Some(tone) => tone.ink(cx),
        None => t.accent,
    };
    Progress::new(id)
        .small()
        .color(color)
        .value(percent.clamp(0., 100.))
}

/// `child` drawn with `rem` px as its rem, whatever the window's is: what
/// is written in rem units under it (the library's own sizes too)
/// resolves against `rem`, and an overlay opened from inside keeps it.
/// The editor is held at 100% in one under *Interface size* (#408).
pub struct RemScope {
    rem: Pixels,
    child: AnyElement,
}

/// See [`RemScope`].
pub fn rem_scope(rem: f32, child: impl IntoElement) -> RemScope {
    RemScope {
        rem: super::fixed(rem),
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
        (): &mut (),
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
        (): &mut (),
        (): &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.with_rem_size(Some(self.rem), |window| self.child.paint(window, cx));
    }
}
