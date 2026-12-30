//! How someone appears in a video (issue #1011): an instruction typed in
//! the video's settings stays with that video.

use super::*;

const STAGE: Stage = Stage::Scenes;

#[gpui_kit::test]
fn how_someone_appears_stays_with_its_video(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, STAGE);
    let who = (e.screen).read_with(e.cx, |screen, _| screen.who_appears.clone());
    let items = who.update_in(e.cx, |who, window, cx| who.pick_for_tests(2, window, cx));
    e.cx.run_until_parked();
    let fields = [items[0], items[1]].map(TypedText::Appears);
    for field in fields {
        e.put(field, TYPED);
    }
    let typed = fields.map(|field| e.holds(field));
    assert!(e.unsaved_at(STAGE));
    // Its field is in the settings: *Show* opens them.
    assert_eq!(e.notices(STAGE).len(), 2);
    e.show(fields[0]);
    assert_eq!(e.notices(STAGE), Vec::<String>::new());

    let other = e.other();
    e.video(other, STAGE);
    assert!(!e.unsaved_at(STAGE));
    who.read_with(e.cx, |who, cx| assert!(!who.dirty(cx)));
    e.video(e.video, STAGE);
    assert_eq!(fields.map(|field| e.holds(field)), typed, "a video");
    e.another_bardo_project();
    e.video(e.video, STAGE);
    assert_eq!(fields.map(|field| e.holds(field)), typed, "a project");
    let first = e.screen.clone();
    e.reopened(STAGE);
    assert_eq!(fields.map(|field| e.holds(field)), typed, "a restart");
    e.screen = first;

    // Taken off the video there, what was typed for one goes; the other's
    // is saved with the choice.
    who.update_in(e.cx, |who, window, cx| {
        who.remove_for_tests(items[0], window, cx)
    });
    e.cx.run_until_parked();
    assert_eq!(e.notices(STAGE), Vec::<String>::new());
    assert!(!e.unsaved_at(STAGE));
    e.video(other, STAGE);
    for field in fields {
        assert_eq!(e.kept(field), None);
    }
}

/// Gone from the video some other way, the words are left over.
#[gpui_kit::test]
fn words_of_someone_who_left_are_left_over(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, STAGE);
    let who = (e.screen).read_with(e.cx, |screen, _| screen.who_appears.clone());
    let items = who.update_in(e.cx, |who, window, cx| who.pick_for_tests(1, window, cx));
    e.cx.run_until_parked();
    let field = TypedText::Appears(items[0]);
    e.put(field, TYPED);
    let other = e.other();
    e.video(other, STAGE);
    (e.screen).update(e.cx, |screen, cx| {
        let bardo = screen.bardo.read(cx);
        bardo.set_who_appears(e.video, Vec::new()).unwrap();
    });
    e.video(e.video, STAGE);
    let ids: Vec<String> = (e.screen).update(e.cx, |screen, cx| {
        let notices = screen.unsaved_notices(STAGE, cx);
        let actions = notices.iter().flat_map(|notice| &notice.actions);
        actions.map(|action| action.id.to_string()).collect()
    });
    assert_eq!(
        ids,
        [
            format!("copy-{}", field.code()),
            format!("discard-{}", field.code())
        ]
    );
}
