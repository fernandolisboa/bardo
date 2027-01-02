//! Shared pieces that carry the presentation rules (issue #59): tonal
//! surfaces, state as icon + label + color, explanations and provenance
//! behind a click. Colors come from the current [`look`], so every piece
//! repaints with the theme.
//!
//! The kit is also where sizes are written (issue #396, ADR-0053):
//!
//! - **Text** takes a role of the type scale, never a number: the
//!   [`TextRoles`] helpers (`text_caption`, `text_body`, `text_heading`,
//!   `text_title`, `text_display`), in regular or in GPUI's
//!   `font_semibold`, the scale's two weights.
//! - **Stock controls** are built here: [`button`], [`icon_button`],
//!   [`input`], [`select`], [`choice_button`], [`checkbox`], [`text_area`]
//!   and [`segmented`]
//!   give each the interface style's height, side padding, corners and
//!   text role at the density on screen, and [`tip`] and [`menu_item`] a
//!   tooltip and a menu's row their text role. No screen builds one or
//!   names a size class.
//! - **Three families** (issue #397): a [`button`] is an action with a
//!   [`Rank`], a [`chip`] a state with a [`Tone`], a [`fact`] plain text
//!   about the item. A button that may be the screen's primary action
//!   names its [`Lead`] instead of a rank, and the kit grants the primary
//!   rank to one button at a time ([`lead`]).
//! - **Other sizes** go through [`scaled`] (px at 100% interface size,
//!   applied in rem units, so it follows the interface size) or [`fixed`]
//!   (what stays in px by rule: a hairline, the focus ring, a picture).
//! - **Spacing** is GPUI's rem helpers on the scale's seven steps (`_1` to
//!   `_6` and `_8`); what a density moves is on the kit's [`panel`] and
//!   [`list_row`].
//!
//! `cargo xtask lint-sizes` holds the rest of the interface to it.

mod attention;
mod bars;
#[cfg(test)]
pub(crate) mod choice_tests;
mod empty;
mod families;
mod fitting;
mod flow;
mod forms;
#[cfg(test)]
pub(crate) mod gauge;
pub mod group;
#[cfg(test)]
mod group_tests;
mod held;
mod in_sight;
pub mod lead;
mod line;
mod miniature;
#[cfg(test)]
pub(crate) mod paid_drawn;
#[cfg(feature = "qa-plant")]
pub mod plant;
pub(crate) mod player;
mod press;
#[cfg(test)]
mod press_tests;
#[cfg(test)]
mod price_tests;
pub mod reach;
#[cfg(test)]
mod reach_tests;
mod refusal;
mod sections;
mod sheet;
mod sought;
mod spoken;
mod steps;
mod stock;
mod stops;
#[cfg(test)]
mod stops_tests;
mod stuck;
mod typed;

use std::rc::Rc;

pub use attention::{attention, standing, standing_in_line};
use bardo_app::bardo_domain::{Channel, ProjectColor};
use bardo_app::{Bardo, ProjectFilter, Side, Text, TextRole, TourAnchor};
pub use bardo_app::{Lead, Rank};
pub use bars::stage_mark;
#[cfg(test)]
pub(crate) use bars::stage_stops;
#[cfg(any(test, feature = "showcase"))]
pub use bars::title_on_screen;
pub use bars::{
    FactsMore, StripStage, Tabs, header_line, header_with_controls, more_menu, more_menu_in_panel,
    more_menu_inked, stage_strip, tab_row, tab_row_with, toolbar_line,
};
#[cfg(feature = "showcase")]
pub use bars::{toolbar_cut_on_screen, toolbar_cut_reset};
pub use empty::empty_state;
pub use families::{
    Above, Paid, RowLook, Segment, action, action_at_start, action_icon, action_icon_kept,
    action_icon_priced, action_kept, chip, chip_with, choice, choice_row, choice_select, choices,
    choices_in_columns, chosen_mark, count, fact, facts, facts_line, focus_ring, focus_ring_in,
    focus_ring_under, focus_ring_while, in_group, labelled, name_by_key, one_of, open_in_view,
    paid, paid_action, price_lines, segmented, segmented_menu, segmented_or_listed, target_choice,
    toggle_chip,
};
pub use fitting::{first_fitting, whole_or_none};
pub use flow::{Flow, SEPARATOR, dotted, flow, prose};
#[cfg(test)]
pub use forms::HEAD_PICTURE;
pub use forms::{
    Save, field_error, field_note, form, form_field, form_group, form_groups, form_heading,
    guide_note, has_keyboard, head_picture, holds_focus, record_bar, save_bar,
};
use gpui_kit::component::IndexPath;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::button::{ButtonCustomVariant, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::component::popover::Popover;
use gpui_kit::component::scroll::{Scrollbar, ScrollbarMode};
use gpui_kit::component::searchable_list::{
    SearchableListDelegate, SearchableListItem, SearchableVec,
};
use gpui_kit::component::select::{Select, SelectState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, Size, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    Anchor, AnyElement, App, BoxShadow, Context, Div, ElementId, Entity, Hsla, Pixels, Rems,
    ScrollHandle, SharedString, Stateful, Window, div, rems,
};
pub use held::{buttons, text_width, with_mark};
use in_sight::in_sight;
pub use lead::{Asked, Leading, Reveal, lead_if, reveal_from, reveal_settled, show_leader};
pub use line::{Piece, line, needs, whole_when_cut};
pub use miniature::{
    miniature, miniature_filling, miniature_in_shape, picture, picture_wide, stage_segments,
    stages_kept,
};
#[cfg(test)]
pub(crate) use player::tests::bars;
pub use player::{Heard, Mark, Player, PlayerAct, player, player_height};
pub use press::{Press, Ways, grouped, picture_choice, press, press_on, press_over};
#[cfg(test)]
pub(crate) use reach::tip_open;
pub use reach::{
    Button, Checkbox, LeadTo, Reached, Scrolls, answer_mark, closes_tips, follows, lead_to,
    presses_in, reached, ring_shows, show_answer, show_question, stepped,
};
pub use refusal::{
    action_to, field_answer, field_refusal, note_said, said, said_as, said_key, said_to, tip_words,
    way_action, way_out, ways_out, ways_to, words,
};
pub use sections::{
    inspector_heading, inspector_section, notice_line, state, state_in_column, unseen_eye,
};
pub use sheet::{SheetWords, reading_column, sheet, sheet_mark, sheet_state};
pub use sought::{seek, sought, stop_seeking};
pub use spoken::{As, Spoken, about, called, option_name, row_name, with_label};
pub use steps::steps;
pub use stock::{
    Tipped, checkbox, checkbox_alone, dated, menu_item, menu_item_held, progress, tip,
};
#[cfg(test)]
pub(crate) use stops::drawn_stops;
pub use stops::{
    CONTEXT as SHELL_CONTEXT, DIALOG_IN_POPOVER, IN_POPOVER, NextStop, PreviousStop, asking,
    behind, dialog, falls_back_to, init as init_stops, lies_over, on_a_control, question, tab,
};
pub use stuck::stuck;
pub(crate) use stuck::uncovered;
#[cfg(test)]
pub(crate) use tests::{named, told};
pub use typed::{LineInput, input, text_area, whole_words};

use crate::appearance::{look, medium_controls, tokens};
use crate::tour::Anchored as _;

/// A size written as px at 100% interface size and applied in rem units,
/// so it follows the interface size: a width, a height, an icon, a
/// padding off the spacing scale.
pub fn scaled(px_at_100: f32) -> Rems {
    rems(px_at_100 / bardo_app::REM)
}

/// The height of `lines` lines of caption, for a place that is as tall
/// before its text is there as with it (#1058).
pub fn caption_lines(lines: usize) -> Rems {
    /// A line's height, of its text's size: GPUI's own, where none is set.
    const LINE: f32 = 1.618_034;
    Rems(tokens().caption.0 * LINE * lines as f32)
}

/// [`scaled`] in px, for what takes no rem units (a picture's side, a
/// room kept clear of another part): the size at the interface size on
/// screen.
pub fn scaled_px(px_at_100: f32) -> Pixels {
    tokens().rem * (px_at_100 / bardo_app::REM)
}

/// A size that stays in px at every interface size, by rule: a hairline,
/// an outline, the focus ring, a corner, a shadow, a picture shown for
/// review, and the window's own size on the screen.
pub fn fixed(px: f32) -> Pixels {
    Pixels::from(px)
}

/// `child` drawn as at 100% interface size whatever the size on screen:
/// its sizes in rem units resolve against 16 px, and a menu it opens keeps
/// that. For the editor, which keeps its size (docs/spec/interface-styles.md,
/// "Interface size").
pub fn at_standard_size(child: impl IntoElement) -> impl IntoElement {
    stock::rem_scope(bardo_app::REM, child)
}

/// The component library's smallest text, in rem (its `text_xs`).
const LIBRARY_SMALL_TEXT: f32 = 0.75;

/// The rem at which the library's smallest text is drawn at the floor of
/// the type scale: the window's own, or more at an interface size under
/// 100%.
fn rem_of_the_floor(rem: f32) -> f32 {
    rem.max(bardo_app::SMALLEST_TEXT / LIBRARY_SMALL_TEXT)
}

/// `child` with the library's own small text held at the floor of the type
/// scale: a stock control that writes text at 0.75 rem (a heading in a
/// command list) is drawn in a rem scope where that is never under 11 px.
/// The same as the window from 100% up.
pub fn over_the_text_floor(child: impl IntoElement, cx: &App) -> impl IntoElement {
    let rem = f32::from(look(cx).tokens.rem);
    stock::rem_scope(rem_of_the_floor(rem), child)
}

/// Text by its role in the type scale (CONTEXT.md, "Type scale"). The
/// interface style gives each role its size; nothing outside the kit
/// writes a text size.
pub trait TextRoles: Styled + Sized {
    /// `role`'s size, and the style's titling family where it has one
    /// for the heading, the title and the display. A family set after
    /// this (the figures') still wins.
    fn text_role(self, role: TextRole) -> Self {
        let sized = self.text_size(tokens().text(role));
        match role {
            TextRole::Caption | TextRole::Body | TextRole::Reading => sized,
            TextRole::Heading | TextRole::Title | TextRole::Display => {
                match crate::appearance::titles_family() {
                    Some(family) => sized.font_family(family),
                    None => sized,
                }
            }
        }
    }

    /// Column heads, labels, counters, times, secondary lines.
    fn text_caption(self) -> Self {
        self.text_role(TextRole::Caption)
    }

    /// Everything else, the title of a list's row included.
    fn text_body(self) -> Self {
        self.text_role(TextRole::Body)
    }

    /// Titles of cards, sections and the inspector.
    fn text_heading(self) -> Self {
        self.text_role(TextRole::Heading)
    }

    /// The screen's title.
    fn text_title(self) -> Self {
        self.text_role(TextRole::Title)
    }

    /// A featured title or figure.
    fn text_display(self) -> Self {
        self.text_role(TextRole::Display)
    }

    /// A long text read and written on the page itself.
    fn text_reading(self) -> Self {
        self.text_role(TextRole::Reading)
    }
}

impl<T: Styled> TextRoles for T {}

/// The window's `root` with the size of a text that names no role: the
/// body's, so a text somebody forgot is never drawn at a size no style
/// sets. In tests it stays at the size GPUI gives a window, which no role
/// has: that is how `text_roles` finds a text with no role (#866).
pub fn text_ground(root: Div) -> Div {
    if cfg!(test) { root } else { root.text_body() }
}

/// The stock button's frame at the style's sizes: the height and side
/// padding of the density on screen and the style's corners, set through
/// `Styled`, which the button applies after its size class (#394). The
/// class still sets the icon's size and the inner gaps.
fn stock_button(id: impl Into<ElementId>, asked: impl Into<Asked>) -> Button {
    let t = tokens();
    let id = id.into();
    // A button that may lead asks the window; it is primary only while
    // its lead is the strongest on screen (issue #397).
    let rank = lead::rank(asked.into(), &id);
    #[cfg(test)]
    tests::note_rank(&id, rank);
    // A test finds any button by its id.
    #[cfg(test)]
    let named = id.to_string();
    let button = Button::new(id).with_size(control_class());
    #[cfg(test)]
    let button = button.debug_selector(|| named);
    let button = match rank {
        Rank::Primary => button.primary().leading(),
        Rank::Secondary => button,
        Rank::Quiet => button.ghost(),
        Rank::Danger => button.danger(),
    };
    button
        .h(t.control)
        .px(t.control_pad)
        .rounded(ButtonRounded::Size(control_radius(&t)))
}

/// The corners of a button, a segment or a stage of the strip: the
/// style's, or half a control's height where the style rounds them
/// fully.
pub(crate) fn control_radius(t: &crate::appearance::Tokens) -> Pixels {
    if t.round {
        t.control.to_pixels(t.rem) / 2.
    } else {
        t.radius
    }
}

fn control_class() -> Size {
    if medium_controls() {
        Size::Medium
    } else {
        Size::Small
    }
}

/// The padding of a quiet button that starts a line, in px at 100%: no
/// more than the least a card or a well keeps at its sides, so what the
/// pointer lights stays inside it.
pub const START_PAD: f32 = 8.;

/// `button`, a quiet one, where it starts a line: pulled left by its
/// padding, so its words start where the line over it does (#867). Not for
/// one that follows another control or stands at a row's end.
pub fn line_start(button: Button) -> Div {
    h_flex()
        .ml(-scaled(START_PAD))
        .child(button.px(scaled(START_PAD)))
}

/// [`line_start`] for a button that opens a menu.
pub fn menu_line_start(mut button: MenuButton) -> Div {
    button.button = button.button.px(scaled(START_PAD));
    h_flex().ml(-scaled(START_PAD)).child(button)
}

/// A frameless icon button where it starts a line: the icon itself stands
/// where the lines under it start.
pub fn icon_line_start(button: impl IntoElement) -> Div {
    let around = (tokens().control - scaled(ICON)) * 0.5;
    h_flex().ml(-around).child(button)
}

/// The side of a control's icon, in px at 100%.
const ICON: f32 = 16.;

/// [`line_start`] for a button that starts its line only while `starts`:
/// what may come before it is not there.
pub fn line_start_if(starts: bool, button: Button) -> AnyElement {
    if starts {
        line_start(button).into_any_element()
    } else {
        button.into_any_element()
    }
}

/// A stock button with `label`, at the style's sizes. The label goes in
/// as a child that carries the body role's size, with the same text as the
/// button's accessible name: a button gives its size class's text to an
/// inner element that `Styled` does not reach (#394).
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    rank: impl Into<Asked>,
) -> Button {
    let label = label.into();
    stock_button(id, rank)
        .accessibility_label(label.clone())
        .child(button_label(label))
}

/// [`button`] with an icon before its label.
pub fn button_with_icon(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
    rank: impl Into<Asked>,
) -> Button {
    let label = label.into();
    stock_button(id, rank)
        .icon(icon.into())
        .accessibility_label(label.clone())
        .child(button_label(label))
}

/// [`button_with_icon`] whose label is only part of what it is called:
/// a bar's paid action as its icon and its price (#875).
fn button_named(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: SharedString,
    name: SharedString,
    rank: impl Into<Asked>,
) -> Button {
    stock_button(id, rank)
        .icon(icon.into())
        .accessibility_label(name)
        .child(button_label(label))
}

/// [`button_with_icon`] with its name in the tooltip only, for what the
/// caller puts beside the icon (a count).
pub fn unnamed_button_with_icon(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    name: impl Into<SharedString>,
    rank: impl Into<Asked>,
) -> Button {
    stock_button(id, rank)
        .icon(icon.into())
        .accessibility_label(name.into())
}

/// [`button`] for a label a narrow card may not hold on one line (*Accept
/// the privacy policy* at 640 px): it goes no wider than what holds it,
/// and its label takes the lines it needs, whole.
pub fn long_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    rank: impl Into<Asked>,
) -> Button {
    let label = label.into();
    wrapping(stock_button(id, rank))
        .accessibility_label(label.clone())
        .child(wrapping_label(label))
}

/// [`long_button`] with an icon before its label.
pub fn long_button_with_icon(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    label: impl Into<SharedString>,
    rank: impl Into<Asked>,
) -> Button {
    let label = label.into();
    wrapping(stock_button(id, rank))
        .icon(icon.into())
        .accessibility_label(label.clone())
        .child(wrapping_label(label))
}

fn wrapping(button: Button) -> Button {
    button.h_auto().min_h(tokens().control).max_w_full()
}

fn wrapping_label(label: SharedString) -> Div {
    div()
        .min_w_0()
        .py(fixed(4.))
        .whitespace_normal()
        .text_center()
        .text_body()
        .child(label)
}

/// A stock button whose content the caller draws (a swatch beside a
/// name, a caret), at the style's sizes. `name` says what it does, to
/// screen readers; text inside takes a role like any other.
pub fn button_holding(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    rank: impl Into<Asked>,
) -> Button {
    stock_button(id, rank).accessibility_label(name)
}

fn button_label(label: SharedString) -> Div {
    let label = div()
        .min_w_0()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_body()
        .child(label);
    // The kit's test reads the text size the label resolved to from
    // inside it: nothing outside a button reaches its label.
    #[cfg(test)]
    let label = label
        .child(tests::text_probe("button.label"))
        .child(gauge::Gauge);
    label
}

/// A stock button that shows an icon alone: square, as high as a control.
/// `name` says what it does, to screen readers and in its tooltip, which
/// the kit attaches at the caption role (a stock button's own tooltip
/// takes no size).
pub fn icon_button(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    name: impl Into<SharedString>,
    rank: impl Into<Asked>,
) -> IconButton {
    let id = id.into();
    let name = name.into();
    IconButton {
        button: stock_button(id.clone(), rank)
            .px_0()
            .w(tokens().control)
            .icon(icon.into())
            .accessibility_label(name.clone()),
        id,
        name,
        says: None,
        tipped: true,
    }
}

/// The whole form of an [`icon_button`], with its name beside the icon. With
/// the same id the two are one control: the keyboard stays on it as one
/// takes the other's place.
pub fn icon_button_named(
    id: impl Into<ElementId>,
    icon: impl Into<Icon>,
    name: impl Into<SharedString>,
    rank: impl Into<Asked>,
) -> IconButton {
    let id = id.into();
    let name = name.into();
    IconButton {
        button: button(id.clone(), name.clone(), rank).icon(icon.into()),
        id,
        name,
        says: None,
        tipped: false,
    }
}

/// What [`icon_button`] builds: the button in the box that shows its
/// tooltip. It takes what a screen sets on an icon button; one that opens
/// a menu goes through [`IconButton::opening`], and any other change to
/// the button through [`IconButton::with_button`], where the box still
/// shows the tooltip.
#[derive(IntoElement)]
pub struct IconButton {
    button: Button,
    id: ElementId,
    name: SharedString,
    /// What its tooltip says, where that is more than its name.
    says: Option<SharedString>,
    tipped: bool,
}

impl IconButton {
    /// Its tooltip says `text`, which has its name in it: why it is off.
    pub fn saying(mut self, text: impl Into<SharedString>) -> Self {
        self.says = Some(text.into());
        self
    }

    /// Whether pointing at it says its name; it does unless told not to.
    pub fn tipped(mut self, tipped: bool) -> Self {
        self.tipped = tipped;
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.button = self.button.on_click(handler);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        use gpui_kit::component::Disableable as _;
        self.button = self.button.disabled(disabled);
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.button = self.button.loading(loading);
        self
    }

    /// The button as a menu's trigger: a click opens the menu `build`
    /// makes, under the button's left edge.
    pub fn opening(
        self,
        build: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
    ) -> MenuButton {
        menu_button(self.button, self.id, self.name, build)
    }

    /// The button changed by `change`.
    pub fn with_button(mut self, change: impl FnOnce(Button) -> Button) -> Self {
        self.button = change(self.button);
        self
    }
}

impl RenderOnce for IconButton {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        div()
            .id((self.id, "tip"))
            .flex_none()
            .child(self.button)
            .when(self.tipped, |button| {
                button.tooltip(tip(self.says.unwrap_or(self.name)))
            })
    }
}

/// A button that names a choice in force and opens the others in a menu:
/// drawn on a field's ground, as a [`select`] is, since both hold a value
/// (#779). The caller gives it its menu. A button whose menu holds actions
/// goes through [`menu_button`].
pub fn choice_button(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    choice_held(id, label).dropdown_caret(true)
}

/// [`choice_button`] where there is only one choice: it says what it is
/// and opens nothing.
pub fn choice_held(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    // The library keeps a button's own ground while its menu is open, as a
    // select keeps its. The corners are a field's too, where a style rounds
    // its buttons fully.
    let label = label.into();
    button(id, label.clone(), Rank::Secondary)
        .bg(tokens().field)
        .rounded(ButtonRounded::Size(tokens().radius))
        // It shows the choice alone: what is chosen by it is in its label.
        .under_label(move |choice, over| {
            choice.accessibility_label(SharedString::from(format!("{over}: {label}")))
        })
}

/// What a menu tells as it opens (`true`) and closes.
pub type OnOpen = Rc<dyn Fn(bool, &mut Window, &mut App)>;

/// What makes a menu's rows when it opens.
type BuildMenu = Box<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>;

/// `button` as the trigger of the menu `build` makes, with a tooltip
/// saying `tip`: for a button that shows its own label. `id` is the
/// button's. One that shows an icon alone goes through
/// [`IconButton::opening`].
pub fn menu_button(
    button: Button,
    id: impl Into<ElementId>,
    tip: impl Into<SharedString>,
    build: impl Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu + 'static,
) -> MenuButton {
    MenuButton {
        button,
        id: id.into(),
        tip: tip.into(),
        anchor: Anchor::TopLeft,
        // The library stops a menu at 500 px, less than its rows' text may
        // take before it wraps: a longer row ran past the menu's edge.
        build: Box::new(move |menu, window, cx| {
            build(menu.max_w(scaled_px(stock::MENU_WIDEST)), window, cx)
        }),
        on_open: None,
    }
}

/// What [`menu_button`] builds: the button, its menu and the box
/// that shows its tooltip while the menu is closed. A tooltip is drawn
/// over everything, so over an open menu it would cover its first rows
/// (#748).
#[derive(IntoElement)]
pub struct MenuButton {
    button: Button,
    id: ElementId,
    tip: SharedString,
    anchor: Anchor,
    build: BuildMenu,
    on_open: Option<OnOpen>,
}

impl MenuButton {
    /// The menu's corner that meets the button, in place of its top left.
    pub fn anchor(mut self, anchor: Anchor) -> Self {
        self.anchor = anchor;
        self
    }

    /// Tells `on_open` as the menu opens and closes: a panel the button is
    /// in stays open while the menu, which may stick out of it, is clicked.
    pub fn on_open(mut self, on_open: OnOpen) -> Self {
        self.on_open = Some(on_open);
        self
    }
}

impl RenderOnce for MenuButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        use gpui_kit::component::menu::DropdownMenu as _;
        let open = window.use_keyed_state((self.id.clone(), "menu-open"), cx, |_, _| false);
        let is_open = *open.read(cx);
        let menu = self
            .button
            .dropdown_menu_with_anchor(self.anchor, self.build)
            .on_open_change(move |now, window, cx| {
                open.update(cx, |open, cx| {
                    *open = *now;
                    cx.notify();
                });
                if let Some(on_open) = &self.on_open {
                    on_open(*now, window, cx);
                }
            });
        let said = self.id.to_string();
        div()
            .id((self.id, "tip"))
            .debug_selector(move || said)
            .flex_none()
            .child(menu)
            .when(!is_open, |boxed| boxed.tooltip(tip(self.tip)))
    }
}

/// The text the library draws in a select or a list given a size of its
/// own, as a part of that size (its `input_text_size`).
const LIBRARY_TEXT_OF_A_SIZE: f32 = 0.875;

/// A stock select over `state`, at the style's sizes. Its trigger takes
/// the body role, and so do the options it opens and the box that
/// searches them (#868): the library draws those by a size class, which
/// is 14 px in every style, unless it is given a size of its own.
pub fn select<D: SearchableListDelegate + 'static>(
    state: &Entity<SelectState<D>>,
) -> Reached<Select<D>> {
    let t = tokens();
    let select = Select::new(state)
        .with_size(Size::Size(t.body.to_pixels(t.rem) / LIBRARY_TEXT_OF_A_SIZE))
        .h(t.control)
        .px(t.control_pad)
        .text_size(t.body)
        .rounded(t.radius);
    reached(select, state).named_by_label(|select, label| select.accessibility_label(label))
}

/// A project's color (#333) as the theme on screen shows it: the values
/// are data beside the themes (`bardo_app::project_color`), the same ones
/// the accent takes when it is a project color.
pub fn project_color(color: ProjectColor) -> Hsla {
    let fill = bardo_app::project_color(color, crate::appearance::theme_on_screen()).fill;
    gpui_kit::rgb(fill.0).into()
}

/// A colour of a video's graphics (#504) as a square swatch beside where
/// it is typed: data of the video, never a colour of the interface.
/// Without one, an empty square crossed by a line: a square in the form's
/// own ground would read as that colour.
pub fn colour_swatch(colour: Option<bardo_app::bardo_domain::Rgb>, cx: &App) -> Div {
    let t = look(cx).tokens;
    div()
        .flex_none()
        .size(t.control)
        .rounded(t.radius)
        .border(t.border_width)
        .border_color(t.border_strong)
        .overflow_hidden()
        .map(|swatch| match colour {
            Some(bardo_app::bardo_domain::Rgb(r, g, b)) => {
                swatch.bg(gpui_kit::rgb(u32::from_be_bytes([0, r, g, b])))
            }
            None => swatch.child(crossed(t.border_strong, t.border_width)),
        })
}

/// A line from corner to corner over its parent.
fn crossed(colour: gpui_kit::Hsla, width: gpui_kit::Pixels) -> impl IntoElement {
    gpui_kit::canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let mut line = gpui_kit::PathBuilder::stroke(width);
            line.move_to(bounds.bottom_left());
            line.line_to(bounds.top_right());
            if let Ok(line) = line.build() {
                window.paint_path(line, colour);
            }
        },
    )
    .size_full()
}

/// [`colour_swatch`] in a line of text: a suggested colour.
pub fn colour_mark(colour: bardo_app::bardo_domain::Rgb, cx: &App) -> Div {
    colour_swatch(Some(colour), cx).size(rems(1.))
}

/// A project's color as a small round swatch.
pub fn project_swatch(color: ProjectColor, size: f32) -> Div {
    div()
        .flex_none()
        .size(scaled(size))
        .rounded_full()
        .bg(project_color(color))
}

/// A screen's channel picker (#333): the picker while the open project
/// has several channels; with one, the channel's name alone, as there is
/// nothing to pick.
pub fn channel_pick(picker: impl IntoElement, channels: &[Channel], cx: &App) -> AnyElement {
    match channels {
        [only] => div()
            .py_1()
            .text_body()
            .font_semibold()
            .text_color(look(cx).tokens.text)
            .truncate()
            .child(SharedString::from(only.details.name().to_owned()))
            .into_any_element(),
        _ => picker.into_any_element(),
    }
}

/// One choice of a project filter (Jobs, Costs).
#[derive(Clone)]
pub struct FilterChoice {
    pub value: ProjectFilter,
    title: SharedString,
}

impl SearchableListItem for FilterChoice {
    type Value = ProjectFilter;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        option_name(self.title())
    }

    fn value(&self) -> &ProjectFilter {
        &self.value
    }
}

pub type FilterSelect = Entity<SelectState<SearchableVec<FilterChoice>>>;

/// All projects, each active project by name, then work for no project.
pub fn filter_choices(bardo: &Bardo) -> Vec<FilterChoice> {
    let text = |text: Text| SharedString::from(bardo.text(text).into_owned());
    let mut projects = bardo.projects().unwrap_or_default();
    projects.retain(|project| project.is_active());
    projects.sort_by_key(|project| project.name().to_lowercase());
    std::iter::once(FilterChoice {
        value: ProjectFilter::All,
        title: text(Text::FilterAllProjects),
    })
    .chain(projects.into_iter().map(|project| FilterChoice {
        value: ProjectFilter::Project(project.id),
        title: SharedString::from(project.name().to_owned()),
    }))
    .chain(std::iter::once(FilterChoice {
        value: ProjectFilter::NoProject,
        title: text(Text::FilterNoProject),
    }))
    .collect()
}

/// A project filter's picker, on `current`.
pub fn filter_select<V: 'static>(
    choices: Vec<FilterChoice>,
    current: ProjectFilter,
    window: &mut Window,
    cx: &mut gpui_kit::Context<V>,
) -> FilterSelect {
    let selected = choices
        .iter()
        .position(|choice| choice.value == current)
        .map(IndexPath::new);
    cx.new(|cx| {
        SelectState::new(SearchableVec::new(choices), selected, window, cx).searchable(true)
    })
}

/// Lists the projects as they are now, on `current`.
pub fn refill_filter(
    select: &FilterSelect,
    choices: Vec<FilterChoice>,
    current: ProjectFilter,
    window: &mut Window,
    cx: &mut App,
) {
    select.update(cx, |select, cx| {
        select.set_items(SearchableVec::new(choices), window, cx);
        select.set_selected_value(&current, window, cx);
    });
}

/// A state's kind; picks the chip's colors. The accent is no tone: it
/// is for the screen's primary action and for what is chosen (issue
/// #397). What waits for a review or is new takes [`Tone::Info`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Success,
    Warning,
    Danger,
    /// To review, new, worth knowing.
    Info,
    /// Present but nothing to act on.
    Neutral,
}

impl Tone {
    /// (ink, tint) of the tone.
    pub(super) fn colors(self, cx: &App) -> (Hsla, Hsla) {
        let t = &look(cx).tokens;
        match self {
            Tone::Success => (t.success, t.success_bg),
            Tone::Warning => (t.warning, t.warning_bg),
            Tone::Danger => (t.danger, t.danger_bg),
            Tone::Info => (t.info, t.info_bg),
            Tone::Neutral => (t.text2, t.sunken),
        }
    }

    /// The icon a state of this tone shows by default.
    pub fn icon(self) -> IconName {
        match self {
            Tone::Success => IconName::CircleCheck,
            Tone::Warning => IconName::TriangleAlert,
            Tone::Danger => IconName::CircleX,
            Tone::Info | Tone::Neutral => IconName::Info,
        }
    }

    /// Ink only, for text that states something without a chip.
    pub fn ink(self, cx: &App) -> Hsla {
        self.colors(cx).0
    }
}

/// A message after an action (saved, failed, exported to …): icon and
/// text in the tone's ink; wraps, unlike a [`chip`].
pub fn notice(tone: Tone, text: impl Into<SharedString>, cx: &App) -> Div {
    notice_with(tone, text, None, cx)
}

/// [`notice`] with what it lists under its sentence, inside it: a notice
/// is a row, so a child added to it stands beside the sentence and takes
/// its width (#880).
pub fn notice_listing(
    tone: Tone,
    text: impl Into<SharedString>,
    lines: impl IntoIterator<Item = SharedString>,
    cx: &App,
) -> Div {
    let lines = gpui_kit::component::v_flex()
        .gap_1()
        .pt_1()
        .children(lines.into_iter().map(|line| {
            h_flex()
                .gap_2()
                .items_start()
                .text_caption()
                .child(div().flex_none().child("•"))
                .child(div().flex_1().min_w_0().child(line))
        }));
    notice_with(tone, text, Some(lines), cx)
}

fn notice_with(tone: Tone, text: impl Into<SharedString>, under: Option<Div>, cx: &App) -> Div {
    let ink = tone.ink(cx);
    h_flex()
        .min_w_0()
        // In a column that starts its children at the left, its text wraps
        // at the column's end rather than run past it (#940).
        .max_w_full()
        .gap(scaled(6.))
        .items_start()
        .text_body()
        .text_color(ink)
        .child(
            div()
                .flex_none()
                .pt(scaled(2.))
                .child(Icon::new(tone.icon()).size(scaled(14.)).text_color(ink)),
        )
        .child(div().min_w_0().child(text.into()).children(under))
}

/// A card: a panel's tone with an outline, or the raised tone with the
/// style's shadow where cards float. In a style with no panels and no
/// cards it is what it holds under a rule, on the ground.
pub fn card(cx: &App) -> Div {
    let t = &look(cx).tokens;
    if t.flat {
        return v_flex().border_t(t.border_width).border_color(t.border);
    }
    let card = v_flex()
        .bg(t.card)
        .border(t.border_width)
        .rounded(t.radius_lg);
    if t.lines {
        card.border_color(t.frame)
    } else {
        card.border_color(gpui_kit::transparent_black())
            .shadow(crate::appearance::card_shadow())
    }
}

/// What is open in place, in the list it was picked from (a scene of the
/// reading view): in a style with no panels, the wash with the panel's
/// corners, and an outline under a terminal theme, or in place of the
/// wash under a high contrast one; in the other styles, a [`card`].
pub fn opened(cx: &App) -> Div {
    let t = &look(cx).tokens;
    if !t.flat {
        return card(cx);
    }
    v_flex()
        .rounded(t.radius_lg)
        .when_some(t.wash, |open, wash| open.bg(wash))
        .when(t.open_outline, |open| {
            open.border(t.border_width).border_color(t.frame)
        })
}

/// A surface an arrangement floats over the ground (the navigation, a
/// list, the inspector) in a style of floating cards: a panel's tone,
/// the style's corners and, in a light theme, its shadow. Cards inside
/// it are a tone higher ([`card`]).
pub fn floating(cx: &App) -> Div {
    let t = &look(cx).tokens;
    v_flex()
        .bg(t.surface)
        .rounded(t.radius_lg)
        .when(t.lines, |panel| {
            // A terminal or a high contrast theme frames it instead.
            panel.border(t.border_width).border_color(t.frame)
        })
        .shadow(crate::appearance::card_shadow())
}

/// The bar that says a list of `scroll` holds more than it shows, laid
/// over the `relative` box around the list: always there while the list
/// scrolls, for where nothing else would say so. A list a few px taller
/// than its room, less than a line, hides nothing to scroll to: no bar.
pub fn scroll_mark(scroll: &ScrollHandle) -> impl IntoElement + use<> {
    let scroll = scroll.clone();
    // Asked once the list, drawn before it, knows its room in this frame.
    gpui_kit::canvas(
        move |bounds, window, cx| {
            (scroll.max_offset().y > fixed(MARKED_FROM)).then(|| {
                let bar = Scrollbar::vertical(&scroll)
                    .mode(ScrollbarMode::Always)
                    // The thumb alone: a filled track would touch the end
                    // of the longest lines.
                    .styles(|styles| {
                        let clear = gpui_kit::transparent_black();
                        styles
                            .track(|track| track.bg(clear).border_color(clear))
                            .track_hover(|track| track.bg(clear).border_color(clear))
                            .track_active(|track| track.bg(clear).border_color(clear))
                    });
                let mut layer = div()
                    .debug_selector(|| "scroll-mark".into())
                    .relative()
                    .size_full()
                    .child(bar)
                    .into_any_element();
                layer.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
                layer
            })
        },
        |_, layer, window, cx| {
            if let Some(mut layer) = layer {
                layer.paint(window, cx);
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

/// How much more than its room a list holds before [`scroll_mark`] says so.
pub const MARKED_FROM: f32 = 6.;

/// A [`card`] that pads itself and spaces what it holds by the density on
/// screen. A screen never pads a panel or spaces its rows with a helper
/// of its own: what a density moves is here and on [`list_row`].
pub fn panel(cx: &App) -> Div {
    let t = &look(cx).tokens;
    if t.flat {
        // Under its rule, in line with the text around it.
        return card(cx).py(t.panel).gap(t.panel);
    }
    card(cx).p(t.panel).gap(t.panel)
}

/// The shadow under an overlay (a menu, a popover, a dialog, a panel that
/// lies over the screen): the interface style's, from one token. Empty
/// under terminal and high contrast themes, where the overlay's outline
/// stands in for it.
pub fn overlay_shadow() -> Vec<BoxShadow> {
    crate::appearance::overlay_shadow()
}

/// An overlay: the top surface level, over everything else on screen,
/// with the style's shadow and an outline. Every overlay Bardo draws
/// itself is one, so none sets a shadow of its own.
pub fn overlay(cx: &App) -> Div {
    let t = &look(cx).tokens;
    v_flex()
        .bg(t.overlay)
        .text_color(t.text)
        .border(t.border_width)
        .border_color(t.border_strong)
        .rounded(t.radius_lg)
        .shadow(overlay_shadow())
}

/// `column`, which has no gap, with a gauge first in it in the tests: it
/// counts what the text there costs to measure ([`gauge`]).
pub(crate) fn gauged(column: Div) -> Div {
    #[cfg(test)]
    let column = column.child(gauge::Gauge);
    column
}

/// A well: read-only text or a prompt, a step below its card. What it
/// holds stands in a column, so a gap set on it shows (#867); one that
/// holds a row says so (`flex_row`).
pub fn well(cx: &App) -> Div {
    let t = &look(cx).tokens;
    v_flex()
        .bg(t.sunken)
        .border(t.border_width)
        .border_color(t.border)
        .rounded(t.radius)
        .px(scaled(10.))
        .py(scaled(6.))
        .text_body()
        .text_color(t.text)
}

/// What is set apart inside a card, where a well would be a box in a box: a
/// rule at its left, in `ink` (#969, #1021).
pub fn ruled(ink: gpui_kit::Hsla) -> Div {
    v_flex()
        .py_1()
        .pl_3()
        .border_l_2()
        .border_color(ink)
        .text_body()
}

/// What an ⓘ says it is about, which shows only the mark: the label it stands
/// beside, else the guide section it leads to.
pub struct InfoAbout {
    /// The sentence, with `{name}` where the name goes.
    pub says: SharedString,
    pub section: SharedString,
}

impl InfoAbout {
    fn names(self, mark: Button) -> Button {
        let says = move |name: &str| self.says.replace("{name}", name);
        mark.accessibility_label(says(&self.section))
            .under_label(move |mark, label| mark.accessibility_label(says(&label)))
    }
}

/// An ⓘ button whose popover holds the how-it-works or billing text, so
/// the screen keeps at most one sentence of explanation, and ends with a
/// link (the guide's "More in the guide"); a click closes the popover and
/// runs `on_more`. Every ⓘ has that link (issue #111): screens draw one
/// with `guide::info`, which names the guide section.
pub fn info_more(
    id: impl Into<ElementId>,
    about: InfoAbout,
    text: SharedString,
    more: SharedString,
    on_more: impl Fn(&mut Window, &mut App) + 'static,
) -> Popover {
    let id = id.into();
    // The kit's own small buttons (an ⓘ, a disclosure, a link in a
    // sentence) sit inside a line of text and stay at the library's
    // smallest class; their words take the caption role.
    let trigger = Button::new(id.clone())
        .ghost()
        .xsmall()
        .icon(IconName::Info);
    info_popover(id, about.names(trigger), text, more, on_more)
}

/// [`info_more`] on a surface with colors of its own (the editor, dark
/// under a light theme): the mark in `ink`, over `hover` under the mouse.
pub fn info_more_inked(
    id: impl Into<ElementId>,
    about: InfoAbout,
    (ink, hover): (Hsla, Hsla),
    text: SharedString,
    more: SharedString,
    on_more: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> Popover {
    let id = id.into();
    let trigger = Button::new(id.clone())
        .custom(
            ButtonCustomVariant::new(cx)
                .foreground(ink)
                .hover(hover)
                .active(hover),
        )
        .xsmall()
        .icon(IconName::Info);
    info_popover(id, about.names(trigger), text, more, on_more)
}

fn info_popover(
    id: ElementId,
    trigger: Button,
    text: SharedString,
    more: SharedString,
    on_more: impl Fn(&mut Window, &mut App) + 'static,
) -> Popover {
    let on_more = Rc::new(on_more);
    let (trigger, keeper) = in_sight(trigger);
    Popover::new(id).trigger(trigger).content(move |_, _, cx| {
        let popover = cx.entity();
        let on_more = Rc::clone(&on_more);
        v_flex()
            .key_context(IN_POPOVER)
            .max_w(scaled(360.))
            .gap_2()
            .text_body()
            .text_color(look(cx).tokens.text)
            .child(keeper.keeps(&popover))
            .child(text.clone())
            .child(
                h_flex().child(
                    Button::new("info-more")
                        .link()
                        .xsmall()
                        .accessibility_label(more.clone())
                        .child(div().text_caption().child(more.clone()))
                        .on_click(move |_, window, cx| {
                            popover.update(cx, |popover, cx| popover.dismiss(window, cx));
                            on_more(window, cx);
                        }),
                ),
            )
    })
}

/// A link inside a line of text ("More in the guide", "Open the
/// source"): the library's smallest class, its words at the caption's
/// role.
pub fn link(id: impl Into<ElementId>, label: impl Into<SharedString>) -> Button {
    let label = label.into();
    Button::new(id)
        .link()
        .linked()
        .xsmall()
        // A long one wraps in a narrow card.
        .max_w_full()
        .accessibility_label(label.clone())
        .child(
            div()
                .min_w_0()
                .whitespace_normal()
                .text_caption()
                .child(label),
        )
}

/// A "Details" button whose popover lists provenance: model, tokens,
/// template version.
pub fn details(id: impl Into<ElementId>, label: SharedString, lines: Vec<SharedString>) -> Popover {
    details_behind(id.into(), label, lines, |button| button)
}

/// [`details`] where it stands in a column or starts a line: its words
/// start at the edge, as those of [`line_start`] do.
pub fn details_line_start(
    id: impl Into<ElementId>,
    label: SharedString,
    lines: Vec<SharedString>,
) -> Div {
    h_flex()
        .ml(-scaled(START_PAD))
        .child(details_behind(id.into(), label, lines, |button| {
            button.px(scaled(START_PAD))
        }))
}

fn details_behind(
    id: ElementId,
    label: SharedString,
    lines: Vec<SharedString>,
    drawn: impl FnOnce(Button) -> Button,
) -> Popover {
    let (trigger, keeper) = in_sight(drawn(
        Button::new(id.clone())
            .ghost()
            .xsmall()
            .dropdown_caret(true)
            .accessibility_label(label.clone())
            .child(div().text_caption().child(label)),
    ));
    Popover::new(id).trigger(trigger).content(move |_, _, cx| {
        let t = &look(cx).tokens;
        v_flex()
            .gap_1()
            .max_w(scaled(420.))
            .text_caption()
            .text_color(t.text2)
            .debug_selector(|| "details-card".into())
            .child(keeper.keeps(&cx.entity()))
            .children(lines.iter().cloned().map(|line| div().child(line)))
    })
}

/// Why a job failed, under the notice that says what stopped: the reason,
/// which wraps where the page is narrow, with the technical detail behind
/// *Details*.
pub fn failure(
    id: impl Into<ElementId>,
    reason: SharedString,
    label: SharedString,
    detail: impl Into<SharedString>,
) -> Div {
    h_flex()
        .min_w_0()
        .gap_1()
        .child(div().min_w_0().text_caption().child(reason))
        .child(
            div()
                .flex_none()
                .child(details(id, label, vec![detail.into()])),
        )
}

/// A screen's title line.
pub fn title(text: impl Into<SharedString>) -> Div {
    div().text_title().font_semibold().child(text.into())
}

/// A section heading, with optional things beside it (a count, an ⓘ). A
/// long one takes the lines it needs, and leaves what stands beside it its
/// room: a row of marks that may not fit next to it wraps (`flex_wrap`).
pub fn section_heading(text: impl Into<SharedString>) -> Div {
    h_flex().min_w_0().gap_2().items_center().child(
        div()
            .min_w_0()
            .text_heading()
            .font_semibold()
            .child(text.into()),
    )
}

/// A row of a list of records; the selected one is tinted and edged. It
/// is at least a row high and padded by the density on screen (at
/// comfortable: 12 px on each side, 8 above and below).
pub fn list_row(id: impl Into<ElementId>, selected: bool, cx: &App) -> Stateful<Div> {
    row(id, RowLook::on_screen(selected, false, cx), cx)
}

/// [`list_row`] drawn as `look` says: what is chosen has the selection's
/// tint and edge, and the row that holds the keyboard's focus a ring of
/// its own outside that edge (issue #397).
pub fn row(id: impl Into<ElementId>, look: RowLook, cx: &App) -> Stateful<Div> {
    let t = crate::appearance::look(cx).tokens;
    v_flex()
        .id(id)
        .relative()
        .justify_center()
        .min_h(t.row)
        // A list too tall for its column scrolls: a row never gives up
        // its lines to fit, which drew one row over the next.
        .flex_shrink_0()
        .px(t.panel * 0.75)
        .py(t.panel * 0.5)
        .gap(scaled(2.))
        .rounded(t.radius)
        .cursor_pointer()
        .border(t.border_width)
        .border_color(look.edge.unwrap_or_else(gpui_kit::transparent_black))
        .map(|row| match look.ground {
            Some(ground) => row.bg(ground),
            None => row.hover(|row| row.bg(t.hover)),
        })
        .children(look.ring.map(focus_ring))
}

/// A form field: its label (with an ⓘ when it needs explaining), the
/// control, and an error or a one-line hint below.
pub fn field(
    label: SharedString,
    info: Option<Popover>,
    control: AnyElement,
    below: Option<AnyElement>,
) -> Div {
    let name = label.clone();
    v_flex()
        .gap_1()
        .child(
            h_flex()
                .gap_1()
                // A label that names a video takes the lines it needs.
                .child(
                    div()
                        .min_w_0()
                        .text_body()
                        .font_semibold()
                        .child(label)
                        .map(|label| {
                            #[cfg(test)]
                            let label = label.child(gauge::Gauge);
                            label
                        }),
                )
                .children(info.map(|info| with_label(name.clone(), info))),
        )
        .child(with_label(name, control))
        .children(below)
}

/// `element` tagged with the component a tour step points at (issue
/// #105): a screen's own control, where the arrangements tag its parts.
pub fn anchor(anchor: TourAnchor, element: impl IntoElement) -> Div {
    anchor_in(anchor, element, None)
}

/// [`anchor`] for a control inside the scroll the screen hands its arrangement
/// (`ScreenParts::scroll`): the tour scrolls it into view rather than
/// taking it for missing.
pub fn anchor_in(
    anchor: TourAnchor,
    element: impl IntoElement,
    scroll: Option<&ScrollHandle>,
) -> Div {
    div()
        .relative()
        .child(element)
        .tour_anchor(anchor, Side::Below, scroll)
}

/// A line that counts what waits for the user on a page, for the ways to
/// each to follow it.
pub fn waiting_line(line: String, cx: &App) -> Div {
    h_flex().flex_wrap().gap_2().items_center().child(
        div()
            .text_body()
            .font_semibold()
            .text_color(cx.theme().info)
            .child(SharedString::from(line)),
    )
}

/// An invisible layer over its parent, which has to be `relative`, that
/// scrolls the parent into `scroll`'s view the first frame it is drawn
/// after `pending` was set, and clears it: what opens on a click (a form
/// in place) shows itself, and the user's scrolling after that is left
/// alone (#696).
pub fn reveal_once(
    pending: Rc<std::cell::Cell<bool>>,
    scroll: Option<&ScrollHandle>,
) -> impl IntoElement {
    reveal_beside(pending, scroll, None)
}

/// [`reveal_once`], scrolling down only as far as what is drawn at `keep`
/// stays in view.
fn reveal_beside(
    pending: Rc<std::cell::Cell<bool>>,
    scroll: Option<&ScrollHandle>,
    keep: Option<KeptInView>,
) -> impl IntoElement {
    let scroll = scroll.cloned();
    gpui_kit::canvas(
        move |bounds, window, _| {
            if pending.replace(false)
                && let Some(scroll) = &scroll
            {
                let from = scroll.offset();
                if !crate::tour::scroll_into_view(uncovered(bounds), scroll) {
                    return;
                }
                if let Some(keep) = keep.as_ref().and_then(|keep| keep.get()) {
                    let most = (scroll.bounds().top() - keep.top()).min(Pixels::ZERO);
                    let to = scroll.offset();
                    scroll.set_offset(gpui_kit::point(to.x, to.y.max(from.y + most)));
                }
                // A refresh asked for while a frame is drawn is dropped.
                window.on_next_frame(|window, _| window.refresh());
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// The one of a list that something elsewhere led to: drawn as chosen, and
/// scrolled into view the first frame it is drawn.
pub struct Picked<T> {
    thing: T,
    pending: Rc<std::cell::Cell<bool>>,
    scroll: ScrollHandle,
    keep: Option<KeptInView>,
}

/// Where something that has to stay in view is drawn.
type KeptInView = Rc<std::cell::Cell<Option<gpui_kit::Bounds<Pixels>>>>;

impl<T: PartialEq> Picked<T> {
    pub fn new(thing: T, scroll: ScrollHandle) -> Self {
        Self {
            thing,
            pending: Rc::new(std::cell::Cell::new(true)),
            scroll,
            keep: None,
        }
    }

    /// Scrolls to it only as far as what is drawn at `keep` stays in view.
    pub fn keeping(mut self, keep: KeptInView) -> Self {
        self.keep = Some(keep);
        self
    }

    /// Whether `thing` is the one.
    pub fn is(&self, thing: &T) -> bool {
        self.thing == *thing
    }

    /// The layer over `thing` (see [`reveal_once`]) when it is the one.
    pub fn reveal(&self, thing: &T) -> Option<AnyElement> {
        self.is(thing).then(|| {
            let pending = Rc::clone(&self.pending);
            reveal_beside(pending, Some(&self.scroll), self.keep.clone()).into_any_element()
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    //! Draws each stock control the kit builds and reads the height and
    //! the text size it came out with (issue #396): a new pin of the
    //! component library that changes how a control takes its size fails
    //! here, not on a screenshot.

    use std::cell::RefCell;
    use std::collections::BTreeMap;

    use bardo_app::bardo_domain::{Density, ThemeFamily, UiStyle, UiTheme, UiThemePreference};
    use gpui_kit::{Bounds, Context, Render, TestAppContext, canvas};

    use gpui_kit::component::input::InputState;

    use super::stock::TIP_WIDEST;
    use super::*;
    use crate::appearance;

    thread_local! {
        /// What each probe measured in the last frame, by name.
        static SHEET: RefCell<BTreeMap<String, f32>> = const { RefCell::new(BTreeMap::new()) };
        /// The rank each button was last built with, by its id.
        static RANKS: RefCell<BTreeMap<String, Rank>> = const { RefCell::new(BTreeMap::new()) };
        /// The titles over the forms built, in order.
        static TITLES: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        /// What each tooltip shown so far said, in order.
        static TIPS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        /// What [`name_by_key`] last said.
        static NAMED: RefCell<Option<String>> = const { RefCell::new(None) };
        /// Each form group built, by its name, with how many links to the
        /// guide it and its fields draw.
        static GROUPS: RefCell<Vec<(String, usize)>> = const { RefCell::new(Vec::new()) };
        static SEEKABLE: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    }

    /// Notes a tooltip as it comes on screen.
    pub(super) fn note_tip(text: &str) {
        TIPS.with_borrow_mut(|tips| tips.push(text.to_owned()));
    }

    /// Notes the name an item says while the keyboard is on it.
    pub(super) fn note_named(text: &str) {
        NAMED.with_borrow_mut(|named| named.replace(text.to_owned()));
    }

    /// A frame starts: none is said in it yet.
    pub(super) fn forget_named() {
        NAMED.take();
    }

    /// The name said that way in the frame drawn last.
    pub(crate) fn named() -> Option<String> {
        NAMED.with_borrow(Clone::clone)
    }

    /// The tooltips that came on screen since it was last asked.
    pub(crate) fn told() -> Vec<String> {
        TIPS.take()
    }

    /// Notes the title over a form as it is built.
    pub(super) fn note_title(title: &SharedString) {
        TITLES.with_borrow_mut(|titles| titles.push(title.to_string()));
    }

    /// The titles over the forms built since the last call.
    pub(crate) fn take_titles() -> Vec<String> {
        TITLES.with_borrow_mut(std::mem::take)
    }

    /// Notes a form's group as it is built.
    pub(super) fn note_group(group: &crate::parts::FormGroup) {
        let hints = group.fields.iter().filter_map(|field| field.hint.as_ref());
        let links = hints
            .chain(&group.note)
            .filter(|hint| hint.shown && hint.more.is_some())
            .count()
            + usize::from(group.more.is_some());
        let name = group
            .name
            .as_ref()
            .map_or_else(String::new, ToString::to_string);
        GROUPS.with_borrow_mut(|groups| groups.push((name, links)));
    }

    /// The form groups built since the last call.
    pub(crate) fn take_groups() -> Vec<(String, usize)> {
        GROUPS.with_borrow_mut(std::mem::take)
    }

    /// Notes a name a search can lead to, as it is drawn.
    pub(super) fn note_seekable(name: Option<&SharedString>) {
        if let Some(name) = name {
            SEEKABLE.with_borrow_mut(|names| names.push(name.to_string()));
        }
    }

    /// The names drawn since the last call that a search can lead to.
    pub(crate) fn take_seekable() -> Vec<String> {
        SEEKABLE.with_borrow_mut(std::mem::take)
    }

    /// Notes the rank a button was built with.
    pub(super) fn note_rank(id: &ElementId, rank: Rank) {
        RANKS.with_borrow_mut(|ranks| {
            ranks.insert(id.to_string(), rank);
        });
    }

    fn rank_of(id: &str) -> Rank {
        RANKS.with_borrow(|ranks| {
            *ranks
                .get(id)
                .unwrap_or_else(|| panic!("no button {id}: {ranks:?}"))
        })
    }

    fn note(key: &str, value: f32) {
        SHEET.with_borrow_mut(|sheet| {
            sheet.insert(key.to_owned(), value);
        });
    }

    pub(super) fn read(key: &str) -> f32 {
        SHEET.with_borrow(|sheet| {
            *sheet
                .get(key)
                .unwrap_or_else(|| panic!("nothing measured {key}: {sheet:?}"))
        })
    }

    /// An element that takes no room and notes the text size it inherits:
    /// placed where a control draws its text, it tells that text's size.
    pub(super) fn text_probe(key: &'static str) -> impl IntoElement {
        canvas(
            move |_, window: &mut Window, _| {
                let size = window.text_style().font_size.to_pixels(window.rem_size());
                note(key, f32::from(size));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
    }

    /// `element`, with the height it was drawn at noted under `key`.
    pub(super) fn measured(key: &'static str, element: impl IntoElement) -> Div {
        div().flex_none().relative().child(element).child(
            canvas(
                move |bounds: Bounds<Pixels>, _, _| {
                    note(key, f32::from(bounds.size.height));
                    note(&format!("{key}.top"), f32::from(bounds.top()));
                    note(&format!("{key}.left"), f32::from(bounds.left()));
                    note(&format!("{key}.right"), f32::from(bounds.right()));
                },
                |_, _, _, _| {},
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
    }

    /// A select's choice that notes the text size of the trigger.
    #[derive(Clone)]
    struct Choice(SharedString);

    impl SearchableListItem for Choice {
        type Value = SharedString;

        fn title(&self) -> SharedString {
            self.0.clone()
        }

        fn display_title(&self) -> Option<AnyElement> {
            Some(
                div()
                    .child(self.0.clone())
                    .child(text_probe("select.text"))
                    .into_any_element(),
            )
        }

        fn value(&self) -> &SharedString {
            &self.0
        }
    }

    struct Controls {
        input: Entity<InputState>,
        area: Entity<gpui_kit::component::input::TextareaState>,
        select: Entity<SelectState<SearchableVec<Choice>>>,
    }

    impl Render for Controls {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let ranks = [
                ("button.primary", Rank::Primary),
                ("button.secondary", Rank::Secondary),
                ("button.quiet", Rank::Quiet),
                ("button.danger", Rank::Danger),
            ];
            h_flex()
                .items_start()
                .flex_wrap()
                .gap_2()
                .children(
                    ranks
                        .into_iter()
                        .map(|(key, rank)| measured(key, button(key, "Draw the scenes", rank))),
                )
                .child(measured(
                    "button.with-icon",
                    button_with_icon("with-icon", IconName::Plus, "New video", Rank::Secondary),
                ))
                .child(measured(
                    "button.icon",
                    icon_button("icon", IconName::Close, "Close", Rank::Quiet),
                ))
                .child(measured(
                    "button.holding",
                    button_holding("holding", "Projects", Rank::Quiet)
                        .child(div().text_body().child("Bardo")),
                ))
                .child(measured(
                    "input",
                    div().w(scaled(240.)).child(
                        input(&self.input)
                            .called("Name")
                            .prefix(text_probe("input.text")),
                    ),
                ))
                .child(measured(
                    "select",
                    div()
                        .w(scaled(200.))
                        .child(with_label("Language", select(&self.select))),
                ))
                .child(measured(
                    "choice-button",
                    choice_button("choice", "Kling 4.0"),
                ))
                .child(measured(
                    "segmented",
                    segmented("view", ["Table", "Gallery"], Some(0), |_, _, _| {}, cx),
                ))
                .child(measured("chip", chip(Tone::Info, "To review", cx)))
                .child(fact(
                    &crate::parts::Fact::labeled("Narrator", "Archivist").icon(IconName::User),
                    cx,
                ))
                // Under a scope the roles resolve against its rem.
                .child(stock::rem_scope(
                    32.,
                    div().text_body().child(text_probe("scoped.text")),
                ))
                .child(measured(
                    "text-area",
                    div()
                        .w(scaled(240.))
                        .child(text_area(&self.area).called("Text")),
                ))
        }
    }

    thread_local! {
        /// Whether the form of [`Leads`] is open, with its *Save*.
        static FORM_OPEN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    /// A screen with a create action, two next steps and, while its form
    /// is open, a decision.
    struct Screen;

    impl Render for Screen {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            lead::begin_test_frame();
            let step = crate::parts::Action::new(
                "step",
                "Draw the scenes",
                Lead::NextStep,
                std::rc::Rc::new(|_, _, _| {}),
            )
            .icon(IconName::Play);
            let held = crate::parts::Action::new(
                "held",
                "Animate the scenes",
                Lead::Decision,
                std::rc::Rc::new(|_, _, _| {}),
            )
            .disabled(Some("The scenes are out of date.".into()));
            h_flex()
                .child(button("create", "New video", Lead::Create))
                .child(action(&step, cx))
                .child(button("step-2", "Draw again", Lead::NextStep))
                .child(action(&held, cx))
                .children(
                    FORM_OPEN
                        .get()
                        .then(|| button("save", "Save", Lead::Decision)),
                )
                .child(button("quiet", "Open video", Rank::Quiet))
        }
    }

    pub(crate) fn init(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            appearance::init(
                UiStyle::Bancada,
                appearance::Choices::themed(UiThemePreference::fixed(UiTheme::Paper)),
                cx,
            );
        });
    }

    /// Issue #404: a choice repaints with what it chose and nothing
    /// else; a theme that brings its own accent keeps it, and the choice
    /// waits for the other themes.
    #[gpui_kit::test]
    fn the_appearance_choices_show_at_once(cx: &mut TestAppContext) {
        use bardo_app::bardo_domain::{Accent, ModeChoice, ThemeMode};
        init(cx);
        cx.update(|cx| {
            let paper = appearance::Choices::themed(UiThemePreference::fixed(UiTheme::Paper));
            let own = tokens().accent;
            let control = tokens().control;
            // A color of the eight stands in for the theme's accent.
            let violet = appearance::Choices {
                accent: Accent::Color(ProjectColor::Violet),
                ..paper
            };
            appearance::apply(violet, ThemeMode::Light, cx);
            assert_ne!(tokens().accent, own);
            assert_eq!(tokens().control, control, "the accent moves no size");
            // The open project's color, and the theme's own with none open.
            let project = appearance::Choices {
                accent: Accent::Project,
                project: Some(ProjectColor::Violet),
                ..paper
            };
            let colored = tokens().accent;
            appearance::apply(project, ThemeMode::Light, cx);
            assert_eq!(tokens().accent, colored);
            appearance::apply(
                appearance::Choices {
                    project: None,
                    ..project
                },
                ThemeMode::Light,
                cx,
            );
            assert_eq!(tokens().accent, own);
            // The density moves the controls and keeps the accent.
            appearance::apply(
                appearance::Choices {
                    density: Density::Compact,
                    ..violet
                },
                ThemeMode::Light,
                cx,
            );
            assert!(tokens().control.0 < control.0);
            assert_eq!(tokens().accent, colored);
            // The mode picks which of the two themes shows.
            let both = appearance::Choices {
                theme: UiThemePreference::follow_system(UiTheme::Paper, UiTheme::Graphite),
                ..paper
            };
            appearance::apply(both, ThemeMode::Dark, cx);
            assert_eq!(look(cx).theme, UiTheme::Graphite);
            appearance::apply(
                appearance::Choices {
                    theme: both.theme.with_mode(ModeChoice::Light),
                    ..both
                },
                ThemeMode::Dark,
                cx,
            );
            assert_eq!(look(cx).theme, UiTheme::Paper);
            // A high contrast theme keeps its own accent.
            let high = appearance::Choices {
                theme: UiThemePreference::fixed(UiTheme::HighContrastDark),
                ..paper
            };
            appearance::apply(high, ThemeMode::Dark, cx);
            let its_own = tokens().accent;
            appearance::apply(
                appearance::Choices {
                    accent: Accent::Color(ProjectColor::Violet),
                    ..high
                },
                ThemeMode::Dark,
                cx,
            );
            assert_eq!(tokens().accent, its_own);
        });
    }

    /// Issue #408: the interface size is the window's rem, a size above
    /// 100% gives way in a window too small for it while the choice
    /// stays, and the library's small text is held at the floor.
    #[gpui_kit::test]
    fn the_interface_size_is_the_rem_and_gives_way_in_a_small_window(cx: &mut TestAppContext) {
        use bardo_app::bardo_domain::{InterfaceSize, ThemeMode};
        init(cx);
        cx.update(|cx| {
            let paper = appearance::Choices::themed(UiThemePreference::fixed(UiTheme::Paper));
            let control = tokens().control;
            assert_eq!(f32::from(tokens().rem), 16.);
            let largest = appearance::Choices {
                size: InterfaceSize::Largest,
                ..paper
            };
            appearance::apply_in(largest, ThemeMode::Light, (1260., 780.), cx);
            assert_eq!(f32::from(tokens().rem), 20.);
            assert_eq!(tokens().control, control, "a size in rem units is the same");
            assert_eq!(scaled_px(100.), gpui_kit::px(125.));
            assert_eq!(appearance::measure(gpui_kit::px(1000.)), 800.);
            // 110% is the largest a window of 720 × 620 has room for.
            appearance::apply_in(largest, ThemeMode::Light, (720., 620.), cx);
            assert_eq!(f32::from(tokens().rem), 17.6);
            assert_eq!(look(cx).size, InterfaceSize::Largest);
            assert_eq!(look(cx).size_shown, InterfaceSize::Larger);
            // The smallest window shows 100%, and the size comes back.
            appearance::apply_in(largest, ThemeMode::Light, (640., 600.), cx);
            assert_eq!(f32::from(tokens().rem), 16.);
            appearance::apply_in(largest, ThemeMode::Light, (800., 700.), cx);
            assert_eq!(look(cx).size_shown, InterfaceSize::Largest);
            // 90% shows in any window.
            let smaller = appearance::Choices {
                size: InterfaceSize::Smaller,
                ..paper
            };
            appearance::apply_in(smaller, ThemeMode::Light, (640., 600.), cx);
            assert!((f32::from(tokens().rem) - 14.4).abs() < 1e-4);
        });
        // The library's 0.75 rem is 10.8 px at 90%: its scope's rem gives 11.
        assert!((rem_of_the_floor(14.4) * LIBRARY_SMALL_TEXT - 11.).abs() < 1e-4);
        for rem in [16., 17.6, 20.] {
            assert_eq!(rem_of_the_floor(rem), rem);
        }
    }

    /// A well with a gap, over a quiet button that starts a line and an
    /// action that does.
    struct Edges;

    impl Render for Edges {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let quiet = |id: &'static str, inside: &'static str| {
                button_holding(id, "Continue", Rank::Quiet).child(measured(inside, "Continue"))
            };
            v_flex()
                .items_start()
                .pl(scaled(40.))
                .child(
                    well(cx)
                        .gap_2()
                        .child(measured("well.first", "A field"))
                        .child(measured("well.second", "A button")),
                )
                .child(measured("words", "A paragraph"))
                .child(line_start(quiet("starts", "starts.words")))
                .child(line_start_if(false, quiet("follows", "follows.words")))
        }
    }

    /// Issue #867: a gap set on a well shows, and a quiet button that
    /// starts a line has its words where the lines over it start.
    #[gpui_kit::test]
    fn a_well_keeps_its_gap_and_a_quiet_button_starts_its_line(cx: &mut TestAppContext) {
        init(cx);
        let (_, cx) = cx.add_window_view(|_, _| Edges);
        for style in UiStyle::ALL {
            for density in Density::ALL {
                cx.update(|window, cx| {
                    appearance::restyle(*style, cx);
                    appearance::set_density(density, cx);
                    window.draw(cx).clear(cx);
                });
                let said = format!("{style:?}, {density:?}");
                let first = read("well.first.top") + read("well.first");
                assert_eq!(read("well.second.top") - first, 8., "{said}");
                assert_eq!(read("words.left"), 40., "{said}");
                assert_eq!(read("starts.words.left"), 40., "{said}");
                let pad = f32::from(tokens().control_pad.to_pixels(tokens().rem));
                assert_eq!(read("follows.words.left"), 40. + pad, "{said}");
            }
        }
    }

    #[gpui_kit::test]
    fn one_button_is_primary_however_many_ask(cx: &mut TestAppContext) {
        init(cx);
        lead::reset();
        FORM_OPEN.set(false);
        let (_, cx) = cx.add_window_view(|_, _| Screen);
        let primaries = |ids: &[&str]| {
            ids.iter()
                .filter(|id| rank_of(id) == Rank::Primary)
                .map(|id| (*id).to_owned())
                .collect::<Vec<_>>()
        };
        let all = ["create", "step", "step-2", "held", "save", "quiet"];
        let draw = |cx: &mut gpui_kit::VisualTestContext| {
            // A change of who leads takes a frame to settle.
            for _ in 0..2 {
                cx.update(|window, cx| window.draw(cx).clear(cx));
            }
        };
        draw(cx);
        // The stage's next step leads over the create action; the second
        // step and the action that cannot run stay ordinary.
        assert_eq!(primaries(&all[..4]), ["step"]);
        assert_eq!(rank_of("create"), Rank::Secondary);
        assert_eq!(rank_of("step-2"), Rank::Secondary);
        assert_eq!(rank_of("held"), Rank::Secondary);
        assert_eq!(rank_of("quiet"), Rank::Quiet);
        // The walk reports who leads and how many more asked for it.
        assert_eq!(lead::on_screen(), (Some(Lead::NextStep), 1));

        // A form opens: its Save is the pending decision, and leads.
        FORM_OPEN.set(true);
        draw(cx);
        assert_eq!(primaries(&all), ["save"]);

        // It closes: the step leads again.
        FORM_OPEN.set(false);
        RANKS.with_borrow_mut(|ranks| ranks.remove("save"));
        draw(cx);
        assert_eq!(primaries(&all[..4]), ["step"]);
    }

    #[gpui_kit::test]
    fn a_focused_and_a_chosen_row_differ_in_every_theme(cx: &mut TestAppContext) {
        init(cx);
        cx.update(|cx| {
            for theme in UiTheme::ALL {
                appearance::show(theme, cx);
                let plain = RowLook::on_screen(false, false, cx);
                let chosen = RowLook::on_screen(true, false, cx);
                let focused = RowLook::on_screen(false, true, cx);
                let both = RowLook::on_screen(true, true, cx);
                // What is chosen has a tint and an edge and no ring;
                // focus is the ring alone; a chosen row in focus has both.
                assert!(chosen.ground.is_some() && chosen.edge.is_some(), "{theme}");
                assert_eq!(chosen.ring, None, "{theme}");
                assert_eq!((focused.ground, focused.edge), (None, None), "{theme}");
                assert!(focused.ring.is_some(), "{theme}");
                assert_eq!((both.ground, both.edge), (chosen.ground, chosen.edge));
                assert_eq!(both.ring, focused.ring, "{theme}");
                for (a, b) in [
                    (plain, chosen),
                    (plain, focused),
                    (chosen, focused),
                    (chosen, both),
                ] {
                    assert_ne!(a, b, "{theme}");
                }
                // The ring is never the chosen row's own tint.
                assert_ne!(focused.ring, chosen.ground, "{theme}");
                // High contrast says what is chosen without color too.
                let high_contrast = theme.family() == ThemeFamily::HighContrast;
                assert_eq!(chosen.marked, high_contrast, "{theme}");
                assert!(!focused.marked, "{theme}");
            }
        });
    }

    /// The sources of the screens, by path: every file of the crate but
    /// the kit's, and the editor's, which is not a screen of the styles.
    fn screens() -> Vec<(String, String)> {
        fn visit(dir: &std::path::Path, found: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    visit(&path, found);
                    continue;
                }
                let name = path.to_string_lossy().replace('\\', "/");
                if !name.contains("/src/kit") && !name.contains("/src/editor") {
                    found.push((name, std::fs::read_to_string(&path).unwrap()));
                }
            }
        }
        let mut found = Vec::new();
        visit(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        found
    }

    /// One call of a builder's chain: its line, and its text on one line.
    type Call = (usize, String);

    /// The chain the call at `at` belongs to, as rustfmt lays it out: every
    /// call at that line's indentation, up to a line further out.
    fn chain(lines: &[&str], at: usize) -> Vec<Call> {
        let indent = |line: &str| line.len() - line.trim_start().len();
        let depth = indent(lines[at]);
        let outside = |line: &&str| !line.trim().is_empty() && indent(line) < depth;
        let start = lines[..at].iter().rposition(&outside);
        let mut calls: Vec<Call> = Vec::new();
        for (number, line) in lines.iter().enumerate().skip(start.map_or(0, |at| at + 1)) {
            if outside(line) {
                break;
            }
            let own = indent(line) == depth && line.trim().starts_with('.');
            if own {
                calls.push((number + 1, line.trim().to_owned()));
            } else if let Some((_, call)) = calls.last_mut() {
                call.push_str(line.trim());
            }
        }
        calls
    }

    /// The lines of `source` where a row that wraps holds a text that
    /// cannot shrink: a bare text, or a `div()` with nothing but type on
    /// it.
    fn stiff_texts(source: &str) -> Vec<usize> {
        let stiff = |call: &str| {
            let mut inner = call.strip_prefix(".child(").unwrap_or_default();
            if let Some(mut styled) = inner.strip_prefix("div()") {
                while styled.starts_with(".text_") || styled.starts_with(".font_") {
                    styled = styled.split_once(')').map_or("", |(_, rest)| rest);
                }
                inner = styled.strip_prefix(".child(").unwrap_or_default();
            }
            [
                "tr(",
                "text)",
                "text.",
                "SharedString",
                "bardo.text",
                "format!",
            ]
            .iter()
            .any(|text| inner.starts_with(text))
        };
        let lines: Vec<&str> = source.lines().collect();
        let mut found: Vec<usize> = (0..lines.len())
            .filter(|at| lines[*at].trim() == ".flex_wrap()")
            .flat_map(|at| chain(&lines, at))
            .filter(|(_, call)| stiff(call))
            .map(|(line, _)| line)
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// The lines of `source` where a row that does not wrap holds two of
    /// the kit's buttons or more.
    fn stiff_buttons(source: &str) -> Vec<usize> {
        let lines: Vec<&str> = source.lines().collect();
        (1..lines.len())
            .filter(|at| lines[at - 1].trim().ends_with("h_flex()"))
            .filter(|at| {
                let calls = chain(&lines, *at);
                let wraps = calls.iter().any(|(_, call)| call == ".flex_wrap()");
                let buttons = calls.iter().filter(|(_, call)| {
                    let child = call.starts_with(".child(") || call.starts_with(".when");
                    child && (call.contains("kit::button") || call.contains("kit::long_button"))
                });
                !wraps && buttons.count() > 1
            })
            .collect()
    }

    /// Issue #849: in a narrow window, a text on a row that wraps runs past
    /// the edge unless it may be narrower than its one line, and so do
    /// buttons on a row that does not wrap.
    #[test]
    fn no_row_is_stiff_in_a_narrow_window() {
        let row = |child: &str| format!("h_flex()\n    .flex_wrap()\n    {child}\n");
        for stiff in [
            ".child(tr(bardo, Text::Name))",
            ".child(div().text_body().child(tr(bardo, Text::Name)))",
            ".child(\n        div()\n            .text_caption()\n            .child(text),\n    )",
        ] {
            assert_eq!(stiff_texts(&row(stiff)), [3], "{stiff}");
        }
        let shrinks = ".child(div().min_w_0().child(tr(bardo, Text::Name)))";
        assert!(stiff_texts(&row(shrinks)).is_empty());

        let buttons = |wrap: &str| {
            format!(
                "h_flex()\n    .gap_2(){wrap}\n    .child(kit::button(\"a\", a))\n    .child(\n        \
                 kit::button(\"b\", b)\n            .on_click(b),\n    )\n"
            )
        };
        assert_eq!(stiff_buttons(&buttons("")), [1]);
        assert!(stiff_buttons(&buttons("\n    .flex_wrap()")).is_empty());

        let everywhere = |stiff: fn(&str) -> Vec<usize>| -> Vec<String> {
            screens()
                .iter()
                .flat_map(|(name, source)| {
                    stiff(source)
                        .into_iter()
                        .map(move |line| format!("{name}:{line}"))
                })
                .collect()
        };
        let texts = everywhere(stiff_texts);
        assert!(
            texts.is_empty(),
            "give these texts `.min_w_0()`, or a narrow window cuts them: {texts:#?}"
        );
        let buttons = everywhere(stiff_buttons);
        assert!(
            buttons.is_empty(),
            "put these buttons in `kit::buttons()`, or a narrow window cuts them: {buttons:#?}"
        );
    }

    /// Issue #397: a screen asks for a lead, never for the primary rank,
    /// so no screen can show two primary buttons.
    #[test]
    fn no_screen_names_the_primary_rank() {
        let mut found = Vec::new();
        for (name, source) in screens() {
            for (number, line) in source.lines().enumerate() {
                let button = line.trim_start().starts_with(".primary()");
                if line.contains("Rank::Primary") || button {
                    found.push(format!("{name}:{}", number + 1));
                }
            }
        }
        assert!(found.is_empty(), "the primary rank is named in {found:?}");
    }

    #[gpui_kit::test]
    fn stock_controls_take_the_styles_height_and_text_role(cx: &mut TestAppContext) {
        init(cx);
        lead::reset();
        let (_, cx) = cx.add_window_view(|window, cx| Controls {
            area: cx.new(|cx| gpui_kit::component::input::TextareaState::new(window, cx)),
            input: cx.new(|cx| InputState::new(window, cx).default_value("A rainy night")),
            select: cx.new(|cx| {
                let choices = ["Portuguese (Brazil)", "English (United States)"]
                    .map(|title| Choice(title.into()))
                    .to_vec();
                SelectState::new(
                    SearchableVec::new(choices),
                    Some(IndexPath::new(0)),
                    window,
                    cx,
                )
            }),
        });
        let controls = [
            "button.primary",
            "button.secondary",
            "button.quiet",
            "button.danger",
            "button.with-icon",
            "button.icon",
            "button.holding",
            "input",
            "select",
            "choice-button",
            "segmented",
        ];
        for (density, height) in Density::ALL.into_iter().zip([24., 28., 32.]) {
            SHEET.with_borrow_mut(BTreeMap::clear);
            cx.update(|window, cx| {
                appearance::set_density(density, cx);
                window.draw(cx).clear(cx);
            });
            for control in controls {
                assert_eq!(read(control), height, "{control} at {density}");
            }
            // A density never moves a text size: Bancada's body, 13 px.
            for text in ["button.label", "input.text", "select.text"] {
                assert_eq!(read(text), 13., "{text} at {density}");
            }
            assert_eq!(read("scoped.text"), 26., "at {density}");
            // A chip is a state, not a control: no density moves it.
            assert_eq!(read("chip"), 20., "chip at {density}");
        }
    }

    /// A screen with one *more* menu, at its top left.
    struct WithMenu;

    impl Render for WithMenu {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(more_menu(crate::parts::More {
                back: None,
                id: "more".into(),
                name: "More actions".into(),
                items: vec![crate::parts::MoreItem::new("Rename", None, |_, _| {})],
            }))
        }
    }

    /// Issue #748: a tooltip is drawn over everything, so the button of an
    /// open menu shows none; it comes back once the menu closes.
    #[gpui_kit::test]
    fn an_open_menus_button_shows_no_tooltip(cx: &mut TestAppContext) {
        init(cx);
        let (_, cx) = cx.add_window_view(|_, _| WithMenu);
        let shown = |cx: &mut gpui_kit::VisualTestContext, at: f32| {
            TIPS.with_borrow_mut(Vec::clear);
            // Away from the button and back, then still for a while.
            for x in [400., at] {
                let to = gpui_kit::point(fixed(x), fixed(10.));
                cx.simulate_mouse_move(to, None, gpui_kit::Modifiers::default());
                cx.run_until_parked();
            }
            cx.executor()
                .advance_clock(std::time::Duration::from_secs(2));
            cx.run_until_parked();
            TIPS.take()
        };
        cx.update(|window, cx| window.draw(cx).clear(cx));
        assert_eq!(shown(cx, 10.), ["More actions"]);
        cx.simulate_click(
            gpui_kit::point(fixed(10.), fixed(10.)),
            gpui_kit::Modifiers::default(),
        );
        assert!(shown(cx, 11.).is_empty(), "over the open menu");
        cx.simulate_keystrokes("escape");
        assert_eq!(shown(cx, 10.), ["More actions"], "the menu closed");
    }

    /// A header's "+N" at its right end, with a long tooltip, and a short
    /// one's at its left.
    struct WithTips;

    const LONG_TIP: &str = "10 more: Narrator: Archivist · Format: Short · \
        Length: 45 to 60 s · Visual style: the channel's notes · Mode: \
        Animated hook · Spend: about $2.45 of $5.00 · Models: GPT-6.3 Astra, \
        Nano Banana Pro, Kling 4.0";

    impl Render for WithTips {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let place = |id: &'static str, text: &'static str| {
                div().id(id).size(fixed(40.)).tooltip(tip(text))
            };
            h_flex()
                .size_full()
                .items_start()
                .justify_between()
                .child(place("short", "Close"))
                .child(place("long", LONG_TIP))
        }
    }

    /// Issue #779: a tooltip never takes more than the window has, and a
    /// short one stays as wide as its words.
    #[gpui_kit::test]
    fn a_long_tooltip_wraps_inside_the_window(cx: &mut TestAppContext) {
        init(cx);
        let (_, cx) = cx.add_window_view(|_, _| WithTips);
        for (width, long) in [(1260., TIP_WIDEST), (640., TIP_WIDEST), (320., 276.)] {
            cx.simulate_resize(gpui_kit::size(fixed(width), fixed(600.)));
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let mut shown = |x: f32| {
                SHEET.with_borrow_mut(BTreeMap::clear);
                for x in [width / 2., x] {
                    let to = gpui_kit::point(fixed(x), fixed(20.));
                    cx.simulate_mouse_move(to, None, gpui_kit::Modifiers::default());
                    cx.run_until_parked();
                }
                cx.executor()
                    .advance_clock(std::time::Duration::from_secs(2));
                cx.run_until_parked();
                cx.update(|window, cx| window.draw(cx).clear(cx));
                (read("tip"), read("tip.left"), read("tip.right"))
            };
            let (one_line, ..) = shown(20.);
            let (lines, left, right) = shown(width - 20.);
            assert!(lines >= 2. * one_line, "{width}: {lines} over {one_line}");
            assert!(right - left <= long, "{width}: {left} to {right}");
            assert!(left >= 0. && right <= width, "{width}: {left} to {right}");
        }
    }

    /// The narrowest a page is drawn: Palco at 640 px.
    const NARROWEST: f32 = 264.;

    /// Notes where the element it is a child of was drawn.
    fn edges(key: String) -> impl IntoElement {
        canvas(
            move |bounds: Bounds<Pixels>, _, _| {
                note(&format!("{key}.left"), f32::from(bounds.left()));
                note(&format!("{key}.right"), f32::from(bounds.right()));
                note(&format!("{key}.height"), f32::from(bounds.size.height));
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    /// Each heading in a card as narrow as they get: alone, with an ⓘ
    /// beside its row, with a chip in it, and as a field's label. Each is
    /// also drawn on one line, for its length.
    struct Headings(Vec<SharedString>);

    impl Render for Headings {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let cx: &App = cx;
            v_flex()
                .items_start()
                .children(self.0.iter().enumerate().map(|(ix, text)| {
                    let heading = |kind: &str| {
                        section_heading(text.clone())
                            .relative()
                            .child(edges(format!("{kind}-{ix}")))
                    };
                    let mark = |kind: &str, mark: Div| {
                        mark.flex_none()
                            .relative()
                            .child(edges(format!("{kind}-mark-{ix}")))
                    };
                    let info = icon_button(("info", ix), IconName::Info, "Info", Rank::Quiet);
                    v_flex()
                        .items_start()
                        .child(
                            div()
                                .flex_none()
                                .relative()
                                .text_heading()
                                .font_semibold()
                                .whitespace_nowrap()
                                .child(text.clone())
                                .child(edges(format!("line-{ix}"))),
                        )
                        .child(
                            div()
                                .flex_none()
                                .relative()
                                .text_body()
                                .font_semibold()
                                .whitespace_nowrap()
                                .child(text.clone())
                                .child(edges(format!("label-{ix}"))),
                        )
                        .child(
                            card(cx).p_4().w(fixed(NARROWEST)).child(
                                v_flex()
                                    .relative()
                                    .child(edges(format!("room-{ix}")))
                                    .child(heading("alone"))
                                    .child(
                                        h_flex()
                                            .gap_1()
                                            .items_center()
                                            .child(heading("beside"))
                                            .child(mark("beside", div().child(info))),
                                    )
                                    .child(
                                        heading("holding")
                                            .child(mark("holding", chip(Tone::Info, "12", cx))),
                                    )
                                    .child(
                                        field(text.clone(), None, div().into_any_element(), None)
                                            .text_body()
                                            .relative()
                                            .child(edges(format!("field-{ix}"))),
                                    ),
                            ),
                        )
                }))
        }
    }

    /// Issue #845: a heading longer than its card ran past the window's
    /// edge, and took what stands beside it along.
    #[gpui_kit::test]
    fn a_long_section_heading_wraps_and_keeps_what_is_beside_it(cx: &mut TestAppContext) {
        use bardo_app::Catalog;
        use bardo_app::bardo_domain::UiLanguage;
        init(cx);
        let name = "The lighthouse keeper who answered a radio call from a ship lost in 1911";
        for &style in UiStyle::ALL {
            for language in UiLanguage::ALL {
                let texts = Catalog::load(language);
                let headings: Vec<SharedString> = [
                    Text::BriefWordsTitle,
                    Text::TakeSpendTitle,
                    Text::SuggestInLine,
                    Text::SourceMatchTitle,
                    Text::PartTitle,
                    Text::ScriptTitle,
                ]
                .into_iter()
                .map(|text| SharedString::from(texts.get(text).into_owned()))
                .chain([
                    texts
                        .format(Text::DeleteVideoTitle, &[("name", name)])
                        .into(),
                    "File:Lighthouse_of_Eddystone_1882_restored.jpg".into(),
                ])
                .collect();
                cx.update(|cx| {
                    let paper = UiThemePreference::fixed(UiTheme::Paper);
                    appearance::init(style, appearance::Choices::themed(paper), cx);
                });
                let (_, cx) = cx.add_window_view(|_, _| Headings(headings.clone()));
                SHEET.with_borrow_mut(BTreeMap::clear);
                cx.update(|window, cx| window.draw(cx).clear(cx));
                let mut long = 0;
                for (ix, text) in headings.iter().enumerate() {
                    let at = format!("{style:?} {language:?} {text:?}");
                    let length =
                        read(&format!("line-{ix}.right")) - read(&format!("line-{ix}.left"));
                    let line = read(&format!("line-{ix}.height"));
                    let left = read(&format!("room-{ix}.left"));
                    let right = read(&format!("room-{ix}.right"));
                    let lines = (length / (right - left)).ceil();
                    for kind in ["alone", "beside", "holding"] {
                        let edge = read(&format!("{kind}-{ix}.right"));
                        assert!(
                            edge <= right + 0.5,
                            "{at}: {kind} ends at {edge} of {right}"
                        );
                        let height = read(&format!("{kind}-{ix}.height"));
                        assert!(
                            height + 0.5 >= lines * line,
                            "{at}: {kind} is {height} high"
                        );
                    }
                    for kind in ["beside", "holding"] {
                        let start = read(&format!("{kind}-mark-{ix}.left"));
                        let end = read(&format!("{kind}-mark-{ix}.right"));
                        assert!(
                            start >= left && end <= right + 0.5,
                            "{at}: {kind} ends at {end}"
                        );
                        assert!(end - start >= 20., "{at}: {kind} is {} wide", end - start);
                    }
                    let label =
                        read(&format!("label-{ix}.right")) - read(&format!("label-{ix}.left"));
                    let high = read(&format!("field-{ix}.height"));
                    let needs =
                        (label / (right - left)).ceil() * read(&format!("label-{ix}.height"));
                    assert!(high + 0.5 >= needs, "{at}: the field is {high} high");
                    long += usize::from(lines > 1.);
                }
                assert!(long > 0, "{style:?} {language:?}: no heading is long");
            }
        }
    }

    /// Issue #779: a choice stands on the ground of the selects beside it,
    /// and a pressed or open button on the palette's selected tone, whose
    /// contrast with the text the app crate checks.
    #[gpui_kit::test]
    fn the_grounds_of_buttons_and_fields_follow_the_theme(cx: &mut TestAppContext) {
        init(cx);
        cx.update(|cx| {
            for theme in UiTheme::ALL {
                appearance::show(theme, cx);
                let shown = gpui_kit::component::Theme::global(cx);
                assert_eq!(tokens().field, shown.input_background(), "{theme:?}");
                assert_eq!(shown.button_active, tokens().selected, "{theme:?}");
            }
        });
    }

    #[test]
    fn a_scaled_size_is_px_at_100_over_the_rem() {
        assert_eq!(scaled(16.), rems(1.));
        assert_eq!(scaled(28.), rems(1.75));
        assert_eq!(fixed(2.), gpui_kit::px(2.));
    }
}
