//! What is missing, and the button that goes where it is given (issue
//! #965). A screen that says a [`Text`] it was handed (an error, why a
//! button is off) says it with one of these, so a refusal that another
//! place of the app solves never stands without its way there. What such a
//! text lacks, and whether it still does, is `bardo_app`'s
//! ([`Bardo::ways_out`], [`Bardo::is_over`]): once the key is saved and the
//! user is back, the line is gone.

use std::panic::Location;
use std::rc::Rc;

use bardo_app::bardo_domain::Provider;
use bardo_app::{Bardo, Text, WayOut};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::{App, ClickEvent, Div, SharedString, Window, div};

use super::{Asked, Button, Rank, Tone, field_error, field_note, long_button, scaled};
use crate::guide;
use crate::parts::{Action, OnClick};

fn follow(way: WayOut) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| guide::follow(way, window, cx)
}

/// The words of a text that may be a refusal, for a screen that draws them
/// itself and puts [`ways_out`] by them.
pub fn words(text: Text, bardo: &Bardo) -> SharedString {
    SharedString::from(bardo.text(text).into_owned())
}

/// The words of a text that may be a refusal, for the tooltip of a button it
/// holds, where the same page says it with [`said`] and its button.
pub fn tip_words(text: Text, bardo: &Bardo) -> SharedString {
    words(text, bardo)
}

/// The button to `way`, for what stands beside words of its own.
pub fn way_out(
    id: impl Into<gpui_kit::ElementId>,
    way: WayOut,
    asked: impl Into<Asked>,
    bardo: &Bardo,
) -> Button {
    long_button(id, words(way.label(), bardo), asked).on_click(follow(way))
}

/// The same as an action of a notice of the attention line.
pub fn way_action(id: &'static str, text: Text, bardo: &Bardo) -> Option<Action> {
    let way = bardo.ways_out(text).into_iter().next()?;
    Some(action_to(id, way, bardo))
}

/// The button to `way`, for a card that takes actions.
pub fn action_to(id: impl Into<gpui_kit::ElementId>, way: WayOut, bardo: &Bardo) -> Action {
    Action::new(
        id,
        words(way.label(), bardo),
        Rank::Secondary,
        Rc::new(follow(way)) as OnClick,
    )
}

/// The buttons `text` takes, in a row that wraps; `None` for a text that
/// needs none, or that is over.
#[track_caller]
pub fn ways_out(text: Text, bardo: &Bardo) -> Option<Div> {
    if bardo.is_over(text) {
        return None;
    }
    ways_to(bardo.ways_out(text), text, bardo)
}

/// The buttons to `ways`, for words that carry their provider and so are
/// no [`Text`] of the refusal alone. `about` tells two of one place apart.
#[track_caller]
pub fn ways_to(
    ways: impl IntoIterator<Item = WayOut>,
    about: impl std::fmt::Debug,
    bardo: &Bardo,
) -> Option<Div> {
    let from = Location::caller();
    let mut ways = ways.into_iter().peekable();
    ways.peek().is_some().then(|| {
        h_flex()
            .min_w_0()
            .flex_wrap()
            .gap_2()
            .children(ways.map(|way| {
                let code = way.code();
                let id = SharedString::from(format!("way-out-{code}-{about:?}-{}", from.line()));
                div()
                    .min_w_0()
                    .max_w_full()
                    .debug_selector(|| format!("way-out-{code}"))
                    .child(way_out(id, way, Rank::Secondary, bardo))
            }))
    })
}

/// `text` in its tone, as [`super::notice`] says one, with its buttons
/// under the sentence. A refusal that is over draws nothing.
#[track_caller]
pub fn said(tone: Tone, text: Text, bardo: &Bardo, cx: &App) -> Div {
    said_as(tone, text, words(text, bardo), bardo, cx)
}

/// What is wrong with the field over it, which a press far from the field
/// brings into view ([`super::show_answer`]).
#[track_caller]
pub fn field_answer(text: Text, bardo: &Bardo, cx: &App) -> Div {
    div()
        .relative()
        .debug_selector(|| "field-answer".into())
        .child(said(Tone::Danger, text, bardo, cx))
        .child(super::answer_mark(super::forms::FIELD_OVER_ERROR))
}

/// [`said`] with the names in the sentence filled in already.
#[track_caller]
pub fn said_as(
    tone: Tone,
    text: Text,
    words: impl Into<SharedString>,
    bardo: &Bardo,
    cx: &App,
) -> Div {
    let ways = ways_out(text, bardo).map(|ways| ways.pt_1());
    super::notice_with(tone, words, ways, cx).when(bardo.is_over(text), Div::hidden)
}

/// A sentence that names the provider whose key is missing, with the
/// button to that provider's row.
#[track_caller]
pub fn said_key(
    tone: Tone,
    provider: Provider,
    words: impl Into<SharedString>,
    bardo: &Bardo,
    cx: &App,
) -> Div {
    said_to(tone, [WayOut::Key(provider)], words, bardo, cx)
}

/// A sentence put together by the app, with the buttons it told to go with
/// it; as [`super::notice`] when it told none.
#[track_caller]
pub fn said_to(
    tone: Tone,
    ways: impl IntoIterator<Item = WayOut>,
    words: impl Into<SharedString>,
    bardo: &Bardo,
    cx: &App,
) -> Div {
    let words = words.into();
    let ways = ways_to(ways, &words, bardo).map(|ways| ways.pt_1());
    super::notice_with(tone, words, ways, cx)
}

#[track_caller]
fn under(line: Div, text: Text, bardo: &Bardo) -> Div {
    match ways_out(text, bardo) {
        None => line,
        Some(ways) => v_flex()
            .min_w_0()
            .gap(scaled(6.))
            .items_start()
            .child(line)
            .child(ways)
            .when(bardo.is_over(text), Div::hidden),
    }
}

/// [`said`] as what is wrong with a field, under it.
#[track_caller]
pub fn field_refusal(text: Text, bardo: &Bardo, cx: &App) -> Div {
    under(field_error(words(text, bardo), cx), text, bardo)
}

/// [`said`] as a quiet line under a control.
#[track_caller]
pub fn note_said(text: Text, bardo: &Bardo, cx: &App) -> Div {
    under(field_note(words(text, bardo), cx), text, bardo)
}
