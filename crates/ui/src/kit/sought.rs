//! What a search over a place's options led to (issue #906): the field or
//! the group of that name comes into view and wears a ring, until the
//! screen that asked for it lets it go.

use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::prelude::*;
use gpui_kit::{App, Div, Global, ScrollHandle, SharedString, div};

use super::{focus_ring, reveal_once};
use crate::appearance::look;

struct Sought {
    name: SharedString,
    /// It was not scrolled to yet.
    pending: Rc<Cell<bool>>,
}

impl Global for Sought {}

/// Looks for the field or the group called `name` from the next frame on,
/// in place of any other.
pub fn seek(name: impl Into<SharedString>, cx: &mut App) {
    cx.set_global(Sought {
        name: name.into(),
        pending: Rc::new(Cell::new(true)),
    });
}

/// Lets go of what [`seek`] looked for.
pub fn stop_seeking(cx: &mut App) {
    if cx.has_global::<Sought>() {
        cx.remove_global::<Sought>();
    }
}

/// The ring over what is called `name`, when it is what a search led to;
/// its parent has to be `relative`.
pub fn sought(name: Option<&SharedString>, scroll: Option<&ScrollHandle>, cx: &App) -> Option<Div> {
    #[cfg(test)]
    super::tests::note_seekable(name);
    let sought = cx.try_global::<Sought>()?;
    if name != Some(&sought.name) {
        return None;
    }
    Some(
        div()
            .debug_selector(|| "sought".to_owned())
            .absolute()
            .inset_0()
            .child(focus_ring(look(cx).tokens.focus))
            .child(reveal_once(Rc::clone(&sought.pending), scroll)),
    )
}
