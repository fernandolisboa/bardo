//! What the tours of Videos and of the Overview light is on screen, and a
//! tour left goes back to where it started (issue #879).

use bardo_app::bardo_domain::{TourId, UiStyle};
use bardo_app::{CatalogPlace, Control, Destination, GuidePlace, PointerTarget, TourAnchor};
use gpui_kit::TestAppContext;

use crate::attention_tests::shell_over;
use crate::covered_tests::Screen;
use crate::guide::GuideEvent;
use crate::{headless, tour};

const VIDEOS: GuidePlace = GuidePlace::Screen(Destination::Videos);

impl Screen<'_> {
    fn guide_event(&mut self, event: GuideEvent) {
        self.shell.update_in(self.cx, |shell, window, cx| {
            shell.guide_event(event, window, cx);
        });
        self.cx.run_until_parked();
    }

    fn step(&mut self) -> Option<bardo_app::TourStepView> {
        self.shell
            .read_with(self.cx, |shell, cx| shell.tour_step(cx))
    }

    /// Where `control` is once the scrolls the light asks for have landed.
    fn landed(&mut self, control: Control) -> Option<tour::Tagged> {
        for _ in 0..3 {
            self.cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
        }
        let anchor = TourAnchor::Control(control);
        self.cx.update(|window, cx| tour::find(anchor, window, cx))
    }

    fn lists(&mut self) -> bool {
        let projects = self
            .shell
            .read_with(self.cx, |shell, _| shell.projects_for_tests());
        projects.read_with(self.cx, |projects, _| projects.lists_videos())
    }

    fn leave_the_list(&mut self) {
        let projects = self
            .shell
            .read_with(self.cx, |shell, _| shell.projects_for_tests());
        projects.update(self.cx, |projects, cx| projects.leave_list(cx));
        self.cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn the_tour_of_videos_starts_on_the_list(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_over(headless::showcase(folder.path()), cx);
    let mut screen = Screen { shell, cx };
    for style in UiStyle::ALL {
        screen.open(*style, VIDEOS, 1260., 780.);
        for listed in [true, false] {
            if !listed {
                screen.leave_the_list();
            }
            let said = format!("{style:?}, from the list: {listed}");
            screen.guide_event(GuideEvent::Start(TourId::Projects));
            assert!(screen.lists(), "{said}");
            assert!(screen.landed(Control::ListedVideos).is_some(), "{said}");
            screen.guide_event(GuideEvent::Next);
            assert!(!screen.lists(), "{said}");
            assert!(screen.landed(Control::ProjectSwitcher).is_some(), "{said}");
            screen.guide_event(GuideEvent::Back);
            assert!(screen.lists(), "{said}");
            // Left on either, the tour gives back what was on screen.
            screen.guide_event(GuideEvent::Skip);
            assert_eq!(screen.lists(), listed, "{said}");
            screen.guide_event(GuideEvent::Start(TourId::Projects));
            screen.guide_event(GuideEvent::Next);
            screen.guide_event(GuideEvent::Skip);
            assert_eq!(screen.lists(), listed, "{said}");
        }
    }
}

/// The title bar's panels opened under the tour's dimming, out of reach.
#[gpui_kit::test]
fn what_opens_from_the_title_bar_closes_the_tour(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_over(headless::showcase(folder.path()), cx);
    let mut screen = Screen { shell, cx };
    screen.open(UiStyle::Bancada, VIDEOS, 1260., 780.);
    screen.guide_event(GuideEvent::Start(TourId::Projects));
    assert!(screen.step().is_some());
    let switcher = screen
        .shell
        .read_with(screen.cx, |shell, _| shell.switcher_for_tests());
    switcher.update_in(screen.cx, |switcher, window, cx| switcher.show(window, cx));
    screen.cx.run_until_parked();
    assert!(screen.step().is_none(), "the list of projects is in reach");
    assert!(switcher.read_with(screen.cx, |switcher, _| switcher.is_open()));
    switcher.update_in(screen.cx, |switcher, window, cx| {
        switcher.put_away(window, cx)
    });
    screen.guide_event(GuideEvent::Resume);
    assert!(
        screen.step().is_some(),
        "the tour goes on from where it was"
    );
}

#[gpui_kit::test]
fn a_pointer_shows_the_side_of_videos_it_lights(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_over(headless::showcase(folder.path()), cx);
    let mut screen = Screen { shell, cx };
    screen.open(UiStyle::Bancada, VIDEOS, 1260., 780.);
    for (control, listed) in [
        (Control::NewVideo, true),
        (Control::VideoList, false),
        (Control::ListedVideos, true),
        (Control::ProjectSwitcher, false),
    ] {
        let target = PointerTarget::new(CatalogPlace::At(VIDEOS), TourAnchor::Control(control));
        screen.shell.update_in(screen.cx, |shell, window, cx| {
            shell.show_pointer(target.unwrap(), window, cx);
        });
        screen.cx.run_until_parked();
        assert_eq!(screen.lists(), listed, "{control:?}");
        let lit = screen.landed(control);
        assert!(
            lit.is_some_and(|lit| !lit.visible.is_empty()),
            "{control:?}"
        );
        screen.guide_event(GuideEvent::PointerDone);
    }
}

#[gpui_kit::test]
fn the_tour_of_the_overview_scrolls_to_what_it_lights(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_over(headless::showcase(folder.path()), cx);
    let mut screen = Screen { shell, cx };
    for style in UiStyle::ALL {
        for (width, height) in [(1260., 780.), (crate::MIN_WIDTH, crate::MIN_HEIGHT)] {
            screen.open(
                *style,
                GuidePlace::Screen(Destination::Overview),
                width,
                height,
            );
            screen.guide_event(GuideEvent::Start(TourId::Overview));
            let mut shown = 0;
            while let Some(step) = screen.step() {
                let said = format!("{style:?} at {width}, step {}", step.number);
                if let Some(TourAnchor::Control(control)) = step.anchor
                    && let Some(lit) = screen.landed(control)
                {
                    let (whole, seen) = (lit.bounds.size, lit.visible.size);
                    let view = lit.visible.size.height >= crate::kit::fixed(height / 3.);
                    assert!(
                        view || f32::from(whole.height - seen.height) < 1.,
                        "{seen:?} of {whole:?}, {said}"
                    );
                    shown += 1;
                }
                screen.guide_event(GuideEvent::Next);
            }
            assert!(shown >= 4, "{style:?} at {width} lit {shown}");
        }
    }
}
