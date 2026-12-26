//! The three families a screen draws with (issue #397,
//! docs/spec/interface-styles.md, "Three families"), told apart at a
//! glance:
//!
//! - a **button** is an action, with a rank ([`button`](super::button));
//! - a **chip** is a state (*ready*, *to review*, *failed*): small, with a
//!   tone, never clickable ([`chip`]);
//! - a **fact** is something true about the item (a channel, a format, a
//!   narrator, a price): plain text with a label or an icon, no ground and
//!   no border ([`fact`]).
//!
//! The **segmented control** ([`segmented`]) shows its choice raised, and
//! a row tells what is chosen from what holds the keyboard's focus
//! ([`RowLook`]).

use std::rc::Rc;

use bardo_app::bardo_domain::ThemeFamily;
use gpui_kit::component::button::{
    Button, ButtonCustomVariant, ButtonRounded, ButtonVariants as _,
};
use gpui_kit::component::{
    Disableable as _, Icon, IconName, Selectable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{AnyElement, App, Div, FocusHandle, Hsla, SharedString, Window, div};

use super::{Asked, Rank, TextRoles as _, Tipped as _, Tone, control_class, fixed, scaled};
use crate::appearance::{Tokens, look, tokens};
use crate::parts::{Action, Fact};

/// A state: icon, short label and color on its tint, never color alone,
/// and never clickable.
pub fn chip(tone: Tone, label: impl Into<SharedString>, cx: &App) -> Div {
    chip_with(tone, tone.icon(), label, cx)
}

/// [`chip`] with an icon of its own.
pub fn chip_with(
    tone: Tone,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
    cx: &App,
) -> Div {
    let (ink, tint) = tone.colors(cx);
    let look = look(cx);
    // High contrast outlines chips so they hold without their tint.
    let outlined = look.theme.family() == ThemeFamily::HighContrast;
    // A terminal theme squares its chips; its family says so.
    let square = look.theme.family() == ThemeFamily::Terminal;
    h_flex()
        .flex_none()
        .gap_1()
        .h(scaled(20.))
        .pl(scaled(6.))
        .pr(scaled(8.))
        .map(|chip| {
            if square {
                chip.rounded(fixed(2.))
            } else {
                chip.rounded_full()
            }
        })
        .bg(tint)
        .text_color(ink)
        .text_caption()
        .font_semibold()
        .when(outlined, |chip| {
            chip.border(look.tokens.border_width).border_color(ink)
        })
        // In a column narrower than the chip, its label ends in "…"
        // rather than run past the column's edge.
        .max_w_full()
        .child(icon.into().size(scaled(12.)).text_color(ink).flex_none())
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label.into()),
        )
}

/// A fact: plain text, with its label or icon before it in the quieter
/// ink. No ground and no border, so it never reads as a button or a chip.
pub fn fact(fact: &Fact, cx: &App) -> Div {
    use gpui_kit::component::ActiveTheme as _;
    let t = &look(cx).tokens;
    h_flex()
        .flex_none()
        .max_w_full()
        .gap_1()
        .text_body()
        .text_color(t.text)
        .children(
            fact.icon
                .clone()
                .map(|icon| Icon::new(icon).size(scaled(13.)).text_color(t.text2)),
        )
        .children(fact.label.clone().map(|label| {
            div()
                .flex_none()
                .text_color(t.text2)
                .child(SharedString::from(format!("{label}:")))
        }))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .when(fact.figure, |value| {
                    value.font_family(cx.theme().mono_font_family.clone())
                })
                .child(fact.value.clone()),
        )
}

/// Facts on lines that wrap between facts, never inside one, a middle dot
/// between two facts on the same line: no line starts or ends with a dot
/// (issue #638).
pub fn facts(facts: &[Fact], cx: &App) -> super::Flow {
    let t = &look(cx).tokens;
    let text2 = t.text2;
    super::flow(
        facts
            .iter()
            .map(|one| fact(one, cx).into_any_element())
            .collect(),
        move || {
            div()
                .flex_none()
                .text_body()
                .text_color(text2)
                .child("·")
                .into_any_element()
        },
    )
}

/// Facts on one line that never wraps, a middle dot between them: a
/// toolbar's end, where the line decides beforehand what fits.
pub fn facts_line(facts: &[Fact], cx: &App) -> Div {
    let t = &look(cx).tokens;
    let mut line = h_flex().min_w_0().gap_2();
    for (ix, one) in facts.iter().enumerate() {
        if ix > 0 {
            line = line.child(div().flex_none().text_body().text_color(t.text2).child("·"));
        }
        line = line.child(fact(one, cx));
    }
    line
}

/// The room a [`labelled`] value and what ends its line keep, in px at
/// 100% interface size: about three words of a value beside a short
/// button.
const LABELLED_ROOM: f32 = 180.;

/// A label, its value and what stands at the line's end (a quiet
/// button): the value follows the label while [`LABELLED_ROOM`] is left
/// for it, and takes a line of its own under the label when a longer
/// label, a translation or a narrow column leaves less. The value always
/// wraps between words, never a few letters to a line.
pub fn labelled(
    label: impl Into<SharedString>,
    value: impl IntoElement,
    end: Option<impl IntoElement>,
) -> Div {
    h_flex()
        .w_full()
        .flex_wrap()
        .gap_x_2()
        .items_center()
        .text_caption()
        .child(
            div()
                .flex_none()
                .max_w_full()
                .font_semibold()
                .child(label.into()),
        )
        .child(
            h_flex()
                .flex_1()
                .min_w(scaled(LABELLED_ROOM))
                .gap_2()
                .items_center()
                .child(div().flex_1().min_w_0().child(value))
                .children(end.map(|end| div().flex_none().child(end))),
        )
}

/// One choice of a [`segmented`] control.
#[derive(Debug, Clone, PartialEq)]
pub struct Segment {
    pub label: SharedString,
    pub disabled: bool,
    /// Drawn in the label's place where room is short (a toolbar of one
    /// line); the label is then the segment's tooltip.
    pub icon: Option<crate::icons::Lucide>,
}

impl<T: Into<SharedString>> From<T> for Segment {
    fn from(label: T) -> Self {
        Self {
            label: label.into(),
            disabled: false,
            icon: None,
        }
    }
}

impl Segment {
    pub fn icon(mut self, icon: crate::icons::Lucide) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// A segmented control: a few choices side by side in a well, the chosen
/// one raised on it, in the strong weight and the text's own ink (never
/// the gray of something disabled). Each segment is a button, so the
/// keyboard reaches it; `on_pick` gets the index of the one clicked.
pub fn segmented<S: Into<Segment>>(
    id: impl Into<SharedString>,
    segments: impl IntoIterator<Item = S>,
    selected: Option<usize>,
    on_pick: impl Fn(&usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let id: SharedString = id.into();
    let look = look(cx);
    let t = look.tokens;
    let high_contrast = look.theme.family() == ThemeFamily::HighContrast;
    let on_pick = Rc::new(on_pick);
    // A segment is as high as a control less the well's edge and padding.
    let inset = 2. + f32::from(t.border_width);
    let height = gpui_kit::rems(t.control.0 - scaled(2. * inset).0);
    let raised = ButtonCustomVariant::new(cx)
        .color(t.raised)
        .foreground(t.text)
        .hover(t.raised)
        .active(t.raised)
        .shadow(!crate::appearance::overlay_shadow().is_empty());
    let resting = ButtonCustomVariant::new(cx)
        .foreground(t.text2)
        .hover(t.hover)
        .active(t.hover);
    // Round where the style's buttons are.
    let outer = super::control_radius(&t);
    let corner = (outer - fixed(2.)).max(fixed(0.));
    let segments: Vec<Segment> = segments.into_iter().map(Into::into).collect();
    let count = segments.len();
    let buttons = segments.into_iter().enumerate().map(|(ix, segment)| {
        let chosen = selected == Some(ix);
        let on_pick = Rc::clone(&on_pick);
        Button::new(gpui_kit::ElementId::NamedInteger(id.clone(), ix as u64))
            .with_size(control_class())
            .custom(if chosen { raised } else { resting })
            .h(height)
            .px(t.control_pad)
            .rounded(ButtonRounded::Size(corner))
            .selected(chosen)
            .disabled(segment.disabled)
            .accessibility_label(segment.label.clone())
            // High contrast tells the choice by a check too, never by its
            // ground alone.
            // A segment that is an icon has no room for it: an outline in
            // the text's ink tells the chosen one there.
            .when(chosen && high_contrast, |button| match segment.icon {
                Some(_) => button.border_2().border_color(t.text),
                None => button.icon(Icon::new(IconName::Check)),
            })
            .on_click(move |_, window, cx| on_pick(&ix, window, cx))
            .map(|button| match segment.icon {
                Some(icon) => button
                    .child(Icon::new(icon).text_color(if chosen { t.text } else { t.text2 }))
                    .tip(segment.label)
                    .into_any_element(),
                None => button
                    .child(
                        div()
                            .whitespace_nowrap()
                            .text_body()
                            .when(chosen, |label| label.font_semibold())
                            .child(segment.label),
                    )
                    .into_any_element(),
            })
            .map(|button| in_group(button, ix, count))
    });
    // Never wider than what holds it: where its segments do not fit on
    // one line they wrap to the next, each whole (#636).
    let well = h_flex()
        .flex_none()
        .max_w_full()
        .flex_wrap()
        .min_h(t.control)
        .p(fixed(2.))
        .gap(fixed(2.))
        .bg(t.sunken)
        .border(t.border_width)
        .border_color(t.border)
        .rounded(outer)
        .children(buttons);
    // The well hugs its segments whatever holds it: in a block that runs
    // the width, the holder runs it and the well does not (#643).
    h_flex().flex_none().max_w_full().child(well)
}

/// A [`segmented`] control's shorter form (#637): one button showing the
/// chosen segment's icon (named `name`, the chosen one's label, in its
/// tooltip), that opens a menu of every segment, the chosen one checked.
/// What a toolbar too short for its controls shows in the segments'
/// place.
pub fn segmented_menu<S: Into<Segment>>(
    id: impl Into<SharedString>,
    segments: impl IntoIterator<Item = S>,
    selected: Option<usize>,
    on_pick: impl Fn(&usize, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let id: SharedString = id.into();
    let segments: Vec<Segment> = segments.into_iter().map(Into::into).collect();
    let chosen = selected.and_then(|ix| segments.get(ix));
    let icon: Icon = chosen
        .and_then(|segment| segment.icon)
        .map_or_else(|| Icon::new(IconName::ChevronDown), Icon::new);
    let name = chosen.map_or_else(SharedString::default, |segment| segment.label.clone());
    let on_pick = Rc::new(on_pick);
    super::icon_button(id, icon, name, Rank::Secondary)
        .opening(move |menu, _, _| {
            segments
                .iter()
                .enumerate()
                .fold(menu, |menu, (ix, segment)| {
                    let on_pick = Rc::clone(&on_pick);
                    menu.item(
                        super::menu_item(segment.label.clone())
                            .checked(selected == Some(ix))
                            .disabled(segment.disabled)
                            .on_click(move |_, window, cx| on_pick(&ix, window, cx)),
                    )
                })
        })
        .into_any_element()
}

/// One of `count` choices of a group the keyboard drives, the `ix`-th:
/// the arrow keys move the focus to the choice before or after it and
/// stop at the group's ends, so Tab is what leaves the group
/// (docs/spec/interface-styles.md, "The Appearance button"). The choices
/// have to be tab stops one after the other, as a row of buttons is.
pub fn in_group(choice: impl IntoElement, ix: usize, count: usize) -> Div {
    div()
        .flex()
        .flex_none()
        .on_key_down(move |event: &gpui_kit::KeyDownEvent, window, cx| {
            if event.keystroke.modifiers.modified() {
                return;
            }
            match event.keystroke.key.as_str() {
                "left" | "up" if ix > 0 => window.focus_prev(cx),
                "right" | "down" if ix + 1 < count => window.focus_next(cx),
                "left" | "up" | "right" | "down" => {}
                _ => return,
            }
            cx.stop_propagation();
        })
        .child(choice)
}

/// Where a choice's name is drawn when the keyboard reaches it: over
/// popovers (100), as the library's tooltips are.
const NAME_PRIORITY: usize = 200;

/// A choice drawn by its screen (a card, a swatch) that the keyboard
/// reaches like a button: a tab stop with the focus ring, picked with
/// Enter or Space as with a click, named for screen readers and in its
/// tooltip, and says to them whether it is the `chosen` one. `content` is
/// what it shows; the caller shapes the box it returns (its corners, its
/// edge when `chosen`).
pub fn choice(
    id: impl Into<gpui_kit::ElementId>,
    name: impl Into<SharedString>,
    chosen: bool,
    content: impl IntoElement,
    on_pick: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::Stateful<Div> {
    choice_named(id, name, chosen, content, true, on_pick, window, cx)
}

/// [`choice`]; `tipped` says its name in a tooltip, which a choice that
/// shows its name whole needs not.
#[allow(clippy::too_many_arguments)]
fn choice_named(
    id: impl Into<gpui_kit::ElementId>,
    name: impl Into<SharedString>,
    chosen: bool,
    content: impl IntoElement,
    tipped: bool,
    on_pick: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::Stateful<Div> {
    let id: gpui_kit::ElementId = id.into();
    let name: SharedString = name.into();
    let focus = window
        // A handle of its own is a tab stop only if the handle says so.
        .use_keyed_state(id.clone(), cx, |_, cx| {
            cx.focus_handle().tab_index(0).tab_stop(true)
        })
        .read(cx)
        .clone();
    // A tooltip shows on hover alone: reached by the keyboard, the choice
    // says its name under itself, over whatever is there.
    let named = (focus.is_focused(window) && window.last_input_was_keyboard()).then(|| {
        gpui_kit::deferred(
            super::overlay(cx)
                .absolute()
                .top_full()
                .left_0()
                .mt_1()
                .px_2()
                .py_1()
                .whitespace_nowrap()
                .text_caption()
                .child(name.clone()),
        )
        // As a tooltip is: over a popover the choice may be in.
        .with_priority(NAME_PRIORITY)
    });
    let on_pick = Rc::new(on_pick);
    let by_key = Rc::clone(&on_pick);
    div()
        .id(id)
        .relative()
        .flex_none()
        .track_focus(&focus)
        .tab_index(0)
        .role(gpui_kit::Role::RadioButton)
        .aria_label(name.clone())
        .aria_selected(chosen)
        .cursor_pointer()
        .when(tipped, |choice| choice.tooltip(super::tip(name)))
        .on_click(move |_, window, cx| on_pick(window, cx))
        .on_key_down(move |event: &gpui_kit::KeyDownEvent, window, cx| {
            if !event.keystroke.modifiers.modified()
                && matches!(event.keystroke.key.as_str(), "enter" | "space")
            {
                by_key(window, cx);
                cx.stop_propagation();
            }
        })
        .child(content)
        .children(named)
        .child(focus_ring_while(focus, tokens().focus, true))
}

/// One of a few targets picked by name (a channel, an audience), as a
/// [`choice`]: a small box the height of a control, outlined; the chosen
/// one has the tint and the accent edge of a chosen row ([`RowLook`]),
/// and under high contrast a check and the strong weight too (#696).
/// `held` draws its name in the quieter ink and picks nothing, while a
/// run holds the choice. Put each in [`in_group`] for the arrow keys.
#[allow(clippy::too_many_arguments)]
pub fn target_choice(
    id: impl Into<gpui_kit::ElementId>,
    name: impl Into<SharedString>,
    chosen: bool,
    held: bool,
    on_pick: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::Stateful<Div> {
    let name: SharedString = name.into();
    let look = look(cx);
    let t = look.tokens;
    let row = RowLook::of(chosen, false, &t, look.theme.family());
    let content = h_flex()
        .min_h(t.control)
        .px_3()
        .items_center()
        .rounded(t.radius)
        .border(t.border_width)
        .border_color(row.edge.unwrap_or(t.frame))
        .text_body()
        .text_color(if held { t.text2 } else { t.text })
        // As a chosen row says it without color: a check, the strong
        // weight.
        .when(row.marked, |content| {
            content.gap_1().font_semibold().child(chosen_mark(cx))
        })
        .map(|content| match row.ground {
            Some(ground) => content.bg(ground),
            None if held => content,
            None => content.hover(|content| content.bg(t.hover)),
        })
        // One longer than what holds the choices takes the lines it needs.
        .child(div().min_w_0().py(fixed(2.)).child(name.clone()));
    // Its name shows whole: no tooltip to say it again.
    choice_named(
        id,
        name,
        chosen,
        content,
        false,
        move |window, cx| {
            if !held {
                on_pick(window, cx);
            }
        },
        window,
        cx,
    )
    .max_w_full()
    .rounded(t.radius)
}

/// One row of a short list of things to pick (a product), as a
/// [`choice`] the width of what holds it: its `title` on one line that
/// ends in "…" when it does not fit, `detail` under it in the quieter
/// ink, and at its end `end`, what picking it does, in the quieter ink
/// too (#698). Hovered it takes the hover ground; picked with a click,
/// Enter or Space. Put each in [`in_group`] for the arrow keys.
#[allow(clippy::too_many_arguments)]
pub fn choice_row(
    id: impl Into<gpui_kit::ElementId>,
    title: impl Into<SharedString>,
    detail: Option<SharedString>,
    end: Option<SharedString>,
    on_pick: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::Stateful<Div> {
    let title: SharedString = title.into();
    let t = look(cx).tokens;
    let content = h_flex()
        .w_full()
        .min_h(t.control)
        .px_3()
        .py_1()
        .gap_3()
        .items_center()
        .rounded(t.radius)
        .border(t.border_width)
        .border_color(t.frame)
        .hover(|content| content.bg(t.hover))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_body()
                        .text_color(t.text)
                        .child(title.clone()),
                )
                .children(detail.map(|detail| {
                    div()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_caption()
                        .text_color(t.text2)
                        .child(detail)
                })),
        )
        .children(end.map(|end| {
            div()
                .flex_none()
                .text_caption()
                .text_color(t.text2)
                .child(end)
        }));
    // The title may end in "…": the tooltip says it whole.
    choice_named(id, title, false, content, true, on_pick, window, cx)
        .w_full()
        .rounded(t.radius)
}

/// An action as its icon alone (a plus when it has none), its label in
/// the tooltip and to screen readers: what a header draws where the
/// title needs the room. An action that says why it cannot run keeps its
/// whole form, since its tooltip is the reason.
pub fn action_icon(action: &Action, cx: &App) -> AnyElement {
    if action.disabled.is_some() || action.estimate.is_some() {
        return self::action(action, cx).into_any_element();
    }
    let asked = match action.asked {
        Asked::Lead(_) if action.held => Asked::Rank(Rank::Secondary),
        asked => asked,
    };
    let on_click = action.on_click.clone();
    let button = super::icon_button(
        action.id.clone(),
        action.icon.clone().unwrap_or_else(|| IconName::Plus.into()),
        action.label.clone(),
        asked,
    )
    .disabled(action.held)
    .on_click(move |event, window, cx| on_click(event, window, cx));
    match action.anchor {
        Some(anchor) => super::anchor(anchor, button).into_any_element(),
        None => button.into_any_element(),
    }
}

/// How a row of a list or a table is drawn, by whether it is the chosen
/// one and whether it holds the keyboard's focus. The two never share a
/// treatment: what is chosen has the selection's tint and edge; focus is
/// a ring of its own, outside that edge, in the theme's focus color
/// whatever the accent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RowLook {
    /// The row's ground; `None` leaves the surface it lies on.
    pub ground: Option<Hsla>,
    /// The row's edge; `None` draws none (the room is kept).
    pub edge: Option<Hsla>,
    /// The focus ring, drawn outside the edge.
    pub ring: Option<Hsla>,
    /// Whether the row says it is chosen without color: a check, or its
    /// title in the strong weight. High contrast always does.
    pub marked: bool,
}

impl RowLook {
    pub fn of(selected: bool, focused: bool, t: &Tokens, family: ThemeFamily) -> Self {
        Self {
            ground: selected.then_some(t.selected),
            edge: selected.then_some(t.accent_edge),
            ring: focused.then_some(t.focus),
            marked: selected && family == ThemeFamily::HighContrast,
        }
    }

    /// [`RowLook::of`] under the theme on screen.
    pub fn on_screen(selected: bool, focused: bool, cx: &App) -> Self {
        let look = look(cx);
        Self::of(selected, focused, &look.tokens, look.theme.family())
    }
}

/// How far outside a row's edge its focus ring is drawn, and how wide.
const RING_GAP: f32 = 1.;
const RING_WIDTH: f32 = 2.;

/// The focus ring of the row (or card) it is a child of, which has to be
/// `relative`: 2 px in `color`, outside the row's own edge with a hair of
/// ground between, so a chosen row that holds the focus shows both. It
/// takes no room and no clicks.
pub fn focus_ring(color: Hsla) -> Div {
    let out = fixed(-(RING_GAP + RING_WIDTH));
    div()
        .absolute()
        .top(out)
        .bottom(out)
        .left(out)
        .right(out)
        .border(fixed(RING_WIDTH))
        .border_color(color)
        .rounded(tokens().radius + fixed(RING_GAP + RING_WIDTH))
}

/// [`focus_ring`] for the chosen row of a collection the keyboard drives:
/// drawn while `focus` (the collection's) holds the window's focus and
/// the keyboard was used last, so a click never leaves a ring behind. It
/// asks the window as it paints, so no screen tracks focus to show it.
///
/// `outside` is how the ring sits: outside the row's edge, or just
/// inside it for a row that fills a scrolling table from side to side,
/// where a ring outside would be cut off.
pub fn focus_ring_while(focus: FocusHandle, color: Hsla, outside: bool) -> impl IntoElement {
    let (out, radius) = if outside {
        (
            fixed(-(RING_GAP + RING_WIDTH)),
            tokens().radius + fixed(RING_GAP + RING_WIDTH),
        )
    } else {
        (fixed(0.), fixed(0.))
    };
    gpui_kit::canvas(
        |_, _, _| (),
        move |bounds, (), window, _| {
            if focus.is_focused(window) && window.last_input_was_keyboard() {
                window.paint_quad(gpui_kit::quad(
                    bounds,
                    radius,
                    gpui_kit::transparent_black(),
                    fixed(RING_WIDTH),
                    color,
                    gpui_kit::BorderStyle::default(),
                ));
            }
        },
    )
    .absolute()
    .top(out)
    .bottom(out)
    .left(out)
    .right(out)
}

/// The mark of a chosen row under high contrast: a check before its
/// title.
pub fn chosen_mark(cx: &App) -> Icon {
    Icon::new(IconName::Check)
        .size(scaled(13.))
        .text_color(look(cx).tokens.text)
        .flex_none()
}

/// [`action`] where it starts a line: a quiet one is pulled left by its
/// padding ([`super::line_start`]).
pub fn action_at_start(action: &Action, cx: &App) -> Div {
    let quiet = action.asked == Asked::Rank(Rank::Quiet);
    drawn_action(action, quiet, cx)
}

/// An action, drawn: a button of its rank, its estimate beside it in the
/// quieter ink, and why it cannot run as its tooltip while it cannot.
pub fn action(action: &Action, cx: &App) -> Div {
    drawn_action(action, false, cx)
}

fn drawn_action(action: &Action, pulled: bool, cx: &App) -> Div {
    let t = &look(cx).tokens;
    // An action that cannot run never leads the screen.
    let asked = match action.asked {
        Asked::Lead(_) if action.disabled.is_some() || action.held => Asked::Rank(Rank::Secondary),
        asked => asked,
    };
    let button = match action.icon.clone() {
        Some(icon) => super::button_with_icon(action.id.clone(), icon, action.label.clone(), asked),
        None => super::button(action.id.clone(), action.label.clone(), asked),
    };
    let on_click = action.on_click.clone();
    let button = button
        .disabled(action.disabled.is_some() || action.held)
        .on_click(move |event, window, cx| on_click(event, window, cx))
        .when(pulled, |button| button.px(scaled(super::START_PAD)));
    // Never wider than what holds it: where the estimate does not fit
    // beside the button it goes under it (#636).
    let row = h_flex()
        .flex_none()
        .max_w_full()
        .flex_wrap()
        .gap_x_2()
        .gap_y_1()
        .items_center();
    let button = match action.disabled.clone() {
        Some(reason) => button
            .tip_as((action.id.clone(), "why"), reason)
            .into_any_element(),
        None => button.into_any_element(),
    };
    // The estimate under it, if it goes there, starts where its words do.
    let button = if pulled {
        h_flex()
            .ml(-scaled(super::START_PAD))
            .child(button)
            .into_any_element()
    } else {
        button
    };
    // What a tour or a pointer lights is the button, not its estimate.
    let row = match action.anchor {
        Some(anchor) => row.child(super::anchor(anchor, button)),
        None => row.child(button),
    };
    row.children(action.estimate.clone().map(|estimate| {
        use gpui_kit::component::ActiveTheme as _;
        div()
            .flex_none()
            .text_caption()
            .text_color(t.text2)
            .font_family(cx.theme().mono_font_family.clone())
            .child(estimate)
    }))
}
