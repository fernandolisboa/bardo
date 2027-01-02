//! A form drawn from its parts (issue #402, docs/spec/interface-styles.md,
//! "Forms"): the item's **heading** with its *more* menu, then **groups**
//! of fields under their names, two columns when the width allows and one
//! below. A field shows what is wrong with it, else its hint.

use std::sync::Arc;

use bardo_app::{BarSaid, REM, SaveBar, Side, form_rows};
use gpui_kit::component::{Disableable as _, IconName, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{
    AnyElement, App, ClickEvent, Div, ElementId, Focusable, Image, ObjectFit, ScrollHandle,
    SharedString, Stateful, Window, div, img,
};

use super::families::RING_OUT;
use super::line::{Line, Piece, laid_slack, line, needs};
use super::stock::Tipped as _;
use super::{As, Lead, Rank, Spoken as _, TextRoles as _, scaled, scaled_px};
use crate::appearance::{look, tokens};
use crate::parts::{FieldHint, Fold, Form, FormField, FormGroup, FormHeading};
use crate::tour::Anchored as _;

/// A form: its heading, what is said about the whole item, then its
/// groups, each set apart from the one before it by a hairline.
/// `columns` is how many its fields take, from the room the arrangement
/// has ([`bardo_app::form_columns`]); `scroll`, the scroll that holds the
/// form, so a tour brings a group into view.
pub fn form(form: Form, columns: usize, scroll: Option<&ScrollHandle>, cx: &App) -> Div {
    let Form {
        heading,
        notices,
        groups,
    } = form;
    v_flex()
        .w_full()
        .min_w_0()
        .gap_4()
        .children(heading.map(|heading| form_heading(heading, scroll, cx)))
        .children(notices)
        .children(form_groups(groups, 0, columns, scroll, cx))
}

/// `groups` of a form, the first of them the form's `from`-th: one under
/// the other, a hairline between them and none over the first, so they
/// may start a column of their own (#901).
pub fn form_groups(
    groups: impl IntoIterator<Item = FormGroup>,
    from: usize,
    columns: usize,
    scroll: Option<&ScrollHandle>,
    cx: &App,
) -> Vec<AnyElement> {
    groups
        .into_iter()
        .enumerate()
        .map(|(ix, group)| group_ruled(group, from + ix, ix > 0, columns, scroll, cx))
        .collect()
}

/// The side of the picture at the head of a record: a face is known at it
/// (#971).
pub const HEAD_PICTURE: f32 = 160.;

/// The least the name has beside the picture; with less, the picture goes
/// under it.
const BESIDE_PICTURE: f32 = 200.;

/// The picture at the head of a record, in a square. One taller than wide
/// (`width`, `height`) shows from its top, where the face is; any other shows
/// whole.
pub fn head_picture(picture: Arc<Image>, (width, height): (u32, u32), cx: &App) -> AnyElement {
    let t = &look(cx).tokens;
    let shown = img(picture).w_full();
    let tall = height > width && width > 0;
    div()
        .debug_selector(|| "form-picture".into())
        .flex_none()
        .size(super::fixed(HEAD_PICTURE))
        .rounded_md()
        .overflow_hidden()
        .border_1()
        .border_color(t.border)
        .bg(t.raised)
        .child(if tall {
            shown
                .h(super::fixed(HEAD_PICTURE * height as f32 / width as f32))
                .object_fit(ObjectFit::Cover)
        } else {
            shown.h_full().object_fit(ObjectFit::Contain)
        })
        .into_any_element()
}

/// The item's heading: its name in the heading's role, its marks, and
/// the *more* menu at the line's end; quiet lines under it. Its picture, when
/// it has one, stands before them, or under them in a narrow column: the
/// name and the menu stay where they are.
pub fn form_heading(heading: FormHeading, scroll: Option<&ScrollHandle>, cx: &App) -> Div {
    let t = &look(cx).tokens;
    let FormHeading {
        title,
        picture,
        marks,
        notes,
        more,
        more_anchor,
        whole,
    } = heading;
    #[cfg(test)]
    super::tests::note_title(&title);
    // A menu with nothing in it (a new item no import can reach) is not
    // drawn.
    let more = more.filter(|more| !more.items.is_empty()).map(|more| {
        let menu = div().relative().flex_none().child(super::more_menu(more));
        match more_anchor {
            Some(anchor) => menu.tour_anchor(anchor, Side::Below, scroll),
            None => menu,
        }
    });
    let said = v_flex()
        .w_full()
        .min_w_0()
        .gap_1()
        .child(
            h_flex()
                .w_full()
                .min_w_0()
                .gap_2()
                .items_center()
                .child(
                    // Beside a narrow list the marks go under the title,
                    // and the title takes a second line before it is cut
                    // (#970).
                    h_flex()
                        .flex_1()
                        .min_w_0()
                        .flex_wrap()
                        .gap_x_2()
                        .gap_y_1()
                        .items_center()
                        .child(
                            div()
                                .debug_selector(|| "form-title".into())
                                .min_w_0()
                                .when(!whole, |title| title.line_clamp(2).text_ellipsis())
                                .text_heading()
                                .font_semibold()
                                .text_color(t.text)
                                .child(title),
                        )
                        .children(marks),
                )
                .children(more),
        )
        .children(
            notes
                .into_iter()
                // The heading may stand over two columns (#901): what it
                // says keeps the measure of a text to read.
                .map(|note| {
                    div()
                        .max_w(super::scaled(crate::layout::page_measure(cx)))
                        .text_body()
                        .text_color(t.text2)
                        .child(note)
                }),
        );
    let Some(picture) = picture else {
        return said;
    };
    // Reversed, the second line of a wrapped row stands over the first, and
    // the end of a line is its top.
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_wrap_reverse()
        .items_end()
        .gap_x_4()
        .gap_y_3()
        .child(picture)
        .child(said.flex_1().flex_basis(scaled(BESIDE_PICTURE)))
}

/// A group: its name as a small caption with what stands beside it, the
/// line that says what it is for, its fields in rows, then its body.
/// Every group but the first has a hairline over it.
pub fn form_group(
    group: FormGroup,
    index: usize,
    columns: usize,
    scroll: Option<&ScrollHandle>,
    cx: &App,
) -> AnyElement {
    group_ruled(group, index, index > 0, columns, scroll, cx)
}

/// [`form_group`], with its hairline or without it whatever its place.
fn group_ruled(
    group: FormGroup,
    index: usize,
    ruled: bool,
    columns: usize,
    scroll: Option<&ScrollHandle>,
    cx: &App,
) -> AnyElement {
    let t = &look(cx).tokens;
    #[cfg(test)]
    super::tests::note_group(&group);
    let FormGroup {
        name,
        beside,
        more,
        note,
        fields,
        body,
        anchor,
        head_anchor,
        fold,
    } = group;
    let closed = fold.as_ref().is_some_and(|fold| !fold.open);
    let more = more.map(|(label, section)| {
        super::link(("form-group-more", index), label)
            .on_click(move |_, window, cx| crate::guide::open_section(section, window, cx))
    });
    let sought = super::sought(name.as_ref(), scroll, cx);
    let of = name.clone();
    let named = name.is_some() || !beside.is_empty() || more.is_some();
    let (fold, said) = match fold {
        Some(fold) => {
            let said = (!fold.open).then(|| fold_values(&fold, cx));
            (Some(fold), said)
        }
        None => (None, None),
    };
    let name_line = named.then(|| {
        // A long state beside the name goes under it.
        h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap_1()
            .items_center()
            .children(name.map(|name| {
                match fold {
                    Some(fold) => fold_button(fold, name),
                    None => div()
                        .text_caption()
                        .font_semibold()
                        .text_color(t.text2)
                        .child(SharedString::from(name.to_uppercase()))
                        .into_any_element(),
                }
            }))
            .children(beside)
            .children(more)
    });
    let wide: Vec<bool> = fields.iter().map(|field| field.wide).collect();
    let rows = form_rows(&wide, columns);
    let mut fields: Vec<Option<FormField>> = fields.into_iter().map(Some).collect();
    let rows = rows.into_iter().map(|row| {
        let alone = row.len() == 1;
        let whole = alone && wide.get(row[0]).copied().unwrap_or(true);
        let drawn = row.into_iter().filter_map(|ix| {
            let field = fields.get_mut(ix)?.take()?;
            Some(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(form_field(field, (index, ix), scroll, cx)),
            )
        });
        h_flex()
            .w_full()
            .min_w_0()
            .gap_4()
            .items_start()
            .children(drawn)
            // A field alone on a row of two keeps one column's width.
            .when(alone && !whole && columns > 1, |row| {
                row.child(div().flex_1().min_w_0())
            })
    });
    // The name and the note as one part, which a tour may light alone.
    let note = note
        .filter(|note| note.shown && !closed)
        .map(|note| field_hint(note, (index, usize::MAX), cx));
    let head = (name_line.is_some() || note.is_some() || head_anchor.is_some()).then(|| {
        let head = v_flex()
            .relative()
            .w_full()
            .min_w_0()
            .gap_3()
            // The name and the values of a closed group read as one.
            .when(said.is_some(), |head| head.gap_1())
            .children(name_line)
            .children(said)
            .children(note);
        match head_anchor {
            Some(anchor) => head.tour_anchor(anchor, Side::Below, scroll),
            None => head,
        }
    });
    let drawn = v_flex()
        .relative()
        .w_full()
        .flex_none()
        .min_w_0()
        .gap_3()
        .when(ruled, |group| {
            group.pt_4().border_t(t.border_width).border_color(t.border)
        })
        .children(head)
        .children(rows.filter(|_| !closed))
        .children(body.into_iter().filter(|_| !closed))
        .children(sought);
    let drawn = match anchor {
        Some(anchor) => drawn.tour_anchor(anchor, Side::Below, scroll),
        None => drawn,
    };
    match of {
        Some(name) => super::about(
            drawn,
            ElementId::NamedInteger(name.clone(), index as u64),
            name,
        )
        .into_any_element(),
        None => drawn.into_any_element(),
    }
}

/// The name of a group that opens and closes, as the button that does it.
fn fold_button(fold: Fold, name: SharedString) -> AnyElement {
    let Fold {
        id,
        open,
        on_toggle,
        ..
    } = fold;
    let icon = if open {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };
    let selector = id.clone();
    super::line_start(
        super::button_with_icon(id, icon, name, Rank::Quiet)
            .on_click(move |event, window, cx| on_toggle(event, window, cx)),
    )
    .font_semibold()
    .debug_selector(move || selector.to_string())
    .into_any_element()
}

/// The values a closed group holds, on three lines at most (#975), which open
/// it as its name does; the pointer gets the whole of a text that is cut.
/// The keyboard has the name.
fn fold_values(fold: &Fold, cx: &App) -> Stateful<Div> {
    let id = SharedString::from(format!("{}-values", fold.id));
    let selector = id.clone();
    let on_toggle = fold.on_toggle.clone();
    field_note(fold.said.clone(), cx)
        .id(id.clone())
        .relative()
        .min_w_0()
        .line_clamp(3)
        .text_ellipsis()
        .cursor_pointer()
        .on_press(As::Button, fold.said.clone(), move |event, window, cx| {
            on_toggle(event, window, cx);
        })
        .debug_selector(move || selector.to_string())
        .child(super::whole_when_cut("whole", fold.said.clone()))
}

/// A field: its label with the info mark that stays, its control, under
/// it its error, else its hint while that shows, and then what belongs
/// to the field.
pub fn form_field(
    field: FormField,
    id: (usize, usize),
    scroll: Option<&ScrollHandle>,
    cx: &App,
) -> Div {
    let t = &look(cx).tokens;
    let FormField {
        label,
        tip,
        info,
        control,
        failed,
        error,
        hint,
        after,
        wide: _,
        anchor,
    } = field;
    let sought = super::sought(label.as_ref(), scroll, cx);
    let (info, control) = match &label {
        Some(name) => (
            info.map(|info| super::with_label(name.clone(), info).into_any_element()),
            super::with_label(name.clone(), control).into_any_element(),
        ),
        None => (info.map(IntoElement::into_any_element), control),
    };
    let labeled = label.is_some() || info.is_some();
    let label = labeled.then(|| {
        // A long state beside the label goes under it.
        h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .gap_1()
            .items_center()
            .children(label.map(|label| {
                div()
                    .id(SharedString::from(format!("form-field-{label}-{id:?}")))
                    .min_w_0()
                    .text_body()
                    .font_semibold()
                    .text_color(t.text)
                    .child(label)
                    .map(|label| {
                        #[cfg(test)]
                        let label = label.child(super::gauge::Gauge);
                        label
                    })
                    .when_some(tip, |label, tip| label.tooltip(super::tip(tip)))
            }))
            .children(info)
    });
    let below = match error {
        Some(error) => Some(field_error(error, cx).into_any_element()),
        None => hint
            .filter(|hint| hint.shown)
            .map(|hint| field_hint(hint, id, cx).into_any_element()),
    };
    let drawn = v_flex()
        .relative()
        .w_full()
        .min_w_0()
        .gap_1()
        .children(label)
        .children(failed.map(|why| super::notice(super::Tone::Danger, why, cx)))
        .child(control)
        .children(below)
        // Set a little apart from the field's own line.
        .children(
            (!after.is_empty()).then(|| v_flex().w_full().min_w_0().gap_2().pt_1().children(after)),
        )
        .children(sought);
    match anchor {
        Some(anchor) => drawn.tour_anchor(anchor, Side::Below, scroll),
        None => drawn,
    }
}

/// The name and the box of a field, over what is wrong with it.
pub(super) const FIELD_OVER_ERROR: f32 = 64.;

/// What is wrong with a field, under it: the caption's role in the
/// danger ink.
pub fn field_error(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_caption()
        .text_color(look(cx).tokens.danger)
        .debug_selector(|| "field-error".into())
        .relative()
        .child(text.into())
        .child(super::answer_mark(FIELD_OVER_ERROR))
}

/// A quiet line under a field or beside a control: the caption's role in
/// the secondary ink.
pub fn field_note(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_caption()
        .text_color(look(cx).tokens.text2)
        .child(text.into())
}

/// A line that always shows under what it explains, with the guide's
/// link after it: what an info mark said beside something that is no
/// field and no title (a post's state, a choice of buttons).
pub fn guide_note(
    id: impl Into<gpui_kit::ElementId>,
    text: impl Into<SharedString>,
    more: impl Into<SharedString>,
    section: bardo_app::GuideRef,
    cx: &App,
) -> Div {
    v_flex()
        .min_w_0()
        .items_start()
        .child(field_note(text, cx))
        .child(
            super::link(id, more)
                .on_click(move |_, window, cx| crate::guide::open_section(section, window, cx)),
        )
}

/// A field's hint: its text, then the guide's link when it took an info
/// mark's place.
fn field_hint(hint: FieldHint, id: (usize, usize), cx: &App) -> Div {
    let FieldHint { text, more, .. } = hint;
    let link = more.map(|(label, section)| {
        super::link(
            SharedString::from(format!("field-hint-{}-{}", id.0, id.1)),
            label,
        )
        .on_click(move |_, window, cx| crate::guide::open_section(section, window, cx))
    });
    v_flex()
        .min_w_0()
        .items_start()
        .child(field_note(text, cx))
        .children(link)
}

/// Whether `field` (an input, a select) or something inside it holds the
/// keyboard's focus: while it does, the field shows its hint. It still does
/// while a link reached from it has the focus: the hint's own would go
/// away under it, and the focus with it (#931).
///
/// From a press of the pointer to its release it answers as before the
/// press: a hint that went with the focus would move what is under it from
/// below the pointer, and the click would be lost (#1085). What is not drawn
/// by it asks [`has_keyboard`].
pub fn holds_focus(field: &impl Focusable, window: &Window, cx: &App) -> bool {
    super::stops::had_keyboard(&field.focus_handle(cx), window, cx)
}

/// [`holds_focus`] at this moment, a press or not: for what must not change
/// while the user types in it.
pub fn has_keyboard(field: &impl Focusable, window: &Window, cx: &App) -> bool {
    super::stops::has_keyboard(&field.focus_handle(cx), window, cx)
}

/// The least width a line beside *Save* is read at; with less it goes under
/// the button, instead of a column of single words.
const NOTICE_BESIDE: f32 = 220.;

/// The bar that keeps a form's *Save* in sight under the item: what
/// waits for an answer before the save goes through, then the button,
/// what the last action did beside it, and under them why the button
/// cannot run.
pub fn save_bar(
    asks: Vec<AnyElement>,
    save: impl IntoElement,
    notice: Option<AnyElement>,
    blocked: Option<AnyElement>,
) -> Div {
    v_flex()
        .min_w_0()
        .gap_2()
        .children(asks)
        .child(
            h_flex()
                .min_w_0()
                .gap_3()
                .items_center()
                .flex_wrap()
                .child(div().min_w_0().child(save))
                .children(
                    notice.map(|notice| div().flex_1().min_w(scaled(NOTICE_BESIDE)).child(notice)),
                ),
        )
        .children(blocked)
}

/// The button of a form that edits a record: a channel, an item of the
/// world, a narrator, a product, a learned style.
pub struct Save {
    pub id: &'static str,
    pub label: SharedString,
    pub bar: SaveBar,
    /// What [`SaveBar::note`] says, in the interface's language.
    pub note: SharedString,
    /// The button stands in the page and not in the bar that keeps its
    /// height: a note too long to go beside it goes under it (#1078).
    pub in_page: bool,
}

/// [`save_bar`] for a form that edits a record (#871): *Save* leads while
/// there is something to save, and says beside it why it is off
/// otherwise. `said` is what the last action said, and how it went.
pub fn record_bar(
    asks: Vec<AnyElement>,
    save: Save,
    said: Option<(BarSaid, AnyElement)>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let Save {
        id,
        label,
        bar,
        note,
        in_page,
    } = save;
    let (how, said) = said.map_or((BarSaid::Nothing, None), |(how, said)| (how, Some(said)));
    let why = note.clone();
    let note = bar.says_note(how).then(|| {
        div()
            .text_body()
            .text_color(look(cx).tokens.text2)
            .child(note)
            .debug_selector(move || format!("{id}-note"))
    });
    let button = super::button(id, label, super::lead_if(bar.enabled(), Lead::Decision))
        .disabled(!bar.enabled())
        .saves()
        .on_click(on_click);
    // Off, its tooltip says why. The box is there on or off, whatever was
    // said: without it the button would be another, and lose the focus.
    let button = button.tip_if(id, (!bar.enabled()).then_some(why));
    // Whether something waits to be saved: the button shows it too, so it
    // is said only where one line holds both (#970).
    if said.is_none() && matches!(bar, SaveBar::Unchanged | SaveBar::Changed | SaveBar::Asking) {
        let button = div()
            .debug_selector(move || id.to_owned())
            .flex_none()
            .child(button);
        return v_flex()
            .w_full()
            .min_w_0()
            .gap_2()
            .children(asks)
            .child(if in_page {
                h_flex()
                    .w_full()
                    .flex_wrap()
                    .gap_x_3()
                    .gap_y_1()
                    .items_center()
                    .child(button)
                    .children(note.map(|note| note.min_w_0()))
            } else {
                h_flex().w_full().child(beside_if_whole(button, note))
            });
    }
    save_bar(
        asks,
        div().debug_selector(move || id.to_owned()).child(button),
        Some(
            v_flex()
                .min_w_0()
                .gap_1()
                .children(said)
                .children(note)
                .into_any_element(),
        ),
        None,
    )
}

/// `button` on a line of its own height, with `note` beside it only where
/// the line holds the whole of it.
fn beside_if_whole(button: impl IntoElement, note: Option<Div>) -> Line {
    let gap = scaled_px(12.);
    // The ring the button wears in focus stays on the line.
    let height = scaled_px(tokens().control.0 * REM) + super::fixed(2. * RING_OUT);
    let mut button = button.into_any_element();
    line(height, gap, move |room, window, cx| {
        let button_needs = needs(&mut button, window, cx);
        let taken = button_needs + gap;
        // A name longer than the line shortens in it.
        let mut pieces = vec![Piece::held(button, button_needs.min(room))];
        if let Some(note) = note {
            let mut note = note.flex_none().whitespace_nowrap().into_any_element();
            if taken + needs(&mut note, window, cx) <= room + laid_slack() {
                pieces.push(Piece::whole(note));
            }
        }
        pieces
    })
}
