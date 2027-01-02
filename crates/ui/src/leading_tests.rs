//! What leads a stage is its next step, and it is in view without
//! scrolling (#968), in the window Bardo opens in.

use bardo_app::bardo_domain::{ScenesForm, StyleField, UiStyle, VideoFormat};
use bardo_app::{Destination, GuidePlace, NavEntry, ShowcasePlace, Stage, Text};
use gpui_kit::{
    Entity, ExternalPaths, FileDropEvent, Modifiers, TestAppContext, VisualTestContext, point, px,
    size,
};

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
    // Publish looks at the files again as it opens.
    crate::projects::rendered(folder.path(), &videos, cx);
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

/// A source video plays only where it can be stopped: not under the stage
/// of a video, nor under another place.
#[gpui_kit::test]
fn a_source_stops_as_its_place_is_left(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let sources = shell.read_with(cx, |shell, _| shell.sources().clone());
    for left_for in [
        GuidePlace::Stage(Stage::Highlight),
        GuidePlace::Screen(Destination::Overview),
    ] {
        open(&shell, GuidePlace::Screen(Destination::Highlights), cx);
        sources.update_in(cx, |sources, window, cx| {
            sources.open_for_tests(true, window, cx);
            sources.play_for_tests(cx);
        });
        let plays = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            sources.read_with(cx, |sources, _| sources.is_playing())
        };
        assert!(plays(cx), "it plays where it is open");
        open(&shell, left_for, cx);
        assert!(!plays(cx), "it stops for {left_for:?}");
    }
}

/// A file dropped on Highlights opens the form of a new source with it, and
/// two at once are refused.
#[gpui_kit::test]
fn one_file_dropped_on_highlights_starts_a_source(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let sources = shell.read_with(cx, |shell, _| shell.sources().clone());
    open(&shell, GuidePlace::Screen(Destination::Highlights), cx);
    let (one, two) = (folder.path().join("one.mp4"), folder.path().join("two.mp4"));
    let drop = |files: &[&std::path::PathBuf], cx: &mut VisualTestContext| {
        let position = point(kit::fixed(700.), kit::fixed(400.));
        let paths = ExternalPaths(files.iter().map(|file| (*file).clone()).collect());
        cx.simulate_event(FileDropEvent::Entered { position, paths });
        cx.simulate_event(FileDropEvent::Submit { position });
        sources.read_with(cx, |sources, _| sources.form_for_tests())
    };
    assert_eq!(
        drop(&[&one, &two], cx),
        (false, Some(Text::SourceOneAtATime)),
        "two at once are refused"
    );
    let (reads, _) = drop(&[&one], cx);
    assert!(reads, "the file is read into the form of a new source");
}

/// The way out of a refused check is in Settings: back from there, its
/// reason is not said of what was fixed.
#[gpui_kit::test]
fn a_refused_check_is_forgotten_back_from_settings(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Stage(Stage::Clips), cx);
    let videos = shell.read_with(cx, |shell, _| shell.videos().clone());
    videos.update(cx, |videos, _| {
        videos.refuse_checks_for_tests(Text::CheckMissingKey);
        assert!(videos.checks_refused_for_tests());
    });
    open(&shell, GuidePlace::Screen(Destination::Settings), cx);
    open(&shell, GuidePlace::Screen(Destination::Videos), cx);
    assert!(!videos.read_with(cx, |videos, _| videos.checks_refused_for_tests()));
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

/// The small windows a page's leading button is in view in as it opens
/// (#1020).
const SMALL: [(f32, f32); 2] = [(640., 600.), (800., 700.)];

/// Runs `check` in every style and small window, once `open` opened its
/// page there.
fn in_small_windows(
    cx: &mut VisualTestContext,
    mut open: impl FnMut(&mut VisualTestContext),
    mut check: impl FnMut(&str, &mut VisualTestContext),
) {
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, style.scenes(), cx));
        for (width, height) in SMALL {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
            cx.run_until_parked();
            open(cx);
            check(&format!("{style:?} at {width}"), cx);
        }
    }
}

#[gpui_kit::test]
fn a_text_that_waits_leads_its_style(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::Styles), cx);
    let styles = shell.read_with(cx, |shell, _| shell.styles_for_tests());
    in_small_windows(
        cx,
        |cx| {
            styles.update_in(cx, |styles, window, cx| {
                styles.open_again_for_tests(window, cx)
            })
        },
        |said, cx| {
            let lead = leads(cx);
            assert!(lead.starts_with("pending-accept"), "{lead}: {said}");
            in_view("pending-leads", said, cx);
        },
    );
    // One by one: what is left leads, or nothing does while it holds a name
    // to take out. A new style never does.
    cx.simulate_resize(size(kit::fixed(1260.), kit::fixed(2300.)));
    let waiting =
        |cx: &mut VisualTestContext| styles.read_with(cx, |styles, _| styles.waiting_for_tests());
    let before = waiting(cx);
    let mut led = 0;
    while leads(cx).starts_with("pending-accept") {
        led += 1;
        let left = waiting(cx);
        let row = cx.debug_bounds("pending-leads").unwrap();
        let button = row.origin + point(kit::fixed(12.), row.size.height / 2.);
        cx.simulate_click(button, Modifiers::none());
        assert_eq!(waiting(cx), left - 1);
    }
    assert!(led > 0 && led <= before);
    let lead = leads(cx);
    match waiting(cx) {
        0 => assert_eq!(lead, "new-learned-style"),
        _ => assert_eq!(lead, ""),
    }
}

/// A form's text areas grow to what they hold once they are drawn: what is
/// low in it comes into view all the same, the first time it opens.
#[gpui_kit::test]
fn a_text_low_in_a_style_never_drawn_comes_into_view(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let bardo = shell.read_with(cx, |shell, _| shell.bardo());
    let first = bardo.read_with(cx, |bardo, _| {
        let project = bardo.open_project().unwrap().map(|project| project.id);
        for style in bardo.learned_styles(project).unwrap() {
            let waits = bardo.style_pending_text(style.id).unwrap();
            if waits.is_empty() {
                continue;
            }
            let line = StyleField::RenderLine;
            assert!(waits.iter().any(|review| review.pending.field == line));
            bardo.discard_pending_text(style.id, line).unwrap();
            return waits.len();
        }
        panic!("a style with a text waiting");
    });
    assert!(first > 1);
    cx.simulate_resize(size(kit::fixed(640.), kit::fixed(600.)));
    shell.update_in(cx, |shell, window, cx| {
        let place = GuidePlace::Screen(Destination::Styles);
        shell.show_place(ShowcasePlace::Place(place), window, cx);
    });
    let lead = leads(cx);
    assert!(lead.starts_with("pending-accept"), "{lead}");
    leads(cx);
    in_view("pending-leads", "first drawn", cx);
    let row = cx.debug_bounds("pending-leads").unwrap();
    let styles = shell.read_with(cx, |shell, _| shell.styles_for_tests());
    let view = styles.read_with(cx, |styles, _| styles.scroll_for_tests().bounds());
    assert!(row.bottom() <= view.bottom(), "{row:?} under {view:?}");
}

/// After an answer in a small window the next text's button comes into view
/// with the keyboard on it, and a second click does not decide on it (#1021).
#[gpui_kit::test]
fn the_next_text_that_waits_comes_into_view(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::Styles), cx);
    let styles = shell.read_with(cx, |shell, _| shell.styles_for_tests());
    cx.simulate_resize(size(kit::fixed(640.), kit::fixed(600.)));
    cx.run_until_parked();
    styles.update_in(cx, |styles, window, cx| {
        styles.open_again_for_tests(window, cx)
    });
    let waiting =
        |cx: &mut VisualTestContext| styles.read_with(cx, |styles, _| styles.waiting_for_tests());
    assert!(leads(cx).starts_with("pending-accept"));
    leads(cx);
    let before = waiting(cx);
    let row = cx.debug_bounds("pending-leads").unwrap();
    let button = row.origin + point(kit::fixed(12.), row.size.height / 2.);
    for click_count in [1, 2] {
        cx.simulate_event(gpui_kit::MouseDownEvent {
            position: button,
            button: gpui_kit::MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count,
            first_mouse: false,
        });
        cx.simulate_event(gpui_kit::MouseUpEvent {
            position: button,
            button: gpui_kit::MouseButton::Left,
            modifiers: Modifiers::none(),
            click_count,
        });
    }
    assert_eq!(waiting(cx), before - 1, "a double click decides on one");
    for _ in 0..2 {
        assert!(leads(cx).starts_with("pending-accept"));
    }
    in_view("pending-awaited", "the next one, with its text", cx);
    press_enter(cx);
    assert_eq!(waiting(cx), before - 2, "the keyboard is on it");
    leads(cx);
    // The one with a name to take out has the keyboard on *Allow*.
    assert_eq!(waiting(cx), 1);
    assert!(!leads(cx).starts_with("pending-accept"));
    in_view("pending-leads", "the one held back", cx);
    press_enter(cx);
    assert!(leads(cx).starts_with("pending-accept"), "nothing holds it");
    press_enter(cx);
    leads(cx);
    assert_eq!(waiting(cx), 0);
    styles.update_in(cx, |styles, window, cx| {
        assert!(styles.stays_for_tests(window, cx), "Tab goes on from there");
    });
}

fn press_enter(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("enter");
    cx.simulate_event(gpui_kit::KeyUpEvent {
        keystroke: gpui_kit::Keystroke::parse("enter").unwrap(),
    });
}

#[gpui_kit::test]
fn a_pose_that_waits_leads_its_character(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::World), cx);
    let world = shell.read_with(cx, |shell, _| shell.world_for_tests());
    in_small_windows(
        cx,
        |cx| {
            world.update(cx, |world, cx| world.leave_poses_for_tests(cx));
        },
        |said, cx| {
            assert_eq!(leads(cx), "pose-go-0", "{said}");
            in_view("pose-go-0", said, cx);
            // It leads to what is to be kept.
            let button = cx.debug_bounds("pose-go-0").unwrap();
            cx.simulate_click(button.center(), Modifiers::none());
            let lead = leads(cx);
            assert!(lead.starts_with("pose-keep"), "{lead}: {said}");
            in_view("pose-leads", said, cx);
            let keep = cx.debug_bounds("pose-leads").unwrap();
            let pose = cx.debug_bounds("pose-picked").unwrap();
            let view = world.read_with(cx, |world, _| world.scroll_for_tests().bounds());
            assert!(
                pose.top() >= view.top() || keep.bottom() - pose.top() > view.size.height,
                "the picture is over its Keep: {said}"
            );
            // The keyboard came along: Tab goes on from there.
            cx.simulate_keystrokes("tab");
            leads(cx);
            in_view("pose-leads", said, cx);
        },
    );
    let row = cx.debug_bounds("pose-leads").unwrap();
    let keep = row.origin + point(kit::fixed(12.), row.size.height / 2.);
    cx.simulate_click(keep, Modifiers::none());
    assert_eq!(leads(cx), "new-character");
    assert!(cx.debug_bounds("poses-waiting").is_none());
    let poses = world.read_with(cx, |world, _| world.poses_for_tests());
    poses.update_in(cx, |poses, window, cx| {
        assert!(poses.stays_for_tests(window, cx), "Tab goes on from there");
    });
}

/// The second of a double click on the question's Keep asked again for a
/// picture already kept, and said that it was gone (#1037).
#[gpui_kit::test]
fn a_double_click_keeps_a_pose_once(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase(folder.path());
    // The resting pose has mouths, so keeping it drawn again asks.
    rusqlite::Connection::open(folder.path().join("bardo.db"))
        .unwrap()
        .execute_batch(
            "CREATE TEMP TABLE again AS SELECT * FROM pose_sheet_picture
                 WHERE pose = 'rest' AND mouth IS NULL AND state = 'kept';
             UPDATE again SET id = '0198c0de-0000-7000-8000-000000001037', state = 'waiting',
                 drawn_from = number,
                 number = (SELECT MAX(number) + 1 FROM pose_sheet_picture);
             INSERT INTO pose_sheet_picture SELECT * FROM again;",
        )
        .unwrap();
    let (shell, cx) = crate::attention_tests::shell_over(bardo, cx);
    open(&shell, GuidePlace::Screen(Destination::World), cx);
    let world = shell.read_with(cx, |shell, _| shell.world_for_tests());
    let poses = world.read_with(cx, |world, _| world.poses_for_tests());
    let go = cx.debug_bounds("pose-go-0").unwrap();
    cx.simulate_click(go.center(), Modifiers::none());
    press_enter(cx);
    cx.run_until_parked();
    let keep = cx.debug_bounds("pose-keep-confirm").unwrap().center();
    for click_count in [1, 2] {
        kit::player::tests::tap(keep, click_count, cx);
    }
    cx.run_until_parked();
    assert!(cx.debug_bounds("pose-keep-confirm").is_none());
    assert!(
        poses.read_with(cx, |poses, _| poses.said_kept_for_tests()),
        "it was kept, and that is what is said"
    );
}

#[gpui_kit::test]
fn ideas_opens_on_the_ideas_that_wait(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::Overview), cx);
    let to = |cx: &mut VisualTestContext| {
        shell.read_with(cx, |shell, _| shell.leads_to_for_tests(NavEntry::Ideas))
    };
    assert_eq!(to(cx), Destination::Themes);
    // Where one waits, whatever Ideas showed before.
    let themes = shell.read_with(cx, |shell, _| shell.themes_for_tests());
    shell.update_in(cx, |shell, window, cx| {
        shell.press_place_for_tests(Destination::Themes, window, cx)
    });
    cx.run_until_parked();
    assert!(themes.read_with(cx, |themes, _| themes.shows_waiting_for_tests()));
    // And the first of them leads, not the button that asks for more.
    let lead = leads(cx);
    assert!(lead.starts_with("approve-theme"), "{lead}");
    // A tab the user goes to there is where the entry stays.
    shell.update_in(cx, |shell, window, cx| {
        shell.press_place_for_tests(Destination::Research, window, cx)
    });
    assert_eq!(to(cx), Destination::Research);
    // With none, the tab last shown.
    shell.update_in(cx, |shell, window, cx| {
        shell.press_place_for_tests(Destination::World, window, cx)
    });
    shell.update(cx, |shell, _| shell.count_ideas_for_tests(1));
    assert_eq!(to(cx), Destination::Themes);
    shell.update(cx, |shell, _| shell.count_ideas_for_tests(0));
    assert_eq!(to(cx), Destination::Research);
}

#[gpui_kit::test]
fn a_highlight_s_way_on_is_in_view_in_a_small_window(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    in_small_windows(
        cx,
        |cx| {
            shell.update_in(cx, |shell, window, cx| {
                let place = GuidePlace::Stage(Stage::Highlight);
                shell.show_place(ShowcasePlace::Place(place), window, cx);
            })
        },
        |said, cx| {
            assert_eq!(leads(cx), "edit-highlight-video", "{said}");
            in_view("edit-highlight-video", said, cx);
            in_view("render-highlight-video", said, cx);
        },
    );
}

#[gpui_kit::test]
fn capture_opens_with_its_next_step_in_view(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let show = |stage, cx: &mut VisualTestContext| {
        shell.update_in(cx, |shell, window, cx| {
            let place = GuidePlace::Stage(stage);
            shell.show_place(ShowcasePlace::Place(place), window, cx);
        });
        cx.run_until_parked();
    };
    in_small_windows(
        cx,
        |cx| {
            show(Stage::Narration, cx);
            show(Stage::Capture, cx);
        },
        |said, cx| {
            assert_eq!(leads(cx), "control-build-0", "{said}");
            in_view("control-build-0", said, cx);
            // From then on the page is the user's.
            let scroll = shell.read_with(cx, |shell, cx| {
                shell.videos().read(cx).page_scroll_for_tests()
            });
            scroll.set_offset(point(px(0.), px(0.)));
            leads(cx);
            assert_eq!(scroll.offset().y, px(0.), "{said}");
        },
    );
}

#[gpui_kit::test]
fn a_source_opens_with_its_name_and_the_moment_to_decide_on(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::Highlights), cx);
    let sources = shell.read_with(cx, |shell, _| shell.sources().clone());
    in_small_windows(
        cx,
        |cx| {
            for suggested in [false, true] {
                sources.update_in(cx, |sources, window, cx| {
                    sources.open_for_tests(suggested, window, cx)
                });
                cx.run_until_parked();
            }
        },
        |said, cx| {
            let lead = leads(cx);
            assert!(lead.starts_with("keep-highlight"), "{lead}: {said}");
            in_view("keep-leads", said, cx);
            let bar = cx.debug_bounds("source-player").expect("the player");
            let keep = cx.debug_bounds("keep-leads").unwrap();
            assert!(keep.bottom() <= bar.top(), "under the player: {said}");
        },
    );
    // The next moment takes the place of the one kept: a double click keeps
    // one alone.
    let waiting =
        |cx: &mut VisualTestContext| sources.read_with(cx, |it, _| it.suggested_for_tests());
    let before = waiting(cx);
    assert!(before > 1);
    let keep = cx.debug_bounds("keep-leads").unwrap().center();
    for click_count in [1, 2] {
        kit::player::tests::tap(keep, click_count, cx);
    }
    assert_eq!(waiting(cx), before - 1);
    // Its name is over the tabs of every one of them.
    for tab in 0..3 {
        sources.update_in(cx, |sources, window, cx| {
            sources.press_tab_for_tests(tab, window, cx)
        });
        leads(cx);
        assert!(cx.debug_bounds("form-title").is_some(), "tab {tab}");
    }
}

/// Beside the list and the jobs panel the player keeps inside its card.
#[gpui_kit::test]
fn the_source_s_player_fits_beside_the_jobs_panel(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    open(&shell, GuidePlace::Screen(Destination::Highlights), cx);
    let sources = shell.read_with(cx, |shell, _| shell.sources().clone());
    sources.update_in(cx, |sources, window, cx| {
        sources.open_for_tests(true, window, cx)
    });
    shell.update_in(cx, |shell, window, cx| {
        shell.show_place(
            ShowcasePlace::Place(GuidePlace::Screen(Destination::Jobs)),
            window,
            cx,
        )
    });
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, style.scenes(), cx));
        for large in [false, true] {
            for width in [900., 1000., 1100., 1260., 1400., 1600.] {
                cx.simulate_resize(size(kit::fixed(width), kit::fixed(780.)));
                leads(cx);
                let bar = cx.debug_bounds("source-player").expect("the player");
                let button = cx.debug_bounds("source-picture-size").expect("its size");
                assert!(
                    button.right() <= bar.right(),
                    "{style:?} at {width}, large {large}: {button:?} past {bar:?}"
                );
            }
            // The other size of its picture, and back.
            let button = cx.debug_bounds("source-picture-size").unwrap().center();
            kit::player::tests::tap(button, 1, cx);
        }
    }
}
