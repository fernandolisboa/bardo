//! Items the keyboard goes through as one (issue #937): the navigation's
//! places, a video's stages. The group is one Tab stop, on the item that is
//! on screen; the arrows move inside it, and Home and End go to its ends.
//! Moving opens nothing: Enter or Space does.

use gpui_kit::{App, FocusHandle, KeyDownEvent, MouseDownEvent, Window};

use super::{reach, stops};

/// How the items of a group stand, and so which arrows move among them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Along {
    /// ↑ and ↓.
    Column,
    /// ← and →.
    Row,
}

/// `items` as one Tab stop: the item with the focus, so that the next Tab
/// leaves the group; else the `current` one; else the first. Call it as the
/// frame is drawn, with the items that show.
pub fn one_stop(
    items: Vec<FocusHandle>,
    current: Option<usize>,
    window: &Window,
) -> Vec<FocusHandle> {
    let focused = items.iter().position(|item| item.is_focused(window));
    let stop = focused
        .or(current.filter(|ix| *ix < items.len()))
        .unwrap_or(0);
    let items: Vec<FocusHandle> = items
        .into_iter()
        .enumerate()
        .map(|(ix, item)| item.tab_index(0).tab_stop(ix == stop))
        .collect();
    stops::note_group(&items);
    items
}

/// Moves the focus among `items` when `event` is one of the group's keys,
/// over what a panel covers, and stops at the ends. Says whether it was.
pub fn walk(
    items: &[FocusHandle],
    along: Along,
    event: &KeyDownEvent,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    if event.keystroke.modifiers.modified() {
        return false;
    }
    let at = items.iter().position(|item| item.is_focused(window));
    let open = |item: &&FocusHandle| !stops::covered(item);
    let to = match (along, event.keystroke.key.as_str()) {
        (Along::Column, "down") | (Along::Row, "right") => {
            items.iter().skip(at.map_or(0, |at| at + 1)).find(open)
        }
        (Along::Column, "up") | (Along::Row, "left") => {
            items[..at.unwrap_or(items.len())].iter().rev().find(open)
        }
        (_, "home") => items.iter().find(open),
        (_, "end") => items.iter().rev().find(open),
        _ => return false,
    };
    reach::keyed();
    if let Some(item) = to {
        window.focus(item, cx);
    }
    true
}

/// A press on an item leaves the keyboard with no control, as one on any
/// button does with none of its own: a field that had it saves what was
/// typed, and the arrows are not the group's until Tab enters it.
pub fn press(_: &MouseDownEvent, window: &mut Window, cx: &mut App) {
    window.prevent_default();
    stops::go_home(window, cx);
}
