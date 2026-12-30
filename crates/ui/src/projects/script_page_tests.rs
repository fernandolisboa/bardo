//! The script as a page (issue #903): what is shown never changes what is
//! stored, the notes and their marks lead to one another, and the text
//! comes first in every window.

use bardo_app::bardo_domain::{ScenesForm, ScriptFieldError, TourId, TypedText, VideoProjectId};
use bardo_app::{Control, GuidePlace, ShowcasePlace, StageState, TourAnchor};
use bardo_storage::Database;
use gpui_kit::{Entity, Focusable as _, Modifiers, TestAppContext, VisualTestContext, size};

use super::publish_tests::{STYLES, on_stage, shows};
use super::script_page::{Checked, ScriptTab};
use super::unsaved_tests::kept_of;
use super::{ProjectsScreen, Stage};
use crate::guide::GuideEvent;
use crate::{kit, layout};

fn stored(screen: &Entity<ProjectsScreen>, cx: &mut VisualTestContext) -> String {
    screen.read_with(cx, |screen, cx| {
        let view = screen.bardo.read(cx).script(screen.project.unwrap());
        view.unwrap().script.unwrap().text().as_str().to_owned()
    })
}

fn shown(screen: &Entity<ProjectsScreen>, cx: &mut VisualTestContext) -> String {
    screen.read_with(cx, |screen, cx| screen.editor.read(cx).value().to_string())
}

/// Puts the caret, or what is selected, in the text, with the keyboard.
fn select(
    screen: &Entity<ProjectsScreen>,
    range: std::ops::Range<usize>,
    cx: &mut VisualTestContext,
) {
    screen.update_in(cx, |screen, window, cx| {
        screen.editor.update(cx, |sheet, cx| {
            sheet.focus(window, cx);
            sheet.set_selected_range(range, cx);
        })
    });
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_script_is_edited_on_the_page_and_stored_as_it_was_written(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Script, cx);
    cx.run_until_parked();
    let before = stored(&screen, cx);
    let page = shown(&screen, cx);
    // A line to a sentence, and nothing to save.
    assert!(
        page.lines().filter(|line| !line.is_empty()).count() > 3,
        "{page}"
    );
    assert_ne!(page, before);
    screen.read_with(cx, |screen, cx| assert!(!screen.script_unsaved(cx)));
    assert!(!shows("save-script", cx));
    screen.update_in(cx, |screen, window, cx| screen.save(window, cx));
    assert_eq!(stored(&screen, cx), before);
    screen.read_with(cx, |screen, _| {
        let view = screen.view.as_ref().unwrap();
        assert!(!view.script.as_ref().unwrap().is_edited());
    });

    // Two sentences typed at the end of the first line.
    let line = page.find('\n').unwrap();
    select(&screen, line..line, cx);
    cx.simulate_input("Água fria. É só isso. ");
    assert!(shows("save-script", cx));
    screen.update_in(cx, |screen, window, cx| screen.save(window, cx));
    cx.run_until_parked();
    let first = &page[..line];
    let after = stored(&screen, cx);
    assert_eq!(
        after,
        before.replacen(first, &format!("{first}Água fria. É só isso. "), 1)
    );
    // Each has its line now, and the caret is where it was typed.
    let lined = shown(&screen, cx);
    assert!(lined.contains("\nÁgua fria. \nÉ só isso. \n"), "{lined}");
    screen.read_with(cx, |screen, cx| {
        assert!(!screen.script_unsaved(cx));
        let caret = screen.editor.read(cx).cursor();
        assert!(lined[..caret].trim_end().ends_with("É só isso."), "{caret}");
    });
    // The history is still there: two steps back, and one forward.
    select(&screen, line..line, cx);
    cx.simulate_keystrokes("ctrl-z ctrl-z");
    assert_eq!(shown(&screen, cx), page);
    screen.read_with(cx, |screen, cx| assert!(screen.script_unsaved(cx)));
    // A period made a comma joins two sentences, with no break of the page.
    let line = page.find(". \n").unwrap();
    select(&screen, line..line + 1, cx);
    cx.simulate_input(",");
    let typed =
        |cx: &mut VisualTestContext| screen.read_with(cx, |screen, cx| screen.typed_script(cx));
    assert_eq!(typed(cx), before.replacen('.', ",", 1));
    // What is copied is the script, and a break typed in it stays.
    cx.simulate_keystrokes("ctrl-a ctrl-c");
    cx.run_until_parked();
    let copied = cx.read_from_clipboard().and_then(|item| item.text());
    assert_eq!(copied, Some(before.replacen('.', ",", 1)));
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(typed(cx), before);
    select(&screen, line..line, cx);
    cx.simulate_keystrokes("enter");
    assert_eq!(typed(cx), before.replacen('.', "\n.", 1));
    // Discarding goes back to what is stored.
    screen.update_in(cx, |screen, window, cx| screen.revert(window, cx));
    assert_eq!(shown(&screen, cx), lined);
}

#[gpui_kit::test]
fn a_note_and_its_mark_lead_to_one_another(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Script, cx);
    cx.run_until_parked();
    let page = shown(&screen, cx);
    let places = screen.read_with(cx, |screen, _| screen.placed_notes());
    assert!(places.len() >= 3, "the showcase has notes of two checks");
    assert!(places.iter().any(|(key, _)| key.0 == Checked::Dossier));
    assert!(places.iter().any(|(key, _)| key.0 == Checked::Script));
    let (key, place) = places
        .iter()
        .rev()
        .find_map(|(key, place)| Some((*key, place.clone()?)))
        .unwrap();
    // The marks are in the text.
    let marks = screen.read_with(cx, |screen, cx| screen.marked(cx));
    assert!(marks.contains(&place));

    // A press on the note goes to its words.
    let well: &'static str = format!("note-{:?}-{}", key.0, key.1).leak();
    assert!(shows(well, cx));
    let at = cx.debug_bounds(well).unwrap();
    cx.simulate_click(at.center(), Modifiers::default());
    screen.update_in(cx, |screen, window, cx| {
        let sheet = screen.editor.read(cx);
        assert_eq!(sheet.selected_range(), place);
        assert!(sheet.focus_handle(cx).is_focused(window));
        assert_eq!(screen.note_at(), Some(key));
    });

    // The caret in another mark goes to its note, and out of them to none.
    let first = place.clone();
    let (other, there) = places
        .iter()
        .filter_map(|(other, place)| Some((*other, place.clone()?)))
        .find(|(_, place)| *place != first)
        .unwrap();
    select(&screen, there.start + 1..there.start + 1, cx);
    screen.read_with(cx, |screen, _| assert_eq!(screen.note_at(), Some(other)));

    // All of it selected is at no note, and leaves the one shown.
    cx.simulate_keystrokes("ctrl-a");
    cx.run_until_parked();
    screen.read_with(cx, |screen, _| assert_eq!(screen.note_at(), Some(other)));

    // Changed words are gone from the text, and coming back they are found.
    let changed = page.replacen(&page[place.clone()], "Another thing.", 1);
    screen.update_in(cx, |screen, window, cx| {
        screen
            .editor
            .update(cx, |sheet, cx| sheet.replace_all(changed, window, cx));
    });
    cx.run_until_parked();
    let now = screen.read_with(cx, |screen, _| screen.placed_notes());
    assert!(now.contains(&(key, None)), "{now:?}");
    cx.simulate_keystrokes("ctrl-z");
    cx.run_until_parked();
    let back = screen.read_with(cx, |screen, _| screen.placed_notes());
    assert_eq!(back, places);
}

#[gpui_kit::test]
fn the_text_comes_first_and_the_checks_beside_or_under_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    // In the shell, which says how much room there is.
    let bardo = crate::headless::showcase(folder.path());
    let (shell, cx) = crate::attention_tests::shell_over(bardo, cx);
    shell.update_in(cx, |shell, window, cx| {
        let script = ShowcasePlace::Place(GuidePlace::Stage(Stage::Script));
        shell.show_place(script, window, cx);
    });
    let screen = shell.read_with(cx, |shell, _| shell.videos().clone());
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for (width, height) in [(1600., 900.), (1280., 780.), (640., 600.)] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
            assert!(shows("script-sheet", cx), "{style:?} at {width}");
            let sheet = cx.debug_bounds("script-sheet").unwrap();
            let facts = cx.debug_bounds("script-facts").unwrap();
            assert!(
                sheet.top() < kit::fixed(height / 2.),
                "{style:?} at {width}: {sheet:?}"
            );
            assert!(
                sheet.size.height > kit::fixed(180.),
                "{style:?} at {width}: {sheet:?}"
            );
            assert!(facts.top() >= sheet.bottom(), "{style:?} at {width}");
            let under = cx.debug_bounds("inspector-under");
            assert_eq!(under.is_some(), width < 700., "{style:?} at {width}");
            if let Some(under) = under {
                assert!(under.top() >= facts.bottom(), "{style:?} at {width}");
            } else {
                assert!(
                    facts.bottom() <= kit::fixed(height),
                    "{style:?} at {width}: {facts:?}"
                );
            }
        }
    }
    // In the narrow window the note comes to the text, not the other way.
    let mark = screen.read_with(cx, |screen, _| {
        screen
            .placed_notes()
            .into_iter()
            .find_map(|(_, place)| place)
            .unwrap()
    });
    assert!(!shows("note-at", cx));
    select(&screen, mark.start + 1..mark.start + 1, cx);
    assert!(shows("note-at", cx));
    let note = cx.debug_bounds("note-at").unwrap();
    assert!(note.top() < kit::fixed(600.), "{note:?}");
}

#[gpui_kit::test]
fn undoing_past_a_save_leaves_the_marks_on_their_sentences(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Script, cx);
    cx.run_until_parked();
    let drawn = |cx: &mut VisualTestContext| screen.read_with(cx, |screen, cx| screen.marked(cx));
    let before = drawn(cx);
    assert!(!before.is_empty());
    let line = shown(&screen, cx).find('\n').unwrap();
    select(&screen, line..line, cx);
    cx.simulate_input("One more. And another. ");
    screen.update_in(cx, |screen, window, cx| screen.save(window, cx));
    cx.run_until_parked();
    for keys in ["ctrl-z", "ctrl-y", "ctrl-z", "ctrl-z"] {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        let whole = shown(&screen, cx).len();
        for range in drawn(cx) {
            assert!(range.len() < whole / 2, "{keys}: {range:?} of {whole}");
        }
    }
    assert_eq!(drawn(cx), before);
}

#[gpui_kit::test]
fn tab_leaves_the_text(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, cx) = on_stage(folder.path(), Stage::Script, cx);
    let page = shown(&screen, cx);
    for keys in ["tab", "shift-tab"] {
        select(&screen, 3..3, cx);
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
        screen.update_in(cx, |screen, window, cx| {
            assert!(!screen.editor.focus_handle(cx).is_focused(window), "{keys}");
        });
        assert_eq!(shown(&screen, cx), page, "{keys}");
    }
}

#[gpui_kit::test]
fn a_tour_opens_the_tab_of_what_it_lights(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let bardo = crate::headless::showcase(folder.path());
    let (shell, cx) = crate::attention_tests::shell_over(bardo, cx);
    cx.simulate_resize(size(kit::fixed(1400.), kit::fixed(780.)));
    shell.update_in(cx, |shell, window, cx| {
        let script = ShowcasePlace::Place(GuidePlace::Stage(Stage::Script));
        shell.show_place(script, window, cx);
        shell.guide_event(GuideEvent::Start(TourId::Script), window, cx);
    });
    let mut lit = Vec::new();
    for _ in 0..8 {
        cx.run_until_parked();
        let (anchor, tab) = shell.read_with(cx, |shell, cx| {
            let screen = shell.videos().read(cx);
            (screen.bardo.read(cx).lit_anchor(), screen.page.tab)
        });
        let Some(anchor) = anchor else { break };
        match anchor {
            TourAnchor::Control(Control::MusicPrompt) => {
                assert_eq!(tab, ScriptTab::Music);
                assert!(cx.debug_bounds("music-card").is_some());
            }
            TourAnchor::Control(Control::ScriptVersions) => assert_eq!(tab, ScriptTab::Languages),
            _ => assert_eq!(tab, ScriptTab::Script, "{anchor:?}"),
        }
        lit.push(anchor);
        shell.update_in(cx, |shell, window, cx| {
            shell.guide_event(GuideEvent::Next, window, cx)
        });
    }
    assert!(
        lit.contains(&TourAnchor::Control(Control::MusicPrompt)),
        "{lit:?}"
    );
    assert!(
        lit.contains(&TourAnchor::Control(Control::ScriptVersions)),
        "{lit:?}"
    );
}

/// The Script stage of a video with no script, in the shell; no key is
/// saved.
fn on_no_script<'a>(
    folder: &std::path::Path,
    cx: &'a mut TestAppContext,
) -> (
    Entity<ProjectsScreen>,
    VideoProjectId,
    &'a mut VisualTestContext,
) {
    let bardo = crate::headless::showcase(folder);
    let video = bardo
        .channels()
        .unwrap()
        .into_iter()
        .flat_map(|channel| bardo.video_projects(channel.id).unwrap())
        .find(|video| {
            !video.is_ad()
                && !video.is_highlight()
                && bardo.script(video.id).unwrap().script.is_none()
        })
        .unwrap()
        .id;
    let (shell, cx) = crate::attention_tests::shell_over(bardo, cx);
    cx.simulate_resize(size(kit::fixed(1400.), kit::fixed(900.)));
    shell.update_in(cx, |shell, window, cx| {
        let script = ShowcasePlace::Place(GuidePlace::Stage(Stage::Script));
        shell.show_place(script, window, cx);
    });
    let screen = shell.read_with(cx, |shell, _| shell.videos().clone());
    open(&screen, video, cx);
    (screen, video, cx)
}

fn open(screen: &Entity<ProjectsScreen>, video: VideoProjectId, cx: &mut VisualTestContext) {
    screen.update_in(cx, |screen, window, cx| {
        screen.show_project(video, window, cx);
        screen.show_stage(Stage::Script, window, cx);
    });
    cx.run_until_parked();
}

fn click(id: &'static str, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let at = cx.debug_bounds(id).expect(id);
    cx.simulate_click(at.center(), Modifiers::default());
    cx.run_until_parked();
}

#[gpui_kit::test]
fn a_script_of_your_own_is_typed_saved_and_narrated_with_no_key(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, video, cx) = on_no_script(folder.path(), cx);
    let narration = |cx: &mut VisualTestContext| {
        screen.read_with(cx, |screen, _| {
            let stages = screen.stages().unwrap();
            let of = stages.iter().find(|of| of.stage == Stage::Narration);
            of.unwrap().state
        })
    };
    assert!(shows("empty-state", cx));
    assert_eq!(narration(cx), StageState::Locked);

    click("write-own-script", cx);
    assert!(shows("script-sheet", cx));
    assert!(!shows("empty-state", cx));
    screen.update_in(cx, |screen, window, cx| {
        assert!(screen.editor.focus_handle(cx).is_focused(window));
        assert!(!screen.script_unsaved(cx));
    });
    // Nothing to save is said, and nothing is made.
    click("save-script", cx);
    screen.read_with(cx, |screen, cx| {
        assert_eq!(screen.field_error, Some(ScriptFieldError::TextRequired));
        let view = screen.bardo.read(cx).script(video).unwrap();
        assert_eq!(view.script, None);
    });
    // Once there is text it is no longer said, and Save stays where it was.
    let save = cx.debug_bounds("save-script").unwrap();
    cx.simulate_input("A");
    screen.read_with(cx, |screen, _| assert_eq!(screen.field_error, None));
    assert!(shows("revert-script", cx));
    assert_eq!(cx.debug_bounds("save-script").unwrap(), save);
    cx.simulate_keystrokes("backspace");
    // Back goes to the two ways, and typing starts over from there.
    click("leave-own-script", cx);
    assert!(shows("empty-state", cx));
    screen.read_with(cx, |screen, _| assert_eq!(screen.field_error, None));
    click("write-own-script", cx);
    cx.simulate_input("The lamp went out. Nobody saw it.");
    assert!(shows("script-unsaved", cx) && shows("revert-script", cx));
    assert!(!shows("leave-own-script", cx));
    assert_eq!(narration(cx), StageState::Locked);

    click("save-script", cx);
    assert_eq!(stored(&screen, cx), "The lamp went out. Nobody saw it.");
    assert_ne!(narration(cx), StageState::Locked);
    assert!(shows("script-own", cx));
    screen.read_with(cx, |screen, _| {
        let view = screen.view.as_ref().unwrap();
        let script = view.script.as_ref().unwrap();
        assert!(script.generation().is_none() && !script.is_edited());
        assert!(!screen.page.writing);
    });
    assert!(!shows("save-script", cx));
}

#[gpui_kit::test]
fn a_script_being_written_by_hand_is_kept_with_its_video(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (screen, video, cx) = on_no_script(folder.path(), cx);
    let db = Database::open(&folder.path().join("bardo.db")).unwrap();
    let kept = || kept_of(&db, video, TypedText::Script).map(|kept| kept.text);
    let other = screen.read_with(cx, |screen, _| {
        let mut others = screen.projects.iter().map(|video| video.id);
        others.find(|id| *id != video).unwrap()
    });
    // Opened and left empty, it is as it was.
    click("write-own-script", cx);
    open(&screen, other, cx);
    open(&screen, video, cx);
    assert!(shows("empty-state", cx));
    assert_eq!(kept(), None);

    click("write-own-script", cx);
    cx.simulate_input("Half a story");
    open(&screen, other, cx);
    assert_eq!(kept().as_deref(), Some("Half a story"));
    open(&screen, video, cx);
    assert_eq!(shown(&screen, cx), "Half a story");
    assert!(shows("script-unsaved", cx));

    // Discarded, the page is empty and undo brings the words back.
    click("revert-script", cx);
    assert_eq!(shown(&screen, cx), "");
    assert!(shows("leave-own-script", cx));
    assert_eq!(kept(), None);
    cx.simulate_keystrokes("ctrl-z");
    assert_eq!(shown(&screen, cx), "Half a story");
    screen.update_in(cx, |screen, _, cx| screen.keep_unsaved(cx));
    assert_eq!(kept().as_deref(), Some("Half a story"));

    // One written meanwhile, as a run ahead does, takes nothing away.
    let bardo = screen.read_with(cx, |screen, _| screen.bardo.clone());
    bardo.read_with(cx, |bardo, _| {
        bardo.save_script_text(video, "Another one.").unwrap();
    });
    screen.update_in(cx, |screen, window, cx| screen.runs_moved(window, cx));
    assert_eq!(shown(&screen, cx), "Half a story");
    assert!(shows("edits-on-earlier", cx));
    click("revert-script", cx);
    assert_eq!(shown(&screen, cx), "Another one.");
}

#[gpui_kit::test]
fn the_two_ways_to_a_script_and_its_empty_page_fit_every_window(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (_, _, cx) = on_no_script(folder.path(), cx);
    for style in STYLES {
        cx.update(|_, cx| layout::show(style, ScenesForm::Table, cx));
        for (width, height) in [(1600., 900.), (1280., 780.), (640., 600.)] {
            cx.simulate_resize(size(kit::fixed(width), kit::fixed(height)));
            let inside = |id: &'static str, cx: &mut VisualTestContext| {
                assert!(shows(id, cx), "{id}: {style:?} at {width}");
                let at = cx.debug_bounds(id).unwrap();
                assert!(
                    at.left() >= kit::fixed(0.) && at.right() <= kit::fixed(width),
                    "{id}: {style:?} at {width}: {at:?}"
                );
            };
            inside("write-own-script", cx);
            click("write-own-script", cx);
            for id in ["script-sheet", "save-script", "leave-own-script"] {
                inside(id, cx);
            }
            click("leave-own-script", cx);
        }
    }
}
