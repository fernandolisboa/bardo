//! No way out of an unsaved script loses it (issue #951): each leaves the
//! edits with their video, still not saved, and the script as it was.

use std::path::Path;

use bardo_app::bardo_domain::{
    GeneratedScript, Generation, GenerationId, Job, JobKind, MusicPrompt,
    MusicPromptRepository as _, Provider, RemovalRepository as _, ScenesForm, Script,
    ScriptRepository as _, TypedText, UnsavedText, VideoProjectId,
};
use bardo_app::{BudgetConsent, Destination, GuidePlace, ShowcasePlace, Stage, Text};
use bardo_storage::Database;
use gpui_kit::{Entity, Focusable as _, Modifiers, TestAppContext, VisualTestContext, size};

use super::ProjectsScreen;
use super::publish_tests::{STYLES, render_ready, shows};
use super::script_page::ScriptTab;
use crate::shell::Shell;
use crate::{kit, layout};

const TYPED: &str = "Água fria, e não era o fim. ";

/// What is kept of `field` of `video` on disk.
pub(super) fn kept_of(
    db: &Database,
    video: VideoProjectId,
    field: TypedText,
) -> Option<UnsavedText> {
    let mut texts = db.unsaved_texts(video).unwrap().into_iter();
    texts.find(|(of, _)| *of == field).map(|(_, text)| text)
}

/// The shell on the script of a video, with `TYPED` before it.
struct Edited<'a> {
    shell: Entity<Shell>,
    screen: Entity<ProjectsScreen>,
    video: VideoProjectId,
    saved: String,
    db: Database,
    cx: &'a mut VisualTestContext,
}

impl<'a> Edited<'a> {
    fn new(folder: &Path, cx: &'a mut TestAppContext) -> Self {
        let bardo = crate::headless::showcase(folder);
        let video = render_ready(&bardo).id;
        let saved = bardo.script(video).unwrap().script.unwrap();
        let (shell, cx) = crate::attention_tests::shell_over(bardo, cx);
        cx.simulate_resize(size(kit::fixed(1400.), kit::fixed(1000.)));
        let screen = shell.read_with(cx, |shell, _| shell.videos().clone());
        let mut edited = Self {
            shell,
            screen,
            video,
            saved: saved.text().as_str().to_owned(),
            db: Database::open(&folder.join("bardo.db")).unwrap(),
            cx,
        };
        edited.place(GuidePlace::Stage(Stage::Script));
        edited.open(video);
        assert!(!shows("save-script", edited.cx));
        edited.type_at_start(TYPED);
        edited.holds_edits("typed");
        edited
    }

    fn place(&mut self, place: GuidePlace) {
        self.shell.update_in(self.cx, |shell, window, cx| {
            shell.show_place(ShowcasePlace::Place(place), window, cx);
        });
        self.cx.run_until_parked();
    }

    fn open(&mut self, video: VideoProjectId) {
        self.screen.update_in(self.cx, |screen, window, cx| {
            screen.show_project(video, window, cx);
            screen.show_stage(Stage::Script, window, cx);
        });
        self.cx.run_until_parked();
    }

    fn type_at_start(&mut self, text: &str) {
        self.screen.update_in(self.cx, |screen, window, cx| {
            screen.editor.update(cx, |sheet, cx| {
                sheet.focus(window, cx);
                sheet.set_selected_range(0..0, cx);
            })
        });
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }

    fn typed(&self) -> String {
        format!("{TYPED}{}", self.saved)
    }

    fn page(&mut self) -> String {
        self.screen
            .read_with(self.cx, |screen, cx| screen.typed_script(cx))
    }

    fn stored(&self) -> String {
        let script = self.db.script(self.video).unwrap().unwrap();
        script.text().as_str().to_owned()
    }

    fn kept(&self) -> Option<UnsavedText> {
        kept_of(&self.db, self.video, TypedText::Script)
    }

    /// The edits are on the page, said not to be saved, with both ways to
    /// settle them.
    fn holds_edits(&mut self, after: &str) {
        let typed = self.typed();
        assert_eq!(self.page(), typed, "{after}");
        for id in ["save-script", "revert-script", "script-unsaved"] {
            assert!(shows(id, self.cx), "{id}: {after}");
        }
    }

    /// Another video is open, with nothing of this one's.
    fn left(&mut self, after: &str) {
        let (open, unsaved) = self.screen.read_with(self.cx, |screen, cx| {
            (screen.project, screen.script_unsaved(cx))
        });
        assert_ne!(open, Some(self.video), "{after}");
        assert!(!unsaved, "{after}");
        assert!(!self.page().contains(TYPED.trim()), "{after}");
        let kept = self.kept().expect(after);
        assert_eq!((kept.text, kept.over), (self.typed(), self.saved.clone()));
        assert_eq!(self.stored(), self.saved, "{after}");
    }

    /// Another video of the channel, with a script of its own.
    fn other(&mut self) -> (VideoProjectId, String) {
        let (id, title) = self.screen.read_with(self.cx, |screen, _| {
            let other = screen
                .projects
                .iter()
                .find(|video| video.id != self.video && !video.is_ad() && !video.is_highlight());
            other.map(|video| (video.id, video.title.clone())).unwrap()
        });
        let ours = self.db.script(self.video).unwrap().unwrap();
        let generation = Generation {
            id: GenerationId::new(),
            project: id,
            output: "Another story. It has two sentences.".into(),
            ..ours.generation().unwrap().clone()
        };
        let now = std::time::SystemTime::now();
        let script = Script::first(GeneratedScript::new(generation).unwrap(), now);
        self.db.save_script(&script).unwrap();
        (id, title)
    }

    /// A script written again waits for the user's yes.
    fn offer(&mut self, text: &str) {
        let mut script = self.db.script(self.video).unwrap().unwrap();
        let generation = Generation {
            id: GenerationId::new(),
            output: text.into(),
            ..script.generation().unwrap().clone()
        };
        script.offer(GeneratedScript::new(generation).unwrap());
        self.db.save_script(&script).unwrap();
        self.reload();
    }

    /// What a job that ends does.
    fn reload(&mut self) {
        self.screen
            .update_in(self.cx, |screen, window, cx| screen.runs_moved(window, cx));
        self.cx.run_until_parked();
    }

    /// What **Accept new script** and **Keep current** do.
    fn review(&mut self, accept: bool) {
        self.screen.update_in(self.cx, |screen, window, cx| {
            screen.review(accept, window, cx)
        });
        self.cx.run_until_parked();
    }

    fn click(&mut self, id: &'static str) {
        self.cx.run_until_parked();
        let at = self.cx.debug_bounds(id).expect(id);
        self.cx.simulate_click(at.center(), Modifiers::default());
        self.cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn another_video_leaves_the_edits_with_theirs(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Edited::new(folder.path(), cx);
    let (other, title) = e.other();

    e.open(other);
    e.left("the list");
    e.open(e.video);
    e.holds_edits("the list");

    e.cx.simulate_keystrokes("ctrl-k");
    e.cx.simulate_input(&title);
    e.cx.simulate_keystrokes("enter");
    e.left("Ctrl+K");
    e.open(e.video);
    e.holds_edits("Ctrl+K");

    // What a row of the menu beside the title does: a video, or a channel.
    e.screen.update_in(e.cx, |screen, window, cx| {
        screen.select_project(Some(other), window, cx)
    });
    e.left("the menu beside the title");
    e.open(e.video);
    e.holds_edits("the menu beside the title");
    let channel = e.screen.read_with(e.cx, |screen, _| {
        let mut others = screen.channels.iter().map(|channel| channel.id);
        others.find(|id| Some(*id) != screen.channel)
    });
    e.screen.update_in(e.cx, |screen, window, cx| {
        screen.select_channel(channel.unwrap(), window, cx)
    });
    e.left("another channel");
    e.open(e.video);
    e.holds_edits("another channel");

    // Saved, nothing is kept of them, and they do not come back.
    e.click("save-script");
    assert_eq!(e.stored(), e.typed().trim());
    assert_eq!(e.kept(), None);
    // More typed at once is on the script just saved, not on an earlier.
    e.type_at_start("Já. ");
    assert!(!shows("edits-on-earlier", e.cx));
    e.open(other);
    assert_eq!(e.kept().unwrap().over, e.stored());
    e.open(e.video);
    assert!(e.page().starts_with("Já. "));
    assert!(!shows("edits-on-earlier", e.cx));
    e.click("revert-script");
    e.open(other);
    assert_eq!(e.kept(), None);
    e.open(e.video);
    assert!(!shows("save-script", e.cx));

    // Nor do discarded ones.
    e.type_at_start("Outra. ");
    e.open(other);
    e.open(e.video);
    assert!(e.page().starts_with("Outra. "));
    e.click("revert-script");
    assert_eq!(e.page().trim(), e.stored());
    assert_eq!(e.kept(), None);
    e.open(other);
    e.open(e.video);
    assert_eq!(e.page().trim(), e.stored());
}

#[gpui_kit::test]
fn another_place_or_project_leaves_them_too(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Edited::new(folder.path(), cx);
    for place in [
        GuidePlace::Stage(Stage::Narration),
        GuidePlace::Screen(Destination::Costs),
        GuidePlace::Screen(Destination::Videos),
    ] {
        e.place(place);
        e.place(GuidePlace::Stage(Stage::Script));
        e.open(e.video);
        e.holds_edits(&format!("{place:?}"));
    }
    for tab in [ScriptTab::Music, ScriptTab::Languages, ScriptTab::Script] {
        e.screen.update(e.cx, |screen, cx| {
            screen.page.tab = tab;
            cx.notify();
        });
        e.cx.run_until_parked();
    }
    e.holds_edits("the tabs");

    // Another Bardo project, and the videos of none.
    let bardo = e.screen.read_with(e.cx, |screen, _| screen.bardo.clone());
    let (home, away) = bardo.read_with(e.cx, |bardo, _| {
        let home = bardo.open_project().unwrap().unwrap().id;
        let all = bardo.projects().unwrap();
        (home, all.iter().find(|p| p.id != home).unwrap().id)
    });
    for loose in [false, true] {
        bardo.update(e.cx, |bardo, cx| {
            match loose {
                true => bardo.open_loose_videos().unwrap(),
                false => drop(bardo.switch_project(away).unwrap()),
            }
            cx.notify();
        });
        e.cx.run_until_parked();
        e.place(GuidePlace::Screen(Destination::Videos));
        let open = e.screen.read_with(e.cx, |screen, _| screen.project);
        assert_ne!(open, Some(e.video));
        bardo.update(e.cx, |bardo, cx| {
            bardo.switch_project(home).unwrap();
            cx.notify();
        });
        e.cx.run_until_parked();
        e.place(GuidePlace::Stage(Stage::Script));
        e.open(e.video);
        e.holds_edits("another project");
        assert_eq!(e.stored(), e.saved);
    }

    // The video archived, and back.
    e.db.set_video_archived(e.video, Some(std::time::SystemTime::now()))
        .unwrap();
    e.screen.update_in(e.cx, |screen, window, cx| {
        screen.reload(window, cx);
        assert_ne!(screen.project, Some(e.video));
        screen.show_project(e.video, window, cx);
        screen.unarchive(window, cx);
        screen.show_stage(Stage::Script, window, cx);
    });
    e.holds_edits("unarchived");
}

/// Discarding is one click on what may be days of edits (#955).
#[gpui_kit::test]
fn undo_brings_discarded_edits_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Edited::new(folder.path(), cx);
    let (other, _) = e.other();
    let discarded = |e: &mut Edited<'_>, says: &str| {
        assert_eq!(e.page(), e.stored(), "{says}");
        assert!(!shows("save-script", e.cx), "{says}");
        assert_eq!(e.kept(), None, "{says}");
    };
    e.click("revert-script");
    discarded(&mut e, "just typed");
    // With the keyboard, and nothing pressed in the text first.
    e.cx.simulate_keystrokes("ctrl-z");
    e.cx.run_until_parked();
    e.holds_edits("undone");
    e.screen
        .update_in(e.cx, |screen, _, cx| screen.keep_unsaved(cx));
    assert_eq!(e.kept().map(|kept| kept.text), Some(e.typed()));
    e.cx.simulate_keystrokes("ctrl-y");
    e.cx.run_until_parked();
    assert_eq!(e.page(), e.stored());
    e.cx.simulate_keystrokes("ctrl-z");
    e.cx.run_until_parked();

    // Edits of another day, with no history of their own.
    e.open(other);
    e.open(e.video);
    e.holds_edits("opened again");
    e.click("revert-script");
    discarded(&mut e, "opened again");
    e.cx.simulate_keystrokes("ctrl-z");
    e.cx.run_until_parked();
    e.holds_edits("opened again, undone");

    // On a script replaced since, they come back saying so.
    const NEW: &str = "The storm came first. Nobody had a radio.";
    e.offer(NEW);
    e.review(true);
    assert!(shows("edits-on-earlier", e.cx));
    e.click("revert-script");
    assert_eq!(e.page(), NEW);
    assert!(!shows("edits-on-earlier", e.cx));
    e.cx.simulate_keystrokes("ctrl-z");
    e.cx.run_until_parked();
    e.holds_edits("on an earlier script");
    assert!(shows("edits-on-earlier", e.cx));

    // Redone at once, what is typed next is on the script as saved.
    e.cx.simulate_keystrokes("ctrl-y");
    e.type_at_start("X");
    assert_eq!(e.page(), format!("X{NEW}"));
    assert!(!shows("edits-on-earlier", e.cx));

    // A new version accepted after them leaves them within reach.
    e.click("revert-script");
    e.offer("A third one. It is short.");
    e.review(true);
    assert_eq!(e.page(), e.stored());
    e.type_at_start("");
    e.cx.simulate_keystrokes("ctrl-z ctrl-z");
    e.cx.run_until_parked();
    assert_eq!(e.page(), format!("X{NEW}"));
    assert!(shows("edits-on-earlier", e.cx));

    // Nothing of them crosses to another video, nor comes back in theirs
    // once it was left.
    e.click("revert-script");
    e.open(other);
    let page = e.page();
    e.type_at_start("");
    e.cx.simulate_keystrokes("ctrl-z");
    assert_eq!(e.page(), page);
    e.open(e.video);
    e.type_at_start("");
    e.cx.simulate_keystrokes("ctrl-z");
    assert_eq!(e.page(), e.stored());
}

/// With a note, the script is written again from the one saved: once it
/// has edits, the question about the cost of that goes (#955).
#[gpui_kit::test]
fn the_cost_question_of_a_note_goes_once_the_script_is_edited(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Edited::new(folder.path(), cx);
    e.click("revert-script");
    let ask = |e: &mut Edited<'_>, note: &'static str| {
        e.screen.update_in(e.cx, |screen, window, cx| {
            screen
                .script_note
                .update(cx, |input, cx| input.set_value(note, window, cx));
            screen.script_ask = Some(screen.view.as_ref().unwrap().estimate.clone());
            cx.notify();
        });
        e.cx.run_until_parked();
        assert!(asked(e), "{note}");
    };
    fn asked(e: &mut Edited<'_>) -> bool {
        shows("script-ask", e.cx)
    }
    ask(&mut e, "Shorter.");
    e.type_at_start("Oh. ");
    assert!(!asked(&mut e));
    // Settled, it does not come back with the price of another script.
    e.click("revert-script");
    assert!(!asked(&mut e));
    // Nor is there one left once a new version took the script's place.
    ask(&mut e, "Shorter.");
    e.offer("The storm came first. Nobody had a radio.");
    e.review(true);
    assert!(!asked(&mut e));
    // Without a note the edits do not matter, and the question stays.
    ask(&mut e, "");
    e.type_at_start("Oh. ");
    assert!(asked(&mut e));
}

/// In a narrow window the button is under the checks, and its question over
/// the script: it comes into sight (#955).
#[gpui_kit::test]
fn the_cost_question_comes_into_sight(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Edited::new(folder.path(), cx);
    e.click("revert-script");
    for style in STYLES {
        e.cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        e.cx.simulate_resize(size(kit::fixed(640.), kit::fixed(780.)));
        e.screen.update(e.cx, |screen, cx| {
            screen.script_ask = None;
            let end = screen.page_scroll.max_offset().y;
            screen
                .page_scroll
                .set_offset(gpui_kit::point(gpui_kit::px(0.), -end));
            assert!(f32::from(end) > 300., "{style:?}: {end:?}");
            let estimate = screen.view.as_ref().unwrap().estimate.clone();
            screen.ask_script_cost(estimate);
            cx.notify();
        });
        e.cx.run_until_parked();
        e.screen.update(e.cx, |_, cx| cx.notify());
        e.cx.run_until_parked();
        let ask = e.cx.debug_bounds("script-ask").unwrap();
        let view = e
            .screen
            .read_with(e.cx, |screen, _| screen.page_scroll.bounds());
        assert!(
            ask.top() >= view.top() && ask.bottom() <= view.bottom(),
            "{style:?}: {ask:?} in {view:?}"
        );
    }
}

/// A new version over the script pushes part of it below the window's edge:
/// the page follows the caret there (#955).
#[gpui_kit::test]
fn the_page_follows_the_caret_under_a_new_version(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Edited::new(folder.path(), cx);
    e.offer(&"The storm came first. Nobody had a radio. ".repeat(40));
    // Longer than its sheet.
    e.type_at_start(&"The storm came first. ".repeat(30));
    let place = |e: &mut Edited<'_>, end: bool| {
        e.screen.update_in(e.cx, |screen, window, cx| {
            screen
                .page_scroll
                .set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)));
            screen.editor.update(cx, |sheet, cx| {
                sheet.focus(window, cx);
                let at = if end { sheet.value().len() } else { 0 };
                sheet.set_selected_range(at..at, cx);
            });
        });
        e.cx.run_until_parked();
    };
    let caret = |e: &mut Edited<'_>| {
        // The text scrolls in its sheet, then the page, each a frame later.
        for _ in 0..3 {
            e.screen.update(e.cx, |_, cx| cx.notify());
            e.cx.run_until_parked();
        }
        e.screen.read_with(e.cx, |screen, cx| {
            let sheet = screen.editor.read(cx);
            let line = sheet.range_to_bounds(&(sheet.cursor()..sheet.cursor()));
            // One with no place in the text as drawn is out of sight.
            let (line, view) = (line.unwrap_or_default(), screen.page_scroll.bounds());
            let offset = screen.page_scroll.offset().y;
            (
                line.top() >= view.top() && line.bottom() <= view.bottom(),
                offset,
            )
        })
    };
    for style in STYLES {
        e.cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for (width, height) in [(1260., 780.), (640., 780.)] {
            let at = format!("{style:?} at {width}");
            e.cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
            place(&mut e, false);
            place(&mut e, true);
            for letter in ["M", "a", "i", "s"] {
                e.cx.simulate_input(letter);
                assert!(caret(&mut e).0, "{at}");
            }
            // Scrolled away by hand, the next letter comes back to it.
            e.screen.update(e.cx, |screen, cx| {
                screen
                    .page_scroll
                    .set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)));
                cx.notify();
            });
            e.cx.run_until_parked();
            assert!(!caret(&mut e).0, "{at}: the new version is over it");
            e.cx.simulate_input(".");
            let (seen, offset) = caret(&mut e);
            assert!(seen, "{at}");
            // In sight, the page stays where it is.
            e.cx.simulate_keystrokes("left");
            assert_eq!(caret(&mut e), (true, offset), "{at}");
            // Scrolled away in its sheet too: the first letter, a line
            // taken out and an undo each come back to it.
            for keys in ["x", "backspace", "enter", "ctrl-z"] {
                e.screen.update(e.cx, |screen, cx| {
                    let zero = gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.));
                    screen.page_scroll.set_offset(zero);
                    screen
                        .editor
                        .update(cx, |sheet, cx| sheet.set_scroll_offset(zero, cx));
                    cx.notify();
                });
                e.cx.run_until_parked();
                match keys {
                    "x" => e.cx.simulate_input(keys),
                    _ => e.cx.simulate_keystrokes(keys),
                }
                assert!(caret(&mut e).0, "{at}: {keys}");
            }
            // Nor does it move for all of it selected, or for a save.
            let top = |e: &mut Edited<'_>| {
                e.screen.update(e.cx, |screen, cx| {
                    screen
                        .page_scroll
                        .set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)));
                    cx.notify();
                });
                e.cx.run_until_parked();
            };
            top(&mut e);
            e.cx.simulate_keystrokes("ctrl-a");
            assert_eq!(caret(&mut e).1, gpui_kit::px(0.), "{at}");
            e.click("save-script");
            assert_eq!(caret(&mut e).1, gpui_kit::px(0.), "{at}");
        }
    }
}

#[gpui_kit::test]
fn a_script_that_changes_under_them_says_so(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Edited::new(folder.path(), cx);
    // A job of the video ends.
    e.reload();
    e.holds_edits("a job ended");

    const NEW: &str = "The storm came first. Nobody had a radio.";
    e.offer(NEW);
    assert!(e.screen.read_with(e.cx, |screen, _| {
        screen
            .view
            .as_ref()
            .unwrap()
            .script
            .as_ref()
            .unwrap()
            .pending()
            .is_some()
    }));
    e.holds_edits("a new version waits");
    e.review(false);
    e.holds_edits("Keep current");
    assert!(!shows("edits-on-earlier", e.cx));

    e.offer(NEW);
    e.review(true);
    assert_eq!(e.stored(), NEW);
    e.holds_edits("Accept new script");
    assert!(shows("edits-on-earlier", e.cx));
    assert!(!shows("script-as-saved", e.cx));
    e.click("compare-script");
    assert!(shows("script-as-saved", e.cx));

    // It is said again when the video opens again, in every style and
    // window, with the text still on screen.
    let (other, _) = e.other();
    e.open(other);
    assert!(!shows("edits-on-earlier", e.cx));
    e.open(e.video);
    e.holds_edits("back on it");
    for style in STYLES {
        e.cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for width in [1600., 1280., 640.] {
            e.cx.simulate_resize(size(kit::fixed(width), kit::fixed(780.)));
            assert!(shows("edits-on-earlier", e.cx), "{style:?} at {width}");
            let said = e.cx.debug_bounds("edits-on-earlier").unwrap();
            let button = e.cx.debug_bounds("compare-script").unwrap();
            let sheet = e.cx.debug_bounds("script-sheet").unwrap();
            assert!(button.right() <= said.right(), "{style:?} at {width}");
            assert!(said.bottom() <= sheet.top(), "{style:?} at {width}");
            assert!(sheet.top() < kit::fixed(500.), "{style:?} at {width}");
        }
    }

    // Discarded, the new one is on the page.
    e.screen
        .update_in(e.cx, |screen, window, cx| screen.revert(window, cx));
    assert_eq!(e.page(), NEW);
    assert!(!shows("edits-on-earlier", e.cx));

    // A script changed while the video was closed.
    e.type_at_start(TYPED);
    e.open(other);
    let mut script = e.db.script(e.video).unwrap().unwrap();
    let text = bardo_app::bardo_domain::ScriptText::new("Brought in.").unwrap();
    script.edit(text, std::time::SystemTime::now());
    e.db.save_script(&script).unwrap();
    e.open(e.video);
    assert_eq!(e.page(), format!("{TYPED}{NEW}"));
    assert!(shows("edits-on-earlier", e.cx));
    e.screen
        .update_in(e.cx, |screen, window, cx| screen.save(window, cx));
    assert_eq!(e.stored(), format!("{TYPED}{NEW}"));
    assert!(!shows("edits-on-earlier", e.cx));
}

#[gpui_kit::test]
fn closing_bardo_keeps_them(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let Edited {
        shell,
        screen,
        video,
        saved,
        db,
        cx,
    } = Edited::new(folder.path(), cx);
    let kept = || kept_of(&db, video, TypedText::Script);
    let typed = format!("{TYPED}{saved}");
    assert_eq!(kept(), None, "not before its time");
    // The window goes: by its button or Alt+F4, nothing else is told.
    drop((shell, screen));
    cx.update(|window, _| window.remove_window());
    cx.run_until_parked();
    let after = kept().expect("kept as the window closed");
    assert_eq!((after.text, after.over), (typed, saved));
}

#[gpui_kit::test]
fn they_are_there_when_bardo_opens_again_and_after_a_quit(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Edited::new(folder.path(), cx);
    // Kept on its own a while after it is typed.
    e.screen.update_in(e.cx, |screen, window, cx| {
        std::thread::sleep(super::unsaved::KEEP_AFTER);
        screen.poll(window, cx);
        assert!(!screen.unsaved.is_due());
    });
    assert_eq!(e.kept().map(|kept| kept.text), Some(e.typed()));
    // Another screen over the same data, as at the next start.
    let bardo = e.screen.read_with(e.cx, |screen, _| screen.bardo.clone());
    let video = e.video;
    let first = e.screen.clone();
    e.screen = e.cx.update(|window, cx| {
        gpui_kit::AppContext::new(cx, |cx| {
            let mut screen = ProjectsScreen::new(bardo, window, cx);
            screen.show_project(video, window, cx);
            screen
        })
    });
    let typed = e.typed();
    assert_eq!(e.page(), typed);
    e.screen.read_with(e.cx, |screen, cx| {
        assert!(screen.script_unsaved(cx));
        assert!(!screen.edits_on_earlier(cx));
    });

    // More typed, and Bardo closes by itself, as for an update.
    first.update_in(e.cx, |screen, window, cx| {
        screen
            .editor
            .update(cx, |sheet, cx| sheet.set_value("Mais.", window, cx));
    });
    e.cx.quit();
    assert!(e.kept().unwrap().text.starts_with("Mais."));
}

#[gpui_kit::test]
fn typing_is_kept_on_its_own_after_a_while(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let e = Edited::new(folder.path(), cx);
    e.screen.update_in(e.cx, |screen, window, cx| {
        std::thread::sleep(super::unsaved::KEEP_AFTER);
        assert!(screen.unsaved.is_due());
        screen.poll(window, cx);
        assert!(!screen.unsaved.is_due());
    });
    assert_eq!(e.kept().map(|kept| kept.text), Some(e.typed()));
}

#[gpui_kit::test]
fn the_note_and_the_music_prompt_stay_with_their_video(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Edited::new(folder.path(), cx);
    let script = e.db.script(e.video).unwrap().unwrap();
    let generation = Generation {
        id: GenerationId::new(),
        output: "Slow strings.".into(),
        ..script.generation().unwrap().clone()
    };
    let prompt = MusicPrompt::generated(generation, std::time::SystemTime::now()).unwrap();
    e.db.save_music_prompt(&prompt).unwrap();
    e.reload();
    let fill = |e: &mut Edited<'_>, note: &'static str, music: &'static str| {
        e.screen.update_in(e.cx, |screen, window, cx| {
            screen
                .script_note
                .update(cx, |input, cx| input.set_value(note, window, cx));
            screen
                .music_editor
                .update(cx, |input, cx| input.set_value(music, window, cx));
        });
    };
    let held = |e: &mut Edited<'_>| {
        e.screen.read_with(e.cx, |screen, cx| {
            (
                screen.script_note.read(cx).value().to_string(),
                screen.music_editor.read(cx).value().to_string(),
            )
        })
    };
    let (other, _) = e.other();
    fill(&mut e, "Shorter.", "Slow strings, then drums.");
    e.open(other);
    // That one has no music prompt, and shows no field for it.
    assert_eq!(held(&mut e).0, "");
    e.open(e.video);
    let both = (
        "Shorter.".to_owned(),
        "Slow strings, then drums.".to_owned(),
    );
    assert_eq!(held(&mut e), both);
    // The prompt says so on its tab, and nothing is written or composed
    // from the one saved while the page shows another.
    let press = |e: &mut Edited<'_>| {
        e.screen.update_in(e.cx, |screen, window, cx| {
            screen.page.tab = ScriptTab::Music;
            (screen.music_error, screen.track_error) = (None, None);
            screen.generate_music(BudgetConsent::Ask, window, cx);
            screen.generate_track(Provider::ElevenLabs, BudgetConsent::Ask, window, cx);
            cx.notify();
        });
        e.cx.run_until_parked();
        // This Bardo has no key: what is asked for is refused.
        e.screen.read_with(e.cx, |screen, _| {
            (screen.music_error.is_some(), screen.track_error.is_some())
        })
    };
    assert_eq!(press(&mut e), (false, false));
    assert!(shows("music-unsaved", e.cx));
    // Emptied and put back as saved, nothing of them returns.
    fill(&mut e, "", "Slow strings.");
    e.open(other);
    e.open(e.video);
    assert_eq!(held(&mut e), (String::new(), "Slow strings.".to_owned()));
    assert_eq!(press(&mut e), (true, true));
    assert!(!shows("music-unsaved", e.cx));
    // *Save* and *Discard changes* have something to do once it changed, and
    // nothing again after (#1019).
    let click = |e: &mut Edited<'_>, button: &'static str| {
        let at =
            e.cx.debug_bounds(button)
                .unwrap_or_else(|| panic!("no {button}"));
        e.cx.simulate_click(at.center(), Modifiers::none());
        e.cx.run_until_parked();
        e.screen
            .read_with(e.cx, |screen, _| screen.music_notice.is_some())
    };
    let save = "save-music-prompt";
    assert!(!click(&mut e, save), "nothing to save");
    fill(&mut e, "", "Slow strings, then bells.");
    e.cx.run_until_parked();
    assert!(click(&mut e, save));
    // The keyboard is back in the prompt, not on to the paid button.
    let in_prompt = |e: &mut Edited<'_>| {
        e.screen.update_in(e.cx, |screen, window, cx| {
            let prompt = screen.music_editor.focus_handle(cx);
            let there = prompt.is_focused(window);
            window.blur(cx);
            there
        })
    };
    assert!(in_prompt(&mut e), "after Save");
    e.screen.update(e.cx, |screen, _| {
        screen.music_notice = Some(Text::MusicPromptCopied)
    });
    // It would take the notice away.
    assert!(click(&mut e, "revert-music-prompt"), "nothing to discard");
    fill(&mut e, "", "Slow strings.");
    e.cx.run_until_parked();
    assert!(!click(&mut e, "revert-music-prompt"));
    assert!(in_prompt(&mut e), "after Discard changes");
    assert_eq!(held(&mut e).1, "Slow strings, then bells.");
    fill(&mut e, "", "Slow strings.");
    e.cx.run_until_parked();
    assert!(click(&mut e, save));
    // While it is written again, nothing can be typed that it would replace.
    for (running, typed) in [(true, "Slow strings."), (false, "Oh. Slow strings.")] {
        e.screen.update_in(e.cx, |screen, window, cx| {
            let owner = screen.bardo.read(cx).profile().id;
            let job = Job::new(owner, JobKind::MusicPrompt, "{}");
            screen.music.as_mut().unwrap().job = running.then_some(job);
            screen.music_editor.update(cx, |input, cx| {
                input.focus(window, cx);
                input.set_selected_range(0..0, cx);
            });
            cx.notify();
        });
        e.cx.run_until_parked();
        e.cx.simulate_input("Oh. ");
        assert_eq!(held(&mut e).1, typed, "running: {running}");
    }
}

/// A disk that is full for a while loses nothing.
#[gpui_kit::test]
fn what_cannot_be_kept_waits_and_is_said(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Edited::new(folder.path(), cx);
    let (other, _) = e.other();
    let raw = rusqlite::Connection::open(folder.path().join("bardo.db")).unwrap();
    raw.execute_batch(
        "CREATE TRIGGER full BEFORE INSERT ON unsaved_text
         BEGIN SELECT RAISE(ABORT, 'full'); END;",
    )
    .unwrap();
    let error = |e: &mut Edited<'_>| e.screen.read_with(e.cx, |screen, _| screen.error);
    e.open(other);
    assert_eq!(error(&mut e), Some(Text::UnsavedNotKept));
    assert_eq!(e.kept(), None);
    e.open(e.video);
    e.holds_edits("not kept");
    e.open(other);
    raw.execute_batch("DROP TRIGGER full").unwrap();
    e.screen.update(e.cx, |screen, cx| screen.keep_unsaved(cx));
    assert_eq!(error(&mut e), None);
    e.left("kept late");
    e.open(e.video);
    e.holds_edits("kept late");
}
