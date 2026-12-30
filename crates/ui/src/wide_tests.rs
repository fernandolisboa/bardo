//! A window from 1200 px (issue #985): a page of cards or tables fills it.
//! From 1600 px (issue #901) a record also puts its groups in two columns,
//! and what is read keeps its measure in the middle. Under each width
//! nothing of it shows.

use std::path::Path;

use bardo_app::bardo_domain::{ScenesForm, Stage, UiStyle};
use bardo_app::{
    CatalogPlace, Control, Destination, GuidePlace, PointerTarget, SettingsTab, ShowcasePlace,
    TourAnchor,
};
use gpui_kit::{Bounds, Entity, Pixels, TestAppContext, VisualTestContext, size};

use crate::form_tests::press;
use crate::guide::GuideEvent;
use crate::parts::scenes::READING_WIDTH;
use crate::shell::Shell;
use crate::{appearance, kit, layout};

/// The widest a window is before its class is the largest, and the window
/// the class is reviewed at.
const UNDER: f32 = 1599.;
/// The widest a window is before its pages fill it, the narrowest that
/// does, and the one Bardo opens in.
const UNDER_FILLED: f32 = 1199.;
const FILLED_FROM: f32 = 1200.;
const OPENS_AT: f32 = 1260.;
/// What a screen's header keeps at its end.
const EDGE: f32 = 16.;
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

#[gpui_kit::test]
fn pages_fill_a_window_from_1200_in_bancada(cx: &mut TestAppContext) {
    pages_fill_from_1200(UiStyle::Bancada, cx);
}

#[gpui_kit::test]
fn pages_fill_a_window_from_1200_in_palco(cx: &mut TestAppContext) {
    pages_fill_from_1200(UiStyle::Palco, cx);
}

#[gpui_kit::test]
fn pages_fill_a_window_from_1200_in_caderno(cx: &mut TestAppContext) {
    pages_fill_from_1200(UiStyle::Caderno, cx);
}

fn a_wide_window_is_used(style: UiStyle, cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = open(style, folder.path(), cx);
    videos_fill_the_page(style, &shell, cx);
    records_take_two_columns(style, &shell, cx);
    what_is_read_stands_in_the_middle(style, &shell, cx);
    a_title_stands_over_both_its_columns(style, &shell, cx);
    a_highlight_is_its_card(style, &shell, cx);
}

fn pages_fill_from_1200(style: UiStyle, cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = open(style, folder.path(), cx);
    pages_end_with_their_header(style, &shell, cx);
    scenes_take_the_page(style, &shell, cx);
}

/// Bardo with the showcase's data in `folder`, in `style`.
fn open<'a>(
    style: UiStyle,
    folder: &Path,
    cx: &'a mut TestAppContext,
) -> (Entity<Shell>, &'a mut VisualTestContext) {
    let bardo = crate::headless::showcase(folder);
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
    (shell, cx)
}

fn place(screen: Destination) -> ShowcasePlace {
    ShowcasePlace::Place(GuidePlace::Screen(screen))
}

/// `what` ends where the header does.
fn ends_with_the_header(what: Bounds<Pixels>, width: f32, said: &str) {
    let end = kit::fixed(width - EDGE);
    assert!(
        (what.right() - end).abs() <= kit::fixed(1.),
        "{said} at {width}: {what:?}"
    );
}

/// The pages of cards, tables and figures: one right edge for the header
/// and what is under it from 1200 px, the style's measure under that.
fn pages_end_with_their_header(style: UiStyle, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let measure = cx.update(|_, cx| kit::fixed(layout::page_measure(cx)));
    let filled = [FILLED_FROM, OPENS_AT, UNDER, FROM];
    for screen in [
        Destination::Videos,
        Destination::Overview,
        Destination::Costs,
    ] {
        show(place(screen), shell, cx);
        let said = format!("{screen:?} in {style:?}");
        let aside = screen != Destination::Videos;
        widen(UNDER_FILLED, cx);
        let page = cx.debug_bounds("page-content").expect(&said);
        // A page of tables takes a page's width in every style (Costs).
        let most = measure.max(kit::fixed(bardo_app::Columns::PAGE));
        assert!(page.size.width <= most, "{said}: {page:?}");
        assert_eq!(cx.debug_bounds("page-aside"), None, "{said}");
        for width in filled {
            widen(width, cx);
            ends_with_the_header(cx.debug_bounds("header-end").expect(&said), width, &said);
            let page = cx.debug_bounds("page-content").expect(&said);
            // At 1200 Palco's large picture needs the whole width.
            let under = style == UiStyle::Palco && width == FILLED_FROM;
            if aside && under {
                assert_eq!(cx.debug_bounds("page-aside"), None, "{said}");
            }
            if aside && !under {
                let beside = cx.debug_bounds("page-aside").expect(&said);
                assert_eq!(beside.top(), page.top(), "{said} at {width}");
                assert!(beside.left() > page.right(), "{said} at {width}");
                assert!(page.size.width >= kit::fixed(600.), "{said} at {width}");
                ends_with_the_header(beside, width, &said);
            } else {
                ends_with_the_header(page, width, &said);
            }
        }
    }

    // Beside a list: the figures and the chart of Performance fill, and
    // what is said of the picked post keeps the measure.
    show(place(Destination::Performance), shell, cx);
    let said = format!("Performance in {style:?}");
    widen(UNDER_FILLED, cx);
    let under = cx.debug_bounds("performance-history").expect(&said);
    assert!(under.size.width <= measure, "{said}: {under:?}");
    for width in filled {
        widen(width, cx);
        let chart = cx.debug_bounds("performance-history").expect(&said);
        ends_with_the_header(chart, width, &said);
        let post = cx.debug_bounds("performance-post-head").expect(&said);
        assert_eq!(post.left(), chart.left(), "{said} at {width}");
        assert!(post.size.width <= measure, "{said} at {width}: {post:?}");
    }

    // The accounts share their rows once two of them have room.
    show(place(Destination::Accounts), shell, cx);
    let said = format!("Accounts in {style:?}");
    for width in [UNDER_FILLED, FILLED_FROM, OPENS_AT, UNDER, FROM] {
        widen(width, cx);
        let first = cx.debug_bounds("account-card-0").expect(&said);
        let second = cx.debug_bounds("account-card-1").expect(&said);
        if width == UNDER_FILLED {
            assert!(first.size.width <= measure, "{said}: {first:?}");
        }
        if width < UNDER {
            assert!(second.top() > first.top(), "{said} at {width}");
        } else {
            assert_eq!(second.top(), first.top(), "{said} at {width}");
            assert_eq!(second.size, first.size, "{said} at {width}");
        }
        if width > UNDER_FILLED {
            let last = if width < UNDER { first } else { second };
            ends_with_the_header(last, width, &said);
        }
    }
}

/// The reading view of Scenes and Clips: its rows and the open scene are as
/// wide as the page from 1200 px, and a text in them keeps the measure.
fn scenes_take_the_page(style: UiStyle, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    cx.update(|_, cx| layout::show(style, ScenesForm::Reading, cx));
    let measure = kit::fixed(READING_WIDTH);
    for stage in [Stage::Scenes, Stage::Clips] {
        show(ShowcasePlace::Place(GuidePlace::Stage(stage)), shell, cx);
        let said = format!("{stage:?} in {style:?}");
        widen(UNDER_FILLED, cx);
        let open = cx.debug_bounds("reading-open").expect(&said);
        assert!(open.size.width <= measure, "{said}: {open:?}");
        let mut opens_with = kit::fixed(0.);
        for width in [FILLED_FROM, OPENS_AT, UNDER, FROM, WIDE] {
            widen(width, cx);
            let open = cx.debug_bounds("reading-open").expect(&said);
            // Palco's rows are in a card of their own, which ends 12 px
            // from the window and keeps 16 inside.
            if style == UiStyle::Palco {
                assert!(
                    open.right() >= kit::fixed(width - 2. * EDGE),
                    "{said} at {width}: {open:?}"
                );
            } else {
                ends_with_the_header(open, width, &said);
            }
            let mut prompts = Vec::new();
            let mut narrations = Vec::new();
            for row in 0..5 {
                let Some(whole) = cx.debug_bounds(format!("reading-row-{row}").leak()) else {
                    continue;
                };
                assert_eq!(whole.right(), open.right(), "{said} at {width}");
                let text = cx
                    .debug_bounds(format!("reading-text-{row}").leak())
                    .expect(&said);
                assert!(text.size.width <= measure, "{said} at {width}: {text:?}");
                narrations.push(text.size.width);
                // At the window it is reviewed at, the prompt has a column.
                let prompt = cx.debug_bounds(format!("reading-prompt-{row}").leak());
                assert_eq!(prompt.is_some(), width >= UNDER, "{said} at {width}");
                if let Some(prompt) = prompt {
                    assert!(prompt.left() > text.right(), "{said} at {width}");
                    assert!(prompt.size.width <= measure, "{said} at {width}");
                    prompts.push(prompt.left());
                }
            }
            // Whatever a row's state says, its prompt starts where the
            // others do.
            prompts.dedup();
            assert!(prompts.len() <= 1, "{said} at {width}: {prompts:?}");
            // A narration whole in the window Bardo opens in is whole in a
            // wider one.
            let least = narrations.into_iter().min().expect(&said);
            if width == OPENS_AT {
                opens_with = least;
            }
            assert!(
                width < OPENS_AT || least >= opens_with,
                "{said} at {width}: {least:?}, {opens_with:?} at {OPENS_AT}"
            );
        }
    }
    cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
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
        widen(UNDER_FILLED, cx);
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

/// Settings › Networks names the apps of both columns, so it is over both.
fn a_title_stands_over_both_its_columns(
    style: UiStyle,
    shell: &Entity<Shell>,
    cx: &mut VisualTestContext,
) {
    let place = GuidePlace::Settings(SettingsTab::Networks);
    show(ShowcasePlace::Place(place), shell, cx);
    widen(WIDE, cx);
    let title = TourAnchor::Control(Control::CredentialsWhy);
    let title = cx.update(|window, cx| crate::tour::find(title, window, cx));
    let title = title.expect("the title").bounds;
    let first = cx.debug_bounds("place-first").expect("a column");
    let second = cx.debug_bounds("place-second").expect("a second");
    assert!(title.bottom() <= first.top(), "{style:?}: {title:?}");
    assert_eq!(first.top(), second.top(), "{style:?}");
}

/// Where highlights are cards, the card itself takes the pointer: nothing
/// smaller lights inside it (#879).
fn a_highlight_is_its_card(style: UiStyle, shell: &Entity<Shell>, cx: &mut VisualTestContext) {
    let highlights = TourAnchor::Control(Control::SourceHighlights);
    let place = GuidePlace::Screen(Destination::Highlights);
    show(ShowcasePlace::Place(place), shell, cx);
    let card = |cx: &mut VisualTestContext| {
        (0..8).find_map(|ix| cx.debug_bounds(format!("highlight-card-{ix}").leak()))
    };
    widen(WIDE, cx);
    let target = PointerTarget::new(CatalogPlace::At(place), highlights).unwrap();
    shell.update_in(cx, |shell, window, cx| {
        shell.show_pointer(target, window, cx);
        shell.guide_event(GuideEvent::PointerDone, window, cx);
    });
    cx.run_until_parked();
    let at = card(cx).unwrap_or_else(|| panic!("no card in {style:?}"));
    // Its padding is the card's: a press at its edge opens it.
    let edge = at.origin + gpui_kit::point(kit::fixed(3.), kit::fixed(3.));
    let before = cx.debug_bounds("highlight-card-0").is_some();
    assert!(before, "{style:?}: the first is a card while closed");
    cx.simulate_click(edge, gpui_kit::Modifiers::none());
    cx.run_until_parked();
    assert_ne!(card(cx), Some(at), "{style:?}: the open one is no card");
    widen(UNDER, cx);
    assert_eq!(card(cx), None, "{style:?}: rows under 1600 px");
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
