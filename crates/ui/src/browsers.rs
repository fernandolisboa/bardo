//! The browsers that film custom scenes (#742): tested by themselves once,
//! hidden and free, the first time a screen offers what needs one.

use bardo_app::{Bardo, BrowserStanding, Text};
use gpui_kit::{App, Entity};

/// Tests the browsers in the background when nothing is known of them yet.
pub(crate) fn test_once(bardo: &Entity<Bardo>, cx: &mut App) {
    if bardo.read(cx).film_room().standing() == BrowserStanding::Unknown {
        test(bardo, cx);
    }
}

/// Tests the browsers in the background now, unless a test runs already.
pub(crate) fn test(bardo: &Entity<Bardo>, cx: &mut App) {
    let room = bardo.read(cx).film_room();
    if !room.begin_test() {
        return;
    }
    let bardo = bardo.clone();
    cx.spawn(async move |cx| {
        cx.background_executor()
            .spawn(async move { room.test_all(&()) })
            .await;
        bardo.update(cx, |_, cx| cx.notify());
    })
    .detach();
}

/// Why nothing can be written or filmed with the browsers as they stand;
/// `None` when one passes.
pub(crate) fn standing(standing: BrowserStanding) -> Option<Text> {
    match standing {
        BrowserStanding::Passes => None,
        BrowserStanding::PickedFails => Some(Text::CustomBrowserPicked),
        BrowserStanding::NonePasses => Some(Text::CustomBrowserNone),
        BrowserStanding::Unknown | BrowserStanding::Testing => Some(Text::CustomBrowserTesting),
    }
}

/// A browser as it names itself (`Chrome/159.0.8154.112`), as people do:
/// *Chrome 159*.
pub(crate) fn short_name(version: &str) -> String {
    match version.split_once('/') {
        Some((name, number)) => {
            let major = number.split('.').next().unwrap_or(number);
            format!("{name} {major}")
        }
        None => version.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::short_name;

    #[test]
    fn a_browser_is_named_with_its_major_version() {
        assert_eq!(short_name("Chrome/159.0.8154.112"), "Chrome 159");
        assert_eq!(short_name("Google Chrome 146"), "Google Chrome 146");
    }
}
