//! What is typed in the scene chat and not sent (issue #1011).

use bardo_app::bardo_domain::ChatTarget;

use super::composed_form::AGAIN;
use super::*;

impl Open<'_> {
    fn chat(&mut self, index: usize, target: ChatTarget) -> TypedText {
        let field = self.scene(index, SceneText::Chat(target));
        self.show(field);
        field
    }

    fn drawn(&mut self) {
        self.cx.update(|window, cx| window.draw(cx).clear(cx));
        self.cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn a_request_not_sent_waits_for_its_scene(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let field = e.chat(0, ChatTarget::Image);
    e.put(field, TYPED);
    assert_eq!(e.notices(Stage::Scenes), Vec::<String>::new());
    assert!(!e.unsaved_at(Stage::Scenes), "it is sent, never saved");
    let says = [format!("unsaved-{}", field.code())];
    let other = e.other();

    // Closed, on another video, project or start: a notice brings it back.
    (e.screen).update(e.cx, |screen, cx| screen.close_scene_chat(cx));
    e.cx.run_until_parked();
    for way in ["closed", "a video", "a project", "a restart"] {
        match way {
            "a video" => {
                e.video(other, Stage::Scenes);
                assert_eq!(e.kept(field), Some((TYPED.into(), String::new())));
                assert_eq!(e.notices(Stage::Scenes), Vec::<String>::new());
                e.video(e.video, Stage::Scenes);
            }
            "a project" => {
                e.another_bardo_project();
                e.video(e.video, Stage::Scenes);
            }
            "a restart" => e.reopened(Stage::Scenes),
            _ => {}
        }
        assert_eq!(e.holds(field), None, "{way}");
        assert_eq!(e.notices(Stage::Scenes), says, "{way}");
        e.show(field);
        assert_eq!(e.holds(field).as_deref(), Some(TYPED), "{way}");
        assert_eq!(e.notices(Stage::Scenes), Vec::<String>::new(), "{way}");
    }
    assert!(!e.waits(SceneAction::Redraw(0)), "nothing paid goes by it");
}

/// The chat turns to the clip, or to another scene: what is typed goes
/// along, unless words wait there already. Then each keeps its own.
#[gpui_kit::test]
fn the_words_follow_the_chat_and_replace_none(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let image = e.chat(0, ChatTarget::Image);
    e.put(image, TYPED);
    let clip = e.chat(0, ChatTarget::Clip);
    assert_eq!(e.holds(clip).as_deref(), Some(TYPED), "it goes along");
    let image = e.chat(1, ChatTarget::Image);
    assert_eq!(e.holds(image).as_deref(), Some(""));
    e.put(image, "Two");
    let clip = e.chat(1, ChatTarget::Clip);
    let again = e.chat(1, ChatTarget::Image);
    assert_eq!(e.holds(again).as_deref(), Some("Two"));
    assert_eq!(e.holds(clip), None);

    // Docked, it follows the scene picked.
    (e.screen).update(e.cx, |screen, cx| {
        screen.bardo.update(cx, |bardo, _| {
            let docked = bardo_app::bardo_domain::ChatPlacement::Bottom;
            bardo.set_chat_placement(docked).unwrap();
        });
    });
    e.drawn();
    let empty = e.scene(2, SceneText::Chat(ChatTarget::Image));
    e.pick(2);
    assert_eq!(e.holds(empty).as_deref(), Some("Two"), "it goes along");
    let first = e.scene(0, SceneText::Chat(ChatTarget::Clip));
    (e.screen).update_in(e.cx, |screen, window, cx| {
        screen.open_field(first, window, cx)
    });
    e.cx.run_until_parked();
    assert_eq!(e.holds(first).as_deref(), Some(TYPED));
    let kept = e.scene(2, SceneText::Chat(ChatTarget::Clip));
    e.put(first, "");
    (e.screen).update(e.cx, |screen, _| {
        screen.keep_text(
            kept,
            Some(bardo_app::bardo_domain::UnsavedText {
                text: "Clip of three".into(),
                over: String::new(),
            }),
        );
    });
    e.pick(2);
    e.drawn();
    assert_eq!(e.holds(kept).as_deref(), Some("Clip of three"));
    e.pick(0);
    e.drawn();
    assert_eq!(e.holds(first).as_deref(), Some(TYPED), "each its own");
}

/// The scenes were planned again: the words are left over.
#[gpui_kit::test]
fn a_request_for_scenes_planned_again_is_left_over(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let field = e.chat(0, ChatTarget::Image);
    e.put(field, TYPED);
    for sql in AGAIN {
        e.raw.execute(sql, [e.video.to_string()]).unwrap();
    }
    e.reload();
    assert_eq!(e.holds(field), None);
    assert_eq!(
        e.notices(Stage::Scenes),
        [format!("unsaved-{}", field.code())]
    );
}

/// *Show* leaves the keyboard after the words, in a box that is in sight,
/// in the scenes' every form; the same for how someone appears.
#[gpui_kit::test]
fn what_show_opens_is_in_sight(cx: &mut TestAppContext) {
    use bardo_app::bardo_domain::UiStyle;

    let folder = tempfile::tempdir().unwrap();
    let mut e = Open::new(folder.path(), false, cx);
    e.video(e.video, Stage::Scenes);
    let chat = e.scene(0, SceneText::Chat(ChatTarget::Image));
    let who = (e.screen).read_with(e.cx, |screen, _| screen.who_appears.clone());
    let items = who.update_in(e.cx, |who, window, cx| who.pick_for_tests(2, window, cx));
    e.cx.run_until_parked();
    let last = TypedText::Appears(items[1]);
    e.put(last, TYPED);
    let at = who.read_with(e.cx, |who, _| who.place_for_tests(items[1]));
    let instruction: &'static str = format!("who-appears-{at}").leak();
    e.show(chat);
    e.put(chat, "Darker");
    for style in UiStyle::ALL {
        for (width, height) in [(1260., 780.), (1260., 900.), (640., 600.)] {
            let said = format!("{style:?} {width}x{height}");
            (e.screen).update(e.cx, |screen, cx| screen.close_scene_chat(cx));
            let mut screen = crate::covered_tests::Screen {
                shell: e.shell.clone(),
                cx: &mut *e.cx,
            };
            screen.open(*style, GuidePlace::Stage(Stage::Scenes), width, height);
            e.video(e.video, Stage::Scenes);
            e.drawn();
            for (field, selector) in [(chat, "scene-chat-box"), (last, instruction)] {
                e.screen.update_in(e.cx, |screen, window, cx| {
                    let action = screen.show_field(field, cx);
                    window.defer(cx, move |window, cx| {
                        (action.on_click)(&gpui_kit::ClickEvent::default(), window, cx)
                    });
                });
                for _ in 0..3 {
                    e.drawn();
                }
                crate::leading_tests::in_view(selector, &said, e.cx);
                let before = e.holds(field).unwrap();
                e.cx.simulate_input("!");
                e.cx.run_until_parked();
                assert_eq!(e.holds(field), Some(format!("{before}!")), "{said}");
            }
            (e.screen).update_in(e.cx, |screen, window, cx| screen.close_settings(window, cx));
        }
    }
}
