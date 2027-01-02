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
//! **One of a few** is a **segmented control**, which shows its choice
//! raised: [`segmented`] on one line, [`choices`] where it wraps,
//! [`choices_in_columns`] in a grid. From about six it is a button with the
//! choices in its menu ([`choice_select`]; [`one_of`] picks between them).
//! What is **on or off** beside others, a filter first of all, is a
//! [`toggle_chip`]. No screen marks a choice with a stock button's
//! `selected` (#868). A row tells what is chosen from what holds the
//! keyboard's focus ([`RowLook`]).

use std::cell::Cell;
use std::rc::Rc;

use bardo_app::bardo_domain::ThemeFamily;
use bardo_app::{Side, TourAnchor};
use gpui_kit::component::button::{ButtonCustomVariant, ButtonRounded, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenu};
use gpui_kit::component::{
    Disableable as _, Icon, IconName, Selectable as _, Sizable as _, StyledExt as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, Bounds, ClickEvent, Div, ElementId, FocusHandle, Hsla, Pixels, Rems,
    ScrollHandle, SharedString, Window, div, relative,
};

use super::line::{Cut, cut_probe, while_cut};
use super::spoken::Choices;
use super::{Asked, Button, Rank, TextRoles as _, Tipped as _, Tone, control_class, fixed, scaled};
use crate::appearance::{Tokens, look, tokens};
use crate::parts::{Action, Fact, Price};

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
    let (icon, label): (Icon, SharedString) = (icon.into(), label.into());
    #[cfg(feature = "qa-plant")]
    let (tone, icon) = match super::plant::chip(tone, &label) {
        Some(tone) => (tone, tone.icon().into()),
        None => (tone, icon),
    };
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
        .child(icon.size(scaled(12.)).text_color(ink).flex_none())
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label),
        )
}

/// A count inside a button, in its tone: how many notes the button opens.
pub fn count(tone: Tone, n: usize, cx: &App) -> Div {
    let (ink, tint) = tone.colors(cx);
    let look = look(cx);
    let outlined = look.theme.family() == ThemeFamily::HighContrast;
    let square = look.theme.family() == ThemeFamily::Terminal;
    h_flex()
        .flex_none()
        .justify_center()
        .h(scaled(18.))
        .min_w(scaled(18.))
        .px(scaled(5.))
        .map(|count| {
            if square {
                count.rounded(fixed(2.))
            } else {
                count.rounded_full()
            }
        })
        .bg(tint)
        .text_color(ink)
        .text_caption()
        .font_semibold()
        .when(outlined, |count| {
            count.border(look.tokens.border_width).border_color(ink)
        })
        .child(SharedString::from(n.to_string()))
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
    /// What a tour or a pointer lights when it is about this choice.
    pub anchor: Option<TourAnchor>,
    /// Why it cannot be picked now, as its tooltip.
    pub held_because: Option<SharedString>,
}

impl<T: Into<SharedString>> From<T> for Segment {
    fn from(label: T) -> Self {
        Self {
            label: label.into(),
            disabled: false,
            icon: None,
            anchor: None,
            held_because: None,
        }
    }
}

impl Segment {
    pub fn icon(mut self, icon: crate::icons::Lucide) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Held back: it cannot be picked now. The chosen one stays in full
    /// ink all the same, since it still says what is in force.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// [`Self::disabled`] while there is a reason, which the pointer shows.
    pub fn held_because(mut self, why: Option<String>) -> Self {
        self.disabled |= why.is_some();
        self.held_because = why.map(SharedString::from);
        self
    }

    pub fn anchor(mut self, anchor: TourAnchor) -> Self {
        self.anchor = Some(anchor);
        self
    }
}

/// How the segments of a control lie in its well.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lie {
    /// Side by side, each label on one line.
    Row,
    /// Side by side; a label longer than the well takes the lines it
    /// needs.
    Wrapped,
    /// So many to a line, all as wide.
    Grid(usize),
}

/// A segmented control: a few choices side by side in a well, the chosen
/// one raised on it, in the strong weight and the text's own ink (never
/// the gray of something disabled). Each segment is a button, so the
/// keyboard reaches it; `on_pick` gets the index of the one clicked.
/// For labels the interface names; [`choices`] takes names people wrote.
pub fn segmented<S: Into<Segment>>(
    id: impl Into<SharedString>,
    segments: impl IntoIterator<Item = S>,
    selected: Option<usize>,
    on_pick: impl Fn(&usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let segments = segments.into_iter().map(Into::into).collect();
    in_a_well(id.into(), segments, selected, on_pick, Lie::Row, cx)
}

/// [`segmented`] for choices that may not fit a line: they wrap to the
/// next, and a label longer than the well (a name somebody wrote) takes
/// the lines it needs. Picking the chosen one again does nothing.
pub fn choices<S: Into<Segment>>(
    id: impl Into<SharedString>,
    segments: impl IntoIterator<Item = S>,
    selected: Option<usize>,
    on_pick: impl Fn(&usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let segments = segments.into_iter().map(Into::into).collect();
    let on_pick = but_the_chosen(selected, on_pick);
    in_a_well(id.into(), segments, selected, on_pick, Lie::Wrapped, cx)
}

/// [`choices`] in `columns` of one width: places that lie as they do in a
/// frame, or with one column a list of long names. Several columns give
/// the width to the names, so a narrow one still holds a word whole
/// (#915): a name keeps only a small padding, and high contrast tells the
/// chosen one by an outline rather than by a check beside it.
pub fn choices_in_columns<S: Into<Segment>>(
    id: impl Into<SharedString>,
    segments: impl IntoIterator<Item = S>,
    selected: Option<usize>,
    columns: usize,
    on_pick: impl Fn(&usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let segments = segments.into_iter().map(Into::into).collect();
    let on_pick = but_the_chosen(selected, on_pick);
    let lie = Lie::Grid(columns.max(1));
    in_a_well(id.into(), segments, selected, on_pick, lie, cx)
}

/// [`segmented`] where the line holds every choice; where it does not, a
/// list of them, rather than the last one alone under the others (#1078).
pub fn segmented_or_listed(
    id: impl Into<SharedString>,
    segments: Vec<Segment>,
    selected: Option<usize>,
    on_pick: impl Fn(&usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let id = id.into();
    let on_pick = Rc::new(on_pick);
    let pick = || {
        let on_pick = Rc::clone(&on_pick);
        move |picked: &usize, window: &mut Window, cx: &mut App| on_pick(picked, window, cx)
    };
    let row = segmented(id.clone(), segments.clone(), selected, pick(), cx);
    let list = choices_in_columns(id, segments, selected, 1, pick(), cx);
    let forms = vec![row.into_any_element(), list.into_any_element()];
    div()
        .w_full()
        .child(super::first_fitting(forms).last_wraps())
}

/// The most choices [`one_of`] shows at once.
const SHOWN_AT_ONCE: usize = 5;

/// One of however many there are: [`choices`] while they are few, and
/// from six on a [`choice_select`], which takes one line.
pub fn one_of<S: Into<Segment>>(
    id: impl Into<SharedString>,
    segments: impl IntoIterator<Item = S>,
    selected: Option<usize>,
    on_pick: impl Fn(&usize, &mut Window, &mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let segments: Vec<Segment> = segments.into_iter().map(Into::into).collect();
    match segments.len() {
        0..=SHOWN_AT_ONCE => choices(id, segments, selected, on_pick, cx).into_any_element(),
        _ => choice_select(id, segments, selected, false, on_pick),
    }
}

/// A select over choices given as data: it names the chosen one on a
/// field's ground ([`super::choice_button`]) and opens the others in a
/// menu, the chosen one checked. `held` opens nothing. For a list that is
/// searched, or whose choice is an entity's, use [`super::select`].
pub fn choice_select<S: Into<Segment>>(
    id: impl Into<SharedString>,
    segments: impl IntoIterator<Item = S>,
    selected: Option<usize>,
    held: bool,
    on_pick: impl Fn(&usize, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let segments: Vec<Segment> = segments.into_iter().map(Into::into).collect();
    let name = selected
        .and_then(|ix| segments.get(ix))
        .map_or_else(|| "\u{2014}".into(), |segment| segment.label.clone());
    // With nothing left to pick it opens nothing.
    let held = held || segments.iter().all(|segment| segment.disabled);
    let on_pick = Rc::new(but_the_chosen(selected, on_pick));
    super::choice_button(id.into(), name)
        .max_w_full()
        .disabled(held)
        .dropdown_menu(move |menu, _, _| segment_rows(menu, &segments, selected, &on_pick))
        .into_any_element()
}

/// `on_pick` for every choice but the one in force.
fn but_the_chosen(
    selected: Option<usize>,
    on_pick: impl Fn(&usize, &mut Window, &mut App) + 'static,
) -> impl Fn(&usize, &mut Window, &mut App) + 'static {
    move |ix, window, cx| {
        if selected != Some(*ix) {
            on_pick(ix, window, cx);
        }
    }
}

/// The well every form of the control draws.
fn in_a_well(
    id: SharedString,
    segments: Vec<Segment>,
    selected: Option<usize>,
    on_pick: impl Fn(&usize, &mut Window, &mut App) + 'static,
    lie: Lie,
    cx: &App,
) -> Div {
    #[cfg(feature = "qa-plant")]
    let selected = {
        let labels: Vec<_> = segments.iter().map(|segment| &segment.label).collect();
        super::plant::chosen(&labels).or(selected)
    };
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
    let count = segments.len();
    // Columns share a width that may be narrow: a control's padding on
    // each side, or a check, would leave less than a word.
    let narrow = matches!(lie, Lie::Grid(columns) if columns > 1);
    let buttons = segments.into_iter().enumerate().map(|(ix, segment)| {
        let chosen = selected == Some(ix);
        let held = segment.disabled;
        let on_pick = Rc::clone(&on_pick);
        let button = Button::new(gpui_kit::ElementId::NamedInteger(id.clone(), ix as u64))
            .with_size(control_class())
            .custom(if chosen { raised } else { resting })
            // The outline of high contrast stands inside the same inset.
            .map(|button| match (narrow, chosen && high_contrast) {
                (true, true) => button.px(fixed(2.)),
                (true, false) => button.px(fixed(4.)),
                (false, _) => button.px(t.control_pad),
            })
            .rounded(ButtonRounded::Size(corner))
            .selected(chosen)
            .toggled(chosen)
            // The one in force is never drawn as if it were off.
            .disabled(held && !chosen)
            .accessibility_label(segment.label.clone())
            // High contrast tells the choice by a check too, never by its
            // ground alone.
            // A segment that is an icon, or one of several columns, has no
            // room for it: an outline in the text's ink tells the chosen
            // one there.
            .when(chosen && high_contrast, |button| {
                if narrow || segment.icon.is_some() {
                    button.border_2().border_color(t.text)
                } else {
                    button.icon(Icon::new(IconName::Check))
                }
            })
            .when(!held, |button| {
                button.on_click(move |_, window, cx| on_pick(&ix, window, cx))
            })
            .map(|button| match lie {
                Lie::Row => button.h(height),
                Lie::Wrapped => button.h_auto().min_h(height).max_w_full(),
                Lie::Grid(_) => button.h_auto().min_h(height).w_full(),
            });
        let button = match segment.icon {
            Some(icon) => button
                .child(Icon::new(icon).text_color(if chosen { t.text } else { t.text2 }))
                .tip(segment.label)
                .into_any_element(),
            None => button
                .child(
                    div()
                        .map(|label| match lie {
                            Lie::Row => label.whitespace_nowrap(),
                            Lie::Wrapped | Lie::Grid(_) => {
                                label.min_w_0().py(fixed(2.)).whitespace_normal()
                            }
                        })
                        // The library centers what a button holds, so a
                        // list's names take the row to start at its edge.
                        .when(lie == Lie::Grid(1), |label| label.flex_1())
                        .debug_selector(|| format!("{id}-label-{ix}"))
                        .text_body()
                        .when(chosen, |label| label.font_semibold())
                        .child(segment.label),
                )
                .map(|button| match segment.held_because {
                    Some(why) if !chosen => button.tip(why).into_any_element(),
                    _ => button.into_any_element(),
                }),
        };
        let choice =
            in_group(button, ix, count).when(lie != Lie::Row, |choice| choice.max_w_full());
        match segment.anchor {
            Some(anchor) => super::anchor(anchor, choice),
            None => choice,
        }
    });
    let well = h_flex()
        .max_w_full()
        .min_h(t.control)
        .p(fixed(2.))
        .gap(fixed(2.))
        .bg(t.sunken)
        .border(t.border_width)
        .border_color(t.border)
        .rounded(outer);
    match lie {
        // Never wider than what holds it: where its segments do not fit
        // on one line they wrap to the next, each whole (#636).
        // The well hugs its segments whatever holds it: in a block that
        // runs the width, the holder runs it and the well does not (#643).
        Lie::Row | Lie::Wrapped => h_flex().flex_none().max_w_full().child(Choices {
            id: id.clone(),
            well: well.flex_none().flex_wrap().children(buttons),
        }),
        Lie::Grid(columns) => {
            let mut lines: Vec<Div> = Vec::new();
            for (ix, button) in buttons.enumerate() {
                if ix % columns == 0 {
                    lines.push(h_flex().w_full().items_stretch().gap(fixed(2.)));
                }
                let cell = div().flex_1().min_w_0().child(button.w_full());
                if let Some(line) = lines.pop() {
                    lines.push(line.child(cell));
                }
            }
            let well = well.flex_col().w_full().children(lines);
            let well = well.when(columns > 1, |well| {
                well.max_w(scaled(GRID_COLUMN * columns as f32))
            });
            h_flex().w_full().child(Choices { id, well })
        }
    }
}

/// The widest a column of [`choices_in_columns`] gets, in px at 100%,
/// where there are several.
const GRID_COLUMN: f32 = 190.;

/// A row of `menu` per segment, the chosen one checked.
fn segment_rows(
    menu: PopupMenu,
    segments: &[Segment],
    selected: Option<usize>,
    on_pick: &Rc<impl Fn(&usize, &mut Window, &mut App) + 'static>,
) -> PopupMenu {
    segments
        .iter()
        .enumerate()
        .fold(menu, |menu, (ix, segment)| {
            let on_pick = Rc::clone(on_pick);
            menu.item(
                super::menu_item(segment.label.clone())
                    .checked(selected == Some(ix))
                    .disabled(segment.disabled)
                    .on_click(move |_, window, cx| on_pick(&ix, window, cx)),
            )
        })
}

/// Something that is on or off by itself: a filter over a list, or the
/// one choice that stands beside pictures to pick. A pill with an outline;
/// on, it takes the tint and the edge of a chosen row and a check before
/// its label, so it never reads as an action that waits to be pressed.
pub fn toggle_chip(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<SharedString>,
    on: bool,
    cx: &App,
) -> Button {
    let label: SharedString = label.into();
    let look = look(cx);
    let t = look.tokens;
    let row = RowLook::of(on, false, &t, look.theme.family());
    let square = look.theme.family() == ThemeFamily::Terminal;
    let ground = row.ground.unwrap_or_else(gpui_kit::transparent_black);
    let ink = if on { t.text } else { t.text2 };
    // The library draws a hovered button's edge in the variant's color, so
    // that is the edge's; the ground is set below.
    // Off, it is a secondary button's edge: a fainter one reads as disabled.
    let edge = row.edge.unwrap_or(t.border_strong);
    let paint = ButtonCustomVariant::new(cx)
        .color(edge)
        .foreground(ink)
        .hover(t.hover)
        .active(if on { ground } else { t.hover });
    Button::new(id)
        .with_size(control_class())
        .custom(paint)
        .h(t.control)
        .max_w_full()
        .px(t.control_pad)
        .rounded(ButtonRounded::Size(if square {
            t.radius
        } else {
            t.control.to_pixels(t.rem) / 2.
        }))
        .bg(ground)
        .border(t.border_width)
        .border_color(edge)
        .selected(on)
        .toggled(on)
        .accessibility_label(label.clone())
        .when(on, |chip| chip.icon(Icon::new(IconName::Check)))
        .child(
            div()
                .min_w_0()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_body()
                .when(on, |label| label.font_semibold())
                .child(label),
        )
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
        .opening(move |menu, _, _| segment_rows(menu, &segments, selected, &on_pick))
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

/// Where an item's name is drawn when the keyboard reaches it: over
/// popovers (100), as the library's tooltips are.
const NAME_PRIORITY: usize = 200;

/// What an item that shows no name says while the keyboard is on it: a
/// tooltip shows on hover alone. It stands at the item's `side` (under it,
/// over it or at its right), over whatever is there and whole in the window, and
/// gives way to a tooltip the pointer opens. The item must be `relative`.
pub fn name_by_key(focus: &FocusHandle, name: SharedString, side: Side) -> impl IntoElement {
    NameByKey {
        focus: focus.clone(),
        name,
        side,
    }
}

#[derive(IntoElement)]
struct NameByKey {
    focus: FocusHandle,
    name: SharedString,
    side: Side,
}

impl RenderOnce for NameByKey {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        if !self.focus.is_focused(window) || !super::reach::name_shows() {
            return gpui_kit::Empty.into_any_element();
        }
        #[cfg(test)]
        super::tests::note_named(&self.name);
        let name = super::overlay(cx)
            .px_2()
            .py_1()
            .whitespace_nowrap()
            .text_caption()
            // Whatever the weight of the item it names.
            .font_weight(gpui_kit::FontWeight::NORMAL)
            .child(self.name);
        let name = gpui_kit::anchored()
            .snap_to_window_with_margin(super::scaled_px(4.))
            .when(self.side == Side::Above, |name| {
                name.anchor(gpui_kit::Anchor::BottomLeft)
            })
            .child(name);
        div()
            .absolute()
            .map(|place| match self.side {
                // Level with the item's middle.
                Side::Right => place.left_full().h_full().ml_2().flex().items_center(),
                Side::Above => place.bottom_full().left_0().mb_1(),
                _ => place.top_full().left_0().mt_1(),
            })
            .child(gpui_kit::deferred(name).with_priority(NAME_PRIORITY))
            .into_any_element()
    }
}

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
    choice_named(id, name, chosen, content, Says::Name, on_pick, window, cx)
}

/// When a choice says its name over what it shows: in a tooltip, and
/// while the keyboard is on it.
enum Says {
    Name,
    /// It shows its name whole.
    Nothing,
    /// While what it shows is cut; to the pointer, what is cut says it
    /// itself, so that what stands beside it keeps its own tooltip.
    WhenCut(Cut),
}

/// [`choice`], which `says` its name when what it shows does not.
#[allow(clippy::too_many_arguments)]
fn choice_named(
    id: impl Into<gpui_kit::ElementId>,
    name: impl Into<SharedString>,
    chosen: bool,
    content: impl IntoElement,
    says: Says,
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
    let named = |name: &SharedString| name_by_key(&focus, name.clone(), Side::Below);
    let (tip, named) = match says {
        Says::Name => (true, Some(named(&name).into_any_element())),
        Says::Nothing => (false, None),
        Says::WhenCut(cut) => {
            let whole = div().relative().size_full().child(named(&name));
            (false, Some(while_cut(cut, whole).into_any_element()))
        }
    };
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
        // What Windows reads a radio button's state from.
        .aria_toggled(chosen.into())
        .cursor_pointer()
        .when(tip, |choice| choice.tooltip(super::tip(name)))
        .map(|choice| super::spoken::pressed(choice, move |_, window, cx| on_pick(window, cx)))
        .capture_key_up(super::press::own_keys)
        .on_key_down(move |event: &gpui_kit::KeyDownEvent, window, cx| {
            if !event.keystroke.modifiers.modified()
                && matches!(event.keystroke.key.as_str(), "enter" | "space")
            {
                by_key(window, cx);
                cx.stop_propagation();
            }
        })
        .child(content)
        .map(|choice| {
            #[cfg(test)]
            let choice = choice.child(super::gauge::Gauge);
            choice
        })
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
        Says::Nothing,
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
    end: Option<AnyElement>,
    on_pick: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::Stateful<Div> {
    let title: SharedString = title.into();
    let t = look(cx).tokens;
    let cut = Cut::default();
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
                .relative()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .relative()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_body()
                        .text_color(t.text)
                        .child(title.clone())
                        .child(cut_probe(title.clone(), Rc::clone(&cut))),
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
                }))
                // Where the title ends in "…", the tooltip says it whole.
                .child(while_cut(
                    Rc::clone(&cut),
                    div()
                        .id("whole")
                        .debug_selector(|| "whole-when-cut".into())
                        .size_full()
                        .tooltip(super::tip(title.clone())),
                )),
        )
        .children(end.map(|end| {
            div()
                .flex_none()
                .text_caption()
                .text_color(t.text2)
                .child(end)
        }));
    choice_named(
        id,
        title,
        false,
        content,
        Says::WhenCut(cut),
        on_pick,
        window,
        cx,
    )
    .w_full()
    .rounded(t.radius)
}

/// An action as its icon alone (a plus when it has none), its label in
/// the tooltip and to screen readers: what a header draws where the
/// title needs the room. One that cannot run gives up its words like any
/// other (#970): its tooltip says its name, then why. A price stays with
/// its button, so an action that has one keeps its whole form.
pub fn action_icon(action: &Action, cx: &App) -> AnyElement {
    if action.price.is_some() {
        return self::action(action, cx).into_any_element();
    }
    let asked = match action.asked {
        Asked::Lead(_) if action.disabled.is_some() || action.held => Asked::Rank(Rank::Secondary),
        asked => asked,
    };
    let on_click = action.on_click.clone();
    let button = super::icon_button(
        action.id.clone(),
        action.icon.clone().unwrap_or_else(|| IconName::Plus.into()),
        action.label.clone(),
        asked,
    )
    .loading(action.loading)
    .disabled(action.disabled.is_some() || action.held)
    .on_click(move |event, window, cx| on_click(event, window, cx));
    let id = action.id.clone();
    let button = button.with_button(|button| button.debug_selector(move || id.to_string()));
    let button = match &action.disabled {
        Some(why) => button.saying(format!("{} · {why}", action.label)),
        None => button,
    };
    match action.anchor {
        Some(anchor) => super::anchor(anchor, button).into_any_element(),
        None => button.into_any_element(),
    }
}

/// [`action_icon`] in a list where some rows cost money and others do not:
/// a price stands beside the icon, in its fewer letters, and the action's
/// name with the whole price is in the tooltip, as on a bar (#875). Words
/// that are no price of pressing it (what the place it opens will cost)
/// stand before the icon, so the icons of a list stay in one column.
pub fn action_icon_priced(action: &Action, cx: &App) -> AnyElement {
    let Some(price) = &action.price else {
        return action_icon(action, cx);
    };
    if price.amount.is_some() {
        return action_on_bar(action, true, true);
    }
    let mut unpriced = action.clone();
    unpriced.price = None;
    if price.rest.is_some() {
        unpriced.label = format!("{} · {}", action.label, price.whole()).into();
    }
    let icon = action_icon(&unpriced, cx);
    match &price.rest {
        Some(rest) if price.words => h_flex()
            .gap_2()
            .items_center()
            .child(beside_a_button(rest.clone(), cx))
            .child(icon)
            .into_any_element(),
        // Not known what it costs: the icon alone, which says so.
        _ => icon,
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
/// How far a focus ring goes past what it is around, in px.
pub(super) const RING_OUT: f32 = RING_GAP + RING_WIDTH;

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
/// the pointer was not pressed since the last key, so a click never leaves
/// a ring behind.
/// It asks the window as it paints, so no screen tracks focus to show it.
/// Where it is drawn is what [`reach`](super::reach) keeps in sight.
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
    ring_while(focus.clone(), color, out, radius, asks(focus, None))
}

/// [`focus_ring_while`] just inside the edge of an item whose corners are
/// `radius`: for items that stand one against the other, where the next
/// one would be drawn over a ring outside.
pub fn focus_ring_in(focus: FocusHandle, color: Hsla, radius: Pixels) -> impl IntoElement {
    ring_while(focus.clone(), color, fixed(0.), radius, asks(focus, None))
}

/// [`focus_ring_in`] for an item that brings along what stands over it, from
/// `above` down: its group's name, or the top of its list (#988).
pub fn focus_ring_under(
    focus: FocusHandle,
    color: Hsla,
    radius: Pixels,
    above: Above,
) -> impl IntoElement {
    ring_while(
        focus.clone(),
        color,
        fixed(0.),
        radius,
        asks(focus, Some(above)),
    )
}

/// Where what goes with an item starts: [`Above::mark`] tells it.
#[derive(Clone, Default)]
pub struct Above {
    top: Rc<Cell<Option<Pixels>>>,
    /// How much further up there is nothing else to see.
    lead: Pixels,
}

impl Above {
    /// With `lead` more over it.
    pub fn with_lead(lead: Pixels) -> Self {
        Self {
            lead,
            ..Self::default()
        }
    }

    /// Goes in what stands over the item, drawn before it. It draws nothing.
    pub fn mark(&self) -> impl IntoElement {
        let top = Rc::clone(&self.top);
        gpui_kit::canvas(
            move |bounds, _, _| top.set(Some(bounds.top())),
            |_, (), _, _| (),
        )
        .absolute()
        .inset_0()
    }

    /// `item` and what stands over it.
    fn with(&self, item: Bounds<Pixels>) -> Bounds<Pixels> {
        let top = self.top.get().map_or(item.top(), |top| top.min(item.top())) - self.lead;
        Bounds::from_corners(gpui_kit::point(item.left(), top), item.bottom_right())
    }
}

/// Says where `focus` is, with what goes with it, for the scrolls.
fn asks(focus: FocusHandle, above: Option<Above>) -> impl FnOnce(Bounds<Pixels>, &Window) {
    move |bounds, window| {
        let shows = above.map_or(bounds, |above| above.with(bounds));
        super::reach::ask(&focus, bounds, shows, window);
    }
}

/// The ring, drawn while `focus` has the keyboard; `note` tells where it is
/// as it is laid out.
pub(super) fn ring_while(
    focus: FocusHandle,
    color: Hsla,
    out: Pixels,
    radius: Pixels,
    note: impl FnOnce(Bounds<Pixels>, &Window) + 'static,
) -> impl IntoElement {
    gpui_kit::canvas(
        move |bounds, window, _| note(bounds, window),
        move |bounds, (), window, _| {
            if focus.is_focused(window) && super::reach::ring_shows() {
                let mask = window.content_mask().bounds;
                let within = super::reach::ring_within(bounds, RING_GAP + RING_WIDTH, mask);
                let bounds = within.unwrap_or(bounds);
                // Rounder than round, it would not be drawn.
                let round = bounds.size.width.min(bounds.size.height) * 0.5;
                window.paint_quad(gpui_kit::quad(
                    bounds,
                    radius.min(round),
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

/// An invisible layer over the open item of the list `list`, the `at`-th,
/// which has to be `relative`: the item comes into view as the list first
/// shows, as another opens and as the window or the text takes another
/// size (#879). The user's own scrolling after that is left alone.
pub fn open_in_view(list: impl Into<ElementId>, at: usize, above: Option<Above>) -> OpenInView {
    OpenInView {
        list: list.into(),
        at,
        above,
    }
}

/// See [`open_in_view`].
#[derive(IntoElement)]
pub struct OpenInView {
    list: ElementId,
    at: usize,
    above: Option<Above>,
}

/// The item that was open, in what window and at what size of text.
type SeenAs = (usize, gpui_kit::Size<Pixels>, Pixels);

impl RenderOnce for OpenInView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { list, at, above } = self;
        let seen: Rc<Cell<Option<SeenAs>>> = window
            .use_keyed_state((list, "open"), cx, |_, _| Rc::new(Cell::new(None)))
            .read(cx)
            .clone();
        gpui_kit::canvas(
            move |bounds, window, _| {
                let now = Some((at, window.viewport_size(), window.rem_size()));
                if seen.replace(now) != now {
                    super::reach::show(above.map_or(bounds, |above| above.with(bounds)));
                }
            },
            |_, (), _, _| (),
        )
        .absolute()
        .inset_0()
    }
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
    drawn_action(action, quiet, false, cx)
}

/// An action, drawn: a button of its rank with what it costs in its
/// label (#875), the rest of its price beside it in the quieter ink, and
/// why it cannot run as its tooltip while it cannot.
pub fn action(action: &Action, cx: &App) -> Div {
    drawn_action(action, false, false, cx)
}

/// An action of a row that is as tall whatever its button costs (#1058):
/// the button at the start of the place, and its price beside it on two
/// lines at most, never under it.
pub fn action_kept(action: &Action, cx: &App) -> Div {
    let price = (action.price.as_ref()).and_then(|price| price.rest.clone());
    let quiet = action.asked == Asked::Rank(Rank::Quiet);
    h_flex()
        .w_full()
        .min_w_0()
        .h(price_lines())
        .gap_2()
        .items_center()
        .child(
            div()
                .flex_none()
                .child(drawn_button(action, quiet, false, cx)),
        )
        .children(price.map(|price| kept_price(price, cx).flex_1()))
}

/// The same where the action is its icon alone ([`action_icon_priced`]), at
/// the end of the place, its price before it.
pub fn action_icon_kept(action: &Action, cx: &App) -> Div {
    let price = (action.price.as_ref()).and_then(|price| price.rest.clone());
    let mut unpriced = action.clone();
    if let Some(price) = unpriced.price.take() {
        // Its tooltip is the price in words, where beside it is short.
        let whole = unpriced.tip.take().unwrap_or_else(|| price.whole());
        unpriced.label = format!("{} · {whole}", action.label).into();
    }
    h_flex()
        .w_full()
        .min_w_0()
        .h(price_lines())
        .gap_2()
        .items_center()
        .justify_end()
        .children(price.map(|price| kept_price(price, cx).flex_1().text_right()))
        .child(div().flex_none().child(action_icon(&unpriced, cx)))
}

/// A line of a price beside its button, as a multiple of its text's size:
/// two of them are as tall as a button.
const PRICE_LINE: f32 = 1.25;

/// The height of a button, or of two lines of its price where they are more.
pub fn price_lines() -> Rems {
    let t = crate::appearance::tokens();
    Rems(t.control.0.max(t.caption.0 * PRICE_LINE * 2.))
}

fn kept_price(price: SharedString, cx: &App) -> Div {
    beside_a_button(price, cx)
        .min_w_0()
        .line_height(relative(PRICE_LINE))
        .line_clamp(2)
        .text_ellipsis()
}

fn drawn_action(action: &Action, pulled: bool, shortens: bool, cx: &App) -> Div {
    priced_row(action, drawn_button(action, pulled, shortens, cx), cx)
}

/// `button` with the rest of its price beside it, or under it where the
/// two do not fit (#636).
fn priced_row(action: &Action, button: AnyElement, cx: &App) -> Div {
    let rest = action.price.as_ref().and_then(|price| price.rest.clone());
    h_flex()
        .flex_none()
        .max_w_full()
        .flex_wrap()
        .gap_x_2()
        .gap_y_1()
        .items_center()
        .child(button)
        .children(rest.map(|rest| beside_a_button(rest, cx)))
}

/// An action's button, never wider than what holds it: where it does not
/// hold the amount, that goes under it.
///
/// `shortens`: the name of a button without an amount shortens ("…") in a
/// column too narrow for it; elsewhere its row gives it the room it needs.
fn drawn_button(action: &Action, pulled: bool, shortens: bool, cx: &App) -> AnyElement {
    let amount = action.price.as_ref().and_then(|price| price.amount.clone());
    let button = if amount.is_none() && !shortens {
        action_button(action, None, false, pulled).into_any_element()
    } else {
        let priced = amount
            .as_ref()
            .map(|amount| action_button(action, Some(amount), false, pulled).into_any_element());
        // The button fills the room it is held to: it shortens there, and
        // an info mark after it stays at its side.
        let held = v_flex()
            .w_full()
            .gap_1()
            .child(action_button(action, None, false, pulled))
            .children(amount.map(|amount| beside_a_button(amount, cx)))
            .into_any_element();
        super::first_fitting(priced.into_iter().chain([held]).collect())
            .last_wraps()
            .into_any_element()
    };
    lit(action, button)
}

/// An action on a bar, which never wraps: `bare` as its icon alone (its
/// name goes to the tooltip), and always with its amount, since a price
/// leaves a bar no sooner than its button (#875). The rest of the price
/// is in the tooltip too.
///
/// `brief`: the amount in its fewer letters, when it has them.
pub(super) fn action_on_bar(action: &Action, bare: bool, brief: bool) -> AnyElement {
    let amount = action
        .price
        .as_ref()
        .and_then(|price| (price.brief.clone().filter(|_| brief)).or_else(|| price.amount.clone()));
    lit(
        action,
        action_button(action, amount.as_ref(), bare, false).into_any_element(),
    )
}

/// What a tour or a pointer lights is the button, not what stands beside
/// it.
fn lit(action: &Action, button: AnyElement) -> AnyElement {
    match action.anchor {
        Some(anchor) => super::anchor(anchor, button).into_any_element(),
        None => button,
    }
}

/// What stands beside a button: the rest of its price.
fn beside_a_button(text: SharedString, cx: &App) -> Div {
    use gpui_kit::component::ActiveTheme as _;
    div()
        .max_w_full()
        .text_caption()
        .text_color(look(cx).tokens.text2)
        .font_family(cx.theme().mono_font_family.clone())
        .child(text)
}

/// An action's button, `amount` after its name; `bare` shows its icon and
/// the amount alone, its name in the tooltip and to screen readers.
fn action_button(
    action: &Action,
    amount: Option<&SharedString>,
    bare: bool,
    pulled: bool,
) -> AnyElement {
    #[cfg(test)]
    if action.price.is_some() {
        super::paid_drawn::record(action);
    }
    // An action that cannot run never leads the screen.
    let asked = match action.asked {
        Asked::Lead(_) if action.disabled.is_some() || action.held => Asked::Rank(Rank::Secondary),
        asked => asked,
    };
    let priced: SharedString = match amount {
        Some(amount) => format!("{} · {amount}", action.label).into(),
        None => action.label.clone(),
    };
    let button = match (action.icon.clone(), amount) {
        (Some(icon), Some(amount)) if bare => super::button_named(
            action.id.clone(),
            icon,
            amount.clone(),
            priced.clone(),
            asked,
        ),
        (Some(icon), _) => super::button_with_icon(action.id.clone(), icon, priced.clone(), asked),
        (None, _) => super::button(action.id.clone(), priced.clone(), asked),
    };
    let on_click = action.on_click.clone();
    let (id, says_it) = (action.id.clone(), amount.is_some());
    let button = button
        .debug_selector(move || match says_it {
            true => format!("priced-{id}"),
            false => id.to_string(),
        })
        .loading(action.loading)
        .disabled(action.disabled.is_some() || action.held)
        .on_click(move |event, window, cx| on_click(event, window, cx))
        .when(pulled, |button| button.px(scaled(super::START_PAD)));
    // On a bar the tooltip says what the bar leaves out.
    let left_out = bare.then(|| match action.price.as_ref() {
        Some(price) => format!("{} · {}", action.label, price.whole()).into(),
        None => action.label.clone(),
    });
    let says = (action.disabled.clone())
        .or(left_out)
        .or_else(|| action.tip.clone());
    let button = match says {
        Some(says) => button
            .tip_as((action.id.clone(), "why"), says)
            .into_any_element(),
        None => button.into_any_element(),
    };
    // What goes under it starts where its words do.
    if pulled {
        h_flex()
            .ml(-scaled(super::START_PAD))
            .child(button)
            .into_any_element()
    } else {
        button
    }
}

/// A button that spends money, with its price (#875): built like
/// [`super::button`], and the only way a screen draws a price beside one.
/// The amount is in the label, what else there is to say beside it, and
/// the budgets it passes for the first time under it.
#[derive(IntoElement)]
pub struct Paid {
    action: Action,
    anchor: Option<(TourAnchor, Option<ScrollHandle>)>,
    mark: Option<AnyElement>,
    beside: Vec<AnyElement>,
}

/// See [`Paid`].
pub fn paid(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    asked: impl Into<Asked>,
    price: Option<Price>,
) -> Paid {
    paid_action(Action::on(id, label, asked, |_, _, _| {}).price(price))
}

/// [`paid`] of an action a screen has as data already.
pub fn paid_action(action: Action) -> Paid {
    Paid {
        action,
        anchor: None,
        mark: None,
        beside: Vec::new(),
    }
}

impl Paid {
    pub fn on_click(
        mut self,
        on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.action.on_click = Rc::new(on_click);
        self
    }

    /// Off, where the screen says why.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.action.held |= disabled;
        self
    }

    /// Off while there is a reason, which its tooltip says.
    pub fn held(mut self, why: Option<SharedString>) -> Self {
        self.action.disabled = why;
        self
    }

    pub fn loading(mut self, loading: bool) -> Self {
        self.action.loading = loading;
        self
    }

    /// What a tour or a pointer lights the button as, inside `scroll`
    /// (see [`super::anchor_in`]).
    pub fn anchor(mut self, anchor: TourAnchor, scroll: Option<&ScrollHandle>) -> Self {
        self.anchor = Some((anchor, scroll.cloned()));
        self
    }

    /// The info mark that tells about it. It goes in here, not after it
    /// in the row: what stands under the button would push it away.
    pub fn mark(mut self, mark: impl IntoElement) -> Self {
        self.mark = Some(mark.into_any_element());
        self
    }

    /// A button that goes with it (*Cancel*), over the budgets it passes.
    pub fn beside(mut self, other: impl IntoElement) -> Self {
        self.beside.push(other.into_any_element());
        self
    }
}

impl RenderOnce for Paid {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        #[cfg(test)]
        super::paid_drawn::record(&self.action);
        let crossings = (self.action.price.iter())
            .flat_map(|price| price.crossings.iter().cloned())
            .map(|crossing| {
                super::notice(Tone::Warning, crossing, cx)
                    .text_caption()
                    // As wide as the row, which its words do not widen.
                    .w_0()
                    .min_w_full()
                    .debug_selector(|| "crossing".to_owned())
            })
            .collect::<Vec<_>>();
        let button = drawn_button(&self.action, false, true, cx);
        let button = match self.anchor {
            Some((anchor, scroll)) => {
                super::anchor_in(anchor, button, scroll.as_ref()).into_any_element()
            }
            None => button,
        };
        // Level with the button also where its amount is under it.
        let button = match self.mark {
            Some(mark) => h_flex()
                .min_w_0()
                .max_w_full()
                .gap_1()
                .items_start()
                .child(
                    div()
                        .flex()
                        .min_w_0()
                        .child(button)
                        .debug_selector(|| "marked-button".to_owned()),
                )
                .child(
                    h_flex()
                        .flex_none()
                        .h(look(cx).tokens.control)
                        .child(mark)
                        .debug_selector(|| "paid-mark".to_owned()),
                )
                .into_any_element(),
            None => button,
        };
        let row = priced_row(&self.action, button, cx).children(self.beside);
        v_flex()
            .min_w_0()
            .max_w_full()
            .gap_1()
            // A line of its own, for the budgets to wrap in.
            .when(!crossings.is_empty(), |paid| paid.w_full())
            .child(row)
            .children(crossings)
    }
}
