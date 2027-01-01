//! The whole editor with the keyboard alone (#1016): Tab goes through its
//! groups and comes back round, and the editor's own keys go on working.

use bardo_app::bardo_domain::{ItemRef, Track, UiStyle};
use gpui_kit::{Entity, TestAppContext};

use crate::attention_tests::shell_over;
use crate::covered_tests::Screen;
use crate::editor::EditorScreen;
use crate::projects::publish_tests::render_ready;
use crate::{headless, kit, layout};

/// The showcase's video with a cut, open in the editor.
fn cutting<'a>(folder: &std::path::Path, cx: &'a mut TestAppContext) -> Screen<'a> {
    let bardo = headless::showcase(folder);
    let video = render_ready(&bardo).id;
    let (shell, cx) = shell_over(bardo, cx);
    shell.update_in(cx, |shell, window, cx| {
        shell.open_editor_for_tests(video, window, cx);
    });
    cx.run_until_parked();
    Screen { shell, cx }
}

impl Screen<'_> {
    fn editor(&mut self) -> Entity<EditorScreen> {
        self.shell
            .read_with(self.cx, |shell, _| shell.editor_for_tests())
    }

    fn sized(&mut self, style: UiStyle, width: f32, height: f32) {
        self.cx
            .update(|_, cx| layout::show(style, bardo_app::bardo_domain::ScenesForm::Table, cx));
        self.cx
            .simulate_resize(gpui_kit::size(kit::fixed(width), kit::fixed(height)));
        let editor = self.editor();
        (self.cx).update(|window, cx| editor.update(cx, |editor, cx| editor.focus(window, cx)));
        self.cx.run_until_parked();
    }

    /// Whether what has the ring is `part`.
    pub(crate) fn is_on(&mut self, part: &'static str) -> bool {
        let seen = (self.cx).update(|window, cx| kit::reach::seen::focused(window, cx));
        seen.zip(self.cx.debug_bounds(part))
            // The ring is inside its edge.
            .is_some_and(|(seen, part)| {
                let apart = part.center() - seen.bounds.center();
                apart.x.abs() < kit::fixed(1.) && apart.y.abs() < kit::fixed(1.)
            })
    }

    pub(crate) fn press(&mut self, keys: &str) {
        for key in keys.split(' ') {
            self.cx.simulate_keystrokes(key);
            self.cx.simulate_event(gpui_kit::KeyUpEvent {
                keystroke: gpui_kit::Keystroke::parse(key).unwrap(),
            });
        }
        self.cx.run_until_parked();
    }

    pub(crate) fn tab_to(&mut self, part: &'static str) {
        for _ in 0..60 {
            self.key("tab", part);
            if self.is_on(part) {
                return;
            }
        }
        panic!("Tab never reached {part}");
    }

    fn selection(&mut self) -> Option<ItemRef> {
        let editor = self.editor();
        editor.read_with(self.cx, |it, _| it.editor.as_ref().unwrap().selection())
    }

    fn on_the_editor(&mut self) -> bool {
        let editor = self.editor();
        (self.cx).update(|window, cx| editor.read(cx).focus.is_focused(window))
    }

    fn playhead(&mut self) -> std::time::Duration {
        let editor = self.editor();
        editor.read_with(self.cx, |it, _| it.editor.as_ref().unwrap().playhead())
    }
}

/// One stop in each part of the editor, by what Tab lands on.
const PARTS: [&str; 7] = [
    "editor-back",
    "bin-scenes",
    "finish",
    "zoom-out",
    "timeline-lanes",
    "timeline-edge",
    "tool-split",
];

#[gpui_kit::test]
fn tab_goes_round_the_editor_and_its_keys_go_on_working(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = cutting(folder.path(), cx);
    for style in UiStyle::ALL {
        for (width, height) in [(1260., 780.), (640., 600.)] {
            screen.sized(*style, width, height);
            // Nothing selected, then a clip with all its controls.
            for keys in [None, Some("ctrl-right")] {
                let said = format!("{style:?} at {width}, {keys:?}");
                keys.into_iter().for_each(|keys| screen.press(keys));
                for key in ["tab", "shift-tab"] {
                    let mut met = Vec::new();
                    screen.round(key, &said, |screen, _, _| {
                        met.extend(PARTS.into_iter().filter(|part| screen.is_on(part)));
                    });
                    for part in PARTS {
                        // A window this low leaves the edge nowhere to go.
                        let gone = screen.cx.debug_bounds(part).is_none();
                        assert!(
                            gone || met.contains(&part),
                            "{said}, {key}: {part}, {met:?}"
                        );
                    }
                }
                screen.tab_to("finish");
                screen.press("escape");
                assert!(screen.is_on("timeline-lanes"), "{said}");
                screen.press("escape");
                assert_eq!(screen.selection(), None);
            }
        }
    }

    screen.sized(UiStyle::Bancada, 1260., 780.);
    // The tracks: from clip to clip, and to the track under.
    screen.tab_to("timeline-lanes");
    screen.press("ctrl-right ctrl-right");
    assert_eq!(screen.selection(), Some(ItemRef::video(1)));
    let start = screen.playhead();
    screen.press("down");
    assert_eq!(
        screen.selection().map(|item| item.track),
        Some(Track::Narration)
    );
    // A tool: Space is its own, the playhead's keys are the editor's.
    let snaps = |screen: &mut Screen| {
        let editor = screen.editor();
        editor.read_with(screen.cx, |it, _| it.editor.as_ref().unwrap().snapping())
    };
    screen.tab_to("tool-split");
    while !screen.is_on("toggle-snap") {
        screen.key("right", "the tools");
    }
    let before = snaps(&mut screen);
    screen.press("space");
    assert_eq!(snaps(&mut screen), !before);
    assert_eq!(screen.playhead(), start);
    // A click on a track's switch, which keeps the press to itself: the next
    // Space is the editor's, not the tool's that had the ring (#1016).
    let at = screen
        .cx
        .debug_bounds("lane-mute-0")
        .expect("the switch shows");
    let muted = |screen: &mut Screen| {
        let editor = screen.editor();
        editor.read_with(screen.cx, |it, _| {
            it.editor.as_ref().unwrap().view().timeline.clone()
        })
    };
    let (before, mix) = (snaps(&mut screen), muted(&mut screen));
    (screen.cx).simulate_click(at.center(), gpui_kit::Modifiers::none());
    assert_ne!(muted(&mut screen), mix, "the click is the switch's");
    assert!(screen.on_the_editor(), "the keys are the editor's again");
    screen.press("space");
    assert_eq!(snaps(&mut screen), before);
    screen.tab_to("finish");
    screen.press("right");
    assert!(screen.playhead() > start);

    // With the suggestions open Tab still goes everywhere.
    screen.tab_to("tool-split");
    while !screen.is_on("toggle-cuts") {
        screen.key("right", "the tools");
    }
    screen.press("enter");
    screen.round("tab", "with the suggestions", |_, _, _| {});
}

/// With no key no model makes a bridge, and the button that asks for one
/// goes away when it is pressed.
#[gpui_kit::test]
fn what_had_the_ring_goes_away_and_the_tracks_have_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut screen = cutting(folder.path(), cx);
    screen.press("ctrl-right ctrl-right");
    assert_eq!(screen.selection(), Some(ItemRef::video(1)));
    screen.tab_to("bridge-smooth");
    screen.press("enter");
    assert!(screen.cx.debug_bounds("bridge-smooth").is_none());
    assert!(screen.is_on("timeline-lanes"));
}
