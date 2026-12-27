//! In a narrow window a place opens on its list, with the inspector that
//! would lie over it put away until the user opens it or picks an item,
//! and a tour or a pointer shows whole what it lights (issue #876).

use bardo_app::bardo_domain::{ScenesForm, Stage, TourId, UiStyle};
use bardo_app::{
    CatalogPlace, Control, Destination, GuidePlace, PointerTarget, ShowcasePlace, TourAnchor,
};
use gpui_kit::{Bounds, Entity, Modifiers, Pixels, TestAppContext, VisualTestContext, size};

use crate::attention_tests::shell_over;
use crate::guide::GuideEvent;
use crate::shell::Shell;
use crate::{kit, layout, tour};

const PLACES: [GuidePlace; 4] = [
    GuidePlace::Screen(Destination::Themes),
    GuidePlace::Screen(Destination::Research),
    GuidePlace::Stage(Stage::Scenes),
    GuidePlace::Stage(Stage::Clips),
];

struct Screen<'a> {
    shell: Entity<Shell>,
    cx: &'a mut VisualTestContext,
}

impl Screen<'_> {
    fn show(&mut self, place: GuidePlace) {
        self.shell.update_in(self.cx, |shell, window, cx| {
            shell.show_place(ShowcasePlace::Place(place), window, cx);
        });
        self.cx.run_until_parked();
    }

    fn style(&mut self, style: UiStyle) {
        self.cx
            .update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        self.cx.run_until_parked();
    }

    fn wide(&mut self, width: f32) {
        let window = size(kit::fixed(width), kit::fixed(600.));
        self.cx.simulate_resize(window);
        self.cx.run_until_parked();
    }

    /// The inspector, while it lies over the list.
    fn over(&mut self) -> Option<Bounds<Pixels>> {
        self.cx.debug_bounds("inspector-over")
    }

    fn press(&mut self, selector: &'static str) {
        let button = self
            .cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("{selector} is not on screen"));
        self.cx
            .simulate_click(button.center(), Modifiers::default());
        self.cx.run_until_parked();
    }

    fn lit(&mut self, anchor: TourAnchor) -> Option<tour::Tagged> {
        // The scrolls the light asks for land in the frames after.
        for _ in 0..3 {
            self.cx.update(|window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
        }
        self.cx.update(|window, cx| tour::find(anchor, window, cx))
    }

    fn guide(&mut self, event: GuideEvent) {
        self.shell.update_in(self.cx, |shell, window, cx| {
            shell.guide_event(event, window, cx);
        });
        self.cx.run_until_parked();
    }

    fn reads(&mut self) -> bool {
        self.cx
            .update(|_, cx| layout::scenes_form(cx).opens_in_place())
    }

    fn covers(&mut self, tagged: &tour::Tagged) -> bool {
        let card = self.cx.debug_bounds("guide-card").expect("the card");
        let covered = card.intersect(&tagged.visible).size;
        f32::from(covered.width) >= 1. && f32::from(covered.height) >= 1.
    }

    /// What `anchor` lights is where it is said to be: whole in the open
    /// inspector, or with no inspector over it, and clear of the card.
    fn shows(&mut self, anchor: TourAnchor, said: &str) -> bool {
        let Some(tagged) = self.lit(anchor) else {
            return false;
        };
        match (anchor.in_inspector(), self.over()) {
            (true, Some(over)) => assert!(
                tagged.bounds.left() >= over.left() && tagged.bounds.right() <= over.right(),
                "{:?} is not in {over:?}, {said}",
                tagged.bounds
            ),
            (false, None) => {}
            // The open scene of the reading view holds it.
            (true, None) if self.reads() => {}
            (true, None) => panic!("the inspector is put away, {said}"),
            (false, Some(_)) => panic!("the inspector lies over it, {said}"),
        }
        let (whole, seen) = (tagged.bounds.size, tagged.visible.size);
        let whole_height = f32::from(whole.height - seen.height) < 1.;
        assert!(
            f32::from(whole.width - seen.width) < 1.
                && (whole_height || !matches!(anchor, TourAnchor::Control(_))),
            "{seen:?} of {whole:?} shows, {said}"
        );
        // A list as large as the window leaves the card nowhere else.
        if anchor != TourAnchor::Collection && self.covers(&tagged) {
            // The light takes a moment to get there, and the card with it.
            std::thread::sleep(tour::MOVE);
            let tagged = self.lit(anchor).expect("still lit");
            assert!(!self.covers(&tagged), "the card covers it, {said}");
        }
        true
    }

    /// Goes through `tour` to its end and back to its start.
    fn walk(&mut self, tour: TourId, place: GuidePlace, style: UiStyle, width: f32) {
        self.style(style);
        self.walk_as_it_is(tour, place, width);
    }

    fn walk_as_it_is(&mut self, tour: TourId, place: GuidePlace, width: f32) {
        let style = self.cx.update(|_, cx| layout::current(cx));
        self.wide(width);
        self.show(place);
        self.guide(GuideEvent::Start(tour));
        let mut back = false;
        let mut shown = 0;
        loop {
            let step = self
                .shell
                .read_with(self.cx, |shell, cx| shell.tour_step(cx));
            let Some(step) = step else { break };
            if let Some(anchor) = step.anchor {
                let said = format!(
                    "{style:?}, {tour:?} step {} at {width}, back: {back}",
                    step.number
                );
                shown += usize::from(self.shows(anchor, &said));
            }
            back |= step.is_last();
            match back {
                true if step.is_first() => self.guide(GuideEvent::Close),
                true => self.guide(GuideEvent::Back),
                false => self.guide(GuideEvent::Next),
            }
        }
        assert!(shown > 4, "{tour:?} lit {shown} steps");
        assert_eq!(self.over(), None, "as it was before {tour:?}");
    }
}

fn screen<'a>(folder: &std::path::Path, cx: &'a mut TestAppContext) -> Screen<'a> {
    let (shell, cx) = shell_over(crate::headless::showcase(folder), cx);
    Screen { shell, cx }
}

#[gpui_kit::test]
fn every_place_opens_on_its_list_and_keeps_what_was_done(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = screen(folder.path(), cx);
    for style in UiStyle::ALL {
        screen.style(*style);
        for width in [640., 800.] {
            for place in PLACES {
                let said = format!("{style:?}, {place:?} at {width}");
                screen.wide(width);
                screen.show(place);
                assert_eq!(screen.over(), None, "{said}");
                assert!(screen.cx.debug_bounds("inspector-open").is_some());
                if width > 640. {
                    continue;
                }

                // Its button in the toolbar opens it, and it stays open
                // for this place alone, whatever the window does since.
                screen.press("inspector-open");
                assert!(screen.over().is_some(), "{said}");
                screen.wide(1000.);
                assert_eq!(screen.over(), None, "beside the list, {said}");
                assert!(screen.lit(TourAnchor::Inspector).is_some(), "{said}");
                assert!(screen.cx.debug_bounds("inspector-open").is_none());
                screen.wide(width);
                assert!(screen.over().is_some(), "{said}");
                screen.show(GuidePlace::Screen(Destination::Overview));
                screen.show(place);
                assert!(screen.over().is_some(), "{said}");

                screen.cx.update(|_, cx| layout::close_inspector(cx));
                screen.cx.run_until_parked();
                assert_eq!(screen.over(), None, "{said}");
            }
        }
    }
}

#[gpui_kit::test]
fn a_scene_picked_in_a_narrow_window_opens_its_details(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = screen(folder.path(), cx);
    let scenes = GuidePlace::Stage(Stage::Scenes);
    screen.show(scenes);
    // Picked where the details stand beside the scenes, nothing opens later.
    for (width, opens) in [(1260., false), (640., true)] {
        screen.wide(width);
        let list = screen.lit(TourAnchor::Collection).expect("the scenes");
        let row = gpui_kit::point(
            list.visible.left() + kit::fixed(40.),
            list.visible.top() + kit::fixed(70.),
        );
        screen.cx.simulate_click(row, Modifiers::default());
        screen.cx.run_until_parked();
        screen.wide(640.);
        assert_eq!(screen.over().is_some(), opens, "picked at {width}");
    }
}

#[gpui_kit::test]
fn an_idea_pressed_in_a_narrow_window_stays_in_view(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = screen(folder.path(), cx);
    screen.wide(640.);
    screen.show(GuidePlace::Screen(Destination::Themes));
    let idea = screen
        .lit(TourAnchor::Control(Control::ThemeIdea))
        .expect("an idea");
    screen
        .cx
        .simulate_click(idea.visible.center(), Modifiers::default());
    screen.cx.run_until_parked();
    assert_eq!(screen.over(), None);
}

#[gpui_kit::test]
fn every_step_of_the_themes_tour_shows_what_it_lights(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = screen(folder.path(), cx);
    for style in UiStyle::ALL {
        for width in [640., 800.] {
            screen.walk(TourId::Themes, PLACES[0], *style, width);
        }
    }
}

/// What is in the inspector is the same in every style, so one round of
/// the longer tours tells.
#[gpui_kit::test]
fn every_step_of_the_other_tours_shows_what_it_lights(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = screen(folder.path(), cx);
    let tours = [TourId::Research, TourId::Scenes, TourId::Clips];
    for (tour, place) in tours.into_iter().zip(&PLACES[1..]) {
        screen.walk(tour, *place, UiStyle::Bancada, 640.);
    }
}

/// The reading view opens a scene in the list, with no inspector.
#[gpui_kit::test]
fn every_step_over_the_reading_view_shows_what_it_lights(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = screen(folder.path(), cx);
    screen
        .cx
        .update(|_, cx| layout::show(UiStyle::Caderno, ScenesForm::Reading, cx));
    screen.wide(800.);
    assert!(screen.reads());
    for (tour, place) in [(TourId::Scenes, PLACES[2]), (TourId::Clips, PLACES[3])] {
        screen.walk_as_it_is(tour, place, 800.);
    }
}

/// A tour or a pointer may name any place, a tab of an entry too: the
/// navigation has what to light for each.
#[gpui_kit::test]
fn every_place_has_something_to_light_in_the_navigation(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = screen(folder.path(), cx);
    screen.wide(1260.);
    for style in UiStyle::ALL {
        screen.style(*style);
        for place in Destination::ALL {
            assert!(
                screen.lit(TourAnchor::NavPlace(place)).is_some(),
                "{place:?} in {style:?}"
            );
        }
    }
}

#[gpui_kit::test]
fn a_pointer_shows_what_it_lights_and_leaves_the_inspector_as_it_was(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = screen(folder.path(), cx);
    screen.wide(640.);
    for place in PLACES {
        screen.show(place);
        let mut shown = 0;
        for known in CatalogPlace::At(place).anchors() {
            let target = PointerTarget::new(CatalogPlace::At(place), known.anchor).unwrap();
            screen.shell.update_in(screen.cx, |shell, window, cx| {
                shell.show_pointer(target, window, cx);
            });
            screen.cx.run_until_parked();
            let said = format!("{place:?}, {:?}", known.anchor);
            shown += usize::from(screen.shows(known.anchor, &said));
            screen.guide(GuideEvent::PointerDone);
            assert_eq!(screen.over(), None, "after {said}");
        }
        assert!(shown > 4, "{place:?} lit {shown}");
    }

    // A press in the inspector it opened keeps the inspector: what was
    // pressed is still there for the click.
    screen.show(PLACES[1]);
    let seeds = TourAnchor::Control(Control::ResearchSeeds);
    let target = PointerTarget::new(CatalogPlace::At(PLACES[1]), seeds).unwrap();
    screen.shell.update_in(screen.cx, |shell, window, cx| {
        shell.show_pointer(target, window, cx);
    });
    screen.cx.run_until_parked();
    let lit = screen.lit(seeds).expect("the niches").visible;
    screen.cx.simulate_click(lit.center(), Modifiers::default());
    screen.cx.run_until_parked();
    assert!(screen.over().is_some());
}
