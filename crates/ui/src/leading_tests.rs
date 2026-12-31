//! What leads a stage is its next step, and it is in view without
//! scrolling (#968), in the window Bardo opens in.

use bardo_app::bardo_domain::{ScenesForm, UiStyle, VideoFormat};
use bardo_app::{Destination, GuidePlace, ShowcasePlace, Stage};
use gpui_kit::{Entity, Modifiers, TestAppContext, VisualTestContext, point, px, size};

use crate::attention_tests::shell_on;
use crate::shell::Shell;
use crate::{kit, layout};

const STYLES: [UiStyle; 3] = [UiStyle::Bancada, UiStyle::Palco, UiStyle::Caderno];

pub(crate) fn open(shell: &Entity<Shell>, place: GuidePlace, cx: &mut VisualTestContext) {
    cx.simulate_resize(size(kit::fixed(1260.), kit::fixed(780.)));
    shell.update_in(cx, |shell, window, cx| {
        shell.show_place(ShowcasePlace::Place(place), window, cx);
    });
    cx.run_until_parked();
}

/// The name of the button that leads the window.
pub(crate) fn leads(cx: &mut VisualTestContext) -> String {
    // A lead that changed is granted in the frame after.
    for _ in 0..2 {
        cx.run_until_parked();
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
    }
    let (lead, contested) = kit::lead::on_screen();
    assert_eq!(contested, 0, "one button leads: {lead:?}");
    kit::lead::holder().map_or_else(String::new, |id| id.to_string())
}

/// `selector` is whole inside the window.
pub(crate) fn in_view(selector: &'static str, said: &str, cx: &mut VisualTestContext) {
    let button = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("no {selector}: {said}"));
    let window = cx.update(|window, _| window.viewport_size());
    assert!(
        button.top() >= px(0.)
            && button.bottom() <= window.height
            && button.right() <= window.width,
        "{button:?} out of {window:?}: {said}"
    );
}

#[gpui_kit::test]
fn an_ads_brief_keeps_its_button_under_the_page(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Stage(Stage::Brief), cx);
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, style.scenes(), cx));
        for (width, height) in [(1260., 780.), (640., 600.)] {
            let said = format!("{style:?} at {width}");
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
            assert_eq!(leads(cx), "confirm-brief", "{said}");
            in_view("brief-lead", &said, cx);
            let before = cx.debug_bounds("brief-lead").unwrap();
            let scroll = shell.read_with(cx, |shell, cx| {
                shell.videos().read(cx).page_scroll_for_tests()
            });
            assert!(scroll.max_offset().y > px(0.), "the page scrolls: {said}");
            scroll.set_offset(point(px(0.), -scroll.max_offset().y));
            cx.update(|window, _| window.refresh());
            cx.run_until_parked();
            assert_eq!(cx.debug_bounds("brief-lead"), Some(before), "{said}");
            scroll.set_offset(point(px(0.), px(0.)));
        }
    }
    // Confirmed, the way on takes its place.
    let button = cx.debug_bounds("brief-lead").unwrap();
    cx.simulate_click(button.center(), Modifiers::none());
    assert_eq!(leads(cx), "brief-to-script");
    in_view("brief-lead", "confirmed", cx);
}

/// With an amount typed on each tab of Costs, the *Save* of the tab on
/// screen leads and the hidden one's does not take its place (#1011).
#[gpui_kit::test]
fn the_save_of_the_tab_on_screen_leads(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::Costs), cx);
    let costs = shell.read_with(cx, |shell, _| shell.costs_for_tests());
    costs.update_in(cx, |costs, window, cx| {
        costs.type_amounts_for_tests(window, cx)
    });
    for (rates, save) in [
        (false, "save-budget"),
        (true, "save-rate"),
        (false, "save-budget"),
    ] {
        costs.update(cx, |costs, cx| costs.show_rates_for_tests(rates, cx));
        let lead = leads(cx);
        assert!(lead.starts_with(save), "{lead}, not {save}");
    }
}

#[gpui_kit::test]
fn once_everything_chosen_is_rendered_publish_leads(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Stage(Stage::Render), cx);
    let videos = shell.read_with(cx, |shell, _| shell.videos().clone());
    videos.update(cx, |videos, cx| videos.all_rendered_for_tests(cx));
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, style.scenes(), cx));
        assert_eq!(leads(cx), "render-to-publish", "{style:?}");
        in_view("render-to-publish", &format!("{style:?}"), cx);
    }
    // Something chosen again takes the lead back.
    videos.update(cx, |videos, cx| videos.tick_for_tests(cx));
    assert_ne!(leads(cx), "render-to-publish");
    assert!(cx.debug_bounds("render-to-publish").is_none());
    videos.update(cx, |videos, cx| videos.all_rendered_for_tests(cx));
    cx.run_until_parked();
    let button = cx.debug_bounds("render-to-publish").unwrap();
    cx.simulate_click(button.center(), Modifiers::none());
    cx.run_until_parked();
    let stage = videos.read_with(cx, |videos, _| videos.current_stage());
    assert_eq!(stage, Some(Stage::Publish));
}

#[gpui_kit::test]
fn clips_opens_on_the_first_new_clip(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Stage(Stage::Clips), cx);
    let videos = shell.read_with(cx, |shell, _| shell.videos().clone());
    let shown = |cx: &mut VisualTestContext| {
        videos.read_with(cx, |videos, _| videos.scene_open_for_tests())
    };
    let video = videos.read_with(cx, |videos, _| videos.open_video());
    let video = video.expect("a video is open");
    // A wide picture takes the page's width where the scenes are read.
    for format in [VideoFormat::Short, VideoFormat::Long] {
        shell.update(cx, |shell, cx| {
            let bardo = shell.bardo().read(cx);
            bardo.set_project_format(video, Some(format)).unwrap();
        });
        open(&shell, GuidePlace::Stage(Stage::Clips), cx);
        for style in STYLES {
            let said = format!("{style:?}, {format:?}");
            cx.update(|_, cx| layout::show(style, style.scenes(), cx));
            assert!(leads(cx).starts_with("accept-scene-clip"), "{said}");
            assert_eq!(shown(cx), Some(1), "{said}");
            in_view("accept-scene-clip", &said, cx);
            if style.scenes() == ScenesForm::Reading {
                // With room left for the notices a video can have over it.
                let button = cx.debug_bounds("accept-scene-clip").unwrap();
                assert!(button.bottom() < kit::fixed(600.), "{said}: {button:?}");
            }
        }
    }
    // Used, the next that waits opens.
    let button = cx.debug_bounds("accept-scene-clip").unwrap();
    cx.simulate_click(button.center(), Modifiers::none());
    assert!(leads(cx).starts_with("accept-scene-clip"));
    assert_eq!(shown(cx), Some(3));
    // With no clip left to review, the first scene without one opens, seen
    // from its top.
    let button = cx.debug_bounds("accept-scene-clip").unwrap();
    cx.simulate_click(button.center(), Modifiers::none());
    assert_eq!(leads(cx), "animate-missing-clips");
    assert_eq!(shown(cx), Some(0));
    let scrolled = videos.read_with(cx, |videos, _| videos.scenes_scrolled_for_tests());
    assert!(scrolled <= kit::fixed(20.), "{scrolled:?}");
    // A scene the user picked stays, on this stage and back on it.
    videos.update(cx, |videos, cx| videos.pick_scene_for_tests(0, cx));
    assert_eq!(leads(cx), "animate-missing-clips");
    open(&shell, GuidePlace::Stage(Stage::Scenes), cx);
    open(&shell, GuidePlace::Stage(Stage::Clips), cx);
    assert_eq!(shown(cx), Some(0));
}

/// The clip to decide on is in the panel: while that is closed, the button
/// that opens it leads, by name.
#[gpui_kit::test]
fn a_closed_panel_with_a_new_clip_says_so(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    for style in STYLES {
        if style.scenes() == ScenesForm::Reading {
            continue;
        }
        for width in [640., 800.] {
            let said = format!("{style:?} at {width}");
            open(&shell, GuidePlace::Stage(Stage::Clips), cx);
            cx.update(|_, cx| layout::show(style, style.scenes(), cx));
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(600.)));
            assert_eq!(leads(cx), "inspector-open", "{said}");
            in_view("inspector-open", &said, cx);
            let opener = cx.debug_bounds("inspector-open").unwrap();
            assert!(opener.size.width > kit::fixed(90.), "by name: {said}");
            cx.simulate_click(opener.center(), Modifiers::none());
            assert!(leads(cx).starts_with("accept-scene-clip"), "{said}");
            cx.update(|_, cx| layout::close_inspector(cx));
            assert_eq!(leads(cx), "inspector-open", "{said}");
        }
    }
}

/// The moments to decide on come before the videos made of others, and by
/// keyboard each decision goes to the next.
#[gpui_kit::test]
fn moments_are_kept_one_after_the_other_by_keyboard(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::Highlights), cx);
    let sources = shell.read_with(cx, |shell, _| shell.sources().clone());
    sources.update_in(cx, |sources, window, cx| {
        sources.open_for_tests(true, window, cx)
    });
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, style.scenes(), cx));
        for (width, height) in [(1260., 780.), (800., 780.), (640., 780.)] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
            let said = format!("{style:?} at {width}");
            assert!(leads(cx).starts_with("keep-highlight"), "{said}");
            in_view("keep-leads", &said, cx);
        }
    }
    cx.simulate_resize(size(kit::fixed(1260.), kit::fixed(780.)));
    let waiting = |cx: &mut VisualTestContext| {
        sources.read_with(cx, |sources, _| sources.suggested_for_tests())
    };
    let before = waiting(cx);
    assert!(before >= 2, "{before} suggested");
    let mut screen = crate::covered_tests::Screen { shell, cx };
    let focus = screen.reach("the first", |screen| screen.cx.debug_bounds("keep-leads"));
    let kept =
        |cx: &mut VisualTestContext| sources.read_with(cx, |sources, _| sources.kept_for_tests());
    let kept_before = kept(screen.cx);
    for left in (0..before).rev() {
        screen.enter();
        leads(screen.cx);
        assert_eq!(waiting(screen.cx), left, "Enter decides the next one");
    }
    assert_eq!(kept(screen.cx), kept_before + before);
    // With none left the button that makes them has it.
    let held = screen.cx.update(|window, cx| window.focused(cx));
    assert!(held.is_some_and(|held| held != focus));
    screen.enter();
    let asks = sources.read_with(screen.cx, |sources, _| sources.asks_batch_for_tests());
    assert!(asks, "Enter goes on to making them");
}

/// Enter on *Discard* goes on to the next *Discard*: it never keeps one.
#[gpui_kit::test]
fn moments_are_discarded_one_after_the_other_by_keyboard(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::Highlights), cx);
    let sources = shell.read_with(cx, |shell, _| shell.sources().clone());
    sources.update_in(cx, |sources, window, cx| {
        sources.open_for_tests(true, window, cx)
    });
    cx.simulate_resize(size(kit::fixed(1260.), kit::fixed(780.)));
    let count = |cx: &mut VisualTestContext| {
        sources.read_with(cx, |sources, _| {
            (sources.suggested_for_tests(), sources.kept_for_tests())
        })
    };
    let (before, kept) = count(cx);
    let mut screen = crate::covered_tests::Screen { shell, cx };
    screen.reach("the first", |screen| {
        screen.cx.debug_bounds("discard-leads")
    });
    for left in (0..before).rev() {
        screen.enter();
        leads(screen.cx);
        assert_eq!(count(screen.cx), (left, kept));
    }
}

#[gpui_kit::test]
fn a_source_with_moments_suggested_opens_on_them(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::Highlights), cx);
    let sources = shell.read_with(cx, |shell, _| shell.sources().clone());
    let tab = |cx: &mut VisualTestContext| {
        cx.run_until_parked();
        sources.read_with(cx, |sources, _| sources.tab_for_tests())
    };
    let source = |suggested, cx: &mut VisualTestContext| {
        sources.update_in(cx, |sources, window, cx| {
            sources.open_for_tests(suggested, window, cx)
        })
    };
    source(true, cx);
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, style.scenes(), cx));
        assert_eq!(tab(cx), 1);
        assert!(
            leads(cx).starts_with("keep-highlight"),
            "{style:?}: {}",
            leads(cx)
        );
        in_view("keep-leads", &format!("{style:?}"), cx);
    }
    source(false, cx);
    assert_eq!(tab(cx), 0);
    // The tab the user picked wins, and nothing new is asked for there
    // while moments wait.
    source(true, cx);
    sources.update_in(cx, |sources, window, cx| {
        sources.press_tab_for_tests(0, window, cx)
    });
    source(true, cx);
    assert_eq!(tab(cx), 0);
    assert_eq!(leads(cx), "");
    source(false, cx);
    assert_eq!(leads(cx), "new-source");
}

#[gpui_kit::test]
fn with_every_niche_measured_ideas_lead(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::Research), cx);
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, style.scenes(), cx));
        assert!(
            leads(cx).starts_with("niche-ideas"),
            "{style:?}: {}",
            leads(cx)
        );
        in_view("niche-ideas-0", &format!("{style:?}"), cx);
    }
    let niches = shell.read_with(cx, |shell, _| shell.niches().clone());
    // Run again, it measures nothing and says so, in view (#1019).
    assert!(cx.debug_bounds("research-kept").is_none());
    for (style, (width, height)) in STYLES
        .into_iter()
        .flat_map(|style| [(640., 600.), (1260., 780.)].map(|size| (style, size)))
    {
        cx.update(|_, cx| {
            layout::show(style, style.scenes(), cx);
            layout::open_inspector(cx);
        });
        cx.simulate_resize(gpui_kit::size(kit::fixed(width), kit::fixed(height)));
        cx.run_until_parked();
        niches.update(cx, |niches, cx| niches.run_for_tests(cx));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let mut frames = 0;
        while frames < 3 {
            assert!(std::time::Instant::now() < deadline, "it says nothing");
            std::thread::sleep(std::time::Duration::from_millis(5));
            cx.executor()
                .advance_clock(std::time::Duration::from_millis(100));
            cx.run_until_parked();
            if cx.debug_bounds("research-kept").is_some() {
                frames += 1;
                cx.update(|window, cx| window.draw(cx).clear(cx));
            }
        }
        let said = cx.debug_bounds("research-kept").unwrap();
        assert!(
            said.top() >= kit::fixed(0.) && said.bottom() <= kit::fixed(height),
            "{style:?} at {width}: {said:?}"
        );
    }
    niches.update_in(cx, |niches, window, cx| {
        niches.type_for_tests("lost satellites", window, cx)
    });
    assert_eq!(leads(cx), "run-research");
    assert!(cx.debug_bounds("research-kept").is_none());
}
