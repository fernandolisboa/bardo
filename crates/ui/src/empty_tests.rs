//! No place is ever a sentence alone (#869): from a fresh install to the
//! first video, each says what goes there and holds the button that makes
//! it, in every interface style and at the narrowest window.

use bardo_app::bardo_domain::{ChannelDraft, ProjectDraft, ScenesForm, UiStyle};
use bardo_app::{
    Bardo, Destination, GuidePlace, LibraryTab, LooseVideoDraft, ShowcasePlace, Stage,
};
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, size};

use crate::attention_tests::{shell_at_first, shell_over};
use crate::shell::Shell;
use crate::{headless, kit, layout};

const STYLES: [UiStyle; 3] = [UiStyle::Bancada, UiStyle::Palco, UiStyle::Caderno];

/// The places that need a channel or a project, or list what is not made
/// yet. The first five are empty until there is a channel.
const PLACES: [Destination; 13] = [
    Destination::Overview,
    Destination::Research,
    Destination::Themes,
    Destination::Videos,
    Destination::Performance,
    Destination::Accounts,
    Destination::Channels,
    Destination::Products,
    Destination::Narrators,
    Destination::World,
    Destination::Styles,
    Destination::Highlights,
    Destination::Costs,
];
/// How many of them, from the first, hold *Create a channel*.
const NEED_A_CHANNEL: usize = 6;

fn show(shell: &Entity<Shell>, place: GuidePlace, cx: &mut VisualTestContext) {
    shell.update_in(cx, |shell, window, cx| {
        shell.show_place(ShowcasePlace::Place(place), window, cx);
    });
    cx.run_until_parked();
}

/// The place's empty state is on screen, with its button inside the window
/// where it `does` something.
fn check(what: &str, does: bool, cx: &mut VisualTestContext) {
    let window = cx.update(|window, _| window.viewport_size());
    let empty = cx
        .debug_bounds("empty-state")
        .unwrap_or_else(|| panic!("nothing says why it is empty: {what}"));
    assert!(empty.right() <= window.width, "{what}: {empty:?}");
    let button = cx.debug_bounds("empty-does");
    assert_eq!(button.is_some(), does, "the button of {what}");
    if let Some(button) = button {
        assert!(
            button.left() >= empty.left()
                && button.right() <= empty.right()
                && button.bottom() <= window.height,
            "{what}: the button at {button:?} of {empty:?}"
        );
    }
}

fn everywhere(bardo: Bardo, said: &str, does: impl Fn(usize) -> bool, cx: &mut TestAppContext) {
    let (shell, cx) = shell_over(bardo, cx);
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for (width, height) in [(1280., 800.), (640., 600.)] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
            for (ix, place) in PLACES.into_iter().enumerate() {
                show(&shell, GuidePlace::Screen(place), cx);
                let what = format!("{place:?} {said}, {style:?} at {width}");
                check(&what, does(ix), cx);
            }
        }
    }
}

/// A Bardo with nothing made, its first steps skipped: until then they
/// are what the Overview shows (`first_steps_tests`).
fn fresh() -> Bardo {
    let mut bardo = headless::bardo();
    bardo.skip_first_steps(true).unwrap();
    bardo
}

/// A Bardo whose open project has no channel.
fn with_a_project() -> Bardo {
    let bardo = fresh();
    let project = bardo
        .create_project(ProjectDraft {
            name: "Deep sea".into(),
            ..ProjectDraft::default()
        })
        .unwrap();
    assert_eq!(bardo.open_project().unwrap().unwrap().id, project.id);
    bardo
}

fn with_a_channel(niche: &str) -> Bardo {
    let bardo = fresh();
    bardo
        .create_channel(ChannelDraft {
            name: "Abyss".into(),
            niche: niche.into(),
            ..ChannelDraft::default()
        })
        .unwrap();
    bardo
}

#[gpui_kit::test]
fn a_fresh_install_says_where_to_start(cx: &mut TestAppContext) {
    // Channels has the form of the first one open, and Costs fills by
    // itself.
    let passive = [Destination::Channels, Destination::Costs];
    everywhere(
        fresh(),
        "on a fresh install",
        |ix| !passive.contains(&PLACES[ix]),
        cx,
    );
}

#[gpui_kit::test]
fn a_project_with_no_channel_says_so(cx: &mut TestAppContext) {
    everywhere(
        with_a_project(),
        "with no channel",
        |ix| ix < NEED_A_CHANNEL,
        cx,
    );
}

#[gpui_kit::test]
fn a_new_channel_says_what_comes_next(cx: &mut TestAppContext) {
    for niche in ["", "deep sea creatures"] {
        let (shell, cx) = shell_over(with_a_channel(niche), cx);
        for style in STYLES {
            cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
            for (width, height) in [(1280., 800.), (640., 600.)] {
                cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
                for place in &PLACES[..5] {
                    // A channel's own niche is on Research already.
                    if *place == Destination::Research && !niche.is_empty() {
                        continue;
                    }
                    show(&shell, GuidePlace::Screen(*place), cx);
                    check(
                        &format!("{place:?}, niche {niche:?}, {style:?} at {width}"),
                        true,
                        cx,
                    );
                }
            }
        }
    }
}

#[gpui_kit::test]
fn a_new_videos_stages_say_what_makes_them(cx: &mut TestAppContext) {
    let bardo = headless::bardo();
    bardo.open_loose_videos().unwrap();
    let (shell, cx) = shell_over(bardo, cx);
    show(&shell, GuidePlace::Screen(Destination::Videos), cx);
    check("Loose videos with none", true, cx);
    show(&shell, GuidePlace::Screen(Destination::Overview), cx);
    check("Overview with No project open", true, cx);
    shell.update(cx, |shell, cx| {
        shell.bardo().update(cx, |bardo, cx| {
            bardo
                .start_loose_video(LooseVideoDraft {
                    title: "Why the Moon drifts away".into(),
                    ..LooseVideoDraft::default()
                })
                .unwrap();
            cx.notify();
        });
    });
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for stage in [Stage::Script, Stage::Scenes, Stage::Clips, Stage::Publish] {
            show(&shell, GuidePlace::Stage(stage), cx);
            check(&format!("{stage:?} in {style:?}"), true, cx);
        }
    }
}

#[gpui_kit::test]
fn create_a_channel_opens_the_form_ready_to_type(cx: &mut TestAppContext) {
    let (shell, cx) = shell_over(with_a_project(), cx);
    cx.simulate_resize(size(kit::fixed(1280.), kit::fixed(800.)));
    show(&shell, GuidePlace::Screen(Destination::Themes), cx);
    let button = cx.debug_bounds("empty-does").unwrap().center();
    cx.simulate_click(button, Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        shell.read_with(cx, |shell, _| shell.shown_screen()),
        Destination::Channels
    );
    cx.simulate_input("Abyss");
    cx.run_until_parked();
    let typed = shell.read_with(cx, |shell, cx| shell.new_channel_name(cx));
    assert_eq!(typed, "Abyss");

    // One half typed is still there from another place's button.
    show(&shell, GuidePlace::Screen(Destination::Performance), cx);
    let button = cx.debug_bounds("empty-does").unwrap().center();
    cx.simulate_click(button, Modifiers::none());
    cx.run_until_parked();
    let typed = shell.read_with(cx, |shell, cx| shell.new_channel_name(cx));
    assert_eq!(typed, "Abyss");
}

#[gpui_kit::test]
fn open_a_project_opens_the_switcher(cx: &mut TestAppContext) {
    let bardo = with_a_project();
    bardo.open_loose_videos().unwrap();
    let (shell, cx) = shell_over(bardo, cx);
    cx.simulate_resize(size(kit::fixed(1280.), kit::fixed(800.)));
    show(&shell, GuidePlace::Screen(Destination::World), cx);
    assert!(!shell.read_with(cx, |shell, cx| shell.switcher_open(cx)));
    let button = cx.debug_bounds("empty-does").unwrap().center();
    cx.simulate_click(button, Modifiers::none());
    cx.run_until_parked();
    assert!(shell.read_with(cx, |shell, cx| shell.switcher_open(cx)));
}

/// Channels sends to the switcher too: its form is refused without one.
#[gpui_kit::test]
fn channels_asks_for_a_project_with_none_open(cx: &mut TestAppContext) {
    let bardo = with_a_channel("");
    bardo.open_loose_videos().unwrap();
    let (shell, cx) = shell_over(bardo, cx);
    cx.simulate_resize(size(kit::fixed(1280.), kit::fixed(800.)));
    show(&shell, GuidePlace::Screen(Destination::Channels), cx);
    let button = cx.debug_bounds("empty-does").unwrap().center();
    cx.simulate_click(button, Modifiers::none());
    cx.run_until_parked();
    assert!(shell.read_with(cx, |shell, cx| shell.switcher_open(cx)));
}

/// The open jobs panel lies over the button in a narrow window, and a
/// press on the panel stays on it.
#[gpui_kit::test]
fn a_press_on_the_jobs_panel_does_not_reach_the_button_under_it(cx: &mut TestAppContext) {
    let (shell, cx) = shell_over(with_a_project(), cx);
    cx.simulate_resize(size(kit::fixed(640.), kit::fixed(600.)));
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        show(&shell, GuidePlace::Screen(Destination::Themes), cx);
        let button = cx.debug_bounds("empty-does").unwrap();
        shell.update(cx, |shell, cx| shell.open_jobs(cx));
        cx.run_until_parked();
        let at = gpui_kit::point(button.right() - kit::fixed(4.), button.center().y);
        cx.simulate_click(at, Modifiers::none());
        cx.run_until_parked();
        assert_eq!(
            shell.read_with(cx, |shell, _| shell.shown_screen()),
            Destination::Themes,
            "{style:?}"
        );
        // Over the button that opened it, it closes from its own.
        let close = cx.debug_bounds("jobs-close").unwrap();
        cx.simulate_click(close.center(), Modifiers::none());
        cx.run_until_parked();
        assert!(!shell.read_with(cx, |shell, cx| shell.over_for_tests(cx)).1);
    }
}

/// The offer stands in the corner, off the screen's own button, and
/// another place answers it.
#[gpui_kit::test]
fn the_tours_offer_leaves_with_the_place(cx: &mut TestAppContext) {
    // The bar that offers to import settings holds the tour's offer back.
    let mut bardo = fresh();
    bardo.take_settings_offer();
    let (shell, cx) = shell_at_first(bardo, cx);
    let bardo = shell.read_with(cx, |shell, _| shell.bardo());
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        // The tests' font is wider than the app's and wraps to more lines:
        // 120 px over the smallest window make up for them. Q869.05 looks at
        // the real one.
        for (width, height) in [(640., 720.), (1280., 800.)] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
            cx.run_until_parked();
            let card = cx.debug_bounds("guide-card").expect("the offer");
            let button = cx.debug_bounds("empty-does").expect("the button");
            assert!(!card.intersects(&button), "{card:?} over {button:?}");
            assert!(card.right() > kit::fixed(width - 40.), "{card:?}");
            assert!(card.bottom() > kit::fixed(height - 40.), "{card:?}");
            assert!(bardo.read_with(cx, |bardo, _| bardo.tour_offer()));
        }
    }
    let button = cx.debug_bounds("empty-does").unwrap().center();
    cx.simulate_click(button, Modifiers::none());
    cx.run_until_parked();
    assert!(!bardo.read_with(cx, |bardo, _| bardo.tour_offer()));
    cx.simulate_input("Abyss");
    cx.run_until_parked();
    let typed = shell.read_with(cx, |shell, cx| shell.new_channel_name(cx));
    assert_eq!(typed, "Abyss", "the card gives the keyboard to the form");
}

/// The global library's lists say it too; Narrators brings its own.
#[gpui_kit::test]
fn the_global_library_says_what_goes_there(cx: &mut TestAppContext) {
    let (shell, cx) = shell_over(headless::bardo(), cx);
    cx.simulate_resize(size(kit::fixed(1280.), kit::fixed(800.)));
    for tab in [LibraryTab::World, LibraryTab::Products, LibraryTab::Styles] {
        show(&shell, GuidePlace::Library(tab), cx);
        check(&format!("the library's {tab:?}"), false, cx);
    }
}

/// Issue #940: World and Highlights kept it in the narrow list, beside a
/// blank three times as wide.
#[gpui_kit::test]
fn with_no_project_world_and_highlights_are_a_page(cx: &mut TestAppContext) {
    let (shell, cx) = shell_over(fresh(), cx);
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for (width, height) in [(1280., 800.), (640., 600.)] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
            let mut at = |place| {
                show(&shell, GuidePlace::Screen(place), cx);
                cx.debug_bounds("empty-state").unwrap()
            };
            let page = at(Destination::Videos);
            for place in [Destination::World, Destination::Highlights] {
                let empty = at(place);
                assert_eq!(
                    (empty.left(), empty.size.width),
                    (page.left(), page.size.width),
                    "{place:?}, {style:?} at {width}"
                );
            }
        }
    }
}

/// Issue #940: *No project* open and none made, Channels offered to open
/// one and the switcher had none.
#[gpui_kit::test]
fn with_no_project_made_the_first_channel_makes_it(cx: &mut TestAppContext) {
    let bardo = fresh();
    bardo.open_loose_videos().unwrap();
    let (shell, cx) = shell_over(bardo, cx);
    cx.simulate_resize(size(kit::fixed(1280.), kit::fixed(800.)));
    show(&shell, GuidePlace::Screen(Destination::Channels), cx);
    // Its form is what makes it: no button sends elsewhere.
    check("Channels", false, cx);
    show(&shell, GuidePlace::Screen(Destination::World), cx);
    let button = cx.debug_bounds("empty-does").unwrap().center();
    cx.simulate_click(button, Modifiers::none());
    cx.run_until_parked();
    assert!(!shell.read_with(cx, |shell, cx| shell.switcher_open(cx)));
    cx.simulate_input("Abyss");
    cx.run_until_parked();
    let typed = shell.read_with(cx, |shell, cx| shell.new_channel_name(cx));
    assert_eq!(typed, "Abyss");
    let bardo = shell.read_with(cx, |shell, _| shell.bardo());
    bardo.read_with(cx, |bardo, _| {
        bardo
            .create_channel(ChannelDraft {
                name: "Abyss".into(),
                ..ChannelDraft::default()
            })
            .unwrap();
        assert_eq!(bardo.open_project().unwrap().unwrap().name(), "Abyss");
    });
}
