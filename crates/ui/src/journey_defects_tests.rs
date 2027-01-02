//! Small defects seen while the journeys of ideas, dossier and performance
//! were played (issue #1069).

use std::time::Duration;

use bardo_app::bardo_domain::{MAX_MEDIA_TERMS, Stage, TourId, UiStyle};
use bardo_app::{Control, Destination, GuidePlace, Text, TourAnchor};
use gpui_kit::component::v_flex;
use gpui_kit::prelude::*;
use gpui_kit::{
    Bounds, Context, FocusHandle, KeyUpEvent, Keystroke, Modifiers, Pixels, ScrollDelta,
    ScrollWheelEvent, Subscription, TestAppContext, VisualTestContext, Window, div, point, size,
};

use crate::attention_tests::shell_on;
use crate::covered_tests::Screen;
use crate::guide::GuideEvent;
use crate::kit::Scrolls as _;
use crate::{headless, kit, tour};

fn wheel(over: gpui_kit::Point<Pixels>, by: f32, cx: &mut VisualTestContext) {
    cx.simulate_event(ScrollWheelEvent {
        position: over,
        delta: ScrollDelta::Pixels(point(kit::fixed(0.), kit::fixed(by))),
        ..ScrollWheelEvent::default()
    });
    cx.run_until_parked();
}

fn redraw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, cx| {
            window.refresh();
            window.draw(cx).clear(cx);
        });
        cx.run_until_parked();
    }
}

fn inside(at: Bounds<Pixels>, height: f32) -> bool {
    at.top() >= Pixels::ZERO && at.bottom() <= kit::fixed(height)
}

/// What each step of Render's tour lights, in `style`, once the page rolled
/// to it: what it is about, and some of it on screen.
fn lights_render(style: UiStyle, cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    let parts = [
        TourAnchor::Summary,
        TourAnchor::Collection,
        TourAnchor::Control(Control::RenderVideo),
        TourAnchor::Control(Control::RenderChecks),
        TourAnchor::Control(Control::RenderSettings),
        TourAnchor::Toolbar,
        TourAnchor::Control(Control::RenderLast),
    ];
    for (width, height) in [(1260., 780.), (crate::MIN_WIDTH, crate::MIN_HEIGHT)] {
        screen.open(style, GuidePlace::Stage(Stage::Render), width, height);
        let tour = |event, screen: &mut Screen| {
            screen.shell.update_in(screen.cx, |shell, window, cx| {
                shell.guide_event(event, window, cx);
            });
            screen.cx.run_until_parked();
            redraw(screen.cx);
        };
        tour(GuideEvent::Start(TourId::Render), &mut screen);
        for part in parts {
            let said = format!("{style:?} at {width}: {part:?}");
            let step = (screen.shell).read_with(screen.cx, |shell, cx| shell.tour_step(cx));
            assert_eq!(step.expect(&said).anchor, Some(part), "{said}");
            let lit = (screen.cx).update(|window, cx| tour::find(part, window, cx));
            let lit = lit.expect(&said);
            // Whole, or most of the page where it is taller than that.
            let shows =
                lit.visible == lit.bounds || lit.visible.size.height > kit::fixed(height / 2.);
            assert!(shows, "{said}: {:?} of {:?}", lit.visible, lit.bounds);
            tour(GuideEvent::Next, &mut screen);
        }
    }
}

#[gpui_kit::test]
fn the_tour_of_render_lights_its_parts_in_bancada(cx: &mut TestAppContext) {
    lights_render(UiStyle::Bancada, cx);
}

#[gpui_kit::test]
fn the_tour_of_render_lights_its_parts_in_palco(cx: &mut TestAppContext) {
    lights_render(UiStyle::Palco, cx);
}

#[gpui_kit::test]
fn the_tour_of_render_lights_its_parts_in_caderno(cx: &mut TestAppContext) {
    lights_render(UiStyle::Caderno, cx);
}

/// What a window needs to draw the kit alone.
fn start(cx: &mut TestAppContext) {
    cx.update(|cx| {
        let bardo = headless::bardo();
        gpui_kit::init(cx);
        crate::appearance::init(UiStyle::Bancada, crate::appearance::Choices::of(&bardo), cx);
        kit::init_stops(cx);
    });
}

/// A page that scrolls, with a line whose *Details* opens a card over it.
struct Page {
    home: FocusHandle,
}

impl Render for Page {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        kit::reach::begin_frame(&self.home, window, cx);
        let lines = vec!["32 under another license".into()];
        let root = div()
            .size_full()
            .key_context(kit::SHELL_CONTEXT)
            .track_focus(&self.home)
            .on_action(|_: &kit::NextStop, window, cx| kit::tab(false, window, cx));
        root.pt(kit::fixed(100.)).child(
            div().id("page").size_full().scrolls_y().child(
                v_flex()
                    .h(kit::fixed(3000.))
                    .items_start()
                    .pt(kit::fixed(200.))
                    .child(div().debug_selector(|| "opener".into()).child(kit::details(
                        "left-out",
                        "32 left out".into(),
                        lines,
                    ))),
            ),
        )
    }
}

#[gpui_kit::test]
fn a_card_goes_once_its_button_rolls_out_of_sight(cx: &mut TestAppContext) {
    start(cx);
    let (page, cx) = cx.add_window_view(|_, cx| Page {
        home: cx.focus_handle(),
    });
    cx.simulate_resize(size(kit::fixed(800.), kit::fixed(600.)));
    redraw(cx);
    let opener = cx.debug_bounds("opener").unwrap();
    cx.simulate_click(opener.center(), Modifiers::none());
    redraw(cx);
    assert!(cx.debug_bounds("details-card").is_some(), "it opens");

    let over = point(kit::fixed(700.), kit::fixed(500.));
    wheel(over, -150., cx);
    redraw(cx);
    assert!(
        cx.debug_bounds("details-card").is_some(),
        "its button is there still"
    );
    wheel(over, -150., cx);
    redraw(cx);
    assert!(
        cx.debug_bounds("details-card").is_none(),
        "left over the page"
    );
    // Opened by the keyboard, it gives the focus back to its button: the
    // page stays where it was rolled to all the same.
    wheel(over, 300., cx);
    redraw(cx);
    cx.update(|window, cx| {
        page.read(cx).home.clone().focus(window, cx);
    });
    redraw(cx);
    cx.simulate_keystrokes("tab");
    redraw(cx);
    assert!(cx.update(|window, cx| kit::on_a_control(window, cx)));
    cx.simulate_keystrokes("enter");
    cx.simulate_event(KeyUpEvent {
        keystroke: Keystroke::parse("enter").unwrap(),
    });
    redraw(cx);
    assert!(cx.debug_bounds("details-card").is_some(), "Enter opens it");
    wheel(over, -300., cx);
    redraw(cx);
    assert!(cx.debug_bounds("details-card").is_none());
    let top = cx.debug_bounds("opener").unwrap().top();
    assert!(top < kit::fixed(50.), "the page rolled back: {top:?}");
    // Nor does it come back with its button.
    wheel(over, 300., cx);
    redraw(cx);
    assert!(cx.debug_bounds("opener").unwrap().top() > kit::fixed(100.));
    assert!(cx.debug_bounds("details-card").is_none());
}

/// A button at the window's corner, which a narrow window moves away.
struct Corner {
    home: FocusHandle,
    _closes: Option<Subscription>,
}

impl Render for Corner {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        kit::reach::begin_frame(&self.home, window, cx);
        let narrow = window.viewport_size().width < kit::fixed(1000.);
        let away = if narrow { 300. } else { 0. };
        div().size_full().child(
            div()
                .absolute()
                .top(kit::fixed(away))
                .left(kit::fixed(away))
                .child(
                    kit::press("corner", "Corner")
                        .tooltip(kit::tip("What it does"))
                        .size(kit::fixed(60.)),
                ),
        )
    }
}

/// The pointer rests at the corner: where a test's window says it is as it
/// changes size.
fn tip_after_a_resize(closes: bool, cx: &mut TestAppContext) -> bool {
    start(cx);
    let (_, cx) = cx.add_window_view(|window, cx| {
        let _closes = closes.then(|| kit::closes_tips(window, cx));
        Corner {
            home: cx.focus_handle(),
            _closes,
        }
    });
    cx.simulate_resize(size(kit::fixed(1260.), kit::fixed(780.)));
    redraw(cx);
    for at in [5., 0.] {
        let at = point(kit::fixed(at), kit::fixed(at));
        cx.simulate_mouse_move(at, None, Modifiers::none());
    }
    cx.executor().advance_clock(Duration::from_secs(2));
    redraw(cx);
    assert!(kit::tip_open(), "{:?}", kit::told());
    cx.simulate_resize(size(kit::fixed(900.), kit::fixed(780.)));
    redraw(cx);
    kit::tip_open()
}

#[gpui_kit::test]
fn a_tooltip_goes_as_the_window_changes_size(cx: &mut TestAppContext) {
    assert!(!tip_after_a_resize(true, cx), "left over something else");
}

/// Once this fails, GPUI closes it by itself: [`kit::closes_tips`] can go.
#[gpui_kit::test]
fn gpui_alone_leaves_the_tooltip_there(cx: &mut TestAppContext) {
    assert!(tip_after_a_resize(false, cx));
}

#[gpui_kit::test]
fn the_guide_marks_the_section_it_was_opened_at(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    for style in UiStyle::ALL {
        screen.open(*style, GuidePlace::Screen(Destination::Guide), 1260., 780.);
        let guide = (screen.shell).read_with(screen.cx, |shell, _| shell.guide_screen_for_tests());
        let read = |screen: &mut Screen| {
            for _ in 0..8 {
                screen.cx.update(|window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                });
                guide.update(screen.cx, |guide, cx| guide.next_frame_for_tests(cx));
            }
            guide.read_with(screen.cx, |guide, cx| guide.read_for_tests(cx))
        };
        guide.update(screen.cx, |guide, cx| {
            guide.open("themes-ranking", None, cx)
        });
        assert_eq!(read(&mut screen), None, "{style:?}: over the first title");
        // The last one never reaches the top of the page.
        guide.update(screen.cx, |guide, cx| {
            guide.open("themes-ranking", Some("next"), cx)
        });
        assert_eq!(read(&mut screen).as_deref(), Some("next"), "{style:?}");
        guide.update(screen.cx, |guide, cx| {
            guide.open("themes-ranking", Some("reasons"), cx)
        });
        assert_eq!(read(&mut screen).as_deref(), Some("reasons"), "{style:?}");
        // What the pointer rests on lights up only once it moves.
        assert!(guide.read_with(screen.cx, |guide, _| guide.rests_for_tests()));
        let link = screen.cx.debug_bounds("guide-toc-reasons").unwrap();
        // In some styles the list is under the text at this width.
        let beside = inside(link, 780.);
        for by in [0., 1.] {
            let at = link.center() + point(kit::fixed(by), Pixels::ZERO);
            (screen.cx).simulate_mouse_move(at, None, Modifiers::none());
        }
        let moved = !beside || !guide.read_with(screen.cx, |guide, _| guide.rests_for_tests());
        assert!(moved, "{style:?}");
        // Rolled on from there, the mark goes along.
        let scroll = guide.read_with(screen.cx, |guide, _| guide.scroll_for_tests());
        scroll.set_offset(point(Pixels::ZERO, Pixels::ZERO));
        assert_eq!(read(&mut screen), None, "{style:?}: back at the top");
    }
}

#[gpui_kit::test]
fn the_form_of_an_own_idea_opens_in_view(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    for style in UiStyle::ALL {
        screen.open(*style, GuidePlace::Screen(Destination::Themes), 1260., 780.);
        let themes = (screen.shell).read_with(screen.cx, |shell, _| shell.themes_for_tests());
        themes.update_in(screen.cx, |themes, window, cx| {
            themes.write_own_for_tests(["", ""], window, cx)
        });
        redraw(screen.cx);
        let save = screen.cx.debug_bounds("own-idea-save").expect("the form");
        assert!(inside(save, 780.), "{style:?}: {save:?}");
    }
}

#[gpui_kit::test]
fn a_scenes_motion_opens_in_view(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    // Low enough for the panel to roll well past the field.
    const HEIGHT: f32 = 620.;
    for style in UiStyle::ALL {
        screen.open(*style, GuidePlace::Stage(Stage::Clips), 1260., HEIGHT);
        let projects = (screen.shell).read_with(screen.cx, |shell, _| shell.projects_for_tests());
        projects.update(screen.cx, |projects, cx| {
            projects.pick_scene_for_tests(0, cx)
        });
        redraw(screen.cx);
        let edit: &'static str = "edit-motion-prompt-0";
        let at = screen.cx.debug_bounds(edit).expect("its button");
        // The panel rolled down to the button: its field opens over that.
        let over = point(at.center().x, kit::fixed(500.));
        wheel(over, f32::from(kit::fixed(260.) - at.top()), screen.cx);
        redraw(screen.cx);
        let at = screen.cx.debug_bounds(edit).unwrap();
        screen.cx.simulate_click(at.center(), Modifiers::none());
        redraw(screen.cx);
        let save = screen
            .cx
            .debug_bounds("save-scene-prompt-0")
            .expect("its field");
        assert!(
            save.top() > kit::fixed(150.) && inside(save, HEIGHT),
            "{style:?}: {save:?}"
        );
        let cancel = screen.cx.debug_bounds("cancel-scene-prompt-0").unwrap();
        screen.cx.simulate_click(cancel.center(), Modifiers::none());
    }
}

#[gpui_kit::test]
fn a_dossier_full_of_terms_says_why_none_is_added(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    screen.open(
        UiStyle::Bancada,
        GuidePlace::Stage(Stage::Dossier),
        1260.,
        780.,
    );
    let projects = (screen.shell).read_with(screen.cx, |shell, _| shell.projects_for_tests());
    let video = projects.read_with(screen.cx, |projects, _| projects.open_video().unwrap());
    let full = screen.shell.update_in(screen.cx, |shell, _, cx| {
        let bardo = shell.bardo_for_tests();
        for ix in 0..MAX_MEDIA_TERMS {
            let _ = bardo
                .read(cx)
                .add_dossier_media_term(video, &format!("term {ix}"), "");
        }
        bardo.read(cx).text(Text::DossierTermsFull).into_owned()
    });
    projects.update_in(screen.cx, |projects, window, cx| {
        projects.reload(window, cx)
    });
    projects.update(screen.cx, |projects, cx| {
        projects
            .dossier_for_tests()
            .update(cx, |dossier, cx| dossier.show_media_for_tests(cx));
    });
    redraw(screen.cx);
    let add = screen.cx.debug_bounds("pool-term-add").expect("Add term");
    assert!(inside(add, 780.), "{add:?}");
    kit::told();
    for by in [0., 1.] {
        let on = add.center() + point(kit::fixed(by), kit::fixed(0.));
        screen.cx.simulate_mouse_move(on, None, Modifiers::none());
    }
    screen.cx.executor().advance_clock(Duration::from_secs(2));
    redraw(screen.cx);
    assert_eq!(kit::told(), [full]);
}
