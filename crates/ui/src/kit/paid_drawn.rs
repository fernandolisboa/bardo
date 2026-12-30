//! The paid buttons drawn, for a test that presses each of them wherever
//! it stands.

use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::parts::{Action, OnClick};

thread_local! {
    static DRAWN: RefCell<BTreeMap<String, Option<OnClick>>> = RefCell::default();
}

pub(super) fn record(action: &Action) {
    let off = action.held || action.disabled.is_some();
    let press = (!off).then(|| action.on_click.clone());
    DRAWN.with_borrow_mut(|drawn| drawn.insert(action.id.to_string(), press));
}

/// Those drawn since the last call, by id, each with its press while it
/// is on.
pub(crate) fn take() -> BTreeMap<String, Option<OnClick>> {
    DRAWN.take()
}
