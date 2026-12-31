//! Tab on real screens, with the keys themselves: never to what an open
//! panel covers, never out of a dialog, and through every field of a form
//! (issue #931).

use std::path::Path;
use std::time::SystemTime;

use bardo_app::bardo_domain::{
    DossierRepository as _, RunAheadRepository as _, ScenesForm, Stage, UiStyle, Unseen,
    UnseenThing,
};
use bardo_app::{Control, Destination, GuidePlace, ShowcasePlace, TourAnchor};
use bardo_storage::Database;
use gpui_kit::{
    Bounds, Entity, FocusHandle, KeyUpEvent, Keystroke, Modifiers, Pixels, TestAppContext,
    VisualTestContext, size,
};

use crate::attention_tests::shell_on;
use crate::kit::reach::seen::{self, Seen};
use crate::shell::Shell;
use crate::{kit, layout, tour};

pub(crate) struct Screen<'a> {
    pub(crate) shell: Entity<Shell>,
    pub(crate) cx: &'a mut VisualTestContext,
}

impl Screen<'_> {
    pub(crate) fn open(&mut self, style: UiStyle, place: GuidePlace, width: f32, height: f32) {
        self.cx
            .update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        self.cx
            .simulate_resize(size(kit::fixed(width), kit::fixed(height)));
        self.shell.update_in(self.cx, |shell, window, cx| {
            shell.show_place(ShowcasePlace::Place(place), window, cx);
        });
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.blur(cx));
        self.cx.run_until_parked();
    }

    /// Leaves the open video's dossier as a run ahead does: confirmed, and
    /// looked at by nobody.
    fn leave_unseen(&mut self, folder: &Path) {
        let projects = self
            .shell
            .read_with(self.cx, |shell, _| shell.projects_for_tests());
        let video = projects.read_with(self.cx, |projects, _| projects.open_video());
        let video = video.expect("a video is open");
        let db = Database::open(&folder.join("bardo.db")).unwrap();
        let dossier = db.dossier(video).unwrap().expect("its dossier");
        let left: Vec<Unseen> = dossier
            .entries()
            .iter()
            .map(|entry| Unseen {
                project: video,
                thing: UnseenThing::entry(entry.id),
                run: None,
                made_at: SystemTime::now(),
                seen: None,
            })
            .collect();
        db.note_unseen(&left).unwrap();
        projects.update_in(self.cx, |projects, window, cx| projects.reload(window, cx));
        self.cx.run_until_parked();
    }

    /// Tab until the focus is on what `of` finds.
    pub(crate) fn reach(
        &mut self,
        said: &str,
        of: impl Fn(&mut Self) -> Option<Bounds<Pixels>>,
    ) -> FocusHandle {
        for _ in 0..200 {
            let (focus, seen) = self.key("tab", said);
            let at = of(self).unwrap_or_else(|| panic!("{said}: it is not on screen"));
            if at.contains(&seen.bounds.center()) {
                return focus;
            }
        }
        panic!("{said}: Tab never reached it");
    }

    /// Enter: a button answers as the key comes up.
    pub(crate) fn enter(&mut self) {
        self.cx.simulate_keystrokes("enter");
        self.cx.simulate_event(KeyUpEvent {
            keystroke: Keystroke::parse("enter").unwrap(),
        });
        self.cx.run_until_parked();
    }

    pub(crate) fn lit(&mut self, anchor: TourAnchor) -> Option<Bounds<Pixels>> {
        let found = self.cx.update(|window, cx| tour::find(anchor, window, cx));
        found.map(|tagged| tagged.bounds)
    }

    /// Presses `key` once: what has the focus then, and where it is once
    /// what scrolls came to it. Its ring is whole.
    pub(crate) fn key(&mut self, key: &str, said: &str) -> (FocusHandle, Seen) {
        self.cx.simulate_keystrokes(key);
        let (focus, seen) = self
            .cx
            .update(|window, cx| {
                let focus = window.focused(cx)?;
                let seen = seen::focused(window, cx)?;
                if seen.in_sight() {
                    return Some((focus, seen));
                }
                window.refresh();
                window.draw(cx).clear(cx);
                Some((focus, seen::focused(window, cx)?))
            })
            .unwrap_or_else(|| panic!("{said}: what has the focus does not say where it is"));
        assert!(seen.whole(), "{said}, {key}: a cut ring, {seen:?}");
        (focus, seen)
    }

    /// Presses `key` until the focus comes back round, with `at` told of
    /// each stop.
    pub(crate) fn round(
        &mut self,
        key: &str,
        said: &str,
        mut at: impl FnMut(&mut Self, &FocusHandle, &Seen),
    ) {
        let mut stops: Vec<FocusHandle> = Vec::new();
        loop {
            assert!(stops.len() < 200, "{said}: {key} never came back round");
            let (focus, seen) = self.key(key, said);
            if let Some(before) = stops.iter().position(|it| *it == focus) {
                assert_eq!(before, 0, "{said}: {key} went back to stop {before}");
                assert!(stops.len() > 1, "{said}: {key} stays where it is");
                return;
            }
            at(self, &focus, &seen);
            stops.push(focus);
        }
    }
}

/// Caderno's navigation folded to a button, open over the screen: Tab
/// goes through its places and comes round to the button, the arrows walk
/// the places, Enter opens one, and Esc closes it (#934).
fn the_open_navigation_menu_can_be_left(screen: &mut Screen) {
    let said = "the menu";
    let overview = GuidePlace::Screen(Destination::Overview);
    let button = |screen: &mut Screen| {
        let at = screen.cx.debug_bounds("nav-menu");
        Some(at.expect("the menu's button"))
    };
    let open = |screen: &mut Screen| screen.cx.update(|_, cx| layout::navigation_menu_open(cx));
    screen.open(
        UiStyle::Caderno,
        overview,
        crate::MIN_WIDTH,
        crate::MIN_HEIGHT,
    );
    screen.reach(said, button);
    screen.enter();
    assert!(open(screen));
    screen.reach(said, button);
    screen.enter();
    assert!(!open(screen), "its button closes it");

    screen.enter();
    assert!(open(screen));
    let stops = screen.cx.update(|_, cx| layout::navigation_stops(cx));
    let row = |place: Destination| stops[place as usize].clone();
    let (first, seen) = screen.key("tab", said);
    assert_eq!(first, row(Destination::Overview), "{seen:?}");
    assert_eq!(screen.key("tab", said).0, row(Destination::Research));
    assert_eq!(screen.key("down", said).0, row(Destination::Videos));
    assert_eq!(screen.key("shift-tab", said).0, row(Destination::Research));
    assert_eq!(screen.key("up", said).0, first);
    assert_eq!(screen.key("up", said).0, first, "it stays on the first");
    let last = row(Destination::Settings);
    assert_eq!(screen.key("end", said).0, last);
    assert_eq!(screen.key("down", said).0, last, "it stays on the last");
    screen.cx.simulate_keystrokes("escape");
    screen.cx.run_until_parked();
    assert!(!open(screen), "Esc closes it");
    let back = screen.cx.update(|window, cx| window.focused(cx));
    assert!(back.is_some_and(|back| back != last), "the button has it");

    screen.enter();
    assert!(open(screen));
    screen.key("down", said);
    screen.key("down", said);
    screen.enter();
    assert!(!open(screen), "a place opened closes it");
    let place = screen
        .shell
        .read_with(screen.cx, |shell, _| shell.screen_for_tests());
    // Ideas wait in the showcase, and it opens on them.
    assert_eq!(place, Destination::Themes);
}

/// Ctrl+K puts the keyboard in the palette's field, and Esc gives it back.
fn the_palette_takes_what_is_typed(screen: &mut Screen) {
    let overview = GuidePlace::Screen(Destination::Overview);
    for style in UiStyle::ALL {
        screen.open(*style, overview, 1260., 780.);
        let before = screen.cx.update(|window, cx| window.focused(cx));
        screen.cx.simulate_keystrokes("ctrl-k");
        screen.cx.simulate_input("probe");
        let typed = screen
            .shell
            .read_with(screen.cx, |shell, cx| shell.palette_typed(cx));
        assert_eq!(typed.as_deref(), Some("probe"), "{style:?}");
        // The first Esc clears what is typed, the second closes it.
        screen.cx.simulate_keystrokes("escape escape");
        screen.cx.run_until_parked();
        let typed = screen
            .shell
            .read_with(screen.cx, |shell, cx| shell.palette_typed(cx));
        assert_eq!(typed, None, "{style:?}: Esc closes it");
        let after = screen.cx.update(|window, cx| window.focused(cx));
        assert_eq!(after, before, "{style:?}");
    }
}

/// One test for them all: the showcase's data take longer to make than
/// each takes to walk.
#[gpui_kit::test]
fn tab_stays_with_what_is_in_sight(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (shell, cx) = shell_on(folder.path(), cx);
    let mut screen = Screen { shell, cx };
    the_palette_takes_what_is_typed(&mut screen);
    tab_never_reaches_what_the_open_details_cover(&mut screen);
    tab_goes_through_every_field_of_a_sources_details(&mut screen);
    the_open_navigation_menu_can_be_left(&mut screen);
    the_unseen_dialog_keeps_the_focus_and_gives_it_back(&mut screen, folder.path());
}

pub(crate) const KEYS: [&str; 2] = ["tab", "shift-tab"];

fn tab_never_reaches_what_the_open_details_cover(screen: &mut Screen) {
    let scenes = GuidePlace::Stage(Stage::Scenes);
    // *Plan again* is paid.
    let paid = TourAnchor::Control(Control::ScenesPlan);
    for style in UiStyle::ALL {
        let said = format!("{style:?}");
        screen.open(*style, scenes, crate::MIN_WIDTH, crate::MIN_HEIGHT);
        let plan = screen.reach(&said, |screen| screen.lit(paid));
        screen.reach(&said, |screen| screen.cx.debug_bounds("inspector-open"));
        screen.enter();
        let panel = screen.cx.debug_bounds("inspector-over").expect("the panel");
        // The button that opened it is under it: the keyboard went in.
        let focused = screen.cx.update(|window, cx| seen::focused(window, cx));
        let focused = focused.expect("something in the panel").bounds;
        assert!(panel.contains(&focused.center()), "{said}: {focused:?}");
        for key in KEYS {
            let (mut inside, mut beside) = (0, 0);
            screen.round(key, &said, |_, focus, seen| {
                let at = seen.bounds;
                assert!(
                    *focus != plan,
                    "{said}: {key} reached the paid button under the panel"
                );
                if at.left() >= panel.left() {
                    inside += usize::from(at.top() >= panel.top());
                } else {
                    beside += 1;
                    let shows = panel.left() - at.left();
                    let under = at.right() > panel.left() && at.bottom() > panel.top();
                    assert!(
                        !under || shows >= kit::fixed(150.),
                        "{said}: {key} reached {at:?} under {panel:?}"
                    );
                }
            });
            assert!(inside > 2 && beside > 2, "{said}: {inside}, {beside}");
        }
        screen.cx.simulate_keystrokes("escape");
        screen.cx.run_until_parked();
    }
}

fn tab_goes_through_every_field_of_a_sources_details(screen: &mut Screen) {
    let place = GuidePlace::Screen(Destination::Highlights);
    for style in UiStyle::ALL {
        screen.open(*style, place, 1260., 2000.);
        // It opens on *Highlights*: its moments wait for a choice.
        let sources = screen
            .shell
            .read_with(screen.cx, |shell, _| shell.sources().clone());
        sources.update_in(screen.cx, |sources, window, cx| {
            sources.press_tab_for_tests(0, window, cx);
        });
        screen.cx.run_until_parked();
        let link = screen.lit(TourAnchor::Control(Control::SourceLink));
        let link = link.expect("the Link field");
        let credit = screen.lit(TourAnchor::Control(Control::SourceCredit));
        let credit = credit.expect("Channel to Save");
        screen.cx.simulate_click(link.center(), Modifiers::none());
        // Out of the form and back to Link.
        let ends = [credit, link];
        for (key, end) in KEYS.into_iter().zip(ends) {
            let said = format!("{style:?}, {key}");
            let mut stops: Vec<FocusHandle> = Vec::new();
            let (mut fields, mut there) = (0, false);
            loop {
                let (focus, seen) = screen.key(key, &said);
                let at = seen.bounds.center();
                assert!(!stops.contains(&focus), "{said}: back to {at:?}");
                stops.push(focus);
                fields += usize::from(credit.contains(&at));
                if there && !end.contains(&at) {
                    break;
                }
                there |= end.contains(&at);
                assert!(stops.len() < 20, "{said}: never in {end:?}");
            }
            assert!(fields >= 3, "{said}: {fields}");
        }
    }
}

fn the_unseen_dialog_keeps_the_focus_and_gives_it_back(screen: &mut Screen, folder: &Path) {
    let scenes = GuidePlace::Stage(Stage::Scenes);
    screen.open(UiStyle::Bancada, scenes, 1260., 780.);
    screen.leave_unseen(folder);
    for style in UiStyle::ALL {
        let said = format!("{style:?}");
        screen.open(*style, scenes, crate::MIN_WIDTH, crate::MIN_HEIGHT);
        let opener = screen.reach(&said, |screen| screen.cx.debug_bounds("attention-unseen"));
        screen.enter();
        let dialog = screen.cx.debug_bounds("run-ahead-card").expect("open");
        for key in KEYS {
            let mut stops = 0;
            screen.round(key, &said, |_, _, seen| {
                assert!(dialog.contains(&seen.bounds.center()), "{said}: {seen:?}");
                stops += 1;
            });
            assert!(stops > 3, "{said}: {stops}");
        }
        screen.cx.simulate_keystrokes("escape");
        assert!(screen.cx.debug_bounds("run-ahead-card").is_none());
        let focus = screen.cx.update(|window, cx| window.focused(cx));
        assert_eq!(focus, Some(opener), "{said}");
    }
}
