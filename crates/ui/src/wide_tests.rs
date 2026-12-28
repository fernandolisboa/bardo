//! A window from 1600 px (issue #901): collections fill it, a record puts
//! its groups in two columns, and what is read keeps its measure in the
//! middle. Under that width nothing of it shows.

use bardo_app::bardo_domain::{ScenesForm, Stage, UiStyle};
use bardo_app::{Destination, GuidePlace, SettingsTab, ShowcasePlace};
use gpui_kit::{Bounds, Entity, Pixels, TestAppContext, VisualTestContext, size};

use crate::form_tests::press;
use crate::shell::Shell;
use crate::{appearance, kit, layout};

/// The widest a window is before its class is the largest, and the window
/// the class is reviewed at.
const UNDER: f32 = 1599.;
const FROM: f32 = 1600.;
const WIDE: f32 = 1920.;

#[gpui_kit::test]
fn a_wide_window_is_used_in_bancada(cx: &mut TestAppContext) {
    a_wide_window_is_used(UiStyle::Bancada, cx);
}

#[gpui_kit::test]
fn a_wide_window_is_used_in_palco(cx: &mut TestAppContext) {
    a_wide_window_is_used(UiStyle::Palco, cx);
}

#[gpui_kit::test]
fn a_wide_window_is_used_in_caderno(cx: &mut TestAppContext) {
    a_wide_window_is_used(UiStyle::Caderno, cx);
}

fn a_wide_window_is_used(style: UiStyle, cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase(folder.path());
    cx.update(|cx| {
        gpui_kit::init(cx);
        appearance::init(UiStyle::Bancada, appearance::Choices::of(&bardo), cx);
        crate::editor::init(cx);
        crate::guide_screen::init(cx);
        crate::appearance_panel::init(cx);
        crate::command_palette::init(cx);
        crate::kit::init_stops(cx);
        layout::follow(&bardo, cx);
    });
    let (shell, cx) = cx.add_window_view(|window, cx| Shell::new(bardo, window, cx));
    shell.update(cx, |shell, cx| shell.prepare_showcase(cx));
    cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));

    videos_fill_the_page(style, &shell, cx);
    records_take_two_columns(style, &shell, cx);
    what_is_read_stands_in_the_middle(style, &shell, cx);
}

fn show(place: ShowcasePlace, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    shell.update_in(cx, |shell, window, cx| shell.show_place(place, window, cx));
    cx.run_until_parked();
}

fn widen(width: f32, cx: &mut VisualTestContext) {
    cx.simulate_resize(size(kit::fixed(width), kit::fixed(1040.)));
    cx.run_until_parked();
}

/// The listed videos on screen, in their order.
fn cards(cx: &mut VisualTestContext) -> Vec<Bounds<Pixels>> {
    (0..16)
        .filter_map(|ix| cx.debug_bounds(format!("video-list-row-{ix}").leak()))
        .collect()
}

fn videos_fill_the_page(style: UiStyle, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let place = ShowcasePlace::Place(GuidePlace::Screen(Destination::Videos));
    show(place, shell, cx);
    widen(WIDE, cx);
    let page = cx.debug_bounds("page-content").expect("the page");
    assert!(
        page.size.width > kit::fixed(WIDE * 0.75),
        "{style:?} leaves the page {page:?}"
    );
    let all = cards(cx);
    assert_eq!(all.len(), 8, "{style:?}: four in progress, four published");
    // Each of the two rows shares its width, and starts at the page's edge.
    for row in all.chunks(4) {
        assert_eq!(row[0].left(), page.left(), "{style:?}");
        for card in row {
            assert_eq!(card.top(), row[0].top(), "{style:?}");
            assert!(
                (card.size.width - row[0].size.width).abs() <= kit::fixed(1.),
                "{style:?}: {row:?}"
            );
        }
    }
    // Published ones are smaller, and a row that is not full keeps the
    // rest of itself empty.
    let last = all[7];
    assert!(last.size.width < all[0].size.width, "{style:?}");
    assert!(last.right() < page.right() - last.size.width, "{style:?}");

    // Where Palco's fourth video starts a second row, it is as wide as the
    // ones over it.
    if style == UiStyle::Palco {
        widen(1260., cx);
        let rows = cards(cx);
        assert!(rows[3].top() > rows[0].top());
        assert!((rows[3].size.width - rows[0].size.width).abs() <= kit::fixed(1.));
        widen(WIDE, cx);
    }

    // One channel's videos alone: the second one's leave.
    press("video-list-channel-label-1", cx);
    let picked = cards(cx).len();
    assert!(picked > 0 && picked < 8, "{style:?} shows {picked}");
    press("video-list-channel-label-0", cx);
    assert_eq!(cards(cx).len(), 8, "{style:?}");

    // A video starts in Ideas, of the channel picked over the list.
    let starts_on = |picked: &'static str, cx: &mut VisualTestContext| {
        show(place, shell, cx);
        press(picked, cx);
        press("video-new", cx);
        shell.read_with(cx, |shell, cx| {
            assert_eq!(shell.shown_screen(), Destination::Themes, "{style:?}");
            shell.ideas_channel(cx).expect("a channel's ideas")
        })
    };
    let first = starts_on("video-list-channel-label-1", cx);
    let second = starts_on("video-list-channel-label-2", cx);
    assert_ne!(first, second, "{style:?}");
    // With all of them shown, Ideas stays where it was.
    assert_eq!(starts_on("video-list-channel-label-0", cx), second);
}

fn records_take_two_columns(style: UiStyle, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let screens = [
        Destination::World,
        Destination::Products,
        Destination::Channels,
        Destination::Narrators,
    ]
    .map(|screen| {
        (
            GuidePlace::Screen(screen),
            ["record-first", "record-second"],
        )
    });
    let settings = [
        SettingsTab::Appearance,
        SettingsTab::Work,
        SettingsTab::Checks,
    ]
    .map(|tab| (GuidePlace::Settings(tab), ["place-first", "place-second"]));
    for (place, [first, second]) in screens.into_iter().chain(settings) {
        show(ShowcasePlace::Place(place), shell, cx);
        widen(UNDER, cx);
        let said = format!("{place:?} in {style:?}");
        assert_eq!(cx.debug_bounds(second), None, "{said} at {UNDER}");
        for width in [FROM, WIDE] {
            widen(width, cx);
            let first = cx.debug_bounds(first).expect(&said);
            let second = cx.debug_bounds(second).expect(&said);
            assert_eq!(first.top(), second.top(), "{said} at {width}");
            assert!(second.left() > first.right(), "{said} at {width}");
            assert!(
                (first.size.width - second.size.width).abs() <= kit::fixed(1.),
                "{said} at {width}: {first:?} {second:?}"
            );
            assert!(second.right() <= kit::fixed(width), "{said} at {width}");
        }
    }
}

fn what_is_read_stands_in_the_middle(
    style: UiStyle,
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
) {
    // A script has a measure of its own, beside its checks (#903).
    for stage in [Stage::Narration, Stage::Dossier] {
        show(ShowcasePlace::Place(GuidePlace::Stage(stage)), shell, cx);
        let said = format!("{stage:?} in {style:?}");
        widen(UNDER, cx);
        let start = cx.debug_bounds("screen-start").expect(&said).left();
        let under = cx.debug_bounds("page-content").expect(&said);
        assert_eq!(under.left(), start, "{said} at {UNDER}");
        widen(WIDE, cx);
        let start = cx.debug_bounds("screen-start").expect(&said).left();
        let read = cx.debug_bounds("page-content").expect(&said);
        assert_eq!(
            read.size.width, under.size.width,
            "{said} keeps its measure"
        );
        let before = read.left() - start;
        let after = kit::fixed(WIDE) - read.right();
        assert!(before > kit::fixed(100.), "{said}: {read:?}");
        // The page keeps its padding (and Palco its gutter) after it.
        assert!(
            (after - before).abs() <= kit::fixed(32.),
            "{said}: {before:?} before, {after:?} after"
        );
    }
}
