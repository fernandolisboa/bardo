//! A note typed for an AI bridge is never lost by leaving it (#1013).

use std::path::Path;

use bardo_app::bardo_domain::{ItemRef, Provider, TypedText, VideoProject, VideoProjectId};
use bardo_app::{Bardo, EditAction};
use gpui_kit::{
    Entity, Focusable, Modifiers, MouseButton, TestAppContext, VisualTestContext, size,
};

use super::BridgeNotes;
use crate::attention_tests::shell_over;
use crate::editor::EditorScreen;
use crate::headless;
use crate::kit;
use crate::projects::publish_tests::render_ready;
use crate::shell::Shell;

const NOTE: &str = "slow push in, same light";
const OTHER: &str = "whip pan to the left";

/// The showcase with a key for bridges, its editor's video and a second
/// video of the same channel.
fn ready(folder: &Path) -> (Bardo, VideoProject) {
    let mut bardo = headless::showcase(folder);
    let key = "api-key-kling-test-0123456789abcdef";
    bardo.save_provider_key(Provider::Kling, key).unwrap();
    let video = render_ready(&bardo);
    (bardo, video)
}

struct Cutting<'a> {
    shell: Entity<Shell>,
    cx: &'a mut VisualTestContext,
}

impl<'a> Cutting<'a> {
    fn over(bardo: Bardo, video: VideoProjectId, cx: &'a mut TestAppContext) -> Self {
        let (shell, cx) = shell_over(bardo, cx);
        // Tall enough for the inspector to show all of a clip.
        cx.simulate_resize(size(kit::fixed(1260.), kit::fixed(2000.)));
        let mut this = Self { shell, cx };
        this.open(video);
        this
    }

    fn open(&mut self, video: VideoProjectId) {
        self.shell.update_in(self.cx, |shell, window, cx| {
            shell.open_editor_for_tests(video, window, cx);
        });
        self.cx.run_until_parked();
    }

    fn editor(&mut self) -> Entity<EditorScreen> {
        self.shell
            .read_with(self.cx, |shell, _| shell.editor_for_tests())
    }

    fn select(&mut self, index: usize) {
        let editor = self.editor();
        editor.update(self.cx, |screen, cx| {
            let editor = screen.editor.as_mut().unwrap();
            editor.select(Some(ItemRef::video(index)));
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn edit(&mut self, index: usize, action: EditAction) {
        self.select(index);
        let editor = self.editor();
        editor.update(self.cx, |screen, cx| {
            let bardo = screen.bardo.clone();
            let editor = screen.editor.as_mut().unwrap();
            bardo.read(cx).edit(editor, action).unwrap();
            cx.notify();
        });
        self.cx.run_until_parked();
    }

    fn shows(&mut self, part: &'static str) -> bool {
        self.cx.debug_bounds(part).is_some()
    }

    fn click(&mut self, part: &'static str) {
        let editor = self.editor();
        let bounds = self.cx.debug_bounds(part);
        let bounds = bounds.unwrap_or_else(|| {
            let said = editor.read_with(self.cx, |screen, _| screen.error);
            panic!("no {part}: {said:?}")
        });
        self.cx
            .simulate_mouse_move(bounds.center(), None::<MouseButton>, Modifiers::default());
        self.cx
            .simulate_click(bounds.center(), Modifiers::default());
        self.cx.run_until_parked();
    }

    /// Opens the panel of the cut into the clip at `index`.
    fn open_bridge(&mut self, index: usize) {
        self.select(index);
        self.click("bridge-smooth");
    }

    fn write(&mut self, note: &str) {
        let editor = self.editor();
        self.cx.update(|window, cx| {
            let input = editor.read(cx).bridge_note.clone();
            input.read(cx).focus_handle(cx).focus(window, cx);
        });
        self.cx.simulate_input(note);
        self.cx.run_until_parked();
    }

    fn note(&mut self) -> String {
        let editor = self.editor();
        editor.read_with(self.cx, |screen, cx| {
            screen.bridge_note.read(cx).value().to_string()
        })
    }

    fn on_disk(&mut self, video: VideoProjectId) -> Vec<String> {
        let editor = self.editor();
        editor.read_with(self.cx, |screen, cx| {
            let texts = screen.bardo.read(cx).unsaved_texts(video).unwrap();
            (texts.into_iter())
                .filter(|(field, _)| matches!(field, TypedText::Bridge(..)))
                .map(|(_, note)| note.text)
                .collect()
        })
    }
}

/// Leaves `note` on the cut into the clip at `index`.
fn leave_note(cutting: &mut Cutting, index: usize, note: &str) {
    cutting.open_bridge(index);
    cutting.write(note);
    assert_eq!(cutting.note(), note);
}

/// Another video of the same channel, with a cut.
fn other_video(bardo: &Bardo, video: &VideoProject) -> VideoProjectId {
    let videos = bardo.video_projects(video.channel.unwrap()).unwrap();
    (videos.into_iter())
        .find(|other| {
            other.id != video.id
                && (bardo.open_editor(other.id)).is_ok_and(|it| it.view().timeline.is_some())
        })
        .expect("another video with a cut")
        .id
}

#[gpui_kit::test]
fn each_cut_has_its_own_note_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (bardo, video) = ready(folder.path());
    let mut cutting = Cutting::over(bardo, video.id, cx);
    leave_note(&mut cutting, 1, NOTE);
    leave_note(&mut cutting, 3, OTHER);
    // Closed, its cut says that it waits.
    cutting.select(1);
    assert!(cutting.shows("bridge-note-waits"));
    cutting.click("bridge-smooth");
    assert_eq!(cutting.note(), NOTE);
    cutting.open_bridge(3);
    assert_eq!(cutting.note(), OTHER);
    // A cut with none starts empty.
    cutting.open_bridge(4);
    assert_eq!(cutting.note(), "");
    assert!(!cutting.shows("bridge-note-left-over"));
}

#[gpui_kit::test]
fn a_note_is_there_after_the_editor_another_video_and_a_restart(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (bardo, video) = ready(folder.path());
    let other = other_video(&bardo, &video);
    let mut cutting = Cutting::over(bardo, video.id, cx);
    leave_note(&mut cutting, 2, NOTE);
    // Closed at once, before it is due on the disk.
    cutting.open(other);
    assert_eq!(cutting.on_disk(video.id), [NOTE]);
    assert!(!cutting.shows("bridge-note-left-over"), "of another video");
    cutting.open(video.id);
    assert_eq!(cutting.note(), "", "no panel is open");
    cutting.open_bridge(2);
    assert_eq!(cutting.note(), NOTE);
    // What another start of Bardo reads, with no goodbye from this one.
    cutting.write("!");
    std::thread::sleep(super::KEEP_AFTER);
    let editor = cutting.editor();
    editor.update(cutting.cx, |screen, cx| screen.poll(cx));
    let read = headless::repositories_in(folder.path());
    let bardo = headless::over(read);
    let kept = BridgeNotes::read(video.id, &bardo);
    let kept: Vec<_> = kept.kept.iter().map(|kept| kept.note.clone()).collect();
    assert_eq!(kept, [Some(format!("{NOTE}!"))]);
}

#[gpui_kit::test]
fn a_note_is_there_after_another_project(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (bardo, video) = ready(folder.path());
    let mut cutting = Cutting::over(bardo, video.id, cx);
    leave_note(&mut cutting, 1, NOTE);
    let shell = cutting.shell.clone();
    let editor = cutting.editor();
    let bardo = editor.read_with(cutting.cx, |screen, _| screen.bardo.clone());
    let here = bardo.read_with(cutting.cx, |bardo, _| {
        let projects = bardo.projects().unwrap();
        let named = projects.iter().map(|project| project.name().to_owned());
        named
            .into_iter()
            .find(|name| name != "Product Ads")
            .unwrap()
    });
    let switcher = shell.read_with(cutting.cx, |shell, _| shell.switcher_for_tests());
    for project in ["Product Ads", &here] {
        switcher.update_in(cutting.cx, |switcher, window, cx| {
            switcher.open_for_tests(project, window, cx);
        });
        cutting.cx.run_until_parked();
    }
    cutting.open(video.id);
    cutting.open_bridge(1);
    assert_eq!(cutting.note(), NOTE);
}

#[gpui_kit::test]
fn cancel_and_an_emptied_field_put_the_note_away(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (bardo, video) = ready(folder.path());
    let mut cutting = Cutting::over(bardo, video.id, cx);
    leave_note(&mut cutting, 1, NOTE);
    cutting.click("bridge-cancel");
    assert!(!cutting.shows("bridge-note-waits"));
    cutting.click("bridge-smooth");
    assert_eq!(cutting.note(), "");
    cutting.write("x");
    cutting.cx.simulate_keystrokes("backspace");
    cutting.open(video.id);
    assert_eq!(cutting.on_disk(video.id), [""; 0]);
}

#[gpui_kit::test]
fn a_note_whose_cut_is_gone_is_said_copied_and_discarded(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (bardo, video) = ready(folder.path());
    let mut cutting = Cutting::over(bardo, video.id, cx);
    leave_note(&mut cutting, 3, NOTE);
    leave_note(&mut cutting, 4, OTHER);
    // The clip between the two cuts.
    cutting.edit(3, EditAction::DeleteSelection);
    // Its panel does not go to the cut that took the place.
    assert!(!cutting.shows("bridge-make"));
    assert!(cutting.shows("bridge-note-left-over"));
    cutting.open_bridge(3);
    assert_eq!(cutting.note(), "");
    cutting.click("bridge-note-copy");
    let copied = cutting.cx.read_from_clipboard().and_then(|it| it.text());
    assert_eq!(copied.as_deref(), Some(NOTE));
    assert!(cutting.shows("bridge-note-left-over"), "copying keeps it");
    // The cut is back with an undo, and its note with it.
    cutting.edit(3, EditAction::Undo);
    assert!(!cutting.shows("bridge-note-left-over"));
    cutting.open_bridge(3);
    assert_eq!(cutting.note(), NOTE);
    cutting.edit(3, EditAction::DeleteSelection);
    cutting.click("bridge-note-discard");
    assert_eq!(cutting.on_disk(video.id), [OTHER]);
    // One at a time.
    cutting.click("bridge-note-copy");
    let copied = cutting.cx.read_from_clipboard().and_then(|it| it.text());
    assert_eq!(copied.as_deref(), Some(OTHER));
    cutting.click("bridge-note-discard");
    assert!(!cutting.shows("bridge-note-left-over"));
    assert_eq!(cutting.on_disk(video.id), [""; 0]);
}

#[gpui_kit::test]
fn the_panel_goes_with_its_cut(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (bardo, video) = ready(folder.path());
    let mut cutting = Cutting::over(bardo, video.id, cx);
    leave_note(&mut cutting, 4, NOTE);
    // A clip before it goes: the same cut, one place sooner.
    cutting.edit(1, EditAction::DeleteSelection);
    let editor = cutting.editor();
    let cut = editor.read_with(cutting.cx, |screen, _| screen.bridge.cut());
    assert_eq!(cut, Some(3));
    cutting.select(3);
    assert!(cutting.shows("bridge-make"));
    assert_eq!(cutting.note(), NOTE);
    assert!(!cutting.shows("bridge-note-left-over"));
}

/// Where the panel only says why no bridge can be made, its button does not
/// drop a note that is not in sight.
#[gpui_kit::test]
fn a_refused_panel_keeps_the_note(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (bardo, video) = ready(folder.path());
    let mut cutting = Cutting::over(bardo, video.id, cx);
    leave_note(&mut cutting, 1, NOTE);
    let editor = cutting.editor();
    let bardo = editor.read_with(cutting.cx, |screen, _| screen.bardo.clone());
    bardo.update(cutting.cx, |bardo, _| {
        bardo.remove_provider_key(Provider::Kling).unwrap()
    });
    cutting.open(video.id);
    cutting.open_bridge(1);
    assert!(!cutting.shows("bridge-make"));
    cutting.click("bridge-cancel");
    assert!(cutting.shows("bridge-note-waits"));
}

/// By mouse: the field keeps the keyboard, and no letter of the note is one
/// of the editor's shortcuts; a clip pressed then gives it to the editor.
#[gpui_kit::test]
fn a_note_is_typed_after_a_click_on_its_field(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (bardo, video) = ready(folder.path());
    let mut cutting = Cutting::over(bardo, video.id, cx);
    cutting.open_bridge(1);
    let editor = cutting.editor();
    let clips = |cutting: &mut Cutting| {
        editor.read_with(cutting.cx, |screen, _| {
            let view = screen.editor.as_ref().unwrap().view();
            view.timeline.as_ref().unwrap().video().len()
        })
    };
    let before = clips(&mut cutting);
    cutting.click("bridge-note");
    for key in ["s", "p", "l", "i", "t"] {
        cutting.cx.simulate_keystrokes(key);
    }
    cutting.cx.run_until_parked();
    assert_eq!(cutting.note(), "split");
    assert_eq!(clips(&mut cutting), before);
    // Straight to a clip: Delete is the editor's again.
    cutting.click("clip-video-3");
    cutting.cx.simulate_keystrokes("delete");
    cutting.cx.run_until_parked();
    assert_eq!(clips(&mut cutting), before - 1);
}

/// In a narrow or low window the line said over the timeline is one line.
#[gpui_kit::test]
fn a_note_left_over_leaves_the_preview_its_room(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (bardo, video) = ready(folder.path());
    let mut cutting = Cutting::over(bardo, video.id, cx);
    let long = "slow push in, the same light and the same hands ".repeat(8);
    leave_note(&mut cutting, 3, long.trim());
    cutting.edit(3, EditAction::DeleteSelection);
    let mut tall = |width, height| {
        cutting
            .cx
            .simulate_resize(size(kit::fixed(width), kit::fixed(height)));
        cutting.cx.run_until_parked();
        let line = cutting.cx.debug_bounds("bridge-note-left-over").unwrap();
        let note = cutting.cx.debug_bounds("bridge-note-gone").unwrap();
        assert!(note.size.width > kit::fixed(100.), "{note:?}");
        line.size.height
    };
    let wide = tall(1260., 780.);
    for (width, height) in [(640., 600.), (1260., 600.)] {
        let line = tall(width, height);
        assert!(line <= kit::fixed(40.) && line < wide, "{line:?}, {wide:?}");
    }
}
